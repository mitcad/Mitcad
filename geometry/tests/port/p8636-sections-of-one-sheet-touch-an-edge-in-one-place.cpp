// SPDX-License-Identifier: MIT
// Port patch 8636 (W-636, follow-up of mitcad#7169): two sections of one sheet that touch an edge
// in one place have one vertex there.
//
// The body is a ring's sector, 31.4 mm long, in B-splines. Its edge at z = 10 is an arc between a
// cylinder and a cone, with the tolerance 0.002. It is split by the plane through that arc and by
// a bent sheet that touches the arc from one side. The sheet has a section with the plane and one
// with the ring's next face, each computed to 5e-6 mm. Arc and sections meet in one place, but
// where three curves as close as these meet follows from them to some hundredths of a millimetre
// only. The three meetings of two were found that far apart and had a vertex each, or were left
// out where the two curves came within 1e-8 mm and not within 1e-9. The faces' wires crossed
// themselves beside the vertex: not valid, with the right volume.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The ring's sector: the arc at z = 10 has the radius.
TopoDS_Shape sector(double radius) {
  BRepBuilderAPI_MakePolygon profile;
  for (const gp_Pnt& p : {gp_Pnt(radius - 10.0, 0.0, 0.0), gp_Pnt(radius, 0.0, 0.0), gp_Pnt(radius, 0.0, 10.0),
                          gp_Pnt(radius - 5.0, 0.0, 15.0), gp_Pnt(radius - 10.0, 0.0, 15.0)}) {
    profile.Add(p);
  }
  profile.Close();
  const gp_Ax1       axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape ring =
    BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), axis, 10.0 * kPi / radius).Shape();
  const TopoDS_Shape body = BRepBuilderAPI_NurbsConvert(ring, true).Shape();
  const auto         arcs = port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-6;
  });
  CHECK(arcs.size() == 1);
  for (const TopoDS_Edge& arc : arcs) {
    BRep_Builder().UpdateEdge(arc, 0.002);
    for (TopExp_Explorer v(arc, TopAbs_VERTEX); v.More(); v.Next()) {
      BRep_Builder().UpdateVertex(TopoDS::Vertex(v.Current()), 0.002);
    }
  }
  return body;
}

// The sheet: its section with the plane is an arc `gap` s^2 / 900 mm inside the body's arc at s mm
// from the place `at`, and there `past` mm outside it. In B-splines, a swept curve or a cone.
struct Sheet {
  double radius;
  bool   cone;
  double at, gap;
  double past = 0.0;
};

TopoDS_Face face_of(const Sheet& sheet) {
  const double r     = sheet.radius;
  const double shift = 2.0 * sheet.gap * r * r / 900.0;
  const gp_Pnt centre(shift * std::cos(sheet.at / r), shift * std::sin(sheet.at / r), 10.0);
  const gp_Dir up(0.0, 0.0, 1.0), ahead(1.0, 0.0, 0.0);
  const double from = -10.0 / r, to = 41.4 / r, middle = 15.7 / r, own = r - shift + sheet.past;
  if (sheet.cone) {
    const occ::handle<Geom_ConicalSurface> cone =
      new Geom_ConicalSurface(gp_Ax3(centre, up, ahead), std::atan(0.6), own);
    const TopoDS_Face face =
      BRepBuilderAPI_MakeFace(cone, from + 2.0 * kPi, to + 2.0 * kPi, -8.0, 8.0, 1e-7).Face();
    return TopoDS::Face(BRepBuilderAPI_NurbsConvert(face, true).Shape());
  }
  const occ::handle<Geom_BSplineCurve> curve = GeomConvert::CurveToBSplineCurve(
    new Geom_TrimmedCurve(new Geom_Circle(gp_Circ(gp_Ax2(centre, up, ahead), own)), from, to));
  const gp_Dir outwards(0.6 * std::cos(middle), 0.6 * std::sin(middle), 1.0);
  return BRepBuilderAPI_MakeFace(new Geom_SurfaceOfLinearExtrusion(curve, outwards), curve->FirstParameter(),
                                 curve->LastParameter(), -8.0, 8.0, 1e-7)
    .Face();
}

