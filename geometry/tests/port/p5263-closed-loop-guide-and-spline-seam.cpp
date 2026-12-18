// SPDX-License-Identifier: MIT
// Port patch 5263: a rounding round a closed loop whose guide was joined at
// different speeds at its closure, and the rebuild of a spline face closed
// in both directions whose seams' curves on it are splines (mitcad#5263).
//
// The guide: a prism 3 high on a closed loop of five cubic edges on a
// circle of radius 3 (from 0, 10, 100, 190 and 280 degrees), each edge
// eight times as fast at its end as at its start, the third one split at
// its middle into two pieces joined C1 only. Its top loop is rounded with
// 1, started from each of its five edges. The guide is joined from the
// edges' curves, each one's speed matched to the one before it, so the
// closure's speeds differ 8^5 times, more than the loop's longest edge
// (4.87 mm) is longer than its shortest (0.52 mm), so the patch joins the
// guide again from the edges' approximations. Without the patch the
// rounding started from the second edge came out a face short and not
// valid; with it every start gives the same valid rounding of 12 faces. The
// boundary: the same loop with each edge four times as fast at its start as
// at its end (the other way round), valid either way.
//
// The seam: a torus of radii 20 and 5 converted to splines, cut by a box
// notch across its outer equator (its seam of revolution) beside the
// tube's seam; the notch's six edges on the torus rounded with 0.5. The
// torus face is rebuilt round the roundings from its pieces of outline;
// where the piece along one seam meets the piece along the other, the
// direction a seam closes the face was told only from curves that are
// lines, and the loop over the seam was left out: the rounded body not
// valid. With the patch it is valid, of the exact torus's rounded volume
// (the boundary: the exact torus, valid either way).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLoopRadius = 3.0; // the loop's circle
constexpr double kHeight     = 3.0; // the prism's height
constexpr double kRound      = 1.0; // the top loop's rounding

gp_Pnt on_circle(double angle) { return gp_Pnt(kLoopRadius * std::cos(angle), kLoopRadius * std::sin(angle), 0.0); }

gp_Vec along_circle(double angle) { return gp_Vec(-std::sin(angle), std::cos(angle), 0.0); }

gp_Pnt middle(const gp_Pnt& a, const gp_Pnt& b) { return gp_Pnt(0.5 * (a.XYZ() + b.XYZ())); }

// The prism on the loop of five cubic edges, each `ratio` times as fast at
// its end as at its start (the arc's own tangent length split so), the third
// one split at its middle into two pieces joined C1 only, the inner pole
// after the split moved 0.3 of their distance on.
TopoDS_Shape prism_on_loop(double ratio) {
  const double             angles[] = {0.0, 10.0, 100.0, 190.0, 280.0, 360.0};
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < 5; ++i) {
    const double t0 = angles[i] * test::kPi / 180.0, t1 = angles[i + 1] * test::kPi / 180.0;
    const double k  = 4.0 / 3.0 * std::tan((t1 - t0) / 4.0) * kLoopRadius;
    const gp_Pnt p0 = on_circle(t0), p3 = on_circle(t1);
    const gp_Pnt p1 = p0.Translated(along_circle(t0) * (k * 2.0 / (1.0 + ratio)));
    const gp_Pnt p2 = p3.Translated(along_circle(t1) * (-k * 2.0 * ratio / (1.0 + ratio)));
    occ::handle<Geom_Curve> curve;
    if (i == 2) {
      const gp_Pnt q1 = middle(p0, p1), m = middle(p1, p2), r2 = middle(p2, p3);
      const gp_Pnt q2 = middle(q1, m);
      gp_Pnt       r1 = middle(m, r2);
      r1.Translate(gp_Vec(q2, r1) * 0.3);
      NCollection_Array1<gp_Pnt> poles(1, 6);
      poles(1) = p0;
      poles(2) = q1;
      poles(3) = q2;
      poles(4) = r1;
      poles(5) = r2;
      poles(6) = p3;
      NCollection_Array1<double> knots(1, 3);
      knots(1) = 0.0;
      knots(2) = 0.5;
      knots(3) = 1.0;
      NCollection_Array1<int> mults(1, 3);
      mults(1) = 4;
      mults(2) = 2;
      mults(3) = 4;
      curve    = new Geom_BSplineCurve(poles, knots, mults, 3);
    } else {
      NCollection_Array1<gp_Pnt> poles(1, 4);
      poles(1) = p0;
      poles(2) = p1;
      poles(3) = p2;
      poles(4) = p3;
      curve    = new Geom_BezierCurve(poles);
    }
    wire.Add(BRepBuilderAPI_MakeEdge(curve).Edge());
  }
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, kHeight)).Shape();
}

