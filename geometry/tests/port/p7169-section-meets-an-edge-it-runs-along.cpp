// SPDX-License-Identifier: MIT
// Port patch 7169 (mitcad#7169, follow-up of mitcad#7116): a section that runs along
// an existing edge within its tolerance and meets it on the way.
//
// The body is that of port test 7116: a block 30 x 20 x 10 in B-splines, its long top
// edge within 0.002, split by a plane through that edge and a bent sheet at once. The
// two meet in a parabola in the plane, which touches the edge in one place (at x = 3 or
// 9) or crosses it in two. From the edge's end to there the parabola lies within the
// edge's tolerance. The edge and the section stayed two edges that meet without a
// vertex, and the faces' wires crossed themselves: not valid, with the right volume.
//
// The places hold the steps that lost the meeting. The section's edge was not put
// together with the block's: the edge/face step takes the middle of the common part for
// the point, which lies off the sheet (3, 0.03) or on it, but not clear of the vertex
// (9, 0.03). And the two edges' own intersection left the point out: where the edge lies
// in both faces (9, 0.01) and where it is one of three edges in the place (the sheet 3
// degrees off the plane: 3, -0.1).
//
// A section through both ends of the edge that crosses it between them is split there too.
// A second geometry beside the block's edge is an arc between a cylinder and a cone.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <numeric>
#include <vector>

#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Builder.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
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

// The body in B-splines; its one edge whose middle passes the test, and the edge's vertices, get
// the tolerance 0.002.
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

// The edge along x at y = 0, z = 10.
bool is_on_the_line(const gp_Pnt& p) { return std::abs(p.Y()) < 1e-6 && std::abs(p.Z() - 10.0) < 1e-6; }

// The block, cut off a longer one so that its edges along x run from 100 to 130.
TopoDS_Shape block() {
  const TopoDS_Shape longer = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, 0.0, 0.0), gp_Pnt(30.0, 20.0, 10.0)).Shape();
  const TopoDS_Shape off    = BRepPrimAPI_MakeBox(gp_Pnt(-110.0, -5.0, -5.0), gp_Pnt(0.0, 25.0, 15.0)).Shape();
  const TopoDS_Shape cut    = BRepAlgoAPI_Cut(longer, off).Shape();
  const TopExp_Explorer solid(cut, TopAbs_SOLID);
  CHECK(solid.More());
  return solid.More() ? with_wide_edge(solid.Current(), is_on_the_line) : TopoDS_Shape();
}

// The second block: it touches the first along that edge alone.
TopoDS_Shape block_beside() {
  return with_wide_edge(BRepPrimAPI_MakeBox(gp_Pnt(0.0, -20.0, 10.0), gp_Pnt(30.0, 0.0, 20.0)).Shape(), is_on_the_line);
}

// The section: gap (x - one) (x - other) / 900 mm off the edge, in the plane. `to_the_end`: that
// times (x - 30) / 30, a curve of degree 3 through the edge's far end.
struct Section {
  double one, other, gap;
  bool   to_the_end = false;
};

// The curve in B-splines, swept `half` to both sides along `direction`.
TopoDS_Face swept(const occ::handle<Geom_Curve>& along, const gp_Dir& direction, double half) {
  const occ::handle<Geom_BSplineCurve> curve = GeomConvert::CurveToBSplineCurve(along);
  return BRepBuilderAPI_MakeFace(new Geom_SurfaceOfLinearExtrusion(curve, direction), curve->FirstParameter(),
                                 curve->LastParameter(), -half, half, 1e-7)
    .Face();
}

