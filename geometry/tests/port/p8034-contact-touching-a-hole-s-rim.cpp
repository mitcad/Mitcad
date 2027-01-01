// SPDX-License-Identifier: MIT
// Port patch 8034: a rounding or chamfer whose contact touches a hole's rim in one
// point, the rim's own vertex, is built, the point a vertex of both (mitcad#8034).
//
// A block of 60 x 40 x 25 with a hole of radius 5 along y, its axis at x = 47 and half
// height. The upright edge at (60, 0) rounded or chamfered with 8 has its contact on
// y = 0 at x = 52, where the rim comes nearest to it. The hole's seam ends there, so
// that the rim starts and ends at the touching point. Without the patch the rounding
// never ends: each blend has a thread of its own, and the test fails when it is late.
//
// At 1/100, 1 and 1000 times the size, and turned; on a block 50 high, one contact
// touching two rims, and each contact one. And two rims whose blend was built without
// the patch and was not valid: two arcs that meet at the point, and a drop of one edge
// that touches the contact with its tip.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <future>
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
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double k_pi = std::acos(-1.0);

TopoDS_Shape block(double height) {
  return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, height)).Shape();
}

// A hole of radius 5 right through along `axis` from `from`, its seam towards `seam`.
TopoDS_Shape less_hole(const TopoDS_Shape& body, const gp_Pnt& from, const gp_Dir& axis, const gp_Dir& seam) {
  return BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(gp_Ax2(from, axis, seam), 5.0, 80.0).Shape()).Shape();
}

TopoDS_Shape less_hole_along_y(const TopoDS_Shape& body, double z, const gp_Dir& seam) {
  return less_hole(body, gp_Pnt(47, -10, z), gp_Dir(0, 1, 0), seam);
}

// The body with what the blend takes away, and the points that its contacts touch.
struct Case {
  const char*         name;
  TopoDS_Shape        body;
  double              volume; // of the body, by calculation
  double              height;
  std::vector<gp_Pnt> touched;
};

// The blend of the upright edge at (60, 0) of a body made in place and then moved by
// `placed`; it fails the test at once when it does not end.
TopoDS_Shape blended(const Case& at, const gp_Trsf& placed, double size, bool bevel) {
  const TopoDS_Shape body = BRepBuilderAPI_Transform(at.body, placed, true).Shape();
  const gp_Trsf      back = placed.Inverted();
  const std::vector<TopoDS_Edge> edge = port::edges_where(body, [&](const gp_Pnt& p) {
    const gp_Pnt q = p.Transformed(back);
    return std::abs(q.X() - 60.0) < 1e-6 && std::abs(q.Y()) < 1e-6;
  });
  CHECK(port::valid(body));
  CHECK(edge.size() == 1);
  const auto                 start = mitcad::test_time::WorkClock::now();
  std::future<TopoDS_Shape> done  = std::async(std::launch::async, [&] {
    return bevel ? port::chamfered(body, edge, 8.0 * size) : port::rounded(body, edge, 8.0 * size);
  });
  if (done.wait_for(std::chrono::duration<double>(mitcad::test_time::limit(20.0))) != std::future_status::ready) {
    std::fprintf(stderr, "%s, %s: does not end\n", at.name, bevel ? "chamfer" : "rounding");
    std::fflush(stderr);
    std::_Exit(1);
  }
  const TopoDS_Shape result = done.get();
  CHECK(mitcad::test_time::within((mitcad::test_time::WorkClock::now() - start).count(), 5.0, at.name));
  return result;
}

// How many edges of `shape` end at p: those that start and end there, and the others.
struct Ends {
  int vertices = 0;
  int closed   = 0;
  int open     = 0;
};

Ends ends_at(const TopoDS_Shape& shape, const gp_Pnt& p, double near) {
  Ends                                                          ends;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices, edges;
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
    if (BRep_Tool::Pnt(vertex).Distance(p) > near) {
      continue;
    }
    ++ends.vertices;
    for (int k = 1; k <= edges.Extent(); ++k) {
      TopoDS_Vertex first, last;
      TopExp::Vertices(TopoDS::Edge(edges(k)), first, last);
      if (first.IsSame(vertex) && last.IsSame(vertex)) {
        ++ends.closed;
      } else if (first.IsSame(vertex) || last.IsSame(vertex)) {
        ++ends.open;
      }
    }
  }
  return ends;
}