// The result's vertices on the body's arc, away from its ends.
int vertices_on_the_arc(const TopoDS_Shape& result, double radius) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(result, TopAbs_VERTEX, all);
  int count = 0;
  for (int i = 1; i <= all.Extent(); ++i) {
    const gp_Pnt p     = BRep_Tool::Pnt(TopoDS::Vertex(all(i)));
    const double along = radius * std::atan2(p.Y(), p.X());
    if (std::abs(p.Z() - 10.0) < 1e-3 && std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-3 && along > 0.1 &&
        along < 10.0 * kPi - 0.1) {
      ++count;
    }
  }
  return count;
}

// Split by the plane and the sheet, or all three put into the general fuse: valid, whole, and
// `vertices` on the arc. No tolerance reaches `widest`.
void check_split(const Sheet& sheet, int vertices, double widest = 0.01, bool fused = false) {
  const TopoDS_Shape body  = sector(sheet.radius);
  const TopoDS_Face  bent  = face_of(sheet);
  const TopoDS_Face  plane = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0)), -200.0,
                                                    200.0, -200.0, 200.0)
                              .Face();
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  TopoDS_Shape result;
  if (fused) {
    arguments.Append(plane);
    arguments.Append(bent);
    BRepAlgoAPI_BuilderAlgo fuse;
    fuse.SetArguments(arguments);
    fuse.SetNonDestructive(true);
    fuse.Build();
    CHECK(fuse.IsDone() && !fuse.HasErrors());
    result = fuse.Shape();
  } else {
    tools.Append(plane);
    tools.Append(bent);
    BRepAlgoAPI_Splitter splitter;
    splitter.SetArguments(arguments);
    splitter.SetTools(tools);
    splitter.SetNonDestructive(true);
    splitter.Build();
    CHECK(splitter.IsDone() && !splitter.HasErrors());
    result = splitter.Shape();
  }
  if (result.IsNull()) {
    CHECK(false);
    return;
  }
  const bool   is_valid  = port::valid(result);
  const int    found     = vertices_on_the_arc(result, sheet.radius);
  const double off       = port::volume_of(result) - port::volume_of(body);
  const double tolerance = port::max_tolerance(result);
  std::printf("%s, radius %g, %s, at %g, gap %g, past %g: valid %d, %d vertices on the arc, %d solids, volume %+.1e, "
              "tolerance %.2e\n",
              fused ? "fused" : "split", sheet.radius, sheet.cone ? "cone" : "swept", sheet.at, sheet.gap, sheet.past,
              is_valid ? 1 : 0, found, port::count_of(result, TopAbs_SOLID), off, tolerance);
  CHECK(is_valid);
  CHECK(found == vertices);
  CHECK(std::abs(off) < 1e-3);
  CHECK(tolerance < widest);
}

// Two or three of the meetings had a vertex, 0.004 to 0.03 mm apart. With the one vertex the
// builder widens it to where the curves cross once more beside it: 0.03 mm in the flattest place.
void test_meetings_found_apart() {
  check_split({100.0, false, 9.0, 0.017}, 1, 0.05);
  check_split({100.0, false, 3.0, -0.007}, 1);
  check_split({20.0, false, 9.0, 0.017}, 1);
}

// One meeting had a vertex, and the third curve passed it by, 2e-9 to 5e-9 mm off.
void test_a_meeting_left_out() {
  check_split({100.0, false, 1.0, 0.01}, 1);
  check_split({20.0, false, 3.0, 0.03}, 1);
}

// Both sections come as near to the arc as they are known and no nearer: it had no vertex.
void test_an_arc_only_touched() {
  check_split({20.0, true, 6.0, 0.01}, 1);
  check_split({20.0, true, 1.0, 0.056}, 1);
}

// The sheet crosses the arc 1 mm to both sides of the place and is 3.3e-5 mm past it between,
// more than the sections are known to: two meetings, with a vertex each.
void test_two_crossings_stay_two() {
  check_split({100.0, false, 9.0, 0.03, 0.03 / 900.0}, 2);
  check_split({20.0, false, 9.0, 0.03, 0.03 / 900.0}, 2);
}

void test_general_fuse() { check_split({20.0, false, 3.0, 0.03}, 1, 0.01, true); }

} // namespace

MITCAD_PORT_TEST("8636", test_meetings_found_apart);
MITCAD_PORT_TEST("8636", test_a_meeting_left_out);
MITCAD_PORT_TEST("8636", test_an_arc_only_touched);
MITCAD_PORT_TEST("8636", test_two_crossings_stay_two);
MITCAD_PORT_TEST("8636", test_general_fuse);
