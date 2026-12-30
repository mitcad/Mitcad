// SPDX-License-Identifier: MIT
// Port patch 8045: two roundings at the end of a slight ridge meet in their
// cut also where the seam of the wall comes down beside that ridge.
//
// A flat strip between two slopes that fall by 9 degrees, a boss of radius 30
// across it, its foot rounded or chamfered by 1.27. The boss's side is one face, cut open
// along its seam, and where the seam lies is of no account to the shape. In the
// middle of the strip it lies `at` degrees from the two ridges: the strip's
// rounding starts there, passes the ridge's end and is prolonged once round the
// boss, to end `at` degrees short of that ridge's end again, a turn on.
//
// Port patch 7268 took the ridge's end for the place a turn on where the
// contact ends within 18 degrees of it. The roundings of the strip and of the
// slope then did not meet, and a small face filled each of the two corners
// beside the seam: a valid body with two faces more. The foot's chamfer was not
// built at all.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kBoss   = 30.0;
constexpr double kHalf   = 50.0;
constexpr double kSize   = 1.27;

// The top over y: flat to the ridges, `half` from the middle, then falling.
double top_at(double y, double half) { return -std::max(std::abs(y) - half, 0.0) * std::tan(9.0 * kDegree); }

enum class Kind { Round, Bevel };

struct Dressed {
  bool   valid  = false;
  int    faces  = 0;
  double volume = 0.0; // what the rounding or the chamfer adds
};

// The edges given to the maker, a chain ending where it turns.
template <typename Maker> void give(Maker& maker, const std::vector<TopoDS_Edge>& edges) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
}

// The boss's foot rounded or chamfered, the ridges `at` degrees from the
// strip's middle and the boss's seam at `seam`.
Dressed foot_dressed(Kind kind, double at, double seam) {
  const double               half = kBoss * std::sin(at * kDegree);
  const double               low  = top_at(kHalf, half);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kHalf, -half, 0.0));
  outline.Add(gp_Pnt(-kHalf, half, 0.0));
  outline.Add(gp_Pnt(-kHalf, kHalf, low));
  outline.Add(gp_Pnt(-kHalf, kHalf, -30.0));
  outline.Add(gp_Pnt(-kHalf, -kHalf, -30.0));
  outline.Add(gp_Pnt(-kHalf, -kHalf, low));
  outline.Close();
  const TopoDS_Shape roof =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kHalf, 0.0, 0.0)).Shape();
  const gp_Ax2       axis(gp_Pnt(0.0, 0.0, -25.0),
                    gp_Dir(0.0, 0.0, 1.0),
                    gp_Dir(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0));
  const TopoDS_Shape body = BRepAlgoAPI_Fuse(roof, BRepPrimAPI_MakeCylinder(axis, kBoss, 45.0).Shape()).Shape();

  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [half](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X(), mid.Y()) - kBoss) < 1e-4 && std::abs(mid.Z() - top_at(mid.Y(), half)) < 1e-4;
  });
  CHECK(foot.size() == 5); // two arcs on the strip, two on the slopes, one of them in two at the seam
  TopoDS_Shape shape;
  if (kind == Kind::Bevel) {
    BRepFilletAPI_MakeChamfer chamfer(body);
    chamfer.SetTangentEdges(true);
    give(chamfer, foot);
    for (const TopoDS_Edge& edge : foot) {
      if (chamfer.Contour(edge) == 0) {
        chamfer.Add(kSize, edge);
      }
    }
    shape = port::built(chamfer, "chamfer");
  } else {
    BRepFilletAPI_MakeFillet fillet(body);
    give(fillet, foot);
    for (const TopoDS_Edge& edge : foot) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(kSize, edge);
      }
    }
    shape = port::built(fillet, "fillet");
  }
  Dressed result;
  result.valid = port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
  if (result.valid) {
    result.faces  = port::count_of(shape, TopAbs_FACE);
    result.volume = port::volume_of(shape) - port::volume_of(body);
  }
  return result;
}

void same_as_with_the_seam_on_a_slope(Kind kind) {
  for (const double at : {12.1, 17.5, 18.5}) {
    const Dressed far = foot_dressed(kind, at, 90.0), between = foot_dressed(kind, at, 0.0);
    std::printf("%s, ridges %g degrees from the seam: %d faces, %.6f mm3 added; seam on a slope: %d, %.6f\n",
                kind == Kind::Bevel ? "chamfer" : "rounding", at, between.faces, between.volume, far.faces, far.volume);
    CHECK(far.valid && between.valid);
    CHECK(far.faces == 16);
    CHECK(between.faces == far.faces); // one arc in two at the seam either way, no face at a corner
    CHECK(std::abs(between.volume - far.volume) <= 1e-4 * far.volume);
  }
}

// 12.1 degrees is the reported wall's; 17.5 and 18.5 lie on either side of the
// 0.05 of a turn within which 7268 takes the place a turn on.
void test_foot_rounded_with_the_seam_between_two_ridges() { same_as_with_the_seam_on_a_slope(Kind::Round); }

void test_foot_chamfered_with_the_seam_between_two_ridges() { same_as_with_the_seam_on_a_slope(Kind::Bevel); }

// The seam nearer to one ridge than to the other.
void test_foot_rounded_with_the_seam_nearer_one_ridge() {
  const Dressed aside = foot_dressed(Kind::Round, 12.1, 3.0);
  std::printf("ridges 12.1 degrees from the middle, the seam 3 degrees off it: %d faces and %.6f mm3 added\n",
              aside.faces, aside.volume);
  CHECK(aside.valid);
  CHECK(aside.faces == 16);
}

} // namespace

MITCAD_PORT_TEST("8045", test_foot_rounded_with_the_seam_between_two_ridges);
MITCAD_PORT_TEST("8045", test_foot_chamfered_with_the_seam_between_two_ridges);
MITCAD_PORT_TEST("8045", test_foot_rounded_with_the_seam_nearer_one_ridge);
