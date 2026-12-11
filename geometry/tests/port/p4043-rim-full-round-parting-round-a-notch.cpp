// SPDX-License-Identifier: MIT
// Port patch 4043: a hollow's rim rounded on both its edges with half its
// width each (a full round), the rim wrapping round a notch whose arcs are
// not rounded (mitcad#4043, after mitcad#4037).
//
// The rim is 0.2 wide: the outer chain (the outline) and the inner chain
// (the cavity's edge) rounded 0.1 each, the two contacts on the rim's top
// are one line along the rim. At the notch (a cylinder of 0.24 from
// z = 0.5 up, centred on the outline, the cavity kept 0.2 off it by a
// cylinder of 0.44 from z = 0.3 up) the rim wraps round it and its arcs are
// not rounded: the top is consumed along the rim and survives only round the
// notch, where the two contacts part (the inner rounding's corners end its
// contact on the top 0.43 from the notch's axis, the outer one's runs on to
// the notch's arc).
//
// Each rounding alone built, but both together failed: their contacts on
// the top lay on each other, and the blends' check for crossings threw.
// Now the inner rounding meets the outer one's contact line where they lie
// on each other (a ride, the top standing for the support), the outer one's
// contact split where the inner one's corners end; past those points the
// outer one's contact bounds what is left of the top.
//
// Two bodies: a stadium plate (straight runs of 20, half circles of 5, 1
// thick; analytic blends, whose line on the inner one's cylinder is now taken
// in that blend's own period) with the notch on a straight run, and the
// spline plate of p3739 with the notch 3 and 20 mm from the outline's
// closing point (the stress corpus' S8631 with the notch away from the
// seam). Each result is one valid solid; near the notch it is the walls less
// what each rounding alone takes (to 1e-5 in boxes 2 and 3 across about the
// notch's axis above its floor, for the stadium also in the whole), and
// along the rim, 1.5 and 10 mm from the notch, it is the un-notched hollow
// rounded on both loops (to 1e-5 in boxes 0.8 across). That full round of
// closed loops failed the same way before (the contacts one line all round
// on one face, each loop of several SurfData there): the un-notched
// stadium's is one valid solid too, the walls less each loop's take.
//
// The time (mitcad#4272): the spline plate's loops are each over 2 m long,
// and a rounding of 0.1 along them takes far longer than any of the
// stadium's. Its case rounds the rim on both loops three times (the
// un-notched hollow and the two notch places) and each chain alone at both
// places, each of a hollow of its own, so no rounding is built twice; nor
// is any of the boxes' volumes. That is inherent to the case: it took 155
// to 200 s of the ctest's former 300 s limit on loaded check machines, and
// the ctest now has a limit of 600 s (geometry/CMakeLists.txt). Each step of
// each test runs guarded and prints its time (a second or more) under the
// test's name, so that a run's output shows where the time goes and
// MITCAD_TEST_ONLY with a test's name runs all its steps.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The rounding as MitCad builds it (geometry/src/dressup.cpp): the contours
// stopped where the given edges turn, carried across notches.
TopoDS_Shape rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// Runs one step of the test `test_name` guarded (an exception a failure),
// printing its time when it takes a second or more, named after the test and
// the step (mitcad#4272).
template <class F>
void timed_step(const char* test_name, const std::string& step, F&& f) {
  const std::string name = std::string(test_name) + ": " + step;
  test::guarded(name.c_str(), std::forward<F>(f));
}

bool one_valid_solid(const char* what, const TopoDS_Shape& result) {
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  return ok;
}

// The volume of a shape in the box d across about (x, y), from z = 0.55 up 1
// (above the notch's floor); 0 where the common is empty.
double volume_in_box(const TopoDS_Shape& shape, double x, double y, double d) {
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(x - 0.5 * d, y - 0.5 * d, 0.55), d, d, 1.0).Shape();
  const TopoDS_Shape part = BRepAlgoAPI_Common(shape, box).Shape();
  return port::count_of(part, TopAbs_SOLID) == 0 ? 0.0 : port::volume_of(part);
}

// The edges of a shape at z = 1.
std::vector<TopoDS_Edge> top_edges(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& mid) { return std::abs(mid.Z() - 1.0) < 1e-9; });
}

