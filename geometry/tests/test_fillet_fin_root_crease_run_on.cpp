// SPDX-License-Identifier: MIT
// A fin's root rounded over a slight crease of its wall, through MitCad's
// Fillet and its concave check (mitcad#2943, GitHub mitcad/Mitcad#845).
//
// The reported body, as geometry.port.2768 builds it: a thin curved fin (a
// profile in the yz plane, 1.575 wide at its foot, extruded 97.79 along x)
// joined onto a concave revolved hub (a disc of 101.6 by 3.175 rising along
// a torus of 90.63 to a post of 12.7 at 76.2). The fin's outer wall is an
// arc of 201.6 that meets the arc of 14.27 of the fin's tip at a concave
// crease of 1.76 degrees; where the crease meets the hub the wall's root
// turns by 2 degrees into the tip's root. The wall's root on the hub rounded
// with 0.0625 in (1.5875): the kernel's rounding runs on past the crease
// along the tip's root to the tip's end face (port patch 2768). Past the
// crease it fills the corner between the tip and the hub; its feet on the
// wall's surface lie past the crease, off the body, and the concave check
// (dressup_check.hpp, mitcad#1260) took that for a rounding hanging out past
// the wall: "The fillet hangs 0.22 mm past the edge of the face beside it".
// Now a point over both faces of the corner the chain runs on into at an
// end of its edge hangs out past nothing (run_on_corners): no warning.
//
// Checks: one valid solid holding the body and more (the rounding's
// material added, as the OCCT-only build of geometry.port.2768 adds it), the
// rounding's faces reaching past the crease over the tip's root (y below 0,
// where the tip's root crosses the hub's seam plane), and no warning, from
// the check and among the result's notes.

#include <algorithm>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/dressup_check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 1.5875;

// A point of the fin's profile (sketch u, v: world y, z at x = 0) and of the
// hub's (u, v: world x, z at y = 0).
gp_Pnt fin_point(double u, double v) {
  return gp_Pnt(0.0, u, v);
}
gp_Pnt hub_point(double u, double v) {
  return gp_Pnt(u, 0.0, v);
}

// The minor arc from a to b about c, through its middle point.
TopoDS_Edge arc(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c) {
  const gp_Vec middle = 0.5 * (gp_Vec(c, a) + gp_Vec(c, b));
  const gp_Pnt through = c.Translated(middle.Normalized() * c.Distance(a));
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, through, b).Value());
}

// The reported body (the design's solved profiles), the fin joined onto the
// hub, as a body of feature F1.
ShapePtr fin_on_hub() {
  const gp_Pnt p2 = fin_point(12.700000000013887, -6.542155892881133e-12);
  const gp_Pnt p3 = fin_point(2.0901851083885985, 64.30224365135301);
  const gp_Pnt p4 = fin_point(-187.29959822238456, 0.026665318032996366);
  const gp_Pnt p12 = fin_point(-9.936993882037305, 60.223399999990455);
  const gp_Pnt p15 = fin_point(14.274800000014071, -6.334473938532574e-12);
  const gp_Pnt p16 = fin_point(3.724137075533494, 64.36386084391792);
  const gp_Pnt p17 = fin_point(-187.32499999998592, -3.285011101896349e-11);
  const gp_Pnt p19 = fin_point(-4.569741957930359, 71.73350889535602);
  const gp_Pnt p21 = fin_point(-3.9042027193412165, 73.1607623983811);
  BRepBuilderAPI_MakeWire fin_wire;
  fin_wire.Add(BRepBuilderAPI_MakeEdge(p2, p15).Edge());
  fin_wire.Add(arc(p15, p16, p17));
  fin_wire.Add(arc(p16, p21, p12));
  fin_wire.Add(BRepBuilderAPI_MakeEdge(p19, p21).Edge());
  fin_wire.Add(arc(p3, p19, p12));
  fin_wire.Add(arc(p2, p3, p4));
  const TopoDS_Face fin_face = BRepBuilderAPI_MakeFace(fin_wire.Wire(), true).Face();
  const TopoDS_Shape fin = BRepPrimAPI_MakePrism(fin_face, gp_Vec(97.79, 0.0, 0.0)).Shape();

  const gp_Pnt h1 = hub_point(0.0, 0.0);
  const gp_Pnt h3 = hub_point(101.6000000000001, 0.0);
  const gp_Pnt h5 = hub_point(101.60000000000014, 3.175000000000091);
  const gp_Pnt h8 = hub_point(12.69999999999993, 76.2);
  const gp_Pnt h7 = hub_point(0.0, 76.2);
  const gp_Pnt h13 = hub_point(101.60000000000048, 93.80054347826149);
  BRepBuilderAPI_MakeWire hub_wire;
  hub_wire.Add(BRepBuilderAPI_MakeEdge(h1, h3).Edge());
  hub_wire.Add(BRepBuilderAPI_MakeEdge(h3, h5).Edge());
  hub_wire.Add(arc(h5, h8, h13));
  hub_wire.Add(BRepBuilderAPI_MakeEdge(h8, h7).Edge());
  hub_wire.Add(BRepBuilderAPI_MakeEdge(h7, h1).Edge());
  const TopoDS_Face hub_face = BRepBuilderAPI_MakeFace(hub_wire.Wire(), true).Face();
  const TopoDS_Shape hub = BRepPrimAPI_MakeRevol(hub_face, gp_Ax1(gp::Origin(), gp::DZ()), 2.0 * kPi).Shape();

  BRepAlgoAPI_Fuse fuse(hub, fin);
  CHECK(fuse.IsDone());
  return import_body(fuse.Shape(), "F1", 0);
}

