// SPDX-License-Identifier: MIT
// Port patch 6382: a rounding whose contour stops at a vertex though its two
// faces run on past it, tangent for the contour (within a tenth of a radian),
// ends in a point at that vertex (mitcad#6382).
//
// Without the patch the walk ran on past the vertex over the same two faces:
// to the wall the flat body ends at, its end refused at the vertex; round the
// waist of the ball and the cylinder, 13 mm on across their other crossing
// curve, where the build crashed or gave a body that is not valid.
//
// The vertices keep the tolerance the split gives them. One case has the
// tolerances widened as a joint of nearly tangent faces leaves them: the
// kernel said it was built, and the body was not valid.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRep_Builder.hxx>
#include <NCollection_Map.hxx>

#include "../faces_running_on_tangent.hpp"
#include "port_test.hpp"

namespace {

// The edge rounded as MitCad rounds: the chain stops where its edges turn.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const TopoDS_Edge& edge, double radius) {
  BRepFilletAPI_MakeFillet                               fillet(body, ChFi3d_Rational);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  selected.Add(edge);
  fillet.StopChainsAtTurns(selected);
  fillet.Add(radius, edge);
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The body's edge rounded: one valid solid with the rounding's faces more,
// ending in a point at each of the body's ends, where it meets the two faces
// that run on (with `stops`; else running on past them), the volume changed by the rounding's sections within `bent` of
// them (the faces bend).
void check_rounding(const char* name, const run_on::Body& body, bool concave, double radius, double bent,
                    bool stops = true) {
  CHECK(port::valid(body.shape));
  const TopoDS_Edge edge = body.shape.IsNull() ? TopoDS_Edge() : run_on::edge_at(body.shape, body.middle);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  const double       before   = port::volume_of(body.shape);
  const double       given    = port::max_tolerance(body.shape);
  const TopoDS_Shape result   = rounded_as_mitcad(body.shape, edge, radius);
  const bool         valid    = port::valid(result);
  const double       change   = result.IsNull() ? 0.0 : port::volume_of(result) - before;
  const double       sections = (concave ? 1.0 : -1.0) * radius * radius * body.section;
  std::printf("%s, radius %g: %s, volume changed by %.4f mm^3 (sections: %.4f)\n", name, radius,
              result.IsNull() ? "not built" : valid ? "valid" : "not valid", change, sections);
  // The input as it was.
  CHECK(port::valid(body.shape));
  CHECK(std::abs(port::volume_of(body.shape) - before) <= 1.0e-9 * before);
  CHECK(valid);
  if (!valid) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body.shape, TopAbs_FACE) + body.pieces);
  for (const gp_Pnt& end : body.ends) {
    CHECK(run_on::faces_at(result, end) == (stops ? 3 : 0));
  }
  CHECK(port::max_tolerance(result) <= given + 0.01);
  CHECK(std::abs(change - sections) <= bent * std::abs(sections));
}

void test_rounding_stops_before_a_wall() {
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::flat_and_ruled(concave, 5.5);
    for (const double radius : {1.0, 2.0}) {
      check_rounding(concave ? "flat, concave" : "flat, convex", body, concave, radius, 0.25);
    }
  }
}

// The faces at the vertex just within the tenth of a radian (0.097), and just
// outside it (0.114): the edge past it is sharp there, and the rounding runs
// on over the vertex to the wall, as without the patch.
void test_rounding_stops_at_the_widest_angle() {
  for (const bool concave : {true, false}) {
    check_rounding(concave ? "flat, concave, split at 4.1" : "flat, convex, split at 4.1",
                   run_on::flat_and_ruled(concave, 4.1), concave, 1.0, 0.25);
    check_rounding(concave ? "flat, concave, split at 3.9" : "flat, convex, split at 3.9",
                   run_on::flat_and_ruled(concave, 3.9), concave, 1.0, 0.25, false);
  }
}

// The wall's vertex widened to 0.3, the rounding's end to 0.95 of the way to
// it, as a joint of nearly tangent faces leaves them.
void test_rounding_stops_at_a_wide_vertex_short_of_the_next() {
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::flat_and_ruled(concave, 5.5);
    CHECK(!body.shape.IsNull());
    if (body.shape.IsNull()) {
      return;
    }
    const gp_Pnt        wall = run_on::on_parabola(run_on::kLength);
    const TopoDS_Vertex v = run_on::vertex_at(body.shape, body.ends[0]), w = run_on::vertex_at(body.shape, wall);
    CHECK(!v.IsNull() && !w.IsNull());
    if (v.IsNull() || w.IsNull()) {
      return;
    }
    BRep_Builder builder;
    builder.UpdateVertex(v, 0.95 * body.ends[0].Distance(wall));
    builder.UpdateVertex(w, 0.3);
    for (const double radius : {1.0, 2.0}) {
      check_rounding(concave ? "flat, concave, wide" : "flat, convex, wide", body, concave, radius, 0.25);
    }
  }
}

void test_rounding_stops_at_the_waist_of_two_crossing_curves() {
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::ball_and_cylinder(concave, 0.3, 0.3);
    for (const double radius : {0.5, 1.0, 2.0}) {
      check_rounding(concave ? "ball and cylinder joined" : "ball and cylinder in common", body, concave, radius,
                     0.2 * radius);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6382", test_rounding_stops_before_a_wall);
MITCAD_PORT_TEST("6382", test_rounding_stops_at_the_widest_angle);
MITCAD_PORT_TEST("6382", test_rounding_stops_at_a_wide_vertex_short_of_the_next);
MITCAD_PORT_TEST("6382", test_rounding_stops_at_the_waist_of_two_crossing_curves);