// The prism's top loop rounded from each of its edges: every start valid,
// of 12 faces and one volume.
bool rounded_from_every_start(double ratio) {
  const TopoDS_Shape             body = prism_on_loop(ratio);
  const std::vector<TopoDS_Edge> top  = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kHeight) < 1e-9;
  });
  bool   ok    = port::valid(body) && top.size() == 5;
  double first = -1.0;
  for (size_t i = 0; i < top.size(); ++i) {
    const TopoDS_Shape r      = port::rounded(body, {top[i]}, kRound);
    const bool         good   = port::valid(r);
    const int          faces  = r.IsNull() ? 0 : port::count_of(r, TopAbs_FACE);
    const double       volume = r.IsNull() ? 0.0 : port::volume_of(r);
    std::printf("loop of speed ratio %g, rounded from edge %d: %s, %d faces, volume %.4f\n", ratio,
                static_cast<int>(i + 1), good ? "valid" : "not valid", faces, volume);
    ok = ok && good && faces == 12;
    if (first < 0.0) {
      first = volume;
    }
    // (The guides of different starts approximate the same loop: within
    // a ten-thousandth of the volume.)
    ok = ok && test::near(volume, first, 1e-4);
  }
  return ok;
}

void test_loop_joined_at_uneven_speeds_rounded_from_every_start() { CHECK(rounded_from_every_start(8.0)); }

void test_loop_joined_the_other_way_round() { CHECK(rounded_from_every_start(0.25)); }

// The torus (splines or exact) with the notch, and its edges on the torus
// face (the largest face).
TopoDS_Shape notched_torus(bool spline, std::vector<TopoDS_Edge>& on_torus) {
  TopoDS_Shape torus = BRepPrimAPI_MakeTorus(20.0, 5.0).Shape();
  if (spline) {
    torus = BRepBuilderAPI_NurbsConvert(torus, true).Shape();
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(22.0, 2.0, -2.0), 8.0, 4.0, 4.0).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(torus, notch).Shape();
  TopoDS_Face        largest;
  double             most = 0.0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const double area = port::area_of(f.Current());
    if (area > most) {
      most    = area;
      largest = TopoDS::Face(f.Current());
    }
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> torus_edges;
  TopExp::MapShapes(largest, TopAbs_EDGE, torus_edges);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> notch_edges;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    if (!f.Current().IsSame(largest)) {
      TopExp::MapShapes(f.Current(), TopAbs_EDGE, notch_edges);
    }
  }
  on_torus.clear();
  for (int i = 1; i <= torus_edges.Extent(); ++i) {
    if (notch_edges.Contains(torus_edges(i))) {
      on_torus.push_back(TopoDS::Edge(torus_edges(i)));
    }
  }
  return body;
}

double rounded_notch(bool spline, bool& good) {
  std::vector<TopoDS_Edge> edges;
  const TopoDS_Shape       body = notched_torus(spline, edges);
  const TopoDS_Shape       r    = port::rounded(body, edges, 0.5);
  good                          = port::valid(body) && edges.size() == 6 && port::valid(r);
  const double volume           = r.IsNull() ? 0.0 : port::volume_of(r);
  std::printf("%s torus, %d notch edges rounded: %s, %d faces, volume %.3f\n", spline ? "spline" : "exact",
              static_cast<int>(edges.size()), port::valid(r) ? "valid" : "not valid",
              r.IsNull() ? 0 : port::count_of(r, TopAbs_FACE), volume);
  return volume;
}

void test_spline_torus_notch_rounded() {
  bool         spline_good = false, exact_good = false;
  const double spline      = rounded_notch(true, spline_good);
  const double exact       = rounded_notch(false, exact_good);
  CHECK(exact_good);
  CHECK(spline_good);
  // (The spline torus approximates the exact one: within a ten-thousandth.)
  CHECK(test::near(spline, exact, 1e-4));
}

} // namespace

MITCAD_PORT_TEST("5263", test_loop_joined_at_uneven_speeds_rounded_from_every_start);
MITCAD_PORT_TEST("5263", test_loop_joined_the_other_way_round);
MITCAD_PORT_TEST("5263", test_spline_torus_notch_rounded);
