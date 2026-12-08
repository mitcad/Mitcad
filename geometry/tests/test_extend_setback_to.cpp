// SPDX-License-Identifier: MIT
// Extend by a negative distance and up to an object (mitcad#3666, GitHub
// mitcad/Mitcad#1236). A negative distance takes a strip as wide off the
// picked edges along the face's own surface: past one edge of a 30 x 20
// rectangle, two round a corner (meeting at the mitre) and all four; past
// the bottom of a plane cut at a slant (the strip ends along the slanted
// edge) and past the inner edge of an L (square at the reflex corner); a
// disc's rim; the top and a straight side of a half cylinder; the top
// opening of four walls. A positive distance still extends the same
// specimens. A setback as wide as the face and one wider than a disc's
// radius are refused in words. Up to an object: the rectangle up to a line
// in its plane, moved, and off it (falling onto the plane), up to a box's
// faces and up to a plane; the half cylinder up to a plane and a circle on
// its surface; the walls up to a plane. A target too short, beside the
// continuation or across the face itself is refused in words. Since
// mitcad#3735: a step whose top runs on in one line past the picked edge,
// set back so that the square end stops above a vertex of the face, and so
// that it ends exactly on it (refused: the rest would hang together at a
// point); the half cylinder up to an ellipse lying on its continuation,
// slanting across it, and a circle starting on the continuation. When a
// closed target on the half cylinder fails, how it falls onto the cylinder
// and splits it is printed. The inputs are left as they were (the input
// check is on).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "../src/spine.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

double area(const g::Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

double z_top(const g::Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape.occt(), box, false, false);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return z1;
}

int named(const g::Shape& shape, const std::string& name) {
  return static_cast<int>(shape.find_faces(name).size());
}

// Whether the shape has a vertex within 1e-6 mm of the point.
bool has_vertex(const g::Shape& shape, const gp_Pnt& point) {
  for (int i = 0; i < shape.vertex_count(); ++i) {
    if (BRep_Tool::Pnt(shape.vertex(i)).Distance(point) <= 1.0e-6) {
      return true;
    }
  }
  std::fprintf(stderr, "  no vertex at (%.9g, %.9g, %.9g); the vertices:\n", point.X(), point.Y(), point.Z());
  for (int i = 0; i < shape.vertex_count(); ++i) {
    const gp_Pnt p = BRep_Tool::Pnt(shape.vertex(i));
    std::fprintf(stderr, "    (%.9g, %.9g, %.9g)\n", p.X(), p.Y(), p.Z());
  }
  return false;
}

// A surface body of the one face, named F2:side(c1).
g::ShapePtr sheet_of(const TopoDS_Face& face) {
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, face);
  return std::make_shared<g::Shape>(shell, std::vector<g::Shape::NamedFace>{{face, {"F2:side(c1)"}}});
}

// A 30 x 20 rectangle at z = 0, from the origin, bounded by its plane's
// parameter range.
g::ShapePtr rectangle_sheet() {
  return sheet_of(BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(gp::XOY())), 0, 30, 0, 20).Face());
}

// A planar face in the plane y = 0 with the corners (x, z) in turn, its
// plane's axes turned 30 degrees from x and z (trimmed inside its plane).
g::ShapePtr plane_sheet(const std::vector<std::pair<double, double>>& corners) {
  BRepBuilderAPI_MakePolygon outline;
  for (const auto& corner : corners) {
    outline.Add(gp_Pnt(corner.first, 0, corner.second));
  }
  outline.Close();
  const gp_Pln plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, -1, 0), gp_Dir(std::sqrt(3.0) / 2, 0, 0.5)));
  return sheet_of(BRepBuilderAPI_MakeFace(plane, outline.Wire(), true).Face());
}

// Half a cylinder of radius 10 about z, from angle 0 to pi (y >= 0), 20
// high.
g::ShapePtr half_cylinder() {
  const occ::handle<Geom_CylindricalSurface> surface = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 10.0);
  return sheet_of(BRepBuilderAPI_MakeFace(surface, 0.0, kPi, 0.0, 20.0, 1.0e-7).Face());
}

