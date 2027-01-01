// SPDX-License-Identifier: MIT
// Port patch 7168 (mitcad#7168, follow-up of mitcad#7116): the vertex where a
// section starts at the end of an edge that two bodies share.
//
// Two bodies have an edge in common and end there, the one in the plane
// z = 10, the other in a plane at a small slope to it. The two planes' section
// starts at the edge's end. The other body's edges cross z = 10 there at that
// slope, so the vertex is widened to 3e-7 / slope while the bodies are
// intersected, and gets its own tolerance back after it
// (BOPAlgo_PaveFiller::CorrectToleranceOfSE). The step measured the vertex
// against the shared edge at the parameter the second body's edge has there. The
// second body starts 5 mm lower, so that was a point 5 mm off, and the vertex
// stayed 1.5e-3 mm wide at a slope of 0.0002, 1.5e-4 at 0.002 and 1.5e-5 at
// 0.02. With the patch it has 1.5e-7 mm.
//
// (The reported place, the hole beside a closed side's seam, is in port test
// 3755: its cut needs the right faces and the vertex's own tolerance.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The body's one solid without what lies beyond the plane.
TopoDS_Shape ended(const TopoDS_Shape& body, const gp_Pln& end) {
  const TopoDS_Shape sheet = BRepBuilderAPI_MakeFace(end, -200.0, 200.0, -200.0, 200.0).Face();
  const TopoDS_Shape beyond = BRepPrimAPI_MakePrism(sheet, gp_Vec(end.Axis().Direction()) * 150.0).Shape();
  const TopoDS_Shape rest = BRepAlgoAPI_Cut(body, beyond).Shape();
  CHECK(port::valid(rest) && port::count_of(rest, TopAbs_SOLID) == 1);
  const TopExp_Explorer solid(rest, TopAbs_SOLID);
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

// A wedge on the triangle from the z axis to (20, y1) and (20, y2), from z =
// low up to the plane z = 10 + slope (y - 0.2 x).
TopoDS_Shape wedge(double low, double y1, double y2, double slope) {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(0.0, 0.0, low), gp_Pnt(20.0, y1, low), gp_Pnt(20.0, y2, low), true);
  const TopoDS_Shape prism =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0.0, 0.0, 30.0)).Shape();
  return ended(prism, gp_Pln(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.2 * slope, -slope, 1.0)));
}

// The same bent: the triangle turned about an axis 50 mm beside the corner, so
// that the shared edge is an arc. It ends at the corner too.
TopoDS_Shape bent_wedge(double from, double y1, double y2, double slope) {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(0.0, 0.0, 10.0), gp_Pnt(20.0, y1, 10.0), gp_Pnt(20.0, y2, 10.0), true);
  const gp_Ax1               axis(gp_Pnt(-50.0, 0.0, 10.0), gp_Dir(0.0, -1.0, 0.0));
  const TopoDS_Shape         face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  gp_Trsf                    back;
  back.SetRotation(axis, -from);
  const TopoDS_Shape ring = BRepPrimAPI_MakeRevol(face.Moved(TopLoc_Location(back)), axis, from + 0.5).Shape();
  return ended(ring, gp_Pln(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.2 * slope, -slope, 1.0)));
}

TopoDS_Shape turned_over(const TopoDS_Shape& body) {
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0)));
  return BRepBuilderAPI_Transform(body, mirror, true).Shape();
}

// The widest vertex within 0.01 mm of the corner; -1 without one.
double corner_width(const TopoDS_Shape& shape) {
  double width = -1.0;
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(gp_Pnt(0.0, 0.0, 10.0)) < 0.01) {
      width = std::max(width, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
    }
  }
  return width;
}

TopoDS_Shape combined(BOPAlgo_Operation what, const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  BRepAlgoAPI_BooleanOperation   operation;
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  tools.Append(tool);
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.SetOperation(what);
  operation.SetNonDestructive(true);
  operation.Build();
  return operation.IsDone() && !operation.HasErrors() ? operation.Shape() : TopoDS_Shape();
}

