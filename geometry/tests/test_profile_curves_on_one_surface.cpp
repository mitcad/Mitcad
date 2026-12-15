// SPDX-License-Identifier: MIT
// An extrusion whose profile runs along one surface over several curves
// lying on one another (mitcad#4984): a ring whose hole runs along a circle
// and arcs lying on it between notches, and a plate whose side is a line
// with two short lines over its ends and whose bottom is two collinear
// lines. The profile's loop passes from one curve to the next along the
// circle or the line, and the extrusion makes a side face of each piece;
// faces on one surface that meet along an edge are joined into one face
// holding all their names (detail::join_same_surfaces, mitcad#1261: a face
// is not left split because the sketch had its curve in pieces), in the
// extrusion and again in a join with a body whose face goes on along the
// same surface. A `.f3d` file's stored body keeps an edge wherever the
// loop passes from one curve to another; the replay's body has one face
// there, its volume the same.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;
using test::kPi;

constexpr double kBore = 20.0;
constexpr double kOuter = 30.0;
constexpr double kTubeTop = 5.0;
constexpr double kRingTop = 8.0;
// Six notches, each 10 degrees wide, every 60 degrees.
constexpr int kNotches = 6;
constexpr double kNotchHalf = 5.0 * kPi / 180.0;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

Segment arc(const std::string& name, double radius, double from, double to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(0.0, 0.0);
  s.radius = radius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// A whole circle about the origin as the loop of one curve.
Loop circle_loop(const std::string& curve, double radius) {
  Loop loop = circle_region(0.0, 0.0, radius).loops.front();
  loop.segments.front().name = curve;
  return loop;
}

// The notch lines' curves: notch k's left c(10 + 2k), its right c(11 + 2k).
std::string notch_left(int k) { return "c" + std::to_string(10 + 2 * (k % kNotches)); }
std::string notch_right(int k) { return "c" + std::to_string(11 + 2 * (k % kNotches)); }

// The piece of the circle c2 across notch k's mouth.
std::string mouth_segment(int k) { return "c2[" + notch_left(k) + "," + notch_right(k) + "]"; }

// The arc c(3 + k) lying on the circle from notch k to notch k + 1.
std::string arc_segment(int k) {
  return "c" + std::to_string(3 + k) + "[" + notch_right(k) + "," + notch_left(k + 1) + "]";
}

// The ring between the circles c1 (kOuter) and c2 (kBore): its hole runs
// along c2 across the notches' mouths and along the arcs c3 to c8, which
// lie on c2, between them (the notches themselves lie in the hole).
Region notched_ring() {
  Region region;
  region.name = "r{c1}";
  region.loops.push_back(circle_loop("c1", kOuter));
  Loop hole;
  for (int k = 0; k < kNotches; ++k) {
    const double at = k * 2.0 * kPi / kNotches;
    const double next = (k + 1) * 2.0 * kPi / kNotches;
    hole.segments.push_back(arc(mouth_segment(k), kBore, at - kNotchHalf, at + kNotchHalf));
    hole.segments.push_back(arc(arc_segment(k), kBore, at + kNotchHalf, next - kNotchHalf));
  }
  region.loops.push_back(hole);
  return region;
}

// A tube between the same circles, its bore the whole circle c2.
Region tube() {
  Region region;
  region.name = "r{c1}";
  region.loops.push_back(circle_loop("c1", kOuter));
  region.loops.push_back(circle_loop("c2", kBore));
  return region;
}

ShapePtr prism(const std::string& feature, const Region& region, double from, double to) {
  ExtrudeFeatureSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.frame.origin = gp_Pnt(0.0, 0.0, from);
  spec.side1.distance = to - from;
  return extrude_feature(spec);
}

// The faces on the cylinder of the bore.
std::vector<int> bore_faces(const Shape& body) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface surface(body.face(i));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kBore) < 1.0e-6) {
      faces.push_back(i);
    }
  }
  return faces;
}

// Every name finds the one face `faces` holds.
void check_one_face(const Shape& body, const std::vector<int>& faces, const std::vector<std::string>& names) {
  CHECK(faces.size() == 1);
  if (faces.size() != 1) {
    std::fprintf(stderr, "  %d faces where one was expected\n", static_cast<int>(faces.size()));
    return;
  }
  for (const std::string& name : names) {
    const std::vector<int> found = body.find_faces(name);
    CHECK(found == faces);
    if (found != faces) {
      std::fprintf(stderr, "  %s finds %d faces\n", name.c_str(), static_cast<int>(found.size()));
    }
  }
}

std::vector<std::string> hole_names(const std::string& feature) {
  std::vector<std::string> names;
  for (int k = 0; k < kNotches; ++k) {
    names.push_back(face_name(feature, "side", mouth_segment(k)));
    names.push_back(face_name(feature, "side", arc_segment(k)));
  }
  return names;
}