// A disc of radius 5 at z = 0.
g::ShapePtr disc() {
  const TopoDS_Edge rim = BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 5.0)).Edge();
  return sheet_of(
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(gp::XOY())), BRepBuilderAPI_MakeWire(rim).Wire(), true).Face());
}

// The four walls of a 20 x 10 box 5 high, open at the top and bottom.
g::ShapePtr walls() {
  g::ExtrudeSpec spec;
  spec.feature = "F2";
  g::Region r = g::rectangle_region(0, 0, 20, 10);
  r.name = "r1";
  for (std::size_t i = 0; i < r.loops.front().segments.size(); ++i) {
    r.loops.front().segments[i].name = "c" + std::to_string(i + 1);
  }
  spec.regions = {r};
  spec.end = 5.0;
  return g::open_faces(*g::extrude(spec), "F2", {"start", "end"});
}

// The index of the walls' opening at the top (z = 5).
int top_opening(const g::Shape& sheet) {
  const std::vector<g::OpenBoundary> openings = g::open_boundaries(sheet);
  for (std::size_t i = 0; i < openings.size(); ++i) {
    if (!openings[i].points.empty() && openings[i].points.front().Z() > 2.5) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

// The opening of a one-face body, its edges nearest the points (all when
// none).
std::vector<g::OpeningEdges> at(std::vector<gp_Pnt> points) { return {{0, {}, std::move(points)}}; }

g::ModelCurve line(const gp_Pnt& a, const gp_Pnt& b) {
  g::ModelCurve curve;
  curve.kind = g::ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return curve;
}

g::ExtendTarget curves(std::vector<g::ModelCurve> list) {
  g::ExtendTarget target;
  target.curves = std::move(list);
  return target;
}

constexpr auto kNatural = g::ExtendMode::Natural;

void test_a_strip_is_taken_off_a_rectangle() {
  const g::ShapePtr sheet = rectangle_sheet();
  CHECK_NEAR_TOL(area(*sheet), 600.0, 1e-9);
  // Past the right edge: 27 x 20, the face and its name kept.
  const g::ShapePtr back = g::extend_surface(*sheet, {}, at({gp_Pnt(30, 10, 0)}), -3.0, kNatural);
  CHECK(back->face_count() == 1);
  CHECK(named(*back, "F2:side(c1)") == 1);
  CHECK_NEAR_TOL(area(*back), 540.0, 1e-6);
  CHECK(has_vertex(*back, gp_Pnt(27, 0, 0)));
  CHECK(has_vertex(*back, gp_Pnt(27, 20, 0)));
  // The mode does not matter: the surface is kept.
  CHECK_NEAR_TOL(area(*g::extend_surface(*sheet, {}, at({gp_Pnt(30, 10, 0)}), -3.0, g::ExtendMode::Curvature)),
                 540.0, 1e-6);
  // A positive distance still extends: 33 x 20.
  CHECK_NEAR_TOL(area(*g::extend_surface(*sheet, {}, at({gp_Pnt(30, 10, 0)}), 3.0, kNatural)), 660.0, 1e-6);
  // The right and bottom edges: 27 x 17, their inner boundaries meeting at
  // the mitre.
  const g::ShapePtr corner =
      g::extend_surface(*sheet, {}, at({gp_Pnt(30, 10, 0), gp_Pnt(15, 0, 0)}), -3.0, kNatural);
  CHECK(corner->face_count() == 1);
  CHECK_NEAR_TOL(area(*corner), 459.0, 1e-6);
  CHECK(has_vertex(*corner, gp_Pnt(27, 3, 0)));
  CHECK(has_vertex(*corner, gp_Pnt(0, 3, 0)));
  CHECK(has_vertex(*corner, gp_Pnt(27, 20, 0)));
  // Every edge: 24 x 14.
  const g::ShapePtr all = g::extend_surface(*sheet, {}, at({}), -3.0, kNatural);
  CHECK(all->face_count() == 1);
  CHECK_NEAR_TOL(area(*all), 336.0, 1e-6);
  CHECK(has_vertex(*all, gp_Pnt(3, 3, 0)));
  CHECK(has_vertex(*all, gp_Pnt(27, 17, 0)));
  // As wide as the face, or more: nothing would be left.
  CHECK(throws_with([&] { g::extend_surface(*sheet, {}, at({gp_Pnt(15, 0, 0)}), -25.0, kNatural); },
                    "nothing of the face would be left"));
  CHECK(throws_with([&] { g::extend_surface(*sheet, {}, at({gp_Pnt(15, 0, 0)}), 0.0, kNatural); }, "zero"));
  // The input is left as it was.
  CHECK_NEAR_TOL(area(*sheet), 600.0, 1e-9);
  CHECK(sheet->edge_count() == 4);
}

void test_a_strip_follows_the_neighbouring_edges_of_a_trimmed_plane() {
  // A plane cut at a slant: 40 long at z = 0, 35 at z = 10. The strip off
  // the bottom ends along the slanted edge: the new bottom edge runs from
  // (0, 2) to (39, 2).
  const g::ShapePtr slanted = plane_sheet({{0, 0}, {40, 0}, {35, 10}, {0, 10}});
  CHECK_NEAR_TOL(area(*slanted), 375.0, 1e-9);
  const g::ShapePtr back = g::extend_surface(*slanted, {}, at({gp_Pnt(20, 0, 0)}), -2.0, kNatural);
  CHECK(back->face_count() == 1);
  CHECK_NEAR_TOL(area(*back), 375.0 - 79.0, 1e-6);
  CHECK(has_vertex(*back, gp_Pnt(0, 0, 2)));
  CHECK(has_vertex(*back, gp_Pnt(39, 0, 2)));
  // An L: the inner edge of its lower leg, from (20, 5) to (10, 5), set
  // back 2. Its neighbour at (10, 5) runs up, away from the strip, so the
  // strip ends square there: a step from (10, 3) up to (10, 5).
  const g::ShapePtr ell = plane_sheet({{0, 0}, {20, 0}, {20, 5}, {10, 5}, {10, 15}, {0, 15}});
  CHECK_NEAR_TOL(area(*ell), 200.0, 1e-9);
  const g::ShapePtr step = g::extend_surface(*ell, {}, at({gp_Pnt(15, 0, 5)}), -2.0, kNatural);
  CHECK(step->face_count() == 1);
  CHECK_NEAR_TOL(area(*step), 180.0, 1e-6);
  CHECK(has_vertex(*step, gp_Pnt(10, 0, 3)));
  CHECK(has_vertex(*step, gp_Pnt(20, 0, 3)));
  // A positive distance still extends the slanted plane: 375 + 81.
  CHECK_NEAR_TOL(area(*g::extend_surface(*slanted, {}, at({gp_Pnt(20, 0, 0)}), 2.0, kNatural)), 456.0, 1e-6);
  CHECK_NEAR_TOL(area(*slanted), 375.0, 1e-9);
}

void test_a_strip_is_taken_off_curved_edges_and_surfaces() {
  // A disc of radius 5 set back 3 along its rim: a disc of radius 2.
  const g::ShapePtr round = disc();
  const g::ShapePtr smaller = g::extend_surface(*round, {}, at({}), -3.0, kNatural);
  CHECK(smaller->face_count() == 1);
  CHECK_NEAR_TOL(area(*smaller), 4.0 * kPi, 1e-5);
  // Past its centre the inner boundary would fold over itself.
  CHECK(throws_with([&] { g::extend_surface(*round, {}, at({}), -6.0, kNatural); }, "fold over itself"));
  // Half a cylinder: 4 off the top (the arc at z = 16 kept), and 4 along
  // the surface off a straight side (0.4 of the angle).
  const g::ShapePtr half = half_cylinder();
  CHECK_NEAR_TOL(area(*half), 200.0 * kPi, 1e-6);
  const g::ShapePtr lower = g::extend_surface(*half, {}, at({gp_Pnt(0, 10, 20)}), -4.0, kNatural);
  CHECK(lower->face_count() == 1);
  CHECK(named(*lower, "F2:side(c1)") == 1);
  CHECK_NEAR_TOL(area(*lower), 160.0 * kPi, 1e-5);
  CHECK_NEAR_TOL(z_top(*lower), 16.0, 1e-6);
  const g::ShapePtr narrower = g::extend_surface(*half, {}, at({gp_Pnt(10, 0, 10)}), -4.0, kNatural);
  CHECK(narrower->face_count() == 1);
  CHECK_NEAR_TOL(area(*narrower), 200.0 * kPi - 80.0, 1e-5);
  // A positive distance still extends the top: 24 high.
  CHECK_NEAR_TOL(area(*g::extend_surface(*half, {}, at({gp_Pnt(0, 10, 20)}), 4.0, kNatural)), 240.0 * kPi, 1e-6);
  CHECK_NEAR_TOL(area(*half), 200.0 * kPi, 1e-6);
}

void test_a_strip_is_taken_off_the_opening_of_walls() {
  // Four walls round 20 x 10, 5 high; the top opening set back 2: 3 high,
  // the four faces sewn again with their names.
  const g::ShapePtr sheet = walls();
  const int top = top_opening(*sheet);
  CHECK(top >= 0);
  const g::ShapePtr lower = g::extend_surface(*sheet, {}, {{top, {}, {}}}, -2.0, kNatural);
  CHECK(lower->face_count() == 4);
  CHECK(named(*lower, "F2:side(c1)") == 1);
  CHECK_NEAR_TOL(area(*lower), 180.0, 1e-6);
  CHECK_NEAR_TOL(z_top(*lower), 3.0, 1e-6);
  // The walls hang together: one top opening and one bottom one.
  CHECK(g::open_boundaries(*lower).size() == 2);
  // Up to the plane z = 8: 8 high.
  g::ExtendTarget plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 8), gp_Dir(0, 0, 1));
  const g::ShapePtr higher = g::extend_surface_to(*sheet, {}, {{top, {}, {}}}, plane, kNatural);
  CHECK(higher->face_count() == 4);
  CHECK_NEAR_TOL(area(*higher), 480.0, 1e-6);
  CHECK_NEAR_TOL(z_top(*higher), 8.0, 1e-6);
  CHECK(g::open_boundaries(*higher).size() == 2);
  CHECK_NEAR_TOL(area(*sheet), 300.0, 1e-9);
}