// The top's edges (at z = 1) of the hollow, not those about the notch at
// (x, y): those on the outline (outer, `on_outline` true) and the cavity's.
void rim_edges(const TopoDS_Shape& hollow, double x, double y,
               const std::function<bool(const TopoDS_Edge&)>& on_outline,
               std::vector<TopoDS_Edge>& outer, std::vector<TopoDS_Edge>& inner) {
  outer.clear();
  inner.clear();
  for (const TopoDS_Edge& edge : top_edges(hollow)) {
    Bnd_Box box;
    BRepBndLib::Add(edge, box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 - z0 > 1e-3) {
      continue;
    }
    const double size = std::max(x1 - x0, y1 - y0);
    if (size < 2.0 && std::hypot(0.5 * (x0 + x1) - x, 0.5 * (y0 + y1) - y) < 0.6) {
      continue; // an arc about the notch
    }
    (on_outline(edge) ? outer : inner).push_back(edge);
  }
}

// The hollow's rim rounded 0.1 on both chains, each chain alone and both:
// the result one valid solid, and near the notch at (x, y) the walls less
// what each rounding alone takes. Returns the result (null on a failure).
// Each step is timed under the test `test_name`.
TopoDS_Shape rim_rounded(const char* test_name, const char* what, const TopoDS_Shape& hollow,
                         const std::vector<TopoDS_Edge>& outer, const std::vector<TopoDS_Edge>& inner, double x,
                         double y, bool whole) {
  const std::string prefix = std::string(what) + ": ";
  std::vector<TopoDS_Edge> both = outer;
  both.insert(both.end(), inner.begin(), inner.end());
  TopoDS_Shape result;
  bool         made = false;
  timed_step(test_name, prefix + "the rim rounded on both chains", [&] {
    result = rounded(hollow, both, 0.1);
    char label[128];
    std::snprintf(label, sizeof(label), "%s: the rim rounded 0.1 on both chains", what);
    made = one_valid_solid(label, result);
  });
  if (!made) {
    return TopoDS_Shape();
  }
  TopoDS_Shape out, in;
  timed_step(test_name, prefix + "the outer chain rounded alone", [&] { out = rounded(hollow, outer, 0.1); });
  timed_step(test_name, prefix + "the inner chain rounded alone", [&] { in = rounded(hollow, inner, 0.1); });
  CHECK(!out.IsNull() && !in.IsNull());
  if (out.IsNull() || in.IsNull()) {
    return TopoDS_Shape();
  }
  timed_step(test_name, prefix + "the boxes about the notch", [&] {
    for (const double d : {2.0, 3.0}) {
      const double v  = volume_in_box(result, x, y, d);
      const double vp = volume_in_box(out, x, y, d) + volume_in_box(in, x, y, d) - volume_in_box(hollow, x, y, d);
      std::printf("%s, box %g about the notch: %.9f, the walls less each rounding's take %.9f\n", what, d, v, vp);
      CHECK(v > 0.0);
      CHECK(std::abs(v - vp) < 1e-5);
    }
  });
  if (whole) {
    timed_step(test_name, prefix + "the whole", [&] {
      const double v  = port::volume_of(result);
      const double vp = port::volume_of(out) + port::volume_of(in) - port::volume_of(hollow);
      std::printf("%s, the whole: %.9f, the walls less each rounding's take %.9f\n", what, v, vp);
      CHECK(std::abs(v - vp) < 1e-5);
    });
  }
  return result;
}

// A stadium (straight runs of 20 along x from 0, half circles of radius r)
// from z = z0 up h, its faces made one.
TopoDS_Shape stadium(double r, double z0, double h) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -r, z0), 20.0, 2.0 * r, h).Shape();
  const TopoDS_Shape c1  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, z0), gp::DZ()), r, h).Shape();
  const TopoDS_Shape c2  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0, 0.0, z0), gp::DZ()), r, h).Shape();
  const TopoDS_Shape all = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(box, c1).Shape(), c2).Shape();
  ShapeUpgrade_UnifySameDomain unify(all, true, true, false);
  unify.Build();
  return unify.Shape();
}

