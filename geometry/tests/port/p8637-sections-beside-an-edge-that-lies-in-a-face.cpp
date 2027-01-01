// SPDX-License-Identifier: MIT
// Port patches 8637 (W-637): a body split at once by a plane through one of its edges and by a
// face that crosses the edge twice.
//
// Reported: a ring's sector, its arc of radius 20 at z = 10 within 0.002, split by the plane z = 10
// and a cone that crosses the arc 3 and 27 mm from its start and is up to 0.0047 mm beside it
// between. The cone's sections with the plane and with the ring's cylinder are 0.0091 mm apart, the
// arc between them, all three between the same two vertices. They were taken for one edge, the part
// below the plane did not close, and the split was valid without its 2356 mm3.
//
// A straight edge, a block split by the plane through its edge and by a bent sheet, was not split at
// all: one solid for three.
//
// The second patch: the check called the mended split not valid, as on the sector's flat end two
// wires cross within the vertex they share, but not within the end of an edge there.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Line.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cone.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The body in B-splines; its one edge whose middle passes the test, and that edge's vertices, get the
// tolerance 0.002.
template <typename IsWide>
TopoDS_Shape with_wide_edge(const TopoDS_Shape& shape, const IsWide& is_wide) {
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

// The sector, 31.4 mm long at its outer radius. The arc between its cylinder and its cone is wide.
TopoDS_Shape sector(double radius) {
  BRepBuilderAPI_MakePolygon profile;
  for (const gp_Pnt& p : {gp_Pnt(radius - 10.0, 0.0, 0.0), gp_Pnt(radius, 0.0, 0.0), gp_Pnt(radius, 0.0, 10.0),
                          gp_Pnt(radius - 5.0, 0.0, 15.0), gp_Pnt(radius - 10.0, 0.0, 15.0)}) {
    profile.Add(p);
  }
  profile.Close();
  const gp_Ax1       axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape turned =
    BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), axis, 10.0 * kPi / radius).Shape();
  return with_wide_edge(turned, [radius](const gp_Pnt& p) {
    return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-6;
  });
}

// A cone, wider upwards, that crosses the arc 3 and 27 mm from its start and is `beside` mm outside
// it in the middle between (below 0: inside).
TopoDS_Face crossing_cone(double radius, double beside) {
  const double  middle = 15.0 / radius, half = 12.0 / radius;
  const double  off  = beside / (1.0 - std::cos(half));
  const double  wide = std::sqrt(radius * radius + off * off - 2.0 * radius * off * std::cos(half));
  const gp_Pnt  centre(off * std::cos(middle), off * std::sin(middle), 10.0);
  const gp_Cone cone(gp_Ax3(centre, gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), std::atan(0.6), wide);
  return BRepBuilderAPI_MakeFace(cone, -6.0 / radius, 38.0 / radius, -9.0, 9.0).Face();
}

// The body split by both faces, or with `fused` the three put into the general fuse. The result is
// valid and has the body's volume and `solids` solids.
void check_split(const TopoDS_Shape& body, const TopoDS_Shape& plane, const TopoDS_Shape& other, int solids,
                 bool fused = false) {
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  (fused ? arguments : tools).Append(plane);
  (fused ? arguments : tools).Append(other);
  BRepAlgoAPI_Splitter    splitter;
  BRepAlgoAPI_BuilderAlgo fuse;
  BRepAlgoAPI_BuilderAlgo& operation = fused ? fuse : splitter;
  operation.SetArguments(arguments);
  if (!fused) {
    splitter.SetTools(tools);
  }
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  if (!operation.IsDone() || operation.HasErrors()) {
    return;
  }
  const TopoDS_Shape result   = operation.Shape();
  const bool         is_valid = port::valid(result);
  const int          found    = port::count_of(result, TopAbs_SOLID);
  const double       volume = port::volume_of(result), whole = port::volume_of(body);
  const double       widest = port::max_tolerance(result);
  std::printf("valid %d, %d solid(s) of %d, %.5f of %.5f mm3, tolerance %.2e\n", is_valid ? 1 : 0, found, solids,
              volume, whole, widest);
  CHECK(is_valid);
  CHECK(found == solids);
  CHECK(std::abs(volume - whole) < 1e-3);
  CHECK(widest < 0.01);
}