// The bent sheet, the section's parabola or cubic swept `half` to both sides along `direction`.
TopoDS_Face sheet(const Section& at, const gp_Dir& direction, double half) {
  std::vector<double> roots = {at.one, at.other};
  double              scale = at.gap / 900.0 * std::sqrt(0.5);
  if (at.to_the_end) {
    roots.push_back(30.0);
    scale /= 30.0;
  }
  // A pole is off by the mean of (t[0] - root) (t[1] - root) ... over all orders of the roots.
  const int                  degree = static_cast<int>(roots.size());
  const double               from = -6.0, to = 36.0;
  NCollection_Array1<gp_Pnt> poles(1, degree + 1);
  for (int i = 0; i <= degree; ++i) {
    std::vector<int> order(roots.size());
    std::iota(order.begin(), order.end(), 0);
    double sum   = 0.0;
    int    count = 0;
    do {
      double product = 1.0;
      for (int k = 0; k < degree; ++k) {
        product *= (k < i ? to : from) - roots[order[k]];
      }
      sum += product;
      ++count;
    } while (std::next_permutation(order.begin(), order.end()));
    const double off = scale * sum / count;
    poles.SetValue(i + 1, gp_Pnt(from + (to - from) * i / degree, off, 10.0 - off));
  }
  return swept(new Geom_BezierCurve(poles), direction, half);
}

TopoDS_Shape split(const NCollection_List<TopoDS_Shape>& arguments, const NCollection_List<TopoDS_Shape>& tools) {
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  splitter.Build();
  CHECK(splitter.IsDone() && !splitter.HasErrors());
  return splitter.Shape();
}

// Valid, of the volume, and no tolerance as wide as `widest`.
void check_result(const TopoDS_Shape& result, double expected, double widest) {
  const bool   is_valid  = port::valid(result);
  const double volume    = result.IsNull() ? 0.0 : port::volume_of(result);
  const double tolerance = result.IsNull() ? 0.0 : port::max_tolerance(result);
  std::printf("valid %d, %d solid(s), %.5f mm3, tolerance %.2e\n", is_valid ? 1 : 0,
              result.IsNull() ? 0 : port::count_of(result, TopAbs_SOLID), volume, tolerance);
  CHECK(is_valid);
  CHECK(std::abs(volume - expected) < 1e-3);
  CHECK(tolerance < widest);
}