void test_stadium_rim_full_round_round_a_notch() {
  const char* const        test_name = __func__;
  TopoDS_Shape             hollow;
  std::vector<TopoDS_Edge> outer, inner;
  bool                     made = false;
  timed_step(test_name, "the walls", [&] {
    const TopoDS_Shape plate  = stadium(5.0, 0.0, 1.0);
    const TopoDS_Shape cavity = stadium(4.8, 0.2, 1.0);
    const TopoDS_Shape notch =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, -5.0, 0.5), gp::DZ()), 0.24, 1.0).Shape();
    const TopoDS_Shape walls_of_notch =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10.0, -5.0, 0.3), gp::DZ()), 0.44, 1.0).Shape();
    hollow = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, notch).Shape(), BRepAlgoAPI_Cut(cavity, walls_of_notch).Shape())
               .Shape();
    if (!one_valid_solid("the stadium's walls", hollow)) {
      return;
    }
    // (On the outline: 5 from the stadium's axis, the cavity's edges 4.8.)
    const auto on_outline = [](const TopoDS_Edge& edge) {
      double                        f = 0.0, l = 0.0;
      const occ::handle<Geom_Curve> c   = BRep_Tool::Curve(edge, f, l);
      const gp_Pnt                  mid = c->Value(0.5 * (f + l));
      const double                  ax  = std::min(20.0, std::max(0.0, mid.X()));
      return std::hypot(mid.X() - ax, mid.Y()) > 4.9;
    };
    rim_edges(hollow, 10.0, -5.0, on_outline, outer, inner);
    std::printf("the stadium's rim: %d outer and %d inner edges\n", static_cast<int>(outer.size()),
                static_cast<int>(inner.size()));
    CHECK(outer.size() == 5 && inner.size() == 5);
    made = true;
  });
  if (!made) {
    return;
  }
  const TopoDS_Shape result = rim_rounded(test_name, "the stadium", hollow, outer, inner, 10.0, -5.0, true);
  if (result.IsNull()) {
    return;
  }
  timed_step(test_name, "the top's face left", [&] {
    // What is left of the top: one face, round the notch.
    int tops = 0;
    for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
      Bnd_Box box;
      BRepBndLib::Add(f.Current(), box);
      double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
      box.Get(x0, y0, z0, x1, y1, z1);
      if (std::abs(z0 - 1.0) < 1e-6 && std::abs(z1 - 1.0) < 1e-6) {
        ++tops;
        std::printf("the top's face left: x %.4f to %.4f, y %.4f to %.4f\n", x0, x1, y0, y1);
        CHECK(x0 > 9.5 && x1 < 10.5 && y1 < -4.5);
      }
    }
    CHECK(tops == 1);
  });
}

void test_stadium_rim_full_round_all_round() {
  const char* const        test_name = __func__;
  TopoDS_Shape             hollow;
  std::vector<TopoDS_Edge> outer, inner;
  bool                     made = false;
  timed_step(test_name, "the walls", [&] {
    hollow = BRepAlgoAPI_Cut(stadium(5.0, 0.0, 1.0), stadium(4.8, 0.2, 1.0)).Shape();
    if (!one_valid_solid("the un-notched stadium's walls", hollow)) {
      return;
    }
    for (const TopoDS_Edge& edge : top_edges(hollow)) {
      double                        f = 0.0, l = 0.0;
      const occ::handle<Geom_Curve> c   = BRep_Tool::Curve(edge, f, l);
      const gp_Pnt                  mid = c->Value(0.5 * (f + l));
      const double                  ax  = std::min(20.0, std::max(0.0, mid.X()));
      (std::hypot(mid.X() - ax, mid.Y()) > 4.9 ? outer : inner).push_back(edge);
    }
    std::printf("the un-notched stadium's rim: %d outer and %d inner edges\n", static_cast<int>(outer.size()),
                static_cast<int>(inner.size()));
    CHECK(outer.size() == 4 && inner.size() == 4);
    made = true;
  });
  if (!made) {
    return;
  }
  TopoDS_Shape result;
  bool         full = false;
  timed_step(test_name, "the rim rounded on both loops", [&] {
    std::vector<TopoDS_Edge> both = outer;
    both.insert(both.end(), inner.begin(), inner.end());
    result = rounded(hollow, both, 0.1);
    full   = one_valid_solid("the un-notched stadium's rim rounded 0.1 on both loops", result);
  });
  if (!full) {
    return;
  }
  TopoDS_Shape out, in;
  timed_step(test_name, "the outer loop rounded alone", [&] { out = rounded(hollow, outer, 0.1); });
  timed_step(test_name, "the inner loop rounded alone", [&] { in = rounded(hollow, inner, 0.1); });
  CHECK(!out.IsNull() && !in.IsNull());
  if (out.IsNull() || in.IsNull()) {
    return;
  }
  timed_step(test_name, "the whole", [&] {
    const double v  = port::volume_of(result);
    const double vp = port::volume_of(out) + port::volume_of(in) - port::volume_of(hollow);
    std::printf("the un-notched stadium, the whole: %.9f, the walls less each loop's take %.9f\n", v, vp);
    CHECK(std::abs(v - vp) < 1e-5);
  });
}

