// SPDX-License-Identifier: MIT
// Port patch 7268: the place of a hole's seam does not change the body when
// the hole's mouth in a valley is rounded or chamfered.
//
// A hole of radius 8 goes down through a valley: a round one, a flat floor of
// radius 20 with a cone rising from its rim, the hole's axis on the rim; or a
// straight one. The hole's wall is one face, cut open along its seam, and
// where that seam lies is of no account to the shape.
//
// - Both edges of the mouth in the round valley rounded at once by 1. The
//   mouth crosses the valley at 101.5 degrees from the outward direction, and
//   the flat side's rounding begins where its contact on the floor does, at
//   103.003: with the seam at 103 it began 0.0004 mm from the seam, and the
//   body was not valid and 185 mm3 (at 3 degrees) or 226 (at 6) smaller, where
//   10.5 and 10.0 belong away. So too where the seam lies on the start of that
//   contact itself (103.003), where the two roundings' contacts on the wall
//   cross (102.832 at 3 degrees, 102.660 at 6), and on the other side (257: at
//   6 degrees the rounding failed there).
// - One edge alone in a straight valley of 3 degrees, the seam away from the
//   valley: the other side's edge is then two edges that meet at the seam. The
//   edge of the side without the seam took 5.7415 mm3 away rounded where
//   5.5441 belong, and the body passed the checker.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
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
constexpr double kRim    = 20.0;
constexpr double kHole   = 8.0;
constexpr double kOuter  = 44.0;

double rise(double degrees) { return std::tan(degrees * kDegree); }

// A body with a hole down through a valley, the valley's height over a point,
// whether a point is on its first side, and the hole's axis on x.
struct Mouth {
  TopoDS_Shape                          body;
  std::function<double(double, double)> height;
  std::function<bool(double, double)>   first;
  double                                at = 0.0;
};

void drill(Mouth& mouth, const TopoDS_Shape& print, double seam) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, -35.0), gp_Pnt(30.0, 30.0, 20.0)).Shape();
  const gp_Ax2       axis(gp_Pnt(mouth.at, 0.0, -40.0),
                    gp_Dir(0.0, 0.0, 1.0),
                    gp_Dir(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0));
  mouth.body = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(block, print).Shape(),
                               BRepPrimAPI_MakeCylinder(axis, kHole, 80.0).Shape())
                 .Shape();
}

// A flat floor at z = 0 with a cone rising from its rim.
Mouth in_round_valley(double degrees, double seam) {
  Mouth        mouth;
  const double height = (kOuter - kRim) * rise(degrees);
  mouth.height        = [degrees](double x, double y) { return std::max(std::hypot(x, y) - kRim, 0.0) * rise(degrees); };
  mouth.first         = [](double x, double y) { return std::hypot(x, y) < kRim; };
  mouth.at            = kRim;
  const gp_Ax2       up(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape print = BRepPrimAPI_MakeCone(up, kRim, kOuter, height).Shape();
  drill(mouth, print, seam);
  // What stands above the cone's top goes too.
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, 0.75 * height), gp_Pnt(50.0, 50.0, 40.0)).Shape();
  mouth.body               = BRepAlgoAPI_Cut(mouth.body, above).Shape();
  return mouth;
}

// A valley along x, its sides rising by `a` degrees at y < 0, by `b` at y > 0.
Mouth in_straight_valley(double a, double b, double seam) {
  Mouth mouth;
  mouth.height = [a, b](double, double y) { return std::abs(y) * rise(y < 0.0 ? a : b); };
  mouth.first  = [](double, double y) { return y < 0.0; };
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kOuter, 0.0, 0.0));
  outline.Add(gp_Pnt(-kOuter, kOuter, kOuter * rise(b)));
  outline.Add(gp_Pnt(-kOuter, kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, kOuter * rise(a)));
  outline.Close();
  drill(mouth,
        BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kOuter, 0.0, 0.0)).Shape(),
        seam);
  return mouth;
}