// The common, the cuts and the union of two bodies that meet in the corner:
// each valid, the volumes adding up, the corner's tolerance within the limits.
// The common's volume is returned.
double check_pair(const char* what, double slope, const TopoDS_Shape& a, const TopoDS_Shape& b, double least,
                  double most, double off = 1e-3) {
  const double       va = port::volume_of(a), vb = port::volume_of(b);
  const TopoDS_Shape common = combined(BOPAlgo_COMMON, a, b), a_less = combined(BOPAlgo_CUT, a, b);
  const TopoDS_Shape b_less = combined(BOPAlgo_CUT, b, a), both = combined(BOPAlgo_FUSE, a, b);
  std::printf("%s, slope %g: the corner's tolerance", what, slope);
  for (const TopoDS_Shape& shape : {common, a_less, b_less, both}) {
    const double width = shape.IsNull() ? -1.0 : corner_width(shape);
    std::printf(" %.2e", width);
    CHECK(port::valid(shape));
    CHECK(width >= least && width <= most);
  }
  std::printf("\n");
  if (common.IsNull() || a_less.IsNull() || b_less.IsNull() || both.IsNull()) {
    return 0.0;
  }
  const double vc = port::volume_of(common);
  CHECK(std::abs(port::volume_of(a_less) + vc - va) < off);
  CHECK(std::abs(port::volume_of(b_less) + vc - vb) < off);
  CHECK(std::abs(port::volume_of(both) + vc - va - vb) < off);
  return vc;
}

// Straight wedges, the slope to either side; the bodies as they are and turned
// over, so that the shared edge starts at the corner. The common is the piece
// from y = -0.2 x to 0.5 x, 10 high less what the slope takes.
void test_section_from_the_end_of_a_shared_edge() {
  for (const double slope : {0.0002, 0.002, 0.02, 0.2, -0.002}) {
    const TopoDS_Shape a = wedge(0.0, -10.0, 10.0, 0.0), b = wedge(-5.0, -4.0, 16.0, slope);
    const double       lower = slope > 0.0 ? 0.08 * slope : -0.045 * slope;
    const double       exact = 1400.0 - lower * 8000.0 / 3.0;
    CHECK(std::abs(check_pair("wedges", slope, a, b, 1e-8, 1e-6) - exact) < 1e-3);
    CHECK(std::abs(check_pair("wedges turned over", slope, turned_over(a), turned_over(b), 1e-8, 1e-6) - exact) < 1e-3);
  }
}

// The shared edge an arc.
void test_section_from_the_end_of_a_shared_arc() {
  for (const double slope : {0.0002, 0.002, 0.02}) {
    check_pair("bent wedges", slope, bent_wedge(0.5, -10.0, 10.0, 0.0), bent_wedge(0.8, -4.0, 16.0, slope), 1e-8, 1e-6);
  }
}

// The other side of the limit: the two edges lie 2e-5 mm apart, within the
// second body's tolerance. The vertex has to reach both. (The volumes add up as
// closely as edges 2e-5 mm apart along faces of 200 mm2 let them.)
void test_vertex_of_two_edges_apart_stays_wide() {
  gp_Trsf aside;
  aside.SetTranslation(gp_Vec(-2e-5, 0.0, 0.0));
  const TopoDS_Shape b = BRepBuilderAPI_Transform(wedge(-5.0, -4.0, 16.0, 0.002), aside, true).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(b, 3e-5);
  check_pair("wedges 2e-5 mm apart", 0.002, wedge(0.0, -10.0, 10.0, 0.0), b, 1e-5, 1e-4, 1e-2);
}