void test_a_plane_is_extended_up_to_curves_faces_and_planes() {
  const g::ShapePtr sheet = rectangle_sheet();
  const std::vector<g::OpeningEdges> right = at({gp_Pnt(30, 10, 0)});
  // Up to a line in its plane at x = 40: 40 x 20.
  const g::ShapePtr to_line =
      g::extend_surface_to(*sheet, {}, right, curves({line(gp_Pnt(40, -5, 0), gp_Pnt(40, 25, 0))}), kNatural);
  CHECK(to_line->face_count() == 1);
  CHECK(named(*to_line, "F2:side(c1)") == 1);
  CHECK_NEAR_TOL(area(*to_line), 800.0, 1e-6);
  CHECK(has_vertex(*to_line, gp_Pnt(40, 0, 0)));
  CHECK(has_vertex(*to_line, gp_Pnt(40, 20, 0)));
  // The line moved to x = 45, and one 5 above the plane (falling onto it
  // at x = 40); each mode continues a plane alike.
  CHECK_NEAR_TOL(
      area(*g::extend_surface_to(*sheet, {}, right, curves({line(gp_Pnt(45, -5, 0), gp_Pnt(45, 25, 0))}), kNatural)),
      900.0, 1e-6);
  CHECK_NEAR_TOL(area(*g::extend_surface_to(*sheet, {}, right, curves({line(gp_Pnt(40, -5, 5), gp_Pnt(40, 25, 5))}),
                                           g::ExtendMode::Tangent)),
                 800.0, 1e-6);
  // Up to a box's faces (an edge of a body is a curve like the line): the
  // first it meets, at x = 35.
  const g::Shape box(BRepPrimAPI_MakeBox(gp_Pnt(35, -10, -10), 10, 40, 20).Shape());
  g::ExtendTarget faces;
  faces.body = &box;
  CHECK_NEAR_TOL(area(*g::extend_surface_to(*sheet, {}, right, faces, kNatural)), 700.0, 1e-6);
  // Up to the plane x = 37.
  g::ExtendTarget plane;
  plane.plane = gp_Pln(gp_Pnt(37, 0, 0), gp_Dir(1, 0, 0));
  CHECK_NEAR_TOL(area(*g::extend_surface_to(*sheet, {}, right, plane, kNatural)), 740.0, 1e-6);
  // Refused: a line too short to bound the whole continuation, one beside
  // it, and one across the face itself.
  CHECK(throws_with(
      [&] {
        g::extend_surface_to(*sheet, {}, right, curves({line(gp_Pnt(40, 5, 0), gp_Pnt(40, 15, 0))}), kNatural);
      },
      "does not reach across the whole continuation"));
  CHECK(throws_with(
      [&] {
        g::extend_surface_to(*sheet, {}, right, curves({line(gp_Pnt(40, 40, 0), gp_Pnt(60, 40, 0))}), kNatural);
      },
      "does not meet the continuation"));
  CHECK(throws_with(
      [&] {
        g::extend_surface_to(*sheet, {}, right, curves({line(gp_Pnt(15, -5, 0), gp_Pnt(15, 25, 0))}), kNatural);
      },
      "crosses the surface itself"));
  CHECK_NEAR_TOL(area(*sheet), 600.0, 1e-9);
}

