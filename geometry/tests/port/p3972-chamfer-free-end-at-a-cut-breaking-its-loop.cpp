// SPDX-License-Identifier: MIT
// Port patch 3972: a chamfer chain with a free end at a cut that breaks its
// edge's loop, the rest of the loop past the cut not chamfered, the bevel
// wider than the cut reaches into the top (mitcad#3972).
//
// Past the cut the bevel's edges have no edge of the body to follow: a
// hole's wall passes beside the bevel's contact on the top and cannot end
// it, and a cut's plane wall met at a slant by a curved edge is met by that
// contact (continued on the side's surface) nowhere near the wall. Before
// the patch such chamfers gave invalid shapes (one of volume 0) or failed in
// a corner computation that named no cause ("Trying to intersect with NULL
// face"). The patch refuses the end, with the corner's message "the bevel
// runs on past the wall of the cut it ends at"; ends that a cut's wall does
// close build as before.
//
// The bodies: the stress corpus' notched hole items (mitcad#3558): a closed
// spline outline of 30 extruded 25, holes of 3.2 at x = -26.8 (the one at
// y = -4.8 breaks the outline), 10 deep, then a square notch of 3.8, 12.5
// deep, on the top's +y edge; chamfered 3.2 across the top and 1.6 down as the
// items' resolved scripts do (the outline's lower piece and the notch's
// edges), and the other edge sets of the ticket. Then a block whose +y top
// edge a hole breaks, and the same block with square, leaning and leaning back
// notches, whose chamfers end at the notch's plane wall, exact.
//
// A rounding of one side of the block's edge, wider than the hole reaches
// into the top, is not refused (mitcad#7904, port patch 7904). As MitCad builds
// it, it is carried on over the hole onto the edge beyond (0260), one rounding
// cut by the hole's wall and the wall's seam cut off at it; without the patch
// the solid was open wherever that seam lay under the rounding. Not carried
// on, as past a hole broader than the ball, it ends at the hole's narrowest
// place in a small flat face across it.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_Map.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr const char* kRefusal = "the bevel runs on past the wall of the cut it ends at";

struct XY {
  double x, y;
};

// A closed spline through the points (x, y) extruded h from z = 0.
TopoDS_Shape spline_prism(const std::vector<double>& xy, double h) {
  const int n = static_cast<int>(xy.size() / 2);
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, n);
  for (int i = 0; i < n; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[static_cast<std::size_t>(2 * i)], xy[static_cast<std::size_t>(2 * i + 1)], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(interpolate.Curve());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true);
  return BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, h)).Shape();
}

// A prism over the polygon from z0 up h.
TopoDS_Shape polygon_prism(const std::vector<XY>& pts, double z0, double h) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const XY& p : pts) {
    polygon.Add(gp_Pnt(p.x, p.y, z0));
  }
  polygon.Close();
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(polygon.Wire(), true);
  return BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, h)).Shape();
}

TopoDS_Shape hole(double x, double y, double r, double z0, double depth) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z0), gp::DZ(), gp::DX()), r, depth).Shape();
}

// The plane face of the body at height h.
TopoDS_Face face_at(const TopoDS_Shape& body, double h) {
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face face = TopoDS::Face(ex.Current());
    const occ::handle<Geom_Plane> plane = occ::down_cast<Geom_Plane>(BRep_Tool::Surface(face));
    if (!plane.IsNull() && std::abs(plane->Location().Z() - h) < 1e-9 &&
        std::abs(std::abs(plane->Axis().Direction().Z()) - 1.0) < 1e-12) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The edge of the face nearest the point.
TopoDS_Edge edge_near(const TopoDS_Face& face, const gp_Pnt& p) {
  const TopoDS_Vertex v = BRepBuilderAPI_MakeVertex(p);
  TopoDS_Edge best;
  double nearest = 1e100;
  for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More(); ex.Next()) {
    BRepExtrema_DistShapeShape dist(ex.Current(), v);
    if (dist.IsDone() && dist.Value() < nearest) {
      nearest = dist.Value();
      best = TopoDS::Edge(ex.Current());
    }
  }
  return best;
}

