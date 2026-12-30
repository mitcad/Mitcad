// SPDX-License-Identifier: MIT
// Port patch 6388: a chamfer whose contour stops at a vertex though its two
// faces run on past it, tangent for the contour (within a tenth of a radian),
// ends there, closed by the plane of its end section; where that section does
// not fit on the two faces the chamfer is refused (mitcad#6388).
//
// Without the patch the walk ran on past the vertex over the same two faces:
// at 0.5 the flat body's chamfer was refused, the ball's and the cylinder's
// was built and not valid.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include "../bevel_run_on_tangent.hpp"
#include "port_test.hpp"

namespace {

enum class Kind { Equal, TwoDistances, DistanceAngle };

// The face of the body on which the edge's contact is measured: the first
// one found with the edge.
TopoDS_Face face_beside(const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      if (e.Current().IsSame(edge)) {
        return TopoDS::Face(f.Current());
      }
    }
  }
  return TopoDS_Face();
}

// The body's edge chamfered; null, with what the kernel says of the corner,
// where it is refused.
TopoDS_Shape bevelled(const TopoDS_Shape& body, const TopoDS_Edge& edge, Kind kind, double distance, double second,
                      std::string& refusal) {
  BRepFilletAPI_MakeChamfer chamfer(body);
  if (kind == Kind::Equal) {
    chamfer.Add(distance, edge);
  } else if (kind == Kind::TwoDistances) {
    chamfer.Add(distance, second, edge, face_beside(body, edge));
  } else {
    chamfer.AddDA(distance, second, edge, face_beside(body, edge));
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  if (result.IsNull() && chamfer.NbFaultyVertices() > 0) {
    refusal = chamfer.FailedCornerMessage(1).ToCString();
  }
  return result;
}

// One valid solid with the chamfer's faces and one for each of its ends
// more, a vertex at each of the ends, no tolerance grown by more than 0.01,
// and the volume changed by the sections' within `bent` of them.
void check_bevel(const char* name, const run_on::Body& body, bool concave, double sections, double bent, Kind kind,
                 double distance, double second = 0.0) {
  CHECK(port::valid(body.shape));
  const TopoDS_Edge edge = body.shape.IsNull() ? TopoDS_Edge() : run_on::edge_at(body.shape, body.middle);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  const double       before = port::volume_of(body.shape);
  const double       given  = port::max_tolerance(body.shape);
  std::string        refusal;
  const TopoDS_Shape result = bevelled(body.shape, edge, kind, distance, second, refusal);
  const bool         valid  = port::valid(result);
  const double       change = result.IsNull() ? 0.0 : port::volume_of(result) - before;
  const double       wanted = concave ? sections : -sections;
  std::printf("%s, distance %g: %s, volume changed by %.4f mm^3 (sections: %.4f) %s\n", name, distance,
              result.IsNull() ? "not built" : valid ? "valid" : "not valid", change, wanted, refusal.c_str());
  // The input as it was.
  CHECK(port::valid(body.shape));
  CHECK(std::abs(port::volume_of(body.shape) - before) <= 1.0e-9 * before);
  CHECK(valid);
  if (!valid) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE)
        == port::count_of(body.shape, TopAbs_FACE) + body.pieces + static_cast<int>(body.ends.size()));
  for (const gp_Pnt& end : body.ends) {
    CHECK(!run_on::vertex_at(result, end).IsNull());
  }
  CHECK(port::max_tolerance(result) <= given + 0.01);
  CHECK(std::abs(change - wanted) <= bent * sections);
}

// The chamfer of 0.5 and 0.8 degrees: the faces meet at 1.6 degrees at the
// vertex, where its other distance is 0.4, and at more before it, where it is
// less: valid, the volume changed by 0.0115.
void check_angle(const char* name, const run_on::Body& body, bool concave) {
  const double pi = std::acos(-1.0);
  check_bevel(name, body, concave, 0.0115, 0.02, Kind::DistanceAngle, 0.5, 0.8 * pi / 180.0);
}