void test_a_cylinder_is_extended_up_to_a_plane_and_a_circle() {
  const g::ShapePtr half = half_cylinder();
  const std::vector<g::OpeningEdges> top = at({gp_Pnt(0, 10, 20)});
  g::ExtendTarget plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 26), gp_Dir(0, 0, 1));
  const g::ShapePtr to_plane = g::extend_surface_to(*half, {}, top, plane, kNatural);
  CHECK(to_plane->face_count() == 1);
  CHECK_NEAR_TOL(area(*to_plane), 260.0 * kPi, 1e-5);
  CHECK_NEAR_TOL(z_top(*to_plane), 26.0, 1e-6);
  // A circle on the cylinder at z = 25.
  g::ModelCurve circle;
  circle.kind = g::ModelCurveKind::Conic;
  circle.center = gp_Pnt(0, 0, 25);
  circle.normal = gp_Dir(0, 0, 1);
  circle.x_axis = gp_Dir(1, 0, 0);
  circle.major = 10.0;
  circle.minor = 10.0;
  circle.first = 0.0;
  circle.last = 2.0 * kPi;
  circle.closed = true;
  const g::ShapePtr to_circle = g::extend_surface_to(*half, {}, top, curves({circle}), kNatural);
  CHECK_NEAR_TOL(area(*to_circle), 250.0 * kPi, 1e-5);
  CHECK_NEAR_TOL(area(*half), 200.0 * kPi, 1e-6);
}