struct Outcome {
  TopoDS_Shape shape; // null where refused
  std::string corner; // the first faulty corner's message
};

// The edges of the top (z = h) nearest the points chamfered d1 across the
// top and d2 down, as MitCad's chamfers (tangent chains stopping where their
// edges turn unless the next edge is given too).
Outcome chamfer_top(const TopoDS_Shape& body, double h, const std::vector<gp_Pnt>& at, double d1, double d2) {
  const TopoDS_Face top = face_at(body, h);
  CHECK(!top.IsNull());
  std::vector<TopoDS_Edge> edges;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const gp_Pnt& p : at) {
    edges.push_back(edge_near(top, p));
    given.Add(edges.back());
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d1, d2, edge, top);
    }
  }
  Outcome outcome;
  outcome.shape = port::built(chamfer, "chamfer");
  if (outcome.shape.IsNull() && chamfer.NbFaultyVertices() > 0) {
    outcome.corner = chamfer.FailedCornerMessage(1).ToCString();
  }
  return outcome;
}

// Refused at a corner, with the patch's message.
void check_refused(const char* what, const Outcome& outcome) {
  std::printf("%s: %s\n", what, outcome.shape.IsNull() ? outcome.corner.c_str() : "built");
  CHECK(outcome.shape.IsNull());
  CHECK(outcome.corner.find(kRefusal) != std::string::npos);
}

// One valid solid.
void check_built(const char* what, const Outcome& outcome) {
  const bool ok = port::valid(outcome.shape) && port::count_of(outcome.shape, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
}

const std::vector<double> kOutline30 = {30, 0, 22.7, 15.1, 0, 18, -22.7, 15.1, -30, 0, -19.7, -13.1, 0, -22, 19.7, -13.1};

// The outline less the cut that breaks it (a hole, or a box), then the
// notch.
TopoDS_Shape notched_outline(bool box_cut) {
  TopoDS_Shape body = spline_prism(kOutline30, 25.0);
  if (box_cut) {
    body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-31, -6.4, 12.5), 3, 3.2, 12.5).Shape()).Shape();
  } else {
    for (const double y : {-4.8, 0.0, 4.8}) {
      body = BRepAlgoAPI_Cut(body, hole(-26.8, y, 1.6, 15.0, 10.0)).Shape();
    }
  }
  body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-1.9, 16.1, 12.5), 3.8, 3.8, 12.5).Shape()).Shape();
  CHECK(port::valid(body));
  return body;
}

// The outline's lower piece (through its closing point), its upper left
// piece, and the notch's three edges.
const std::vector<gp_Pnt> kLower = {gp_Pnt(0, -22, 25), gp_Pnt(22.7, 15.1, 25)};
const std::vector<gp_Pnt> kUpperLeft = {gp_Pnt(-30, 0, 25)};
const std::vector<gp_Pnt> kNotch = {gp_Pnt(0, 16.1, 25), gp_Pnt(-1.9, 17.05, 25), gp_Pnt(1.9, 17.05, 25)};

std::vector<gp_Pnt> joined(std::vector<gp_Pnt> a, const std::vector<gp_Pnt>& b) {
  a.insert(a.end(), b.begin(), b.end());
  return a;
}

// The items' resolved edge sets and the ticket's others, on the holed body:
// every partial loop refused (the hole's wall passes beside the bevel's
// contact), the whole loop built (its ends joined over the hole).
void test_holed_outline() {
  const TopoDS_Shape body = notched_outline(false);
  check_refused("holes: lower piece and notch", chamfer_top(body, 25.0, joined(kLower, kNotch), 3.2, 1.6));
  check_refused("holes: lower piece", chamfer_top(body, 25.0, kLower, 3.2, 1.6));
  check_refused("holes: upper left piece", chamfer_top(body, 25.0, kUpperLeft, 3.2, 1.6));
  check_refused("holes: upper left piece and notch", chamfer_top(body, 25.0, joined(kUpperLeft, kNotch), 3.2, 1.6));
  check_built("holes: whole loop", chamfer_top(body, 25.0, joined(joined(kLower, kUpperLeft), kNotch), 3.2, 1.6));
}

