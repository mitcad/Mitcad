// SPDX-License-Identifier: MIT
// Port patch 9281: a rounding or chamfer whose contact touches a hole's rim between the
// rim's vertices is one valid solid, the point a vertex of both; and a chamfer whose
// contact goes over the rim by a hair is built (W-281).
//
// The block of 8034's test: 60 x 40 x 25 with a hole of radius 5 along y, its axis at
// x = 47 and half height. The upright edge at (60, 0) rounded or chamfered with 8 has its
// contact on y = 0 at x = 52, where the rim comes nearest to it. Without the patch the
// body is not valid when the hole's seam ends elsewhere, and the chamfer is not built
// when the hole is up to 0.001 mm nearer to the edge.
//
// The seam all round, and 0.05 to 0.000005 mm beside the point; at 1/100 and 1000 times
// the size, and turned; a rim of two arcs and an elliptic one; one contact touching two
// rims, and each contact one; and a disc, whose contact is a circle.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double k_pi = std::acos(-1.0);

// What a rounding and a chamfer of 8 take from the block, per height.
const double k_rounded_off  = 64.0 - 16.0 * k_pi;
const double k_bevelled_off = 32.0;

TopoDS_Shape less(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  return BRepAlgoAPI_Cut(body, tool).Shape();
}

TopoDS_Shape block(double height) {
  return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, height)).Shape();
}

// A hole of radius 5 along y, its axis at (x, z), its seam `turn` (radians) from the side
// that faces the edge at x = 60.
TopoDS_Shape hole(double x, double z, double turn) {
  const gp_Dir seam(std::cos(turn), 0, std::sin(turn));
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, -10, z), gp_Dir(0, 1, 0), seam), 5.0, 80.0).Shape();
}

TopoDS_Shape prism(const TopoDS_Wire& section) {
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(section).Face(), gp_Vec(0, 80, 0)).Shape();
}

// A body, the middle of the edge to blend, what it has to have afterwards, and the points
// where the contacts touch rims.
struct Case {
  std::string         name;
  TopoDS_Shape        body;
  gp_Pnt              edge;
  double              size;     // of the blend
  double              rounded;  // the volumes, by calculation
  double              bevelled;
  std::vector<gp_Pnt> touched;
};

Case block_case(const std::string& name, const TopoDS_Shape& body, double height, double holes,
                const std::vector<gp_Pnt>& touched) {
  const double volume = 60.0 * 40.0 * height - holes;
  return {name,    body, gp_Pnt(60, 0, height / 2), 8.0, volume - k_rounded_off * height, volume - k_bevelled_off * height,
          touched};
}

// The reported block, its hole `nearer` to the edge than touching.
Case reported(double nearer, double turn) {
  char name[80];
  std::snprintf(name, sizeof name, "hole %g nearer, its seam at %g", nearer, turn);
  return block_case(name, less(block(25), hole(47.0 + nearer, 12.5, turn)), 25.0, 40.0 * 25.0 * k_pi,
                    {gp_Pnt(52, 0, 12.5)});
}

// Whether p is one vertex where four edges start or end: the contact's two pieces and
// the rim's.
void check_touch(const TopoDS_Shape& shape, const gp_Pnt& p, double near) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices, edges;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  int found = 0, ends = 0;
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
    if (BRep_Tool::Pnt(vertex).Distance(p) > near) {
      continue;
    }
    ++found;
    for (int k = 1; k <= edges.Extent(); ++k) {
      TopoDS_Vertex first, last;
      TopExp::Vertices(TopoDS::Edge(edges(k)), first, last);
      ends += (first.IsSame(vertex) ? 1 : 0) + (last.IsSame(vertex) ? 1 : 0);
    }
  }
  CHECK(found == 1);
  CHECK(ends == 4);
}

// One valid solid of the right volume with one face more; the body made in place and then
// moved by `placed`, which makes it `scale` times as large.
void check_blend(const Case& at, bool bevel, const gp_Trsf& placed = gp_Trsf(), double scale = 1.0) {
  const TopoDS_Shape body = BRepBuilderAPI_Transform(at.body, placed, true).Shape();
  const gp_Pnt       middle = at.edge.Transformed(placed);
  const std::vector<TopoDS_Edge> edge =
      port::edges_where(body, [&](const gp_Pnt& p) { return p.Distance(middle) < 1e-5 * scale; });
  CHECK(port::valid(body));
  CHECK(edge.size() == 1);
  const TopoDS_Shape result = bevel ? port::chamfered(body, edge, at.size * scale) : port::rounded(body, edge, at.size * scale);
  const bool         valid  = port::valid(result);
  const double       wanted = bevel ? at.bevelled : at.rounded;
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result) / (scale * scale * scale);
  std::printf("%s, %g times, %s: %s, %.6f of %.6f\n", at.name.c_str(), scale, bevel ? "chamfer" : "rounding",
              valid ? "valid" : "not valid", volume, wanted);
  CHECK(valid);
  CHECK(std::abs(volume - wanted) <= 1e-7 * wanted);
  if (result.IsNull()) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(at.body, TopAbs_FACE) + 1);
  for (const gp_Pnt& p : at.touched) {
    check_touch(result, p.Transformed(placed), std::max(1e-6 * scale, 1e-7));
  }
}

void check_both(const Case& at) {
  for (const bool bevel : {false, true}) {
    check_blend(at, bevel);
  }
}

void test_rim_touched_between_its_vertices() {
  for (const double turn : {k_pi / 4, k_pi, -1.5, 1e-2, 1e-4, -1e-5, 1e-6}) {
    check_both(reported(0.0, turn));
  }
}

