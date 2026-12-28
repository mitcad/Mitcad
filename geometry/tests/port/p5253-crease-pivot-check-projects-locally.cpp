// SPDX-License-Identifier: MIT
// Port patch 5253: the crease pivot's check whether the cut of a blend by
// the face at the end leaves that face (ChFi3d_CutLeavesFace, patch 1620)
// projects locally from the last foot (mitcad#5253, follow-up of
// mitcad#5237).
//
// The check projects nine points of the cut's chord on the blend's surface
// and on the face's plane in turn. Each projection on the blend was a new
// GeomAPI_ProjectPointOnSurf, which samples the whole surface first: on a
// wavy plate's long B-spline blends some 20 ms a projection, about 25 of
// them at each corner whose end crease is acute, most of the plate's
// rounding, for a try that is then not taken. With the patch the surface is
// sampled once per check and the steps after a point's first projection
// search locally from the last foot; the feet, and so the answer and the
// body, are the same.
//
// The bound is a ratio, not a wall-clock limit (as 4966's), on two plates
// of 24.5 waves whose ends mirror each other: with its top rising and its
// bottom falling from both end faces, every end crease is acute and the
// check is asked at all eight corners; with its top falling and its bottom
// rising, every end crease is obtuse and the check is never asked. The two
// share their blends (the same waves, lengths and curvatures) and every
// other cost of the rounding, so the load of the machine cancels out of the
// ratio: 1.3 with the patch, 8.9 without it in the OCCT lab (case
// 5253-wavy-plate-corners-crease-pivot-check, the shortest of two runs).
// One run of each under a ratio of 2 is enough; three are made before it is
// found over the limit of 3.
// The bodies are checked too: valid, the plate's 6 faces and the 4 blends,
// each blend of the area of a quarter of the ball's circle swept along its
// edge. The pivot's own cases (the check answering yes) are 1620's test,
// geometry.fillet_crease_end_corner.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The plates: waves of amplitude 0.5 and length 4, kPoles poles 0.5 apart
// over kLength (24.5 waves, so each end mirrors the other), 5 thick between
// the waves' axes, extruded 20; the four long wavy edges rounded with 0.5.
constexpr int kPoles = 197;
constexpr double kLength = 98.0;
constexpr double kRadius = 0.5;
// The acute plate's rounding takes at most this many times as long as the
// obtuse plate's.
constexpr double kRatio = 3.0;
// A round under this proves it, and no other is run (one between the two may
// be a burst of load on one plate).
constexpr double kPlainRatio = 2.0;

// A cubic B-spline whose poles lie on z = z0 + sign 0.5 sin(2 pi x / 4),
// 0.5 apart for x from 0 to kLength (clamped).
occ::handle<Geom_BSplineCurve> wave(double z0, double sign) {
  NCollection_Array1<gp_Pnt> poles(1, kPoles);
  for (int i = 0; i < kPoles; ++i) {
    const double x = kLength * i / (kPoles - 1.0);
    poles(i + 1) = gp_Pnt(x, 0.0, z0 + sign * 0.5 * std::sin(2.0 * kPi * x / 4.0));
  }
  constexpr int kKnots = kPoles - 2;
  NCollection_Array1<double> knots(1, kKnots);
  NCollection_Array1<int> mults(1, kKnots);
  for (int k = 0; k < kKnots; ++k) {
    knots(k + 1) = k;
    mults(k + 1) = (k == 0 || k == kKnots - 1) ? 4 : 1;
  }
  return new Geom_BSplineCurve(poles, knots, mults, 3);
}

// The plate between a top wave about z = 5 and a bottom wave about z = 0,
// closed by straight ends and extruded 20 along y. `acute`: the top rises
// from both end faces and the bottom falls (the end creases acute); else
// the other way round (obtuse).
TopoDS_Shape wavy_plate(bool acute) {
  const occ::handle<Geom_BSplineCurve> top = wave(5.0, acute ? 1.0 : -1.0);
  const occ::handle<Geom_BSplineCurve> bottom = wave(0.0, acute ? -1.0 : 1.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(top).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(top->EndPoint(), bottom->EndPoint()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(bottom).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(bottom->StartPoint(), top->StartPoint()).Edge());
  const gp_Pln plane(gp_Ax3(gp::Origin(), gp::DY(), gp::DX()));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 20, 0)).Shape();
}

