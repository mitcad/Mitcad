// SPDX-License-Identifier: MIT
// Port patch 4018: a chamfer of a tab's foot wider than the tab, on a wall
// whose face goes on along the chamfer's contact past the tab to its
// tangent edge with a rounded inside corner, is cut by the tab's sides as
// on a plain wall (mitcad#4018).
//
// Two walls 2.5 thick and 20 high (x -2.5..0 and y -2.5..0) meet in an
// inside corner rounded with 3, so the first wall's inner face (x = 0)
// runs from its tangent edge with the rounding at y = 3 to y = 20. On it
// stands a tab over the outline 0,10 / 1,10 / 3,11 / 1,12 / 0,12 (a strip
// 1 deep and an arrow tip 3 deep at its middle) from z = 5 to 15. The
// concave edge of the tab's bottom with the wall (x = 0, z = 5, y 10..12)
// is chamfered d both ways. From d = 1 the bevel's contact on the tab's
// bottom leaves the bottom across its slanted sides: the chamfer is the
// wedge under the tab's outline, cut by the tab's four sides carried down,
// one face more than the body. Its volume is 2 d - 1 + (3 - d) (d - 1)^2 / 2
// + (d - 1)^3 / 3 (the wedge's sections across the strip and the tip).
//
// Before the patch, where the wall's contact, extended to the end of its
// domain, ended on the tangent edge with the rounding 7 past the edge's
// end, SplitKPart took the rounding for the blend's continuation and cut
// that contact back to where the contact on the tab's bottom left the
// bottom: the result was an invalid solid with two faces more (1.5, 2.5
// and 2.99 alike), where the same tab on a wall without the rounded corner
// built. The rounding does not reach the edge's end vertex, so the face at
// the end, the tab's side, cuts the bevel before: the contact keeps its end
// on the arc and the end is made by the intersection with the tab's side.
//
// The same for a convex rounding whose face at the end closes it
// (mitcad#4475): a block (x -20..20, y 0..20, z 0..10) with a bead on its
// wall y = 0 from x = -9 to 9 (its profile the quarter circle about y 0,
// z 1 from the bottom out to y -1, z 1, then straight back to the wall at
// z 2: its lower face a cylinder tangent to the bottom), and a hole of
// radius 1.5 at x 0, y 2.2 up into the bottom with its rim rounded with
// 0.5, a torus going on tangentially from the bottom whose edge with the
// bottom (a circle of radius 2) crosses the line y = 0.5 at x = +-1.05.
// The bottom's edge with the wall from x = 9 to 20 rounded with 0.5: the
// rounding's contact on the wall ends at the bead's end cap (the plane
// x = 9, its material past the end); the contact on the bottom, extended
// past the end, runs into the hole's rounding 7.9 further on. OCCT took
// that torus for the blend's continuation and cut the wall's contact back:
// the rounding failed (the reported design: a lid's rim rounded up to its
// beads, a recess's rounding beside one of them). The cap reaches the
// edge's end vertex and faces back along the edge, so it ends the
// rounding: one face more, the straight rounding's 11 (1 - pi / 4) 0.25
// removed, the cap's plane cutting it. Without the hole it built before
// too.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The extent of an edge's or face's vertices along each axis.
struct Extent {
  gp_Pnt lo{1e9, 1e9, 1e9};
  gp_Pnt hi{-1e9, -1e9, -1e9};
};

Extent extent_of(const TopoDS_Shape& shape) {
  Extent e;
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    e.lo.SetCoord(std::fmin(e.lo.X(), p.X()), std::fmin(e.lo.Y(), p.Y()), std::fmin(e.lo.Z(), p.Z()));
    e.hi.SetCoord(std::fmax(e.hi.X(), p.X()), std::fmax(e.hi.Y(), p.Y()), std::fmax(e.hi.Z(), p.Z()));
  }
  return e;
}

bool at(double a, double b) {
  return std::abs(a - b) < 1e-6;
}

// The walls, with the inside corner rounded with 3 or left sharp.
TopoDS_Shape walls(bool rounded) {
  if (!rounded) {
    return BRepPrimAPI_MakeBox(gp_Pnt(-2.5, 0.0, 0.0), gp_Pnt(0.0, 20.0, 20.0)).Shape();
  }
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(-2.5, -2.5, 0.0), gp_Pnt(0.0, 20.0, 20.0)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(-2.5, -2.5, 0.0), gp_Pnt(20.0, 0.0, 20.0)).Shape();
  const TopoDS_Shape l = unified(BRepAlgoAPI_Fuse(a, b).Shape());
  BRepFilletAPI_MakeFillet fillet(l);
  for (TopExp_Explorer e(l, TopAbs_EDGE); e.More(); e.Next()) {
    const Extent x = extent_of(e.Current());
    if (at(x.lo.X(), 0.0) && at(x.hi.X(), 0.0) && at(x.lo.Y(), 0.0) && at(x.hi.Y(), 0.0)) {
      fillet.Add(3.0, TopoDS::Edge(e.Current()));
    }
  }
  return port::built(fillet, "corner rounding");
}

TopoDS_Shape with_tab(const TopoDS_Shape& wall) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 10.0, 5.0));
  outline.Add(gp_Pnt(1.0, 10.0, 5.0));
  outline.Add(gp_Pnt(3.0, 11.0, 5.0));
  outline.Add(gp_Pnt(1.0, 12.0, 5.0));
  outline.Add(gp_Pnt(0.0, 12.0, 5.0));
  outline.Close();
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape tab = BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, 10.0)).Shape();
  return unified(BRepAlgoAPI_Fuse(wall, tab).Shape());
}

