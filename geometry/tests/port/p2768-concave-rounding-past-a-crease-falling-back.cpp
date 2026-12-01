// SPDX-License-Identifier: MIT
// Port patch 2768: a concave rounding whose contour would stop at a turn
// where the face beyond a slight crease of its wall falls back away from the
// ball runs on into the next edge, and its ball passes over such a concave
// crease onto the face beyond (mitcad#2768, GitHub mitcad/Mitcad#845).
//
// The reported case, with OCCT's fillet alone, contours stopped at turns as
// MitCad rounds (StopChainsAtTurns through the selected edge): a thin curved
// fin (a profile in the yz plane, 1.575 wide at its foot, extruded 97.79
// along x) joined onto a concave revolved hub (a disc of 101.6 by 3.175
// rising along a torus of 90.63 to a post of 12.7 at 76.2). The fin's outer
// wall is an arc of 201.6 that meets the arc of 14.27 of the fin's tip at a
// concave crease of 1.76 degrees; the tip's arc comes back inside the
// wall's surface 0.94 from the crease. The root edge of the wall on the
// torus rounded with 0.0625 in (1.5875), 0.3 and 3: before the patch the
// contour stopped where the root turns by 2 degrees into the tip's root,
// and the rounding could not end there at any radius (no face crosses it:
// "IntersectionAtEnd : Trying to intersect with NULL face"); with the
// contour run on, the walk took the crease for one the ball turns about and
// failed. Now the rounding runs over the crease along the tip's root (the
// contour 3 edges, the tip's root split by the torus's seam) to the tip's
// end face: one valid solid holding the body, the rounding's material added
// (its volume going with the square of the radius), no sliver faces, the
// sharp corner where the wall's root met the crease gone.
//
// The boundaries: a wall standing on a floor whose side is two vertical
// planes meeting at a crease of 3 degrees, its root edge before the crease
// rounded with 1. Concave (the plane beyond leaning out towards the ball,
// wholly outside the first plane): the contour stops at the turn and that
// plane cuts the rounding, as before. Convex (the plane beyond falling
// away): the contour runs on into the next root edge (before, it stopped
// there and the end had no face to meet).
//
// Known limit: where the ball passes from the wall onto the tip's face the
// two pieces of the rounding are joined end to end and the gap between them
// (the ball touching the wall and the tip's face 1.76 degrees apart, about
// the radius times the crease's angle) is closed by the edges' tolerance:
// 0.053 at 1.5875.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Map.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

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

// The reported body: the fin (the design's solved profile) joined onto the
// hub.
TopoDS_Shape fin_on_hub() {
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
  const TopoDS_Shape hub =
      BRepPrimAPI_MakeRevol(hub_face, gp_Ax1(gp::Origin(), gp::DZ()), 2.0 * kPi).Shape();

  BRepAlgoAPI_Fuse fuse(hub, fin);
  CHECK(fuse.IsDone());
  return fuse.Shape();
}

// The edge from a to b (its vertices within 1e-3 of them, either way round).
TopoDS_Edge edge_between(const TopoDS_Shape& shape, const gp_Pnt& a, const gp_Pnt& b) {
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    const gp_Pnt first = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt last = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if ((first.Distance(a) < 1e-3 && last.Distance(b) < 1e-3) ||
        (first.Distance(b) < 1e-3 && last.Distance(a) < 1e-3)) {
      return edge;
    }
  }
  return TopoDS_Edge();
}

// Whether a vertex of the shape lies within 1e-3 of p.
bool has_vertex_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(p) < 1e-3) {
      return true;
    }
  }
  return false;
}

// The smallest area of the shape's faces.
double smallest_face(const TopoDS_Shape& shape) {
  double smallest = 1e300;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    smallest = std::min(smallest, port::area_of(f.Current()));
  }
  return smallest;
}

struct Rounding {
  TopoDS_Shape shape;
  int contour_edges = 0;
};