// mitcad#3735: a setback whose square end reaches a vertex of the face.
void test_a_square_end_reaching_a_face_vertex() {
  // A step: 20 wide and 20 high from x = 10 to 30, with a ledge 10 wide on
  // its left from z = 12 to 20; the top runs on from (10, 20) along the
  // ledge's top to (0, 20), so the two top edges lie on one line.
  const g::ShapePtr step = plane_sheet({{10, 0}, {30, 0}, {30, 20}, {10, 20}, {0, 20}, {0, 12}, {10, 12}});
  CHECK_NEAR_TOL(area(*step), 480.0, 1e-9);
  const std::vector<g::OpeningEdges> top = at({gp_Pnt(20, 0, 20)});
  // The right part's top set back 6: at (10, 20) the ledge's top runs on
  // beside the edge's line, so the strip ends square there, down to
  // (10, 14), above the ledge's corner; at (30, 20) it ends along the side.
  const g::ShapePtr back = g::extend_surface(*step, {}, top, -6.0, kNatural);
  CHECK(back->face_count() == 1);
  CHECK(named(*back, "F2:side(c1)") == 1);
  CHECK_NEAR_TOL(area(*back), 360.0, 1e-6);
  CHECK(has_vertex(*back, gp_Pnt(10, 0, 14)));
  CHECK(has_vertex(*back, gp_Pnt(30, 0, 14)));
  CHECK(has_vertex(*back, gp_Pnt(10, 0, 12)));
  // Set back 8, the square end ends exactly on the ledge's corner
  // (10, 12): the ledge and the part under the strip would hang together
  // only at that point. Refused in words.
  CHECK(throws_with([&] { g::extend_surface(*step, {}, top, -8.0, kNatural); }, "separate pieces"));
  CHECK_NEAR_TOL(area(*step), 480.0, 1e-9);
}