// The mouth's edges on the first side (1), on the second (2) or on both (0).
std::vector<TopoDS_Edge> edges_on(const Mouth& mouth, int side) {
  return port::edges_where(mouth.body, [&](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X() - mouth.at, mid.Y()) - kHole) < 1e-4
           && std::abs(mid.Z() - mouth.height(mid.X(), mid.Y())) < 1e-4
           && (side == 0 || mouth.first(mid.X(), mid.Y()) == (side == 1));
  });
}

enum class Kind { Bevel, Round };

// What the edges' dressup by 1 takes away, the edges selected as MitCad does;
// 0 where there is no one valid closed solid.
double taken(const Mouth& mouth, int side, Kind kind) {
  const std::vector<TopoDS_Edge> edges = edges_on(mouth, side);
  CHECK(!edges.empty());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  TopoDS_Shape shape;
  if (kind == Kind::Bevel) {
    BRepFilletAPI_MakeChamfer chamfer(mouth.body);
    chamfer.SetTangentEdges(true);
    chamfer.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (chamfer.Contour(edge) == 0) {
        chamfer.Add(1.0, edge);
      }
    }
    shape = port::built(chamfer, "chamfer");
  } else {
    BRepFilletAPI_MakeFillet fillet(mouth.body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(1.0, edge);
      }
    }
    shape = port::built(fillet, "fillet");
  }
  const bool ok = port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    return 0.0;
  }
  CHECK(port::max_tolerance(shape) < 0.02);
  return port::volume_of(mouth.body) - port::volume_of(shape);
}

// Both edges at once, the seam where the flat side's contact starts and where
// the contacts cross, on either side, against the seam at 0.
void test_both_edges_rounded_with_the_seam_where_a_contact_starts() {
  for (const double degrees : {3.0, 6.0}) {
    const double right = taken(in_round_valley(degrees, 0.0), 0, Kind::Round);
    CHECK(right > 9.0 && right < 11.0);
    for (const double seam : {103.0, 103.003, degrees < 4.0 ? 102.83172607 : 102.66018874, 257.0}) {
      const double moved = taken(in_round_valley(degrees, seam), 0, Kind::Round);
      std::printf("a round valley of %g degrees, both edges rounded: %.6f mm3 taken away, %.6f with the seam at %.8g\n",
                  degrees, right, moved, seam);
      CHECK(std::abs(moved - right) <= 0.01 * right);
    }
  }
}

// Each edge alone, the seam in the valley and away from it, against both at
// once.
void check_each_alone(double a, double b, double seam) {
  for (const Kind kind : {Kind::Round, Kind::Bevel}) {
    const Mouth  still = in_straight_valley(a, b, 0.0), moved = in_straight_valley(a, b, seam);
    const char*  what    = kind == Kind::Round ? "rounded" : "chamfered";
    const double first   = taken(moved, 1, kind), second = taken(moved, 2, kind);
    const double first0  = taken(still, 1, kind), second0 = taken(still, 2, kind);
    const double both    = taken(moved, 0, kind);
    std::printf("a valley of %g and %g degrees, each edge %s alone: %.6f and %.6f mm3 taken away with the seam at %g, "
                "%.6f and %.6f with it in the valley, both at once %.6f\n",
                a, b, what, first, second, seam, first0, second0, both);
    CHECK(first0 > 5.0 && second0 > 5.0);
    CHECK(std::abs(first - first0) <= 0.001 * first0);
    CHECK(std::abs(second - second0) <= 0.001 * second0);
    CHECK(std::abs(first + second - both) <= 0.01 * both);
  }
}

void test_one_edge_alone_with_the_seam_away_from_the_valley() {
  check_each_alone(0.0, 3.0, 45.0);
  check_each_alone(1.5, 1.5, 90.0);
}

} // namespace

MITCAD_PORT_TEST("7268", test_both_edges_rounded_with_the_seam_where_a_contact_starts);
MITCAD_PORT_TEST("7268", test_one_edge_alone_with_the_seam_away_from_the_valley);