// A block 60 x 40 x 25 whose +y top edge (y = 20) a cut breaks; the edge
// from the block's corner at x = -30 up to the cut chamfered.
TopoDS_Shape block_less(const TopoDS_Shape& cut) {
  return BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-30, -20, 0), 60, 40, 25).Shape(), cut).Shape();
}

// A hole of 3.2 breaking the edge, reaching 1.8 into the top: refused at
// 3.2 across, built at 1.0.
void test_block_hole() {
  const TopoDS_Shape body = block_less(hole(0.0, 19.8, 1.6, 12.5, 12.5));
  check_refused("block hole 3.2", chamfer_top(body, 25.0, {gp_Pnt(-10, 20, 25)}, 3.2, 1.6));
  check_built("block hole 1.0", chamfer_top(body, 25.0, {gp_Pnt(-10, 20, 25)}, 1.0, 0.5));
}

// What a rounding of one side takes: at the depth s under the top the block
// from its end at x = -30 (or 30) to the hole, its axis `inside` from the edge,
// `rim` in radius at the top and `narrowing` less for each mm down, and past
// the hole's narrowest place to x = 0; inward from the edge as far as the
// rounding goes at that depth.
double taken_by_a_side(double r, double narrowing, double rim = 1.6, double inside = 0.2) {
  constexpr double kHalfPi = 1.57079632679489661923;
  constexpr int steps = 20000;
  double sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    // (s = r (1 - cos a), smooth at both ends.)
    const double a = (i + 0.5) * kHalfPi / steps;
    const double radius = rim - narrowing * r * (1.0 - std::cos(a));
    const double width = r * (1.0 - std::sin(a));
    // (The integral of sqrt(radius^2 - y^2).)
    const auto under = [radius](double y) {
      return 0.5 * (y * std::sqrt(std::max(0.0, radius * radius - y * y)) + radius * radius * std::asin(y / radius));
    };
    sum += (30.0 * width - (under(std::min(width - inside, radius)) - under(-inside))) * r * std::sin(a);
  }
  return sum * kHalfPi / steps;
}

// Each side of the block's broken edge rounded alone, then the other one on
// that body: one valid closed solid each time, its volume the sections' within
// a thousandth of a cubic millimetre. The hole's seam at `seam` degrees from
// the x axis, its axis `inside` from the edge.
void check_sides_rounded(double seam, double r, double narrowing, double rim = 1.6, double inside = 0.2) {
  const double turn = seam * 0.01745329251994329577;
  const double depth = 12.5;
  const gp_Ax2 axes(gp_Pnt(0.0, 20.0 - inside, 25.0 - depth), gp::DZ(), gp_Dir(std::cos(turn), std::sin(turn), 0.0));
  const TopoDS_Shape body = block_less(narrowing == 0.0
                                         ? BRepPrimAPI_MakeCylinder(axes, rim, depth).Shape()
                                         : BRepPrimAPI_MakeCone(axes, rim - narrowing * depth, rim, depth).Shape());
  CHECK(port::valid(body));
  const double before = port::volume_of(body);
  const double each = taken_by_a_side(r, narrowing, rim, inside);
  const auto sides_of = [](const TopoDS_Shape& shape) {
    return port::edges_where(
      shape, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6 && std::abs(p.Y() - 20.0) < 1e-6; });
  };
  // One valid solid with `count` sides rounded.
  const auto check = [&](const TopoDS_Shape& result, int count) {
    CHECK(port::valid(result));
    if (result.IsNull()) {
      return;
    }
    const double wanted = before - count * each;
    const double volume = port::volume_of(result);
    std::printf("hole %.1f, seam %.0f, narrowing %.2f, radius %.1f, %d side(s): volume %.6f, wanted %.6f\n", rim, seam,
                narrowing, r, count, volume, wanted);
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
  };
  const std::vector<TopoDS_Edge> sides = sides_of(body);
  CHECK(sides.size() == 2);
  for (const TopoDS_Edge& side : sides) {
    const TopoDS_Shape first = port::rounded(body, {side}, r);
    check(first, 1);
    if (first.IsNull()) {
      continue;
    }
    const std::vector<TopoDS_Edge> other = sides_of(first);
    CHECK(other.size() == 1);
    if (other.size() == 1) {
      check(port::rounded(first, other, r), 2);
    }
  }
}