// The spline plate of p3739 (its outline closing at (500, 0)).
occ::handle<Geom_BSplineCurve> outline_curve() {
  const double knots[] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                          0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double poles[][2] = {{500, 2.6175130485686526e-17},
                             {497.57717286550189, 24.408742026855318},
                             {271.28641300038203, 141.15679919328019},
                             {-2.0187205634984714e-14, 52.830877387892812},
                             {-271.28641300038191, 141.15679919328022},
                             {-576.99031436478583, -16.562130973217403},
                             {-236.44921176585279, -84.621695498091256},
                             {-1.7661388911768267e-13, -126.35390207682782},
                             {236.44921176585305, -84.621695498091242},
                             {503.1096088675597, -31.327716109804115},
                             {500, 2.6175130485686526e-17}};
  const int                  nk = static_cast<int>(sizeof(knots) / sizeof(knots[0]));
  const int                  np = static_cast<int>(sizeof(poles) / sizeof(poles[0]));
  NCollection_Array1<double> k(1, nk);
  NCollection_Array1<int>    m(1, nk);
  for (int i = 1; i <= nk; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == nk) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> p(1, np);
  for (int i = 1; i <= np; ++i) {
    p(i) = gp_Pnt(poles[i - 1][0], poles[i - 1][1], 0.0);
  }
  return new Geom_BSplineCurve(p, k, m, 3);
}

// The outline offset 0.2 inward, as a face at z = 0 (as p3443's).
TopoDS_Face inner_outline(const TopoDS_Face& outline) {
  for (const double d : {-0.2, 0.2}) {
    BRepOffsetAPI_MakeOffset offset(outline, GeomAbs_Arc);
    offset.Perform(d);
    if (!offset.IsDone()) {
      continue;
    }
    for (TopExp_Explorer w(offset.Shape(), TopAbs_WIRE); w.More(); w.Next()) {
      TopExp_Explorer e(w.Current(), TopAbs_EDGE);
      if (!e.More()) {
        continue;
      }
      double                        f = 0.0, l = 0.0;
      const occ::handle<Geom_Curve> c = BRep_Tool::Curve(TopoDS::Edge(e.Current()), f, l);
      if (c.IsNull()) {
        continue;
      }
      BRepClass_FaceClassifier inside(outline, c->Value(0.5 * (f + l)), 1e-7);
      if (inside.State() == TopAbs_IN) {
        return BRepBuilderAPI_MakeFace(TopoDS::Wire(w.Current()), true).Face();
      }
    }
  }
  return TopoDS_Face();
}