void test_rim_touched_at_other_sizes_and_turned() {
  const Case at = reported(0.0, k_pi / 4);
  for (const double scale : {0.01, 1000.0}) {
    gp_Trsf placed;
    placed.SetScale(gp_Pnt(0, 0, 0), scale);
    for (const bool bevel : {false, true}) {
      check_blend(at, bevel, placed, scale);
    }
  }
  gp_Trsf turned;
  turned.SetRotation(gp_Ax1(gp_Pnt(3, 5, 7), gp_Dir(1, 2, 3)), 0.7);
  for (const bool bevel : {false, true}) {
    check_blend(at, bevel, turned);
  }
}

// The hole nearer to the edge than touching: the reported 0.00002 mm, and down to ten times
// the smallest distance of two points. (What the hole takes from the chamfer, less than
// 1e-6 mm3, is not counted.) And the hole as much farther away, which was right before.
void test_chamfer_over_the_rim_by_a_hair() {
  for (const double turn : {0.0, k_pi / 4}) {
    for (const double nearer : {1e-6, 5e-6, 2e-5, 1e-4, 1e-3, -1e-6, -2e-5}) {
      Case at = reported(nearer, turn);
      at.touched.clear();
      check_blend(at, true);
    }
  }
}

// Two arcs that meet above and below, and an ellipse whose edge starts on its long axis.
void test_rims_of_two_arcs_and_of_an_ellipse() {
  const gp_Pnt            at(47, -10, 12.5);
  const gp_Circ           circle(gp_Ax2(at, gp_Dir(0, 1, 0), gp_Dir(0, 0, 1)), 5.0);
  BRepBuilderAPI_MakeWire arcs(BRepBuilderAPI_MakeEdge(circle, 0.0, k_pi).Edge(),
                               BRepBuilderAPI_MakeEdge(circle, k_pi, 2.0 * k_pi).Edge());
  check_both(block_case("a rim of two arcs", less(block(25), prism(arcs.Wire())), 25.0, 40.0 * 25.0 * k_pi,
                        {gp_Pnt(52, 0, 12.5)}));
  const gp_Elips ellipse(gp_Ax2(at, gp_Dir(0, 1, 0), gp_Dir(0, 0, 1)), 8.0, 5.0);
  check_both(block_case("an elliptic rim",
                        less(block(25), prism(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(ellipse).Edge()).Wire())),
                        25.0, 40.0 * 40.0 * k_pi, {gp_Pnt(52, 0, 12.5)}));
}

// One contact touches two rims, or each contact one.
void test_two_rims_touched() {
  const TopoDS_Shape first = less(block(50), hole(47, 12.5, 1.0));
  check_both(block_case("two rims on one contact", less(first, hole(47, 37.5, -2.0)), 50.0, 80.0 * 25.0 * k_pi,
                        {gp_Pnt(52, 0, 12.5), gp_Pnt(52, 0, 37.5)}));
  const TopoDS_Shape across =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-10, 13, 37.5), gp_Dir(1, 0, 0), gp_Dir(0, 1, 1)), 5.0, 80.0).Shape();
  check_both(block_case("a rim on each contact", less(first, across), 50.0, 100.0 * 25.0 * k_pi,
                        {gp_Pnt(52, 0, 12.5), gp_Pnt(60, 8, 37.5)}));
}

// A disc of radius 30, 20 high, its upper edge rounded with 5: the contact on the top is a
// circle of radius 25, touched from inside by the rims of two holes of radius 5 and 3. The
// volumes of the rings by their section and its middle (Pappus). (Its chamfer is walked,
// its contact no exact circle, and is not covered.)
void test_contact_circle_touching_rims() {
  TopoDS_Shape        body = BRepPrimAPI_MakeCylinder(30.0, 20.0).Shape();
  std::vector<gp_Pnt> touched;
  double              volume = 900.0 * 20.0 * k_pi;
  for (const auto& [angle, radius] : {std::pair<double, double>{1.0, 5.0}, {2.5, 3.0}}) {
    const gp_Dir out(std::cos(angle), std::sin(angle), 0), seam(std::cos(angle + 0.8), std::sin(angle + 0.8), 0);
    const gp_Pnt axis((25.0 - radius) * out.X(), (25.0 - radius) * out.Y(), -5.0);
    body = less(body, BRepPrimAPI_MakeCylinder(gp_Ax2(axis, gp_Dir(0, 0, 1), seam), radius, 40.0).Shape());
    touched.push_back(gp_Pnt(25.0 * out.X(), 25.0 * out.Y(), 20.0));
    volume -= radius * radius * 20.0 * k_pi;
  }
  const double section = 25.0 - 6.25 * k_pi;
  check_blend({"a disc", body, gp_Pnt(-30, 0, 20), 5.0, volume - 2.0 * k_pi * (25.0 * section + 125.0 / 6.0),
               volume - 2.0 * k_pi * 12.5 * (30.0 - 5.0 / 3.0), touched},
              false);
}

} // namespace

MITCAD_PORT_TEST("9281", test_rim_touched_between_its_vertices);
MITCAD_PORT_TEST("9281", test_rim_touched_at_other_sizes_and_turned);
MITCAD_PORT_TEST("9281", test_chamfer_over_the_rim_by_a_hair);
MITCAD_PORT_TEST("9281", test_rims_of_two_arcs_and_of_an_ellipse);
MITCAD_PORT_TEST("9281", test_two_rims_touched);
MITCAD_PORT_TEST("9281", test_contact_circle_touching_rims);