// The edge rounded with radius r as MitCad rounds it: contours stopped at
// turns, the edge passed through.
Rounding rounded_stopping_at_turns(const TopoDS_Shape& body, const TopoDS_Edge& edge, double r) {
  BRepFilletAPI_MakeFillet maker(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  selected.Add(edge);
  maker.StopChainsAtTurns(selected);
  maker.Add(r, edge);
  Rounding rounding;
  rounding.contour_edges = maker.NbContours() == 1 ? maker.NbEdges(1) : 0;
  rounding.shape = port::built(maker, "fillet");
  return rounding;
}

// The volume of a less b (nothing where b holds a).
double left_over(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut cut(a, b);
  CHECK(cut.IsDone());
  return cut.IsDone() ? port::volume_of(cut.Shape()) : 1e300;
}

void test_fin_root_rounded_over_the_crease() {
  const TopoDS_Shape body = fin_on_hub();
  CHECK(port::valid(body));
  const double whole = port::volume_of(body);
  // The wall's root on the torus, from the crease's end on the torus (where
  // the root turns into the tip's root) to the fin's front.
  const gp_Pnt inner(15.445822871638892, 3.7241367856250851, 64.36386055400952);
  const gp_Pnt front(97.789998999999, 14.249120905619229, 3.2175660969855993);
  const TopoDS_Edge root = edge_between(body, inner, front);
  CHECK(!root.IsNull());
  if (root.IsNull()) {
    return;
  }
  double added_small = 0.0;
  for (const double r : {0.3, 1.5875, 3.0}) {
    const Rounding rounding = rounded_stopping_at_turns(body, root, r);
    std::printf("radius %g: contour of %d edges\n", r, rounding.contour_edges);
    // (The wall's root and the tip's root in two pieces.)
    CHECK(rounding.contour_edges == 3);
    CHECK(!rounding.shape.IsNull());
    if (rounding.shape.IsNull()) {
      continue;
    }
    CHECK(port::valid(rounding.shape));
    CHECK(port::count_of(rounding.shape, TopAbs_SOLID) == 1);
    const double added = port::volume_of(rounding.shape) - whole;
    std::printf("radius %g: %.6f added, smallest face %.6f, largest tolerance %.6f\n", r, added,
                smallest_face(rounding.shape), port::max_tolerance(rounding.shape));
    // A concave rounding adds material: the root's corner, its section
    // between 0.097 r^2 (the faces at 108 degrees at the crease) and
    // 0.215 r^2 (at right angles at the front), along about 123.
    CHECK(added > 0.05 * r * r * 110.0 && added < 0.2146 * r * r * 124.0);
    CHECK(smallest_face(rounding.shape) > 1e-3);
    CHECK(!has_vertex_at(rounding.shape, inner));
    // (The gap where the ball passes over the crease, about r times its
    // angle, closed by tolerance.)
    CHECK(port::max_tolerance(rounding.shape) < 0.04 * r);
    if (r == 0.3) {
      added_small = added;
    } else if (r == 1.5875 && added_small > 0.0) {
      // The added volume goes with the square of the radius (the ends'
      // share aside).
      CHECK(std::abs(added / added_small / (r * r / 0.09) - 1.0) < 0.05);
    }
  }
}

// A floor 60 x 60 x 2 with a wall 10 high whose -y side is two vertical
// planes meeting at x = 0, the one beyond turned by `degrees` (positive:
// towards -y, a concave crease).
TopoDS_Shape wall_on_floor(double degrees) {
  const double y = -20.0 * std::tan(degrees * kPi / 180.0);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-20, 0, 2));
  outline.Add(gp_Pnt(0, 0, 2));
  outline.Add(gp_Pnt(20, y, 2));
  outline.Add(gp_Pnt(20, 6, 2));
  outline.Add(gp_Pnt(-20, 6, 2));
  outline.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape wall = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape();
  const TopoDS_Shape base = BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, 0), 60, 60, 2).Shape();
  BRepAlgoAPI_Fuse fuse(base, wall);
  CHECK(fuse.IsDone());
  return fuse.Shape();
}

void test_wall_root_at_a_crease() {
  for (const double degrees : {3.0, -3.0}) {
    const TopoDS_Shape body = wall_on_floor(degrees);
    const TopoDS_Edge root = edge_between(body, gp_Pnt(-20, 0, 2), gp_Pnt(0, 0, 2));
    CHECK(!root.IsNull());
    if (root.IsNull()) {
      continue;
    }
    const Rounding rounding = rounded_stopping_at_turns(body, root, 1.0);
    std::printf("crease %g degrees: contour of %d edges\n", degrees, rounding.contour_edges);
    // Concave: stopped at the turn, the plane beyond cutting the rounding.
    // Convex: on into the next root edge.
    CHECK(rounding.contour_edges == (degrees > 0.0 ? 1 : 2));
    CHECK(!rounding.shape.IsNull());
    if (rounding.shape.IsNull()) {
      continue;
    }
    CHECK(port::valid(rounding.shape));
    CHECK(left_over(body, rounding.shape) < 1e-6 * port::volume_of(body));
    if (degrees < 0.0) {
      // Both root edges rounded: the corner's section, 1 - pi / 4, along
      // 20 and 20 / cos 3 degrees, the turn at the crease aside.
      const double length = 20.0 + 20.0 / std::cos(3.0 * kPi / 180.0);
      CHECK(std::abs(port::volume_of(rounding.shape) - port::volume_of(body) - (1.0 - kPi / 4.0) * length) <
            0.03);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("2768", test_fin_root_rounded_over_the_crease);
MITCAD_PORT_TEST("2768", test_wall_root_at_a_crease);