// The hole's seam on the top beside the edge (as the block's above), off the
// body, in the middle of the hole's rim on the top, where the rounding ends,
// and beside that; a hole that narrows downwards; and one of 24 with its axis
// off the block, too broad for MitCad to carry the rounding over. With 1.0 the
// rounding meets the hole's rim and ends on its wall.
void test_block_hole_sides_rounded() {
  for (const double seam : {0.0, 90.0, -90.0, -80.0}) {
    check_sides_rounded(seam, 3.2, 0.0);
  }
  check_sides_rounded(-80.0, 3.2, 0.1);
  check_sides_rounded(-90.0, 3.2, 0.0, 12.0, -10.5);
  check_sides_rounded(0.0, 1.0, 0.0);
}

// The same edge as MitCad rounds it: a rounding that ends at a notch narrower
// than its ball is wide and less deep than its contact is carried on over it
// onto the edge beyond (0260). Either side given, or both: one valid closed
// solid with no side left sharp, its volume both sides' sections'. The hole's
// axis `inside` from the edge, its seam at `seam` degrees from the x axis: cut
// off where the rounding crosses it.
void check_carried_over_hole(double seam, double r, double radius, double inside) {
  const double turn = seam * 0.01745329251994329577;
  const gp_Ax2 axes(gp_Pnt(0.0, 20.0 - inside, 12.5), gp::DZ(), gp_Dir(std::cos(turn), std::sin(turn), 0.0));
  const TopoDS_Shape body = block_less(BRepPrimAPI_MakeCylinder(axes, radius, 12.5).Shape());
  CHECK(port::valid(body));
  const double wanted = port::volume_of(body) - 2.0 * taken_by_a_side(r, 0.0, radius, inside);
  const auto sides_of = [](const TopoDS_Shape& shape) {
    return port::edges_where(
      shape, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6 && std::abs(p.Y() - 20.0) < 1e-6; });
  };
  const std::vector<TopoDS_Edge> sides = sides_of(body);
  CHECK(sides.size() == 2);
  if (sides.size() != 2) {
    return;
  }
  const std::vector<std::vector<TopoDS_Edge>> given = {{sides[0]}, {sides[1]}, sides};
  for (const std::vector<TopoDS_Edge>& edges : given) {
    BRepFilletAPI_MakeFillet fillet(body);
    for (const TopoDS_Edge& edge : edges) {
      fillet.Add(r, edge);
    }
    CHECK(fillet.CarryChainsAcrossNotches() == (edges.size() == 1 ? 1 : 0));
    const TopoDS_Shape result = port::built(fillet, "carried over the hole");
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    const double volume = port::volume_of(result);
    std::printf("hole %.1f, seam %.0f, radius %.1f, %d given, carried: volume %.6f, wanted %.6f\n", radius, seam, r,
                static_cast<int>(edges.size()), volume, wanted);
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(sides_of(result).empty());
    CHECK(std::abs(volume - wanted) <= 1e-3);
  }
}

// The hole's seam beside either end of the rounding, a little past it, off the
// body, and in the middle of the rim and beside that; and a hole of 3.6 with
// its axis 1 inside the edge, whose wall reaches 0.3 past its mouth.
void test_block_hole_carried_over() {
  for (const double seam : {0.0, 180.0, 90.0, -90.0, -80.0}) {
    check_carried_over_hole(seam, 3.2, 1.6, 0.2);
  }
  for (const double seam : {0.0, -90.0, -150.0}) {
    check_carried_over_hole(seam, 3.2, 1.8, 1.0);
  }
}

