// SPDX-License-Identifier: MIT
// Port patch 4480: a rounding chain of two collinear edges whose second
// face changes at a vertex where a sliver of another face ends in a point
// on the chain rolls on over the wider corner's faces past the vertex, one
// cylinder over the whole chain, cut by the narrower corner's side along a
// sharp line.
//
// A plate 6 high and a box 30 x 30 x 5 on it whose side x = 0 is flush with
// the plate's side there (one face from z 0 to 11). At the box's corner
// (0, 30) the plate's side runs on at 104.8 degrees with the face x = 0, at
// (0, 0) at 149.9 degrees; the box's sides there make 90. Each corner line
// is two collinear edges, z 0 to 6 and 6 to 11, one tangent chain whose
// second face changes at z = 6, where a sliver of the plate's top face ends
// in a point at the line. Without the patch the upper edge was rounded on
// the box's side (a 90-degree section): at z = 6 the two sections did not
// meet, and the sliver's outline crossed itself
// (BRepCheck_SelfIntersectingWire).
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet with radius 2 (and as
// MitCad rounds them, the chains stopped at turns) of the four corner edges
// and the box's two far vertical corners: valid, one solid, four cylindrical
// faces (each corner chain one), the volume removed the exact one (the lower
// edges' roundings, the box's far corners, and over the upper edges the
// lower edges' cylinders cut by the box's sides), and material inside the
// lower edge's cylinder continued where a 90-degree rounding of the upper
// edge takes it away; and each corner chain alone the same.
//
// With RollOnPastSliversInto (as MitCad's fillet builds a selection grown by
// its own tangent chains) the contour runs on past the sliver only where
// both edges are of the edges given there: the lower edge given alone does
// not take the upper one.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kR = 2.0;
const double kTa = 104.8 * test::kPi / 180.0;  // the plate's side at (0, 30)
const double kTb = 149.9 * test::kPi / 180.0;  // the plate's side at (0, 0)

TopoDS_Shape body() {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 0.0, 0.0));
  outline.Add(gp_Pnt(0.0, 30.0, 0.0));
  const double ay = 30.0 - 20.0 * std::cos(kTa);
  const double by = 20.0 * std::cos(kTb);
  outline.Add(gp_Pnt(20.0 * std::sin(kTa), ay, 0.0));
  outline.Add(gp_Pnt(40.0, ay, 0.0));
  outline.Add(gp_Pnt(40.0, by, 0.0));
  outline.Add(gp_Pnt(20.0 * std::sin(kTb), by, 0.0));
  outline.Close();
  const TopoDS_Shape plate =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0.0, 0.0, 6.0)).Shape();
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 6.0), 30.0, 30.0, 5.0).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(plate, box).Shape());
  unify.Build();
  return unify.Shape();
}

// The edge of the shape through `mid`.
TopoDS_Edge edge_at(const TopoDS_Shape& shape, const gp_Pnt& mid) {
  const std::vector<TopoDS_Edge> found =
      port::edges_where(shape, [&](const gp_Pnt& p) { return p.Distance(mid) < 1e-7; });
  return found.size() == 1 ? found.front() : TopoDS_Edge();
}

// A convex corner of angle t rounded with kR over a length h.
double lower(double t, double h) { return h * kR * kR * (1.0 / std::tan(t / 2.0) - (test::kPi - t) / 2.0); }

// A 90-degree corner cut by the cylinder of a corner of angle t on one of
// its faces (its axis s = kR cot(t/2) along that face, kR from it) over h.
double upper(double t, double h) {
  const double s = kR / std::tan(t / 2.0);
  return h * (kR * s - (s / 2.0 * std::sqrt(kR * kR - s * s) + kR * kR / 2.0 * std::asin(s / kR)));
}

double far_corner() { return 5.0 * kR * kR * (1.0 - test::kPi / 4.0); }

TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges) {
  BRepFilletAPI_MakeFillet maker(shape, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(kR, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  return port::built(maker, "fillet as MitCad");
}

int cylinders_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(ex.Current())).GetType() == GeomAbs_Cylinder) {
      ++n;
    }
  }
  return n;
}

bool inside(const TopoDS_Shape& shape, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(shape, p, 1e-7);
  return classifier.State() == TopAbs_IN;
}

struct Set {
  const char* what;
  bool a;      // the chain at (0, 30)
  bool b;      // the chain at (0, 0)
  bool far;    // the box's far vertical corners
};