// The edges of a shape lying on a B-spline curve: the four long wavy ones.
std::vector<TopoDS_Edge> wavy_edges_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Edge> edges;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_BSplineCurve) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// The plate's wavy edges rounded; its seconds in `seconds`.
TopoDS_Shape rounded_plate(const TopoDS_Shape& plate, double& seconds) {
  const std::vector<TopoDS_Edge> edges = wavy_edges_of(plate);
  CHECK(edges.size() == 4);
  const auto start = std::chrono::steady_clock::now();
  const TopoDS_Shape result = port::rounded(plate, edges, kRadius);
  seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  return result;
}

// The rounding valid, with the plate's 6 faces and the 4 blends (its
// B-spline faces; the wavy faces are extrusions), each blend a quarter of
// the ball's circle swept along a wavy edge: of area R pi / 2 times the
// edge's length within 0.5 % (the edges' corners are right angles, the
// wavy faces ruled along y and square to the sides; the waves' turns and
// the ends' slants change it by a few tenths of a percent at most; the
// lab measured 85.83 to 85.88 mm2 against 85.85). (The areas integrated to
// 1e-9: OCCT's default integration is 1.4 % off on these blends, and the
// plate's planar faces bounded by the long waves are integrated wrongly
// at any tolerance, so neither their areas nor the volumes are used.)
void check_rounded(const TopoDS_Shape& plate, const TopoDS_Shape& result, const char* what) {
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = wavy_edges_of(plate);
  const double length = edges.empty() ? 0.0 : GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edges.front()), 1.0e-9);
  const double expected = kRadius * 0.5 * kPi * length;
  int blends = 0;
  for (TopExp_Explorer faces(result, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    ++blends;
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props, 1.0e-9);
    std::printf("%s: a blend of %.4f mm2 (%.4f along an edge of %.4f mm)\n", what, props.Mass(), expected, length);
    CHECK(std::abs(props.Mass() - expected) < 0.005 * expected);
  }
  std::printf("%s: valid %d, %d faces, %d blends\n", what, port::valid(result) ? 1 : 0,
              port::count_of(result, TopAbs_FACE), blends);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 10);
  CHECK(blends == 4);
}

// The bound: the acute plate's rounding takes at most kRatio times the
// obtuse plate's (the shortest of up to three interleaved runs of each, one
// where it is within kPlainRatio), and both bodies are right.
void test_crease_pivot_check_projects_locally() {
  const TopoDS_Shape acute = wavy_plate(true);
  const TopoDS_Shape obtuse = wavy_plate(false);
  double acute_seconds = 1e300;
  double obtuse_seconds = 1e300;
  for (int round = 0; round < 3; ++round) {
    double seconds = 0.0;
    const TopoDS_Shape acute_rounded = rounded_plate(acute, seconds);
    acute_seconds = std::min(acute_seconds, seconds);
    const TopoDS_Shape obtuse_rounded = rounded_plate(obtuse, seconds);
    obtuse_seconds = std::min(obtuse_seconds, seconds);
    if (round == 0) {
      check_rounded(acute, acute_rounded, "the plate with acute end creases");
      check_rounded(obtuse, obtuse_rounded, "the plate with obtuse end creases");
    }
    if (acute_seconds < kPlainRatio * obtuse_seconds) {
      break;
    }
  }
  const double ratio = acute_seconds / obtuse_seconds;
  std::printf("rounding of a wavy plate of 24.5 waves: %.3f s with acute end creases (the check asked at eight "
              "corners), %.3f s with obtuse ones, ratio %.2f\n",
              acute_seconds, obtuse_seconds, ratio);
  CHECK(ratio < kRatio);
}

} // namespace

MITCAD_PORT_TEST("5253", test_crease_pivot_check_projects_locally);