// `solids`: the parts above and below the plane, and what the cone cuts off above it.
void check_sector(double radius, double beside, int solids, bool in_splines = false, bool fused = false) {
  const gp_Pln      level(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(level, -200.0, 200.0, -200.0, 200.0).Face();
  TopoDS_Shape      cone  = crossing_cone(radius, beside);
  if (in_splines) {
    cone = BRepBuilderAPI_NurbsConvert(cone, true).Shape();
  }
  std::printf("radius %g, the cone %g beside%s%s: ", radius, beside, in_splines ? ", in B-splines" : "",
              fused ? ", fused" : "");
  check_split(sector(radius), plane, cone, solids, fused);
}

// A second geometry: a block 30 x 20 x 10, split by the plane through its long top edge at 45 degrees and
// by a sheet square to that plane, whose section in it is a parabola that crosses the edge at x = `one`
// and `other`, gap (x - one) (x - other) / 900 mm off it: two halves, and a lens between edge and sheet.
void check_block(double one, double other, double gap) {
  const TopoDS_Shape body =
    with_wide_edge(BRepPrimAPI_MakeBox(30.0, 20.0, 10.0).Shape(),
                   [](const gp_Pnt& p) { return std::abs(p.Y()) < 1e-6 && std::abs(p.Z() - 10.0) < 1e-6; });
  const gp_Ax3               along(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 1.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Face          plane = BRepBuilderAPI_MakeFace(gp_Pln(along), -7.0, 37.0, -9.0, 9.0).Face();
  const double               from = -6.0, to = 36.0, scale = gap / 900.0 * std::sqrt(0.5);
  const double               off[3] = {scale * (from - one) * (from - other),
                                       scale * 0.5 * ((from - one) * (to - other) + (to - one) * (from - other)),
                                       scale * (to - one) * (to - other)};
  NCollection_Array1<gp_Pnt> poles(1, 3);
  for (int i = 0; i < 3; ++i) {
    poles.SetValue(i + 1, gp_Pnt(from + (to - from) * i / 2.0, off[i], 10.0 - off[i]));
  }
  const occ::handle<Geom_SurfaceOfLinearExtrusion> bent =
    new Geom_SurfaceOfLinearExtrusion(new Geom_BezierCurve(poles), gp_Dir(0.0, 1.0, 1.0));
  std::printf("block, crossed at %g and %g, gap %g: ", one, other, gap);
  check_split(body, plane, BRepBuilderAPI_MakeFace(bent, 0.0, 1.0, -8.0, 8.0, 1e-7).Face(), 3);
}

void test_reported_sector() {
  check_sector(20.0, 0.00467, 2);
  check_sector(20.0, 0.00467, 2, true);
}

// The same distance to the other side, where the cone cuts a sliver off above the plane, and the
// cone clear of the arc (a sliver at each end) and within its tolerance.
void test_cone_nearer_and_farther() {
  check_sector(20.0, -0.00467, 3);
  check_sector(20.0, 0.03, 4);
  check_sector(20.0, 0.002, 2);
}

void test_arc_of_a_larger_radius() {
  check_sector(100.0, 0.00467, 2);
  check_sector(100.0, -0.00467, 3);
}

void test_straight_edge_of_a_block() {
  check_block(3.0, 27.0, -0.03);
  check_block(6.0, 20.0, -0.08);
}

void test_general_fuse() { check_sector(20.0, 0.00467, 2, false, true); }

// An edge on the plane z = 0 and on the face there, whose parameters are x and y.
TopoDS_Edge line(const TopoDS_Face& face, const TopoDS_Vertex& from, const gp_Pnt2d& begin, const TopoDS_Vertex& to,
                 const gp_Pnt2d& end) {
  const BRep_Builder builder;
  const gp_Dir2d     along(gp_Vec2d(begin, end));
  TopoDS_Edge        edge;
  builder.MakeEdge(edge, new Geom_Line(gp_Pnt(begin.X(), begin.Y(), 0.0), gp_Dir(along.X(), along.Y(), 0.0)), 1e-7);
  builder.UpdateEdge(edge, new Geom2d_Line(begin, along), face, 1e-7);
  builder.Add(edge, from.Oriented(TopAbs_FORWARD));
  builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  builder.Range(edge, 0.0, begin.Distance(end));
  return edge;
}

// A square of 10 mm whose corner at the origin is a vertex 0.01 wide. Its lower side, the first edge,
// starts 0.005 before the corner. An edge hangs in the square from the same vertex and crosses the lower
// side at `x`. The face is a B-spline surface: on a plane the check has the vertex's own point.
bool is_square_valid(double x, bool& are_wires_crossed) {
  const BRep_Builder builder;
  const auto         vertex = [&builder](const gp_Pnt2d& p, double tolerance) {
    TopoDS_Vertex v;
    builder.MakeVertex(v, gp_Pnt(p.X(), p.Y(), 0.0), tolerance);
    return v;
  };
  NCollection_Array2<gp_Pnt> poles(1, 2, 1, 2);
  NCollection_Array1<double> knots(1, 2);
  NCollection_Array1<int>    counts(1, 2);
  const double               ends[2] = {-1.0, 11.0};
  for (int i = 0; i < 2; ++i) {
    knots.SetValue(i + 1, ends[i]);
    counts.SetValue(i + 1, 2);
    for (int j = 0; j < 2; ++j) {
      poles.SetValue(i + 1, j + 1, gp_Pnt(ends[i], ends[j], 0.0));
    }
  }
  TopoDS_Face face;
  builder.MakeFace(face, new Geom_BSplineSurface(poles, knots, knots, counts, counts, 1, 1), 1e-7);
  const gp_Pnt2d      o(0.0, 0.0), b(10.0, 0.0), c(10.0, 10.0), d(0.0, 10.0), inside(5.0, 5.0);
  const TopoDS_Vertex corner = vertex(o, 0.01);
  const TopoDS_Vertex vb = vertex(b, 1e-7), vc = vertex(c, 1e-7), vd = vertex(d, 1e-7), vi = vertex(inside, 1e-7);
  TopoDS_Wire         outline, hanging;
  builder.MakeWire(outline);
  builder.Add(outline, line(face, corner, gp_Pnt2d(-0.005, 0.0), vb, b));
  builder.Add(outline, line(face, vb, b, vc, c));
  builder.Add(outline, line(face, vc, c, vd, d));
  builder.Add(outline, line(face, vd, d, corner, o));
  outline.Closed(true);
  // The hanging edge starts 0.004 below the lower side, on the straight line through (x, 0).
  const gp_Pnt2d start(x - 0.004 * (5.0 - x) / 5.0, -0.004);
  builder.MakeWire(hanging);
  builder.Add(hanging, line(face, corner, start, vi, inside).Oriented(TopAbs_INTERNAL));
  builder.Add(face, outline);
  builder.Add(face, hanging);
  const BRepCheck_Analyzer             check(face);
  const occ::handle<BRepCheck_Result>& found = check.Result(face);
  are_wires_crossed                          = false;
  if (!found.IsNull()) {
    for (const BRepCheck_Status status : found->Status()) {
      are_wires_crossed = are_wires_crossed || status == BRepCheck_IntersectingWires;
    }
  }
  std::printf("wires cross %g from the vertex: valid %d, crossed %d\n", x, check.IsValid() ? 1 : 0,
              are_wires_crossed ? 1 : 0);
  return check.IsValid();
}

// The lower side's end is 0.005 farther from the crossing than the vertex is.
void test_wires_that_cross_within_their_vertex() {
  bool are_crossed = false;
  CHECK(is_square_valid(0.004, are_crossed));
  CHECK(is_square_valid(0.0099, are_crossed));
  CHECK(!is_square_valid(0.0101, are_crossed) && are_crossed);
  CHECK(!is_square_valid(0.02, are_crossed) && are_crossed);
}

} // namespace

MITCAD_PORT_TEST("8637", test_reported_sector);
MITCAD_PORT_TEST("8637", test_cone_nearer_and_farther);
MITCAD_PORT_TEST("8637", test_arc_of_a_larger_radius);
MITCAD_PORT_TEST("8637", test_straight_edge_of_a_block);
MITCAD_PORT_TEST("8637", test_general_fuse);
MITCAD_PORT_TEST("8637", test_wires_that_cross_within_their_vertex);