// Refused at the corner, for the reason given.
void check_refused(const char* name, const run_on::Body& body, double distance, const char* reason) {
  CHECK(port::valid(body.shape));
  const TopoDS_Edge edge = body.shape.IsNull() ? TopoDS_Edge() : run_on::edge_at(body.shape, body.middle);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  std::string        refusal;
  const TopoDS_Shape result = bevelled(body.shape, edge, Kind::Equal, distance, 0.0, refusal);
  std::printf("%s, distance %g: %s (%s)\n", name, distance, result.IsNull() ? "refused" : "built", refusal.c_str());
  CHECK(result.IsNull());
  CHECK(refusal.find(reason) != std::string::npos);
}

constexpr const char* kNoFit   = "does not fit on them";
constexpr const char* kCrosses = "crosses another blend";
constexpr const char* kRises   = "rise over it";
constexpr const char* kFlat    = "too flat to close";

void test_chamfer_stops_before_a_wall() {
  const double unit = run_on::flat_bevel_section(5.5);
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::flat_and_ruled(concave, 5.5);
    const char* const  name = concave ? "flat, concave" : "flat, convex";
    for (const double distance : {0.015, 0.5, 1.0}) {
      check_bevel(name, body, concave, distance * distance * unit, 0.15, Kind::Equal, distance);
    }
    // The vertex is 0.00014 over the end section, within twice the tolerance
    // of its curves (0.0001).
    check_refused(name, body, 0.01, kFlat);
    // The end section reaches past the wall at x = 6.
    check_refused(name, body, 2.0, kNoFit);
  }
}

void test_chamfer_of_two_distances_stops_there() {
  const double unit = run_on::flat_bevel_section(5.5);
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::flat_and_ruled(concave, 5.5);
    check_bevel(concave ? "flat, concave, 0.5 and 0.8" : "flat, convex, 0.5 and 0.8", body, concave, 0.5 * 0.8 * unit,
                0.15, Kind::TwoDistances, 0.5, 0.8);
    check_angle(concave ? "flat, concave, 0.5 at 0.8 degrees" : "flat, convex, 0.5 at 0.8 degrees", body, concave);
  }
}

// The faces at the vertex just within the tenth of a radian (0.097).
void test_chamfer_stops_at_the_widest_angle() {
  for (const bool concave : {true, false}) {
    check_bevel(concave ? "flat, concave, split at 4.1" : "flat, convex, split at 4.1",
                run_on::flat_and_ruled(concave, 4.1), concave, 0.25 * run_on::flat_bevel_section(4.1), 0.15, Kind::Equal,
                0.5);
  }
}

void test_chamfer_stops_at_the_waist_of_two_crossing_curves() {
  const double unit = run_on::waist_bevel_section(0.3, 0.3);
  for (const bool concave : {true, false}) {
    const run_on::Body body = run_on::ball_and_cylinder(concave, 0.3, 0.3);
    const char* const  name = concave ? "ball and cylinder joined" : "ball and cylinder in common";
    check_bevel(name, body, concave, 0.04 * unit, 0.05, Kind::Equal, 0.2);
    if (concave) {
      // Both faces bulge out of the solid: past 0.31 they rise over the end
      // section's straight line beside its contacts, past 0.6 over all of it.
      check_refused(name, body, 0.35, kRises);
      check_refused(name, body, 1.0, kRises);
    } else {
      check_bevel(name, body, concave, 0.25 * unit, 0.1, Kind::Equal, 0.5);
      // The end sections at the two vertices, 0.6 apart, cross on the ball.
      check_refused(name, body, 1.0, kCrosses);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6388", test_chamfer_stops_before_a_wall);
MITCAD_PORT_TEST("6388", test_chamfer_of_two_distances_stops_there);
MITCAD_PORT_TEST("6388", test_chamfer_stops_at_the_widest_angle);
MITCAD_PORT_TEST("6388", test_chamfer_stops_at_the_waist_of_two_crossing_curves);