void check(const TopoDS_Shape& made, const TopoDS_Shape& start, const Set& set, const char* how) {
  const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  std::printf("%s, %s: %s\n", set.what, how, made.IsNull() ? "not built" : ok ? "valid" : "not valid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double want = (set.a ? lower(kTa, 6.0) + upper(kTa, 5.0) : 0.0) +
                      (set.b ? lower(kTb, 6.0) + upper(kTb, 5.0) : 0.0) + (set.far ? 2.0 * far_corner() : 0.0);
  const double removed = port::volume_of(start) - port::volume_of(made);
  std::printf("  removed %.6f, exact %.6f\n", removed, want);
  CHECK_NEAR_TOL(removed, want, 1e-6);
  // One cylinder per corner chain.
  const int cylinders = cylinders_of(made);
  std::printf("  cylindrical faces %d\n", cylinders);
  CHECK(cylinders == (set.a ? 1 : 0) + (set.b ? 1 : 0) + (set.far ? 2 : 0));
  // Inside the lower edge's cylinder continued over the upper edge, where a
  // 90-degree rounding of the upper edge takes the material away; the corner
  // beyond the rounding taken away.
  if (set.a) {
    CHECK(inside(made, gp_Pnt(0.3, 29.2, 8.0)));
    CHECK(!inside(made, gp_Pnt(0.05, 29.95, 8.0)));
    CHECK(!inside(made, gp_Pnt(0.05, 29.95, 3.0)));
  }
  if (set.b) {
    CHECK(inside(made, gp_Pnt(0.1, 0.25, 8.0)));
    CHECK(!inside(made, gp_Pnt(0.02, 0.02, 8.0)));
  }
}

void test_corner_chains_roll_on_past_the_sliver() {
  const TopoDS_Shape start = body();
  CHECK(port::valid(start));
  CHECK(port::count_of(start, TopAbs_FACE) == 12);
  const gp_Pnt a_low(0.0, 30.0, 3.0), a_high(0.0, 30.0, 8.5), b_low(0.0, 0.0, 3.0), b_high(0.0, 0.0, 8.5);
  const gp_Pnt far_a(30.0, 30.0, 8.5), far_b(30.0, 0.0, 8.5);
  const std::vector<Set> sets = {
      {"both corner chains and the far corners", true, true, true},
      {"the chain at the 104.8-degree side", true, false, false},
      {"the chain at the 149.9-degree side", false, true, false},
  };
  for (const Set& set : sets) {
    std::vector<gp_Pnt> mids;
    if (set.a) {
      mids.insert(mids.end(), {a_low, a_high});
    }
    if (set.b) {
      mids.insert(mids.end(), {b_low, b_high});
    }
    if (set.far) {
      mids.insert(mids.end(), {far_a, far_b});
    }
    std::vector<TopoDS_Edge> edges;
    for (const gp_Pnt& mid : mids) {
      const TopoDS_Edge edge = edge_at(start, mid);
      CHECK(!edge.IsNull());
      if (edge.IsNull()) {
        return;
      }
      edges.push_back(edge);
    }
    check(port::rounded(start, edges, kR), start, set, "rounded");
    check(rounded_as_mitcad(start, edges), start, set, "rounded as MitCad");
  }
}

// The contour of the lower edge at (0, 30) given alone with a radius, both
// edges of its chain given to StopChainsAtTurns (as MitCad's build of a
// selection its own tangent chain grew), and `selected` given to
// RollOnPastSliversInto unless `limited` is false: whether the contour takes
// the upper edge.
bool takes_the_upper_edge(const TopoDS_Shape& shape,
                          const TopoDS_Edge& low,
                          const TopoDS_Edge& high,
                          const std::vector<TopoDS_Edge>& selected,
                          bool limited) {
  BRepFilletAPI_MakeFillet maker(shape, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> through;
  through.Add(low);
  through.Add(high);
  maker.StopChainsAtTurns(through);
  if (limited) {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> own;
    for (const TopoDS_Edge& edge : selected) {
      own.Add(edge);
    }
    maker.RollOnPastSliversInto(own);
  }
  maker.Add(kR, low);
  const int contour = maker.Contour(low);
  return contour != 0 && maker.Contour(high) == contour;
}

// A chain followed past the edges selected stops at the sliver's tip, where
// other sharp edges meet (RollOnPastSliversInto, mitcad#4480 after its UI
// test of a fillet's remark there): the contour rolls on past it only where
// both edges are of the edges selected themselves; by default wherever the
// next edge is given to StopChainsAtTurns, as before.
void test_chain_followed_past_the_selection_stops_at_the_sliver() {
  const TopoDS_Shape start = body();
  const TopoDS_Edge low = edge_at(start, gp_Pnt(0.0, 30.0, 3.0));
  const TopoDS_Edge high = edge_at(start, gp_Pnt(0.0, 30.0, 8.5));
  CHECK(!low.IsNull() && !high.IsNull());
  if (low.IsNull() || high.IsNull()) {
    return;
  }
  const bool alone = takes_the_upper_edge(start, low, high, {low}, true);
  const bool both = takes_the_upper_edge(start, low, high, {low, high}, true);
  const bool unlimited = takes_the_upper_edge(start, low, high, {}, false);
  std::printf("the upper edge taken: the lower one selected alone %d, both selected %d, not limited %d\n",
              alone ? 1 : 0, both ? 1 : 0, unlimited ? 1 : 0);
  CHECK(!alone);
  CHECK(both);
  CHECK(unlimited);
}

} // namespace

MITCAD_PORT_TEST("4480", test_corner_chains_roll_on_past_the_sliver);
MITCAD_PORT_TEST("4480", test_chain_followed_past_the_selection_stops_at_the_sliver);
