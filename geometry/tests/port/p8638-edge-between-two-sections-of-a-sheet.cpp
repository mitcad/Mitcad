// SPDX-License-Identifier: MIT
// Port patch 8638 (W-638): an edge of the body between the two sections that a sheet makes with
// the faces on its two sides, all three between the same two vertices.
//
// The body and the plane are those of port test 7169: a block 30 x 20 x 10 in B-splines, its long
// top edge within 0.002, split by the plane through that edge at 45 degrees and a bent sheet at
// once. The sheet's section in the plane is a curve of degree 3 through both ends of the edge,
// which crosses it c mm from one of them. The sheet has another section on the block's top or side,
// nearer to the edge. Where the three lay within the edge's tolerance they were made one edge,
// which is right, and wider. By the width of its vertices the next three, up to 0.045 mm apart, were
// made one edge as well: valid, the volume up to 0.011 mm3 short. Or only the two sections were, the
// edge beside them, and the splitter failed.
//
// A second geometry is an arc of a ring's sector, another caller the general fuse.

#include <cmath>
#include <cstdio>
#include <functional>

#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The body in B-splines; its one edge whose middle passes the test, and that edge's vertices, get the
// tolerance 0.002.
TopoDS_Shape with_wide_edge(const TopoDS_Shape& shape, const std::function<bool(const gp_Pnt&)>& is_wide) {
  const TopoDS_Shape body  = BRepBuilderAPI_NurbsConvert(shape, true).Shape();
  const auto         edges = port::edges_where(body, is_wide);
  CHECK(edges.size() == 1);
  for (const TopoDS_Edge& edge : edges) {
    BRep_Builder().UpdateEdge(edge, 0.002);
    for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
      BRep_Builder().UpdateVertex(TopoDS::Vertex(v.Current()), 0.002);
    }
  }
  return body;
}

// The sheet through the curve point(s), s from -6 to `length` + 6, 8 mm to both sides along `direction`.
TopoDS_Face sheet(double length, const gp_Dir& direction, const std::function<gp_Pnt(double)>& point) {
  constexpr int                                count = 43;
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  for (int i = 0; i < count; ++i) {
    points->SetValue(i + 1, point(-6.0 + (length + 12.0) * i / (count - 1)));
  }
  GeomAPI_Interpolate through(points, false, 1e-9);
  through.Perform();
  CHECK(through.IsDone());
  const occ::handle<Geom_BSplineCurve> curve = through.Curve();
  return BRepBuilderAPI_MakeFace(new Geom_SurfaceOfLinearExtrusion(curve, direction), curve->FirstParameter(),
                                 curve->LastParameter(), -8.0, 8.0, 1e-7)
    .Face();
}

// The body split by both faces, or with `fused` the three put into the general fuse: valid, the
// body's volume, and no tolerance as wide as 0.006, which is what the first three edges need.
void check_split(const TopoDS_Shape& body, const TopoDS_Shape& plane, const TopoDS_Shape& bent, bool fused) {
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  (fused ? arguments : tools).Append(plane);
  (fused ? arguments : tools).Append(bent);
  BRepAlgoAPI_Splitter     splitter;
  BRepAlgoAPI_BuilderAlgo  fuse;
  BRepAlgoAPI_BuilderAlgo& operation = fused ? fuse : splitter;
  operation.SetArguments(arguments);
  if (!fused) {
    splitter.SetTools(tools);
  }
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  if (!operation.IsDone() || operation.HasErrors()) {
    std::printf("no result\n");
    return;
  }
  const TopoDS_Shape result    = operation.Shape();
  const bool         is_valid  = port::valid(result);
  const double       off       = port::volume_of(result) - port::volume_of(body);
  const double       tolerance = port::max_tolerance(result);
  std::printf("valid %d, %d solid(s), the volume %+.1e off, tolerance %.2e\n", is_valid ? 1 : 0,
              port::count_of(result, TopAbs_SOLID), off, tolerance);
  CHECK(is_valid);
  CHECK(std::abs(off) < 2e-5);
  CHECK(tolerance < 0.006);
}

// The section `gap` s (s - c) (s - length) / 27000 mm off the edge, into the material.
double off_the_edge(double s, double c, double length, double gap) { return gap * s * (s - c) * (s - length) / 27000.0; }

void check_block(double c, double gap, bool fused = false) {
  const TopoDS_Shape body = with_wide_edge(BRepPrimAPI_MakeBox(30.0, 20.0, 10.0).Shape(), [](const gp_Pnt& p) {
    return std::abs(p.Y()) < 1e-6 && std::abs(p.Z() - 10.0) < 1e-6;
  });
  const gp_Ax3      along(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 1.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(along), -7.0, 37.0, -9.0, 9.0).Face();
  const TopoDS_Face bent  = sheet(30.0, gp_Dir(0.0, -0.6, 1.0), [&](double x) {
    const double off = off_the_edge(x, c, 30.0, gap) * std::sqrt(0.5);
    return gp_Pnt(x, off, 10.0 - off);
  });
  std::printf("block%s, crossed at %g, gap %g: ", fused ? ", fused" : "", c, gap);
  check_split(body, plane, bent, fused);
}

// A ring's sector, 30 mm long at its outer radius: the arc between its cylinder and its cone at
// z = 10 is the edge, and the plane is z = 10.
void check_sector(double radius, double c, double gap) {
  BRepBuilderAPI_MakePolygon profile;
  for (const gp_Pnt& p : {gp_Pnt(radius - 10.0, 0.0, 0.0), gp_Pnt(radius, 0.0, 0.0), gp_Pnt(radius, 0.0, 10.0),
                          gp_Pnt(radius - 5.0, 0.0, 15.0), gp_Pnt(radius - 10.0, 0.0, 15.0)}) {
    profile.Add(p);
  }
  profile.Close();
  const gp_Ax1       axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape ring =
    BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), axis, 30.0 / radius).Shape();
  const TopoDS_Shape body = with_wide_edge(ring, [radius](const gp_Pnt& p) {
    return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-6;
  });
  const double      middle = 15.0 / radius;
  const TopoDS_Face bent   = sheet(30.0, gp_Dir(0.6 * std::cos(middle), 0.6 * std::sin(middle), 1.0), [&](double s) {
    const double r = radius - off_the_edge(s, c, 30.0, gap);
    return gp_Pnt(r * std::cos(s / radius), r * std::sin(s / radius), 10.0);
  });
  const TopoDS_Face plane =
    BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0)), -200.0, 200.0, -200.0, 200.0).Face();
  std::printf("sector of radius %g, crossed at %g, gap %g: ", radius, c, gap);
  check_split(body, plane, bent, false);
}

void test_reported_block() {
  check_block(5.0, -0.4);
  check_block(27.0, 0.15);
  check_block(2.0, 0.15);
  check_block(12.0, 0.4);
}

// The edge beside the two sections all along, and the three one edge.
void test_block_split_right_before() {
  check_block(12.0, -0.4);
  check_block(12.0, 0.08);
}

void test_edge_that_is_an_arc() {
  check_sector(100.0, 5.0, 0.08);
  check_sector(100.0, 2.0, -0.08);
  check_sector(40.0, 25.0, 0.08);
  check_sector(40.0, 12.0, 0.4);
}

void test_general_fuse() {
  check_block(5.0, -0.4, true);
  check_block(5.0, -0.15, true);
}

} // namespace

MITCAD_PORT_TEST("8638", test_reported_block);
MITCAD_PORT_TEST("8638", test_block_split_right_before);
MITCAD_PORT_TEST("8638", test_edge_that_is_an_arc);
MITCAD_PORT_TEST("8638", test_general_fuse);