// `rims` edges start and end at each touched point (the whole rim), and `others` end there.
void check_blend(const Case& at, const gp_Trsf& placed, double size, bool bevel, int rims, int others) {
  const TopoDS_Shape result = blended(at, placed, size, bevel);
  const double       cut    = bevel ? 32.0 : 64.0 - 16.0 * k_pi;
  const double       wanted = at.volume - cut * at.height;
  const bool         valid  = port::valid(result);
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result) / (size * size * size);
  std::printf("%s, %g times, %s: %s, %.6f of %.6f\n", at.name, size, bevel ? "chamfer" : "rounding",
              valid ? "valid" : "not valid", volume, wanted);
  CHECK(valid);
  CHECK(std::abs(volume - wanted) <= 1e-7 * wanted);
  if (result.IsNull()) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(at.body, TopAbs_FACE) + 1);
  for (const gp_Pnt& p : at.touched) {
    const Ends ends = ends_at(result, p.Transformed(placed), 1e-5 * size);
    CHECK(ends.vertices == 1);
    CHECK(ends.closed == rims);
    CHECK(ends.open == others);
  }
}

void check_both(const Case& at, int rims, int others) {
  for (const bool bevel : {false, true}) {
    check_blend(at, gp_Trsf(), 1.0, bevel, rims, others);
  }
}

const double k_hole = 25.0 * k_pi; // its section

// The reported block, its hole's seam towards the edge that is rounded.
Case reported(const gp_Dir& seam) {
  return {"the reported block", less_hole_along_y(block(25), 12.5, seam), 60000.0 - 40.0 * k_hole, 25.0,
          {gp_Pnt(52, 0, 12.5)}};
}

// The rim, the hole's seam and the two pieces of the contact end at the point.
void test_contact_touching_a_rim_at_its_vertex() {
  const Case at = reported(gp_Dir(1, 0, 0));
  for (const double size : {0.01, 1.0, 1000.0}) {
    gp_Trsf placed;
    placed.SetScale(gp_Pnt(0, 0, 0), size);
    for (const bool bevel : {false, true}) {
      check_blend(at, placed, size, bevel, 1, 3);
    }
  }
  gp_Trsf turned;
  turned.SetRotation(gp_Ax1(gp_Pnt(3, 5, 7), gp_Dir(1, 2, 3)), 0.7);
  for (const bool bevel : {false, true}) {
    check_blend(at, turned, 1.0, bevel, 1, 3);
  }
}

// Two halves of the rim, the edge between the wall's two faces and the contact's pieces.
void test_contact_touching_a_rim_of_two_arcs() {
  const gp_Circ           circle(gp_Ax2(gp_Pnt(47, -10, 12.5), gp_Dir(0, 1, 0), gp_Dir(1, 0, 0)), 5.0);
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(circle, 0.0, k_pi).Edge(),
                               BRepBuilderAPI_MakeEdge(circle, k_pi, 2.0 * k_pi).Edge());
  const TopoDS_Shape      hole =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire()).Face(), gp_Vec(0, 80, 0)).Shape();
  check_both({"a rim of two arcs", BRepAlgoAPI_Cut(block(25), hole).Shape(), 60000.0 - 40.0 * k_hole, 25.0,
              {gp_Pnt(52, 0, 12.5)}},
             0, 5);
}

// A drop through the block, its rim one edge that starts and ends in the tip. The section
// of a closed cubic with the poles P, Q, R, P is 3/20 of (Q - P) x (R - P).
void test_contact_touching_the_tip_of_a_drop() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(52, -10, 12.5);
  poles(2) = gp_Pnt(40, -10, 20.5);
  poles(3) = gp_Pnt(40, -10, 4.5);
  poles(4) = poles(1);
  const TopoDS_Edge  rim  = BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge();
  const TopoDS_Shape drop = BRepPrimAPI_MakePrism(
      BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(rim).Wire()).Face(), gp_Vec(0, 80, 0)).Shape();
  check_both({"the tip of a drop", BRepAlgoAPI_Cut(block(25), drop).Shape(), 60000.0 - 40.0 * 28.8, 25.0,
              {gp_Pnt(52, 0, 12.5)}},
             1, 3);
}

// One contact touches two rims, or each contact one.
void test_contacts_touching_two_rims() {
  const TopoDS_Shape first = less_hole_along_y(block(50), 12.5, gp_Dir(1, 0, 0));
  check_both({"two rims on one contact", less_hole_along_y(first, 37.5, gp_Dir(1, 0, 0)), 120000.0 - 80.0 * k_hole,
              50.0, {gp_Pnt(52, 0, 12.5), gp_Pnt(52, 0, 37.5)}},
             1, 3);
  check_both({"a rim on each contact",
              less_hole(first, gp_Pnt(-10, 13, 37.5), gp_Dir(1, 0, 0), gp_Dir(0, -1, 0)), 120000.0 - 100.0 * k_hole,
              50.0, {gp_Pnt(52, 0, 12.5), gp_Pnt(60, 8, 37.5)}},
             1, 3);
}

} // namespace

MITCAD_PORT_TEST("8034", test_contact_touching_a_rim_at_its_vertex);
MITCAD_PORT_TEST("8034", test_contact_touching_a_rim_of_two_arcs);
MITCAD_PORT_TEST("8034", test_contact_touching_the_tip_of_a_drop);
MITCAD_PORT_TEST("8034", test_contacts_touching_two_rims);