// mitcad#3735: a target curve that lies exactly on the continued surface,
// slanting across it.
void test_a_cylinder_is_extended_up_to_an_ellipse_on_it() {
  // The plane z = 25 + y / 4 cuts the half cylinder's continuation in an
  // ellipse that lies on it: (-10 sin t, 10 cos t, 25 + 2.5 cos t). The top
  // runs up to it: from z = 25 at the straight sides to 27.5 at y = 10,
  // 10 x the integral of (25 + 2.5 sin a) over the half turn, 250 pi + 50.
  const g::ShapePtr half = half_cylinder();
  g::ModelCurve ellipse;
  ellipse.kind = g::ModelCurveKind::Conic;
  ellipse.center = gp_Pnt(0, 0, 25);
  ellipse.normal = gp_Dir(0, -1, 4);
  ellipse.x_axis = gp_Dir(0, 4, 1);
  ellipse.major = 10.0 * std::sqrt(17.0) / 4.0;
  ellipse.minor = 10.0;
  ellipse.first = 0.0;
  ellipse.last = 2.0 * kPi;
  ellipse.closed = true;
  const g::ShapePtr up = g::extend_surface_to(*half, {}, at({gp_Pnt(0, 10, 20)}), curves({ellipse}), kNatural);
  CHECK(up->face_count() == 1);
  CHECK(named(*up, "F2:side(c1)") == 1);
  CHECK_NEAR_TOL(area(*up), 250.0 * kPi + 50.0, 1e-4);
  CHECK_NEAR_TOL(z_top(*up), 27.5, 1e-4);
  CHECK_NEAR_TOL(area(*half), 200.0 * kPi, 1e-6);
}

// mitcad#3735: a closed target curve that starts on the continuation. The
// ellipse above starts at (0, 10, 27.5); this circle at z = 25 starts at
// (0, 10, 25); both run across the cylinder's seam (x = 10, y = 0) on the
// face's continuation and lie on the cylinder, so they cut it as they are.
void test_a_cylinder_is_extended_up_to_a_circle_starting_on_it() {
  const g::ShapePtr half = half_cylinder();
  g::ModelCurve circle;
  circle.kind = g::ModelCurveKind::Conic;
  circle.center = gp_Pnt(0, 0, 25);
  circle.normal = gp_Dir(0, 0, 1);
  circle.x_axis = gp_Dir(0, 1, 0);
  circle.major = 10.0;
  circle.minor = 10.0;
  circle.first = 0.0;
  circle.last = 2.0 * kPi;
  circle.closed = true;
  const g::ShapePtr up = g::extend_surface_to(*half, {}, at({gp_Pnt(0, 10, 20)}), curves({circle}), kNatural);
  CHECK(up->face_count() == 1);
  CHECK_NEAR_TOL(area(*up), 250.0 * kPi, 1e-5);
  CHECK_NEAR_TOL(z_top(*up), 25.0, 1e-6);
  CHECK_NEAR_TOL(area(*half), 200.0 * kPi, 1e-6);
}