void test_spline_plate_rim_full_round_round_a_notch() {
  const char* const                    test_name = __func__;
  const occ::handle<Geom_BSplineCurve> curve     = outline_curve();
  TopoDS_Shape                         plate, cavity, outline_top;
  bool                                 made = false;
  timed_step(test_name, "the plate and the cavity", [&] {
    const TopoDS_Edge  edge    = BRepBuilderAPI_MakeEdge(curve).Edge();
    const TopoDS_Face  outline = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
    plate                      = BRepPrimAPI_MakePrism(outline, gp_Vec(0.0, 0.0, 1.0)).Shape();
    const TopoDS_Face  inner   = inner_outline(outline);
    CHECK(!inner.IsNull());
    if (inner.IsNull()) {
      return;
    }
    gp_Trsf up;
    up.SetTranslation(gp_Vec(0.0, 0.0, 0.2));
    cavity = BRepPrimAPI_MakePrism(BRepBuilderAPI_Transform(inner, up, true).Shape(), gp_Vec(0.0, 0.0, 0.8))
               .Shape();
    // (On the outline: the top's outline edge, translated to z = 1.)
    gp_Trsf top;
    top.SetTranslation(gp_Vec(0.0, 0.0, 1.0));
    outline_top = BRepBuilderAPI_Transform(edge, top, true).Shape();
    made        = true;
  });
  if (!made) {
    return;
  }
  const auto on_outline = [&outline_top](const TopoDS_Edge& e) {
    BRepExtrema_DistShapeShape dist(e, outline_top);
    return dist.IsDone() && dist.Value() < 1e-6;
  };
  // The un-notched hollow rounded on both loops: the rim's full round.
  TopoDS_Shape full;
  bool         full_made = false;
  timed_step(test_name, "the un-notched hollow's rim rounded on both loops", [&] {
    const TopoDS_Shape       full_hollow = BRepAlgoAPI_Cut(plate, cavity).Shape();
    std::vector<TopoDS_Edge> full_outer, full_inner;
    rim_edges(full_hollow, 0.0, 0.0, on_outline, full_outer, full_inner);
    std::vector<TopoDS_Edge> full_both = full_outer;
    full_both.insert(full_both.end(), full_inner.begin(), full_inner.end());
    full      = rounded(full_hollow, full_both, 0.1);
    full_made = one_valid_solid("the un-notched hollow's rim rounded 0.1 on both loops", full);
  });
  if (!full_made) {
    return;
  }
  // The outline's point at the length s along it from the closing point.
  const GeomAdaptor_Curve adaptor(curve);
  const auto              along = [&](double s) {
    GCPnts_AbscissaPoint at(adaptor, s, curve->FirstParameter());
    return curve->Value(at.Parameter());
  };
  for (const double place : {3.0, 20.0}) {
    const gp_Pnt c = along(place);
    char         what[96];
    std::snprintf(what, sizeof(what), "the notch %g from the closing point", place);
    const std::string        prefix = std::string(what) + ": ";
    TopoDS_Shape             hollow;
    std::vector<TopoDS_Edge> outer, inner_edges;
    bool                     walls = false;
    timed_step(test_name, prefix + "the walls", [&] {
      const TopoDS_Shape notch =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c.X(), c.Y(), 0.5), gp::DZ()), 0.24, 0.5).Shape();
      const TopoDS_Shape walls_of_notch =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(c.X(), c.Y(), 0.3), gp::DZ()), 0.44, 0.7).Shape();
      hollow = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, notch).Shape(), BRepAlgoAPI_Cut(cavity, walls_of_notch).Shape())
                 .Shape();
      if (!one_valid_solid(what, hollow)) {
        return;
      }
      rim_edges(hollow, c.X(), c.Y(), on_outline, outer, inner_edges);
      std::printf("%s: %d outer and %d inner edges\n", what, static_cast<int>(outer.size()),
                  static_cast<int>(inner_edges.size()));
      CHECK(!outer.empty() && !inner_edges.empty());
      walls = true;
    });
    if (!walls) {
      continue;
    }
    const TopoDS_Shape result = rim_rounded(test_name, what, hollow, outer, inner_edges, c.X(), c.Y(), false);
    if (result.IsNull()) {
      continue;
    }
    timed_step(test_name, prefix + "the boxes along the rim", [&] {
      for (const double s : {-10.0, -1.5, 1.5, 10.0}) {
        if (place + s < 0.5) {
          continue;
        }
        const gp_Pnt b  = along(place + s);
        const double v  = volume_in_box(result, b.X(), b.Y(), 0.8);
        const double vf = volume_in_box(full, b.X(), b.Y(), 0.8);
        std::printf("%s, box 0.8 %+g along the rim: %.9f, the full round %.9f\n", what, s, v, vf);
        CHECK(v > 0.0);
        CHECK(std::abs(v - vf) < 1e-5);
      }
    });
  }
}

} // namespace

MITCAD_PORT_TEST("4043", test_stadium_rim_full_round_round_a_notch);
MITCAD_PORT_TEST("4043", test_stadium_rim_full_round_all_round);
MITCAD_PORT_TEST("4043", test_spline_plate_rim_full_round_round_a_notch);
