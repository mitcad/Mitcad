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
// The body: a stadium plate (straight runs of 20, half circles of 5, 1 thick;
// analytic blends, whose line on the inner one's cylinder is now taken in that
// blend's own period) with the notch on a straight run. (The spline plate of
// p3739, the stress corpus' S8631, is p4171's.) The result is one valid solid,
// each rounding alone too; near the notch, in boxes 2 and 3 across about its
// axis above its floor, and in the whole it is the walls less what each
// rounding alone takes, to 1e-5. The full round of the un-notched stadium's
// closed loops failed the same way before (the contacts one line all round on
// one face, each loop of several SurfData there): it is one valid solid too,
// the walls less each loop's take.
//
// Each step of each test runs guarded and prints its time (a second or more)
// under the test's name, so that a run's output shows where the time goes and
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
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>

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
  // (The inner one alone is port patch 4180's fault: one solid, not valid.)
  timed_step(test_name, prefix + "each chain rounded alone is valid", [&] {
    one_valid_solid((prefix + "the outer chain rounded alone").c_str(), out);
    one_valid_solid((prefix + "the inner chain rounded alone").c_str(), in);
  });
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

} // namespace

MITCAD_PORT_TEST("4043", test_stadium_rim_full_round_round_a_notch);
MITCAD_PORT_TEST("4043", test_stadium_rim_full_round_all_round);