// The wedge under the tab's outline, d both ways.
double wedge_volume(double d) {
  return 2.0 * d - 1.0 + (3.0 - d) * (d - 1.0) * (d - 1.0) / 2.0 + (d - 1.0) * (d - 1.0) * (d - 1.0) / 3.0;
}

void check_foot(bool rounded, double d) {
  const char*        name = rounded ? "beside a rounded corner" : "on a plain wall";
  const TopoDS_Shape wall = walls(rounded);
  CHECK(!wall.IsNull());
  const TopoDS_Shape body = with_tab(wall);
  CHECK(port::valid(body));
  TopoDS_Edge foot;
  TopoDS_Face face;
  for (TopExp_Explorer e(body, TopAbs_EDGE); e.More(); e.Next()) {
    const Extent x = extent_of(e.Current());
    if (at(x.lo.X(), 0.0) && at(x.hi.X(), 0.0) && at(x.lo.Z(), 5.0) && at(x.hi.Z(), 5.0) &&
        at(x.lo.Y(), 10.0) && at(x.hi.Y(), 12.0)) {
      foot = TopoDS::Edge(e.Current());
    }
  }
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const Extent x = extent_of(f.Current());
    if (at(x.lo.X(), 0.0) && at(x.hi.X(), 0.0) && x.hi.Y() > 19.0) {
      face = TopoDS::Face(f.Current());
    }
  }
  CHECK(!foot.IsNull());
  CHECK(!face.IsNull());
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.Add(d, d, foot, face);
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  CHECK(!result.IsNull());
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
  const double added = port::volume_of(result) - port::volume_of(body);
  std::printf("tab's foot %s chamfered %.2f: added %.6f, the wedge %.6f\n", name, d, added, wedge_volume(d));
  CHECK(std::abs(added - wedge_volume(d)) <= 1e-6);
}

void test_tab_foot_beside_a_rounded_corner() {
  check_foot(true, 1.5);
  check_foot(true, 2.5);
  check_foot(true, 2.99);
}

void test_tab_foot_on_a_plain_wall() {
  check_foot(false, 1.5);
  check_foot(false, 2.99);
}

constexpr double kPi = 3.14159265358979323846;

// The block with the bead on its wall, with or without the hole with its
// rounded rim.
TopoDS_Shape block_with_bead(bool hole) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, 0.0, 0.0), gp_Pnt(20.0, 20.0, 10.0)).Shape();
  const gp_Circ      quarter(gp_Ax2(gp_Pnt(-9.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, -1.0)), 1.0);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(quarter, -kPi / 2.0, 0.0).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-9.0, 0.0, 0.0), gp_Pnt(-9.0, 0.0, 2.0)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-9.0, 0.0, 2.0), gp_Pnt(-9.0, -1.0, 1.0)).Edge());
  const TopoDS_Face  section = BRepBuilderAPI_MakeFace(profile.Wire(), true).Face();
  const TopoDS_Shape bead    = BRepPrimAPI_MakePrism(section, gp_Vec(18.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape body    = unified(BRepAlgoAPI_Fuse(block, bead).Shape());
  if (!hole) {
    return body;
  }
  const TopoDS_Shape bore =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 2.2, 0.0), gp_Dir(0.0, 0.0, 1.0)), 1.5, 3.0).Shape();
  const TopoDS_Shape bored = BRepAlgoAPI_Cut(body, bore).Shape();
  const std::vector<TopoDS_Edge> rim = port::edges_where(bored, [](const gp_Pnt& m) {
    return std::abs(m.Z()) < 1e-6 && std::abs(std::hypot(m.X(), m.Y() - 2.2) - 1.5) < 1e-6;
  });
  CHECK(rim.size() == 1);
  return port::rounded(bored, rim, 0.5);
}

// The bottom's edges with the wall beside the bead (side 1: x 9..20, -1:
// x -20..-9, 0: both) rounded with 0.5.
void check_rim_rounding(bool hole, int side) {
  const TopoDS_Shape body = block_with_bead(hole);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [side](const gp_Pnt& m) {
    return std::abs(m.Y()) < 1e-6 && std::abs(m.Z()) < 1e-6 && std::abs(m.X()) > 9.0 && side * m.X() >= 0.0;
  });
  const std::size_t wanted = side == 0 ? 2 : 1;
  CHECK(edges.size() == wanted);
  const TopoDS_Shape result = port::rounded(body, edges, 0.5);
  CHECK(!result.IsNull());
  CHECK(port::valid(result));
  if (result.IsNull() || !port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + static_cast<int>(edges.size()));
  const double removed  = port::volume_of(body) - port::volume_of(result);
  const double straight = static_cast<double>(edges.size()) * 11.0 * 0.25 * (1.0 - kPi / 4.0);
  std::printf("rim rounding up to the bead (%s, side %d): removed %.6f, the straight rounding %.6f\n",
              hole ? "a rounded hole beside it" : "no hole", side, removed, straight);
  CHECK(std::abs(removed - straight) <= 1e-6);
}

void test_convex_rounding_ending_at_a_beads_cap() {
  check_rim_rounding(true, 1);
  check_rim_rounding(true, -1);
  check_rim_rounding(true, 0);
}

void test_convex_rounding_ending_at_a_beads_cap_without_the_hole() {
  check_rim_rounding(false, 1);
  check_rim_rounding(false, 0);
}

} // namespace

MITCAD_PORT_TEST("4018", test_tab_foot_beside_a_rounded_corner);
MITCAD_PORT_TEST("4018", test_tab_foot_on_a_plain_wall);
MITCAD_PORT_TEST("4018", test_convex_rounding_ending_at_a_beads_cap);
MITCAD_PORT_TEST("4018", test_convex_rounding_ending_at_a_beads_cap_without_the_hole);