// The ring alone: its side along the circle and the arcs on it is one
// face, holding the names of the twelve pieces.
void test_ring_along_a_circle_with_arcs_on_it() {
  const ShapePtr ring = prism("F16", notched_ring(), kTubeTop, kRingTop);
  CHECK(BRepCheck_Analyzer(ring->occt()).IsValid());
  CHECK_NEAR_TOL(volume(ring->occt()), kPi * (kOuter * kOuter - kBore * kBore) * (kRingTop - kTubeTop), 1.0e-7);
  // The outer side, the bore, the start and the end.
  CHECK(ring->face_count() == 4);
  check_one_face(*ring, bore_faces(*ring), hole_names("F16"));
}

// The ring joined onto a tube of the same bore: the bore is one face from
// the tube's bottom to the ring's top, holding the tube's name and the
// ring's pieces'.
void test_ring_joined_onto_the_same_bore() {
  const ShapePtr below = prism("F10", tube(), 0.0, kTubeTop);
  const ShapePtr ring = prism("F16", notched_ring(), kTubeTop, kRingTop);
  const BooleanResult joined = boolean(BooleanOp::Join, {below.get()}, *ring);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const Shape& body = *joined.pieces.front().shape;
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK_NEAR_TOL(volume(body.occt()), kPi * (kOuter * kOuter - kBore * kBore) * kRingTop, 1.0e-7);
  CHECK(body.face_count() == 4);
  std::vector<std::string> names = hole_names("F16");
  names.push_back(face_name("F10", "side", "c2"));
  check_one_face(body, bore_faces(body), names);
}

// The faces of the plate on the plane x = `x` (facing either way).
std::vector<int> faces_on_x(const Shape& body, double x) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface surface(body.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().X()) - 1.0) < 1.0e-9 &&
        std::abs(plane.Location().X() - x) < 1.0e-6) {
      faces.push_back(i);
    }
  }
  return faces;
}

// The faces of the plate on the plane y = `y`.
std::vector<int> faces_on_y(const Shape& body, double y) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface surface(body.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Y()) - 1.0) < 1.0e-9 &&
        std::abs(plane.Location().Y() - y) < 1.0e-6) {
      faces.push_back(i);
    }
  }
  return faces;
}

// A plate 40 x 20: its bottom two collinear lines c1 and c2, its left
// side the line c5 with the short lines c6 and c7 drawn over its ends, the
// loop passing from c6 to c5 to c7. Each side is one face holding the
// names of its pieces.
void test_plate_with_lines_on_one_another() {
  Region region;
  region.name = "r{c1[c7,c2],c2[c1,c3],c3[c2,c4],c4[c3,c6],c6[c4,c5],c5[c6,c7],c7[c5,c1]}";
  Loop loop;
  loop.segments.push_back(line("c1[c7,c2]", 0.0, 0.0, 25.0, 0.0));
  loop.segments.push_back(line("c2[c1,c3]", 25.0, 0.0, 40.0, 0.0));
  loop.segments.push_back(line("c3[c2,c4]", 40.0, 0.0, 40.0, 20.0));
  loop.segments.push_back(line("c4[c3,c6]", 40.0, 20.0, 0.0, 20.0));
  loop.segments.push_back(line("c6[c4,c5]", 0.0, 20.0, 0.0, 17.0));
  loop.segments.push_back(line("c5[c6,c7]", 0.0, 17.0, 0.0, 3.0));
  loop.segments.push_back(line("c7[c5,c1]", 0.0, 3.0, 0.0, 0.0));
  region.loops.push_back(loop);
  const ShapePtr plate = prism("F33", region, 0.0, 4.0);
  CHECK(BRepCheck_Analyzer(plate->occt()).IsValid());
  CHECK_NEAR_TOL(volume(plate->occt()), 40.0 * 20.0 * 4.0, 1.0e-7);
  // Four sides, the start and the end.
  CHECK(plate->face_count() == 6);
  check_one_face(*plate, faces_on_y(*plate, 0.0),
                 {face_name("F33", "side", "c1[c7,c2]"), face_name("F33", "side", "c2[c1,c3]")});
  check_one_face(*plate, faces_on_x(*plate, 0.0),
                 {face_name("F33", "side", "c6[c4,c5]"), face_name("F33", "side", "c5[c6,c7]"),
                  face_name("F33", "side", "c7[c5,c1]")});
}

} // namespace

MITCAD_BUNDLED_TEST(profile_curves_on_one_surface) {
  test::guarded("test_ring_along_a_circle_with_arcs_on_it", test_ring_along_a_circle_with_arcs_on_it);
  test::guarded("test_ring_joined_onto_the_same_bore", test_ring_joined_onto_the_same_bore);
  test::guarded("test_plate_with_lines_on_one_another", test_plate_with_lines_on_one_another);
  return test::failures == 0 ? 0 : 1;
}
