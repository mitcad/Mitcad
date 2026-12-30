// SPDX-License-Identifier: MIT
// Port patch 7191: both edges of a hole's mouth across a slight valley rounded
// at once.
//
// A hole down through a valley of a few degrees: its mouth is two convex edges
// that meet in the valley. Both given, they were one contour that ran on
// round the whole mouth, over both ends of the valley; rounded, its body was
// not valid and 696 or 659 mm3 larger where 10.5 mm3 belong away. The contour
// of each edge ends at the valley now, as with one edge given (port patch
// 7150) and as at a steeper valley.
//
// Where the two roundings meet, the slope of the valley cuts the other side's
// rounding along 0.012 mm (ChFi3d_ComputeCurves). The walk of that cut kept
// one point of its line between the two ends and gave up; the corner was
// filled another way, and with the hole's seam a few degrees before the
// valley the body was 231 mm3 too small.
//
// What stays one contour: the mouth chamfered; a square hole's mouth, whose
// walls are flat where the valley ends; and a rim along a flat face that
// kinks inwards, open or closed.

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
  // (The print's flat top is the floor; turned over, it opens upwards.)
  const gp_Ax2 up(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  TopoDS_Shape print = BRepPrimAPI_MakeCone(up, kRim, kOuter, height).Shape();
  drill(mouth, print, seam);
  // What stands above the cone's top goes too.
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, 0.75 * height), gp_Pnt(50.0, 50.0, 40.0)).Shape();
  mouth.body               = BRepAlgoAPI_Cut(mouth.body, above).Shape();
  return mouth;
}

// A valley along x, its sides rising by `a` degrees at y < 0, by `b` at y > 0.
// The hole's axis at `at` on it.
Mouth in_straight_valley(double a, double b, double seam, double at = 0.0) {
  Mouth mouth;
  mouth.at     = at;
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

struct Dressed {
  int    contours = 0;
  double taken    = 0.0; // 0 where there is no one valid closed solid
};

// The edges' dressup, the edges selected as MitCad does.
Dressed dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, Kind kind, double size) {
  CHECK(!edges.empty());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  Dressed      result;
  TopoDS_Shape shape;
  if (kind == Kind::Bevel) {
    BRepFilletAPI_MakeChamfer chamfer(body);
    chamfer.SetTangentEdges(true);
    chamfer.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (chamfer.Contour(edge) == 0) {
        chamfer.Add(size, edge);
      }
    }
    result.contours = chamfer.NbContours();
    shape           = port::built(chamfer, "chamfer");
  } else {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(size, edge);
      }
    }
    result.contours = fillet.NbContours();
    shape           = port::built(fillet, "fillet");
  }
  const bool ok = port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (ok) {
    CHECK(port::max_tolerance(shape) < 0.02);
    result.taken = port::volume_of(body) - port::volume_of(shape);
  }
  return result;
}

void check(const char* what, const Mouth& mouth, Kind kind, double size = 1.0) {
  const Dressed first  = dressed(mouth.body, edges_on(mouth, 1), kind, size);
  const Dressed second = dressed(mouth.body, edges_on(mouth, 2), kind, size);
  const Dressed both   = dressed(mouth.body, edges_on(mouth, 0), kind, size);
  std::printf("%s, %s by %g: %.6f and %.6f taken away, together %.6f, both at once %.6f in %d contours\n", what,
              kind == Kind::Bevel ? "chamfered" : "rounded", size, first.taken, second.taken,
              first.taken + second.taken, both.taken, both.contours);
  CHECK(first.taken > 0.0 && second.taken > 0.0);
  CHECK(both.contours == (kind == Kind::Round ? 2 : 1));
  CHECK(std::abs(first.taken + second.taken - both.taken) <= 0.01 * both.taken);
}

void test_round_valley_of_3_degrees() {
  for (const double seam : {0.0, 180.0}) {
    check("a round valley of 3 degrees", in_round_valley(3.0, seam), Kind::Round);
  }
  check("a round valley of 3 degrees", in_round_valley(3.0, 0.0), Kind::Round, 2.0);
  check("a round valley of 3 degrees", in_round_valley(3.0, 0.0), Kind::Bevel);
}

// The mouth crosses the valley at 101.5 degrees from the outward direction.
void test_seam_a_little_before_the_valley() {
  for (const double seam : {95.0, 100.0}) {
    check("a round valley of 3 degrees, the seam near its end", in_round_valley(3.0, seam), Kind::Round);
  }
}

void test_straight_valley_of_3_degrees() {
  check("a straight valley of 3 degrees, flat on one side", in_straight_valley(0.0, 3.0, 0.0), Kind::Round);
  check("a straight valley of 1.5 degrees on each side", in_straight_valley(1.5, 1.5, 0.0), Kind::Round);
}

