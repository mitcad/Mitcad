// SPDX-License-Identifier: MIT
// Port patch 3056: the edge overflow's search for a start (StartSolOverflow)
// takes no section on unbounded surfaces whose contact lies farther from its
// face than the ball is wide (mitcad#3056).
//
// A fin narrower than the ball on a ring: a lens between a cylinder of
// radius 25 about the z axis and one of radius 5.185 about (0, 20.355)
// bulging 0.54 out of it, from z = 21.43 to 41.43, on a ring of radius
// 23.955 to 25 up to z = 40.92, the fin's top edge along its outer side
// rounded with 2. The search goes from the fin's top over its inner side and
// the ring's top onto the ring's inner wall. Where that wall's axis is
// tilted a little from the fin's (as the inner walls of an exact sweep along
// a thread are, 9e-8 rad, in the reported nut), the section on the two
// unbounded cylinders is solved far up (3.3e7 mm in the nut), where the tilt
// brings them a ball apart; the search went on from there onto the fin's
// foot, and every walk failed ("PerformSurf : Failed processing!"). With
// the patch the tilted walls give the rounding of the parallel one: the
// fin's top taken away (12 faces, 0.78 mm3), valid once healed as MitCad's
// dressup heals a result BRepCheck rejects (the end faces' orientation,
// the same with the axes parallel before the patch).
//
// The ball never touches the fin's top, and the edges at the fin's ends stand
// square to its top edge: port patch 6218's second walk past the edge's ends
// cannot succeed and took 4 s for each body (mitcad#8043). The walk's trace
// says that it is not made.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ShapeFix_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"
#include "traced_walk.hpp"

namespace {

// The fin on its ring, the ring's inner wall turned by `tilt` radians about
// the x axis through (0, 0, 40.92).
TopoDS_Shape fin_on_ring(double tilt) {
  const gp_Dir z(0.0, 0.0, 1.0);
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 20.355, 21.43), z), 5.185, 20.0).Shape();
  const TopoDS_Shape nut = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 21.43), z), 25.0, 20.0).Shape();
  BRepAlgoAPI_Cut lens(outer, nut);
  CHECK(lens.IsDone());
  const TopoDS_Shape rim = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), z), 25.0, 40.92).Shape();
  const TopoDS_Shape bore = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -5.0), z), 23.955, 50.0).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 40.92), gp_Dir(1.0, 0.0, 0.0)), tilt);
  const TopoDS_Shape tilted = BRepBuilderAPI_Transform(bore, turn, false).Shape();
  BRepAlgoAPI_Cut ring(rim, tilted);
  CHECK(ring.IsDone());
  BRepAlgoAPI_Fuse fuse(lens.Shape(), ring.Shape());
  CHECK(fuse.IsDone());
  return fuse.Shape();
}

// The fin's top edge along its outer side.
std::vector<TopoDS_Edge> top_edge(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - 41.43) < 1e-6 && p.Y() > 25.3; });
}

// The shape healed as MitCad's dressup heals a result BRepCheck rejects.
TopoDS_Shape healed(const TopoDS_Shape& shape) {
  ShapeFix_Shape fix(shape);
  fix.Perform();
  return fix.Shape();
}

void test_fin_top_rounded_beside_a_tilted_wall() {
  // The wall parallel first, then tilted as in the nut and more.
  const double tilts[] = {0.0, 9.0e-8, 1.0e-6};
  double parallel = 0.0;
  for (int i = 0; i < 3; ++i) {
    const double tilt = tilts[i];
    const TopoDS_Shape body = fin_on_ring(tilt);
    CHECK(port::valid(body));
    const std::vector<TopoDS_Edge> edges = top_edge(body);
    CHECK(edges.size() == 1);
    if (edges.size() != 1) {
      continue;
    }
    TopoDS_Shape      shape;
    const std::string trace = port::traced_walk([&]() { shape = port::rounded(body, edges, 2.0); });
    CHECK(port::times_in(trace, "contacts past the edge's ends: the faces' edges at the ends do not pass each other") > 0);
    CHECK(port::times_in(trace, "contacts past the edge's ends: the walk over") == 0);
    CHECK(!shape.IsNull());
    if (shape.IsNull()) {
      std::fprintf(stderr, "the fin's top beside a wall tilted %g rad: not rounded\n", tilt);
      continue;
    }
    CHECK(port::count_of(shape, TopAbs_SOLID) == 1);
    CHECK(port::count_of(shape, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 4);
    CHECK(port::valid(healed(shape)));
    const double taken = port::volume_of(body) - port::volume_of(shape);
    CHECK(taken > 0.7 && taken < 0.9);
    if (i == 0) {
      parallel = taken;
    } else {
      CHECK(std::abs(taken - parallel) < 1e-4);
    }
  }
}

MITCAD_PORT_TEST("3056", test_fin_top_rounded_beside_a_tilted_wall);

} // namespace