// The body's parameters at the corner and at the foot, of its edge between them.
std::pair<double, double> shared_edge_ends(const TopoDS_Shape& body, const gp_Pnt& foot) {
  const gp_Pnt corner(0.0, 0.0, 10.0);
  for (TopExp_Explorer e(body, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    TopoDS_Vertex      first, last;
    TopExp::Vertices(edge, first, last);
    if (first.IsNull() || last.IsNull()) {
      continue;
    }
    if (BRep_Tool::Pnt(first).Distance(corner) > 1e-6) {
      std::swap(first, last);
    }
    if (BRep_Tool::Pnt(first).Distance(corner) < 1e-6 && BRep_Tool::Pnt(last).Distance(foot) < 1e-6) {
      return {BRep_Tool::Parameter(first, edge), BRep_Tool::Parameter(last, edge)};
    }
  }
  CHECK(false); // no such edge
  return {0.0, 0.0};
}

// The shared edge has the same range in both bodies, 0 to 10, and runs up in the
// first and down in the second one, which is drawn down from its sloping end. Equal
// ranges say nothing of which end is which: the vertex was measured at the edge's
// other end, 10 mm off. The second body's foot slopes as its end does, so the common
// is lower by the slope on both sides of y = 0.2 x. And the same with an arc.
void test_shared_edge_of_equal_range_the_other_way_round() {
  const auto triangle = [](double y1, double y2, double slope) {
    BRepBuilderAPI_MakePolygon outline(gp_Pnt(0.0, 0.0, 10.0), gp_Pnt(20.0, y1, 10.0 + slope * (y1 - 4.0)),
                                       gp_Pnt(20.0, y2, 10.0 + slope * (y2 - 4.0)), true);
    return BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  };
  const auto opposite = [](const TopoDS_Shape& a, const TopoDS_Shape& b, const gp_Pnt& foot) {
    const std::pair<double, double> up = shared_edge_ends(a, foot), down = shared_edge_ends(b, foot);
    CHECK(up.first == down.second && up.second == down.first && up.first > up.second);
  };
  for (const double slope : {0.0002, 0.002, 0.02, -0.002}) {
    BRepBuilderAPI_MakePolygon base(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(20.0, -10.0, 0.0), gp_Pnt(20.0, 10.0, 0.0), true);
    const TopoDS_Shape         a =
        BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(base.Wire(), true).Face(), gp_Vec(0.0, 0.0, 10.0)).Shape();
    const TopoDS_Shape b = BRepPrimAPI_MakePrism(triangle(-4.0, 16.0, slope), gp_Vec(0.0, 0.0, -10.0)).Shape();
    opposite(a, b, gp_Pnt(0.0, 0.0, 0.0));
    const double exact = 1400.0 - 0.125 * std::abs(slope) * 8000.0 / 3.0;
    CHECK(std::abs(check_pair("wedges, edges opposite", slope, a, b, 1e-8, 1e-6) - exact) < 1e-3);
  }
  const gp_Ax1 axis(gp_Pnt(-50.0, 0.0, 10.0), gp_Dir(0.0, -1.0, 0.0));
  gp_Trsf      back;
  back.SetRotation(axis, -0.5);
  const TopoDS_Shape a = BRepPrimAPI_MakeRevol(triangle(-10.0, 10.0, 0.0).Moved(TopLoc_Location(back)), axis, 0.5).Shape();
  for (const double slope : {0.0002, 0.02}) {
    const TopoDS_Shape b = BRepPrimAPI_MakeRevol(triangle(-4.0, 16.0, slope), axis.Reversed(), 0.5).Shape();
    opposite(a, b, gp_Pnt(0.0, 0.0, 10.0).Transformed(back));
    check_pair("bent wedges, arcs opposite", slope, a, b, 1e-8, 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("7168", test_section_from_the_end_of_a_shared_edge);
MITCAD_PORT_TEST("7168", test_section_from_the_end_of_a_shared_arc);
MITCAD_PORT_TEST("7168", test_vertex_of_two_edges_apart_stays_wide);
MITCAD_PORT_TEST("7168", test_shared_edge_of_equal_range_the_other_way_round);