// A square hole of 16 with corners of radius 3 across the same valley.
void test_square_mouth_stays_one_contour() {
  const TopoDS_Shape sharp = BRepPrimAPI_MakeBox(gp_Pnt(-8.0, -8.0, -45.0), gp_Pnt(8.0, 8.0, 45.0)).Shape();
  const TopoDS_Shape tool  = port::rounded(
    sharp, port::edges_where(sharp, [](const gp_Pnt& mid) { return std::abs(mid.Z()) < 1e-6; }), 3.0);
  CHECK(port::valid(tool));
  // (The valley's block with no round hole in it: drilled beside it.)
  Mouth valley = in_straight_valley(0.0, 3.0, 0.0, 20.0);
  valley.body  = BRepAlgoAPI_Cut(valley.body, tool).Shape();
  const std::vector<TopoDS_Edge> mouth = port::edges_where(valley.body, [&](const gp_Pnt& mid) {
    return std::abs(mid.X()) < 8.001 && std::abs(mid.Y()) < 8.001
           && std::abs(mid.Z() - valley.height(mid.X(), mid.Y())) < 1e-4;
  });
  CHECK(mouth.size() == 10); // (the two sides across the valley are two edges each)
  const Dressed one = dressed(valley.body, mouth, Kind::Round, 1.0);
  // The corner's section along the mouth, 58.8 long.
  const double expected = (1.0 - 45.0 * kDegree) * (40.0 + 2.0 * 180.0 * kDegree * 3.0);
  std::printf("a square mouth, rounded by 1: %.6f of about %.6f taken away in %d contours\n", one.taken, expected,
              one.contours);
  CHECK(one.contours == 1);
  CHECK(std::abs(one.taken - expected) <= 0.03 * expected);
}

// A plate 1 thick, 40 long, its far side kinking inwards by 1.4 degrees in the
// middle: the top's whole rim, and the two edges at the kink alone. The plate's
// corners are sharp or rounded with 3, where the rim comes round to itself.
void test_rim_that_kinks_inwards_is_one_contour() {
  constexpr double           kSize = 0.263;
  const double               far_y = 20.0 * rise(0.7);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-20.0, -10.0, 0.0));
  outline.Add(gp_Pnt(20.0, -10.0, 0.0));
  outline.Add(gp_Pnt(20.0, far_y, 0.0));
  outline.Add(gp_Pnt(0.0, 0.0, 0.0));
  outline.Add(gp_Pnt(-20.0, far_y, 0.0));
  outline.Close();
  const TopoDS_Shape sharp =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(0.0, 0.0, 1.0)).Shape();
  const TopoDS_Shape plate = port::rounded(sharp,
                                           port::edges_where(sharp,
                                                             [](const gp_Pnt& mid) {
                                                               return std::abs(mid.Z() - 0.5) < 1e-6
                                                                      && std::abs(mid.X()) > 19.0
                                                                      && std::abs(mid.Y() + 5.0) > 4.0;
                                                             }),
                                           3.0);
  CHECK(port::valid(plate));
  const auto   onTop    = [](const gp_Pnt& mid) { return std::abs(mid.Z() - 1.0) < 1e-6; };
  const auto   atKink   = [&](const gp_Pnt& mid) { return onTop(mid) && std::abs(mid.X()) < 15.0 && mid.Y() > -1.0; };
  const double kRound   = 1.0 - 0.25 * 180.0 * kDegree;
  const double kinked   = 40.0 / std::cos(0.7 * kDegree);
  for (const Kind kind : {Kind::Bevel, Kind::Round}) {
    const double  section = (kind == Kind::Bevel ? 0.5 : kRound) * kSize * kSize;
    const Dressed atIt    = dressed(sharp, port::edges_where(sharp, atKink), kind, kSize);
    CHECK(atIt.contours == 1);
    CHECK(std::abs(atIt.taken - section * kinked) <= 0.01 * section * kinked);
    const std::vector<TopoDS_Edge> rim    = port::edges_where(plate, onTop);
    const Dressed                  whole  = dressed(plate, rim, kind, kSize);
    CHECK(whole.contours == 1);
    // (The bends of the four round corners take a little off.)
    double length = 0.0;
    for (const TopoDS_Edge& edge : rim) {
      GProp_GProps props;
      BRepGProp::LinearProperties(edge, props);
      length += props.Mass();
    }
    CHECK(std::abs(whole.taken - section * length) <= 0.02 * section * length);
    std::printf("a rim that kinks inwards, %s: %.6f taken away of %.6f, the whole rim %.6f of %.6f\n",
                kind == Kind::Bevel ? "chamfered" : "rounded", atIt.taken, section * kinked, whole.taken,
                section * length);
  }
}

} // namespace

MITCAD_PORT_TEST("7191", test_round_valley_of_3_degrees);
MITCAD_PORT_TEST("7191", test_straight_valley_of_3_degrees);
MITCAD_PORT_TEST("7191", test_seam_a_little_before_the_valley);
MITCAD_PORT_TEST("7191", test_square_mouth_stays_one_contour);
MITCAD_PORT_TEST("7191", test_rim_that_kinks_inwards_is_one_contour);