// The edge chamfered up to a notch's plane wall through (px, py) whose
// normal (nx, ny) points away from the bevel: the block less the notch less
// the wedge along the edge on the bevel's side of the wall's plane, within
// the volume integration's error.
void check_ends_at_plane(const char* what, const TopoDS_Shape& notch, double d1, double d2, double px, double py,
                         double nx, double ny) {
  const TopoDS_Shape body = block_less(notch);
  const Outcome outcome = chamfer_top(body, 25.0, {gp_Pnt(-10, 20, 25)}, d1, d2);
  check_built(what, outcome);
  if (outcome.shape.IsNull()) {
    return;
  }
  // The wedge: the triangle of the bevel's section (its long side on the
  // bevel's line, carried on past the block) along x.
  const double t = 0.5;
  BRepBuilderAPI_MakePolygon triangle;
  triangle.Add(gp_Pnt(-40.0, 20.0 - d1 - t * d1, 25.0 + t * d2));
  triangle.Add(gp_Pnt(-40.0, 20.0 + t * d1, 25.0 - d2 - t * d2));
  triangle.Add(gp_Pnt(-40.0, 20.0 + t * d1, 25.0 + t * d2));
  triangle.Close();
  const TopoDS_Shape prism =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(triangle.Wire(), true), gp_Vec(80.0, 0.0, 0.0)).Shape();
  const gp_Pln plane(gp_Pnt(px, py, 0.0), gp_Dir(nx, ny, 0.0));
  const TopoDS_Shape half =
    BRepPrimAPI_MakeHalfSpace(BRepBuilderAPI_MakeFace(plane, -100, 100, -100, 100), gp_Pnt(px - nx, py - ny, 10.0))
      .Solid();
  const TopoDS_Shape taken = BRepAlgoAPI_Common(prism, half).Shape();
  const double expected = port::volume_of(BRepAlgoAPI_Cut(body, taken).Shape());
  const double volume = port::volume_of(outcome.shape);
  std::printf("%s: volume %.6f, expected %.6f\n", what, volume, expected);
  // (The faces are planes: within a thousandth of a cubic millimetre.)
  CHECK(std::abs(volume - expected) <= 1e-3);
}

// The notch's wall square to the edge, leaning away from the bevel (the
// bevel's contact on the top meets its plane past the end section) and
// leaning back over it, each 1.8 deep: at 3.2 the bevel reaches past the
// wall's end, and the wall's plane closes it with a cap past the wall; at
// 1.0 it ends on the wall.
void test_block_plane_walls() {
  const TopoDS_Shape square = BRepPrimAPI_MakeBox(gp_Pnt(-1.9, 18.2, 12.5), 3.8, 3.0, 12.5).Shape();
  const TopoDS_Shape away = polygon_prism({{-2.211, 20.4}, {2.0, 20.4}, {2.0, 18.2}, {-0.5, 18.2}}, 12.5, 12.5);
  const TopoDS_Shape back = polygon_prism({{-1.589, 20.4}, {2.0, 20.4}, {2.0, 18.2}, {-3.3, 18.2}}, 12.5, 12.5);
  const double n = std::hypot(1.8, 1.4);
  for (const double d : {3.2, 1.0}) {
    const std::string at = " " + std::to_string(d);
    check_ends_at_plane(("square" + at).c_str(), square, d, d / 2.0, -1.9, 18.0, 1.0, 0.0);
    check_ends_at_plane(("leaning away" + at).c_str(), away, d, d / 2.0, -1.9, 20.0, 1.8 / n, 1.4 / n);
    check_ends_at_plane(("leaning back" + at).c_str(), back, d, d / 2.0, -1.9, 20.0, 1.8 / n, -1.4 / n);
  }
}

} // namespace

MITCAD_PORT_TEST("3972", test_holed_outline);
MITCAD_PORT_TEST("3972", test_block_hole);
MITCAD_PORT_TEST("3972", test_block_hole_sides_rounded);
MITCAD_PORT_TEST("3972", test_block_hole_carried_over);
MITCAD_PORT_TEST("3972", test_block_plane_walls);