// The name of the edge from a to b (its vertices within 1e-3 of them,
// either way round); empty for none.
std::string edge_between(const Shape& shape, const gp_Pnt& a, const gp_Pnt& b) {
  for (int e = 0; e < shape.edge_count(); ++e) {
    const TopoDS_Edge& edge = shape.edge(e);
    const gp_Pnt first = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt last = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if ((first.Distance(a) < 1e-3 && last.Distance(b) < 1e-3) ||
        (first.Distance(b) < 1e-3 && last.Distance(a) < 1e-3)) {
      return shape.edge_name(e);
    }
  }
  return std::string();
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solids(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool mentions(const std::vector<std::string>& notes, const char* text) {
  return std::any_of(notes.begin(), notes.end(),
                     [text](const std::string& note) { return note.find(text) != std::string::npos; });
}

void test_root_rounded_over_the_crease() {
  const ShapePtr body = fin_on_hub();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // The wall's root on the torus, from the crease's end on the torus (where
  // the root turns into the tip's root) to the fin's front.
  const gp_Pnt inner(15.445822871638892, 3.7241367856250851, 64.36386055400952);
  const gp_Pnt front(97.789998999999, 14.249120905619229, 3.2175660969855993);
  const std::string root = edge_between(*body, inner, front);
  std::printf("  root: %s\n", root.c_str());
  CHECK(!root.empty());
  if (root.empty()) {
    return;
  }
  const ShapePtr rounded = fillet("F5", *body, std::vector<std::string>{root}, kRadius);
  CHECK(rounded != nullptr);
  if (!rounded) {
    return;
  }
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  CHECK(solids(rounded->occt()) == 1);
  const double whole = volume(body->occt());
  const double added = volume(rounded->occt()) - whole;
  std::printf("  added %.4f mm3\n", added);
  // (37.56 in the OCCT-only build; the root's corner, at most 0.2146 r^2
  // along about 124.)
  CHECK(added > 30.0 && added < 0.2146 * kRadius * kRadius * 124.0);
  // The rounding runs on past the crease over the tip's root.
  Bnd_Box box;
  for (int f = 0; f < rounded->face_count(); ++f) {
    const NameList& names = rounded->face_names(f);
    if (std::any_of(names.begin(), names.end(),
                    [](const std::string& name) { return name.compare(0, 10, "F5:fillet(") == 0; })) {
      BRepBndLib::AddOptimal(rounded->face(f), box, false, false);
    }
  }
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  if (!box.IsVoid()) {
    box.Get(x0, y0, z0, x1, y1, z1);
  }
  std::printf("  rounding: y from %.4f to %.4f, z up to %.4f\n", y0, y1, z1);
  CHECK(!box.IsVoid() && y0 < -1.0 && z1 > 70.0);
  const std::string warning =
      detail::dressup_warning(*body, *rounded, "F5", "fillet", detail::DressupSide::Outside, kRadius);
  std::printf("  warning: %s\n", warning.empty() ? "none" : warning.c_str());
  CHECK(warning.empty());
  CHECK(!mentions(rounded->notes(), "hangs"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_fin_root_crease_run_on) {
  test::guarded("root rounded over the crease", test::test_root_rounded_over_the_crease);
  if (test::failures == 0) {
    std::puts("test_fillet_fin_root_crease_run_on: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