// The block split by the plane and the sheet: `lean` 0 is the steep sheet, else the
// degrees it lies off the plane. `fused`: the second block, the block and the two faces
// put into the general fuse instead. `widest`: what no tolerance reaches.
void check_split(double lean, const Section& at, bool fused = false, double widest = 0.01) {
  const double      half  = lean == 0.0 ? 8.0 : 19.0;
  const double      angle = (45.0 + lean) * kPi / 180.0;
  const gp_Dir      to    = lean == 0.0 ? gp_Dir(0.0, -0.6, 1.0) : gp_Dir(0.0, std::cos(angle), -std::sin(angle));
  const gp_Ax3      along(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 1.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(along), -7.0, 37.0, -half - 1.0, half + 1.0).Face();
  const TopoDS_Face bent  = sheet(at, to, half);
  const TopoDS_Shape body = block();
  if (body.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  TopoDS_Shape result;
  if (fused) {
    arguments.Append(block_beside());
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
    result = split(arguments, tools);
  }
  std::printf("%s, lean %g, section at %g and %g%s, gap %g: ", fused ? "fused" : "split", lean, at.one, at.other,
              at.to_the_end ? " and 30" : "", at.gap);
  check_result(result, fused ? 12000.0 : 6000.0, widest);
}

void test_section_touches_the_edge() {
  check_split(0.0, {3.0, 3.0, 0.03});
  check_split(0.0, {9.0, 9.0, 0.03});
  check_split(0.0, {9.0, 9.0, 0.01});
  check_split(-3.0, {3.0, 3.0, -0.1});
}

// The meeting at the edge's vertex, near it and in the middle. The section is computed
// to 5e-6 mm and lies 0.03 / 900 x^2 off the edge at the vertex: from x = 0.39 on that is
// more, and the two are split where they touch. Nearer the vertex the touch is less than
// what is known of the section (as with the curves of port test 7273 that leave a vertex
// tangent to each other, where a split made a body that is not valid): the vertex takes it
// in, as wide as that is far.
void test_meeting_near_the_vertex() {
  for (const double x : {0.0, 0.5, 1.0, 15.0}) {
    check_split(0.0, {x, x, 0.03});
  }
  for (const double x : {0.004, 0.02, 0.2, 0.3}) {
    check_split(0.0, {x, x, 0.03}, false, x + 0.01);
  }
}

void test_section_crosses_the_edge_twice() {
  check_split(0.0, {3.0, 9.0, 0.03});
  check_split(0.0, {3.0, 9.0, -0.03});
  check_split(3.0, {3.0, 6.0, 0.1});
  check_split(0.0, {3.0, 27.0, 0.01});
}

// Through both ends of the edge and across it on the way: the two edges have the same vertices.
// They were taken for one, and an end's vertex grew over the crossing, 2 and 3 mm wide.
void test_section_through_both_ends() {
  check_split(3.0, {0.0, 2.0, -0.4, true});
  check_split(-3.0, {0.0, 27.0, 0.15, true});
  check_split(3.0, {0.0, 5.0, 0.15, true});
}

// The general fuse, with the piece of the edge common to two bodies.
void test_general_fuse_with_a_second_block() {
  check_split(0.0, {3.0, 3.0, 0.03}, true);
  check_split(0.0, {9.0, 9.0, 0.03}, true);
}

// A second geometry: the edge is an arc of radius 100 between a cylinder and a cone, 31.4 mm
// long, on a ring's sector. The plane goes through the arc, and the bent sheet's section in it
// is an arc of a slightly smaller radius, `gap` s^2 / 900 mm off the edge at s mm from the place
// `at` where it touches the edge from within.
void check_split_beside_an_arc(double at, double gap) {
  const double               radius = 100.0;
  BRepBuilderAPI_MakePolygon profile;
  for (const gp_Pnt& p : {gp_Pnt(radius - 10.0, 0.0, 0.0), gp_Pnt(radius, 0.0, 0.0), gp_Pnt(radius, 0.0, 10.0),
                          gp_Pnt(radius - 5.0, 0.0, 15.0), gp_Pnt(radius - 10.0, 0.0, 15.0)}) {
    profile.Add(p);
  }
  profile.Close();
  const gp_Ax1       axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape ring =
    BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), axis, 10.0 * kPi / radius).Shape();
  const TopoDS_Shape body = with_wide_edge(ring, [&](const gp_Pnt& p) {
    return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-6;
  });

  const double      shift = 2.0 * gap * radius * radius / 900.0;
  const gp_Pnt      centre(shift * std::cos(at / radius), shift * std::sin(at / radius), 10.0);
  const gp_Circ     circle(gp_Ax2(centre, gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), radius - shift);
  const gp_Dir      outwards(0.6 * std::cos(0.157), 0.6 * std::sin(0.157), 1.0);
  const TopoDS_Face bent  = swept(new Geom_TrimmedCurve(new Geom_Circle(circle), -0.1, 0.414), outwards, 8.0);
  const gp_Pln      level(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(level, -200.0, 200.0, -200.0, 200.0).Face();

  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  tools.Append(plane);
  tools.Append(bent);
  std::printf("arc, section touches at %g, gap %g: ", at, gap);
  check_result(split(arguments, tools), port::volume_of(body), 0.01);
}

void test_section_touches_an_arc() {
  check_split_beside_an_arc(1.0, 0.04);
  check_split_beside_an_arc(3.0, 0.017);
  check_split_beside_an_arc(3.0, 0.03);
  check_split_beside_an_arc(6.0, 0.03);
}

} // namespace

MITCAD_PORT_TEST("7169", test_section_touches_the_edge);
MITCAD_PORT_TEST("7169", test_meeting_near_the_vertex);
MITCAD_PORT_TEST("7169", test_section_crosses_the_edge_twice);
MITCAD_PORT_TEST("7169", test_section_through_both_ends);
MITCAD_PORT_TEST("7169", test_general_fuse_with_a_second_block);
MITCAD_PORT_TEST("7169", test_section_touches_an_arc);