// Printed when a closed target on the half cylinder is not met as it should
// be (mitcad#3735), to show where the cut goes wrong: how far the curve
// lies from the cylinder at most, and how the half cylinder 0..40 high
// splits along the curve itself (the way such a target is cut with).
void diagnose_closed_target(const char* name, const g::ModelCurve& curve) {
  const occ::handle<Geom_CylindricalSurface> surface = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 10.0);
  const TopoDS_Face tall = BRepBuilderAPI_MakeFace(surface, 0.0, kPi, 0.0, 40.0, 1.0e-7).Face();
  const TopoDS_Edge edge = g::detail::model_edge(curve);
  const BRepAdaptor_Curve along(edge);
  double farthest = 0.0;
  for (int i = 0; i <= 32; ++i) {
    const gp_Pnt p = along.Value(along.FirstParameter() + (along.LastParameter() - along.FirstParameter()) * i / 32);
    farthest = std::max(farthest, std::abs(std::hypot(p.X(), p.Y()) - 10.0));
  }
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(tall);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(edge);
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  splitter.Build();
  std::printf("DIAG %s: at most %.3g off the cylinder, edge tolerance %.3g; split: done %d, errors %d, pieces", name,
              farthest, BRep_Tool::Tolerance(edge), splitter.IsDone() ? 1 : 0, splitter.HasErrors() ? 1 : 0);
  if (splitter.IsDone()) {
    for (TopExp_Explorer f(splitter.Shape(), TopAbs_FACE); f.More(); f.Next()) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(f.Current(), props);
      Bnd_Box box;
      BRepBndLib::AddOptimal(f.Current(), box, false, false);
      std::printf(" [area %.6g pi, z %.6g .. %.6g]", props.Mass() / kPi, box.CornerMin().Z(), box.CornerMax().Z());
    }
  }
  std::printf("\n");
}

g::ModelCurve conic_at_25(const gp_Dir& normal, const gp_Dir& x_axis, double major) {
  g::ModelCurve c;
  c.kind = g::ModelCurveKind::Conic;
  c.center = gp_Pnt(0, 0, 25);
  c.normal = normal;
  c.x_axis = x_axis;
  c.major = major;
  c.minor = 10.0;
  c.first = 0.0;
  c.last = 2.0 * kPi;
  c.closed = true;
  return c;
}

void diagnose_closed_targets() {
  diagnose_closed_target("circle from the side", conic_at_25(gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 10.0));
  diagnose_closed_target("ellipse", conic_at_25(gp_Dir(0, -1, 4), gp_Dir(0, 4, 1), 10.0 * std::sqrt(17.0) / 4.0));
  diagnose_closed_target("circle from the continuation", conic_at_25(gp_Dir(0, 0, 1), gp_Dir(0, 1, 0), 10.0));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extend_setback_to) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("a strip is taken off a rectangle", test::test_a_strip_is_taken_off_a_rectangle);
  test::guarded("a strip follows the neighbouring edges of a trimmed plane",
                test::test_a_strip_follows_the_neighbouring_edges_of_a_trimmed_plane);
  test::guarded("a strip is taken off curved edges and surfaces",
                test::test_a_strip_is_taken_off_curved_edges_and_surfaces);
  test::guarded("a strip is taken off the opening of walls", test::test_a_strip_is_taken_off_the_opening_of_walls);
  test::guarded("a plane is extended up to curves, faces and planes",
                test::test_a_plane_is_extended_up_to_curves_faces_and_planes);
  const int before_cylinders = test::failures;
  test::guarded("a cylinder is extended up to a plane and a circle",
                test::test_a_cylinder_is_extended_up_to_a_plane_and_a_circle);
  test::guarded("a square end reaching a face vertex", test::test_a_square_end_reaching_a_face_vertex);
  test::guarded("a cylinder is extended up to an ellipse on it",
                test::test_a_cylinder_is_extended_up_to_an_ellipse_on_it);
  test::guarded("a cylinder is extended up to a circle starting on it",
                test::test_a_cylinder_is_extended_up_to_a_circle_starting_on_it);
  if (test::failures != before_cylinders) {
    test::diagnose_closed_targets();
  }
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures == 0) {
    std::puts("test_extend_setback_to: all checks passed");
  } else {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
