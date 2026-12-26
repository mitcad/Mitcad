// SPDX-License-Identifier: MIT
// A planar face of a body revolved as a profile (face_revolve.hpp,
// mitcad#539): a block's side turned a quarter about the edge it has on the
// X axis, to two sides and a full turn; a ring's top turned about a line
// in its plane outside it, its hole kept; faces that are not planar, not
// there, pierced by the axis or square to it (mitcad#6472) refused. Up to
// an object (mitcad#5751): the reported split tube's face turned up to the
// other piece's turned end, a block's side up to a plane, a face and a
// body, and targets the turn never reaches refused. Across the axis (mitcad#5888): the face parted at
// the axis for a turn of less than half and up to an object, refused for
// more, naming how far it reaches past the axis.

#include <cmath>
#include <string>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/face_revolve.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// The box of the shape, exact to its geometry (no tolerance added).
void bounds(const TopoDS_Shape& shape, double& x0, double& y0, double& z0, double& x1, double& y1,
            double& z1) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  box.Get(x0, y0, z0, x1, y1, z1);
}

// The middle of the face named `name` (the centre of its area).
gp_Pnt face_middle(const Shape& shape, const std::string& name) {
  for (int f = 0; f < shape.face_count(); ++f) {
    if (has_name(shape.face_names(f), name)) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(shape.face(f), props);
      return props.CentreOfMass();
    }
  }
  return gp_Pnt(1e9, 1e9, 1e9);
}

const gp_Ax1 kXAxis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0));

FaceRevolveSpec spec_of(const std::string& face, const gp_Ax1& axis, double angle1) {
  FaceRevolveSpec spec;
  spec.feature = "F3";
  spec.face = face;
  spec.key = face;
  spec.axis = axis;
  spec.angle1 = angle1;
  return spec;
}

// A 60 x 40 x 20 block's side at y = 0 (its edge at z = 0 on the X axis)
// turned a quarter about the X axis: a quarter of a cylinder of radius 20,
// 60 long, below y = 0; the side's edges off the axis name the sides, the
// side the caps; the block stays as it was. Then a quarter and an eighth
// to two sides, and a full turn without caps.
void test_block_side_turned() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const std::string face = side("F2", 1, 0);
  const std::string start = face_name("F3", "start", face);
  const std::string end = face_name("F3", "end", face);
  double x0, y0, z0, x1, y1, z1;

  const ShapePtr quarter = revolve_face(*block, spec_of(face, kXAxis, kPi / 2.0));
  CHECK(BRepCheck_Analyzer(quarter->occt()).IsValid());
  CHECK_NEAR(volume_of(*quarter), kPi / 4.0 * 20.0 * 20.0 * 60.0);
  bounds(quarter->occt(), x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(x0, 0.0, 1e-7);
  CHECK_NEAR_TOL(x1, 60.0, 1e-7);
  CHECK_NEAR_TOL(y0, -20.0, 1e-7);
  CHECK_NEAR_TOL(y1, 0.0, 1e-7);
  CHECK_NEAR_TOL(z0, 0.0, 1e-7);
  CHECK_NEAR_TOL(z1, 20.0, 1e-7);
  CHECK(faces_named(*quarter, start) == 1);
  CHECK(faces_named(*quarter, end) == 1);
  CHECK(face_middle(*quarter, start).Distance(gp_Pnt(30.0, 0.0, 10.0)) < 1e-7);
  CHECK(face_middle(*quarter, end).Distance(gp_Pnt(30.0, -10.0, 0.0)) < 1e-7);
  // The top edge sweeps the cylinder, the ends quarter discs; the edge on
  // the axis sweeps nothing.
  CHECK(faces_named(*quarter, face_name("F3", "side", edge(face, end_cap("F2", 1)))) == 1);
  CHECK(faces_named(*quarter, face_name("F3", "side", edge(face, side("F2", 1, 1)))) == 1);
  CHECK(faces_named(*quarter, face_name("F3", "side", edge(face, side("F2", 1, 3)))) == 1);
  CHECK(quarter->face_count() == 5);
  CHECK(edge_names_unique(*quarter));

  // To two sides: the end of side one is the start, of side two the end.
  FaceRevolveSpec two = spec_of(face, kXAxis, kPi / 2.0);
  two.angle2 = kPi / 4.0;
  const ShapePtr both = revolve_face(*block, two);
  CHECK(BRepCheck_Analyzer(both->occt()).IsValid());
  CHECK_NEAR(volume_of(*both), 3.0 * kPi / 8.0 * 20.0 * 20.0 * 60.0);
  CHECK(face_middle(*both, start).Distance(gp_Pnt(30.0, -10.0, 0.0)) < 1e-7);
  const double c = 10.0 * std::cos(kPi / 4.0);
  CHECK(face_middle(*both, end).Distance(gp_Pnt(30.0, c, c)) < 1e-7);

  // A full turn: a cylinder, no caps.
  const ShapePtr full = revolve_face(*block, spec_of(face, kXAxis, 2.0 * kPi));
  CHECK(BRepCheck_Analyzer(full->occt()).IsValid());
  CHECK_NEAR(volume_of(*full), kPi * 20.0 * 20.0 * 60.0);
  CHECK(faces_named(*full, start) == 0);
  CHECK(faces_named(*full, end) == 0);

  CHECK_NEAR(volume_of(*block), 60.0 * 40.0 * 20.0);
  CHECK(block->face_count() == 6);
}

// A ring's top (a circle of radius 10 with a hole of radius 4, at z = 10)
// turned a full turn about the line y = 20 in its plane: a solid ring of
// the annulus's area times the way its centre goes (Pappus).
void test_annular_face_keeps_its_hole() {
  Region ring = circle(1, 0, 0, 10);
  ring.loops.push_back(circle(2, 0, 0, 4).loops.front());
  const ShapePtr body = extrude("F2", {ring}, 0, 10);
  const std::string top = face_name("F2", "end", "r{c1}");
  CHECK(faces_named(*body, top) == 1);
  const gp_Ax1 axis(gp_Pnt(0.0, 20.0, 10.0), gp_Dir(1.0, 0.0, 0.0));
  const ShapePtr turned = revolve_face(*body, spec_of(top, axis, 2.0 * kPi));
  CHECK(BRepCheck_Analyzer(turned->occt()).IsValid());
  CHECK_NEAR(volume_of(*turned), kPi * (10.0 * 10.0 - 4.0 * 4.0) * 2.0 * kPi * 20.0);
  CHECK(faces_named(*turned, face_name("F3", "side", edge(top, face_name("F2", "side", "c1")))) == 1);
  CHECK(faces_named(*turned, face_name("F3", "side", edge(top, face_name("F2", "side", "c2")))) == 1);
}

// A rod's side is no plane; a name the body has no face of; the axis across
// the block's side or through its top; an angle of zero: errors.
void test_refusals() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 20);
  CHECK(throws_with([&] { revolve_face(*rod, spec_of(face_name("F2", "side", "c1"), kXAxis, 1.0)); },
                    "is not planar"));
  CHECK(throws_with([&] { revolve_face(*rod, spec_of(face_name("F2", "top"), kXAxis, 1.0)); }, "has no face"));
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  // The axis across the side in its middle (mitcad#5888): parted there for
  // a turn of less than half, refused for more, naming the overhang.
  const gp_Ax1 upright(gp_Pnt(30.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  CHECK_NEAR(volume_of(*revolve_face(*block, spec_of(side("F2", 1, 0), upright, 1.0))),
             1.0 / 2.0 * (30.0 * 30.0 + 30.0 * 30.0) * 20.0);
  CHECK(throws_with([&] { revolve_face(*block, spec_of(side("F2", 1, 0), upright, 4.0)); },
                    "the face reaches 30\xC2\xA0mm past the revolve axis"));
  const gp_Ax1 through(gp_Pnt(30.0, 20.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  CHECK(throws_with([&] { revolve_face(*block, spec_of(end_cap("F2", 1), through, 1.0)); },
                    "passes through face"));
  CHECK(throws_with([&] { revolve_face(*block, spec_of(side("F2", 1, 0), kXAxis, 0.0)); },
                    "must be greater than zero"));
}

// A block's top turned about an upright axis (mitcad#6472): beside the
// block, along the upright edge at the top's own corner (an easy pick, where
// the axis meets the face's rim) and along one in the middle of a side. The
// top turns within its own plane and sweeps nothing: refused by an angle, to
// two sides, a full turn and up to an object, with the axis either way up.
// One that leans sweeps a solid and is made.
void test_axis_square_to_the_face() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const std::string top = end_cap("F2", 1);
  const char* const refused = "the revolve axis is square to the face";
  for (const gp_Pnt& at : {gp_Pnt(-10.0, 0.0, 0.0), gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(30.0, 0.0, 0.0)}) {
    for (const double up : {1.0, -1.0}) {
      const gp_Ax1 axis(at, gp_Dir(0.0, 0.0, up));
      CHECK(throws_with([&] { revolve_face(*block, spec_of(top, axis, kPi / 2.0)); }, refused));
      CHECK(throws_with([&] { revolve_face(*block, spec_of(top, axis, 2.0 * kPi)); }, refused));
    }
  }
  const gp_Ax1 beside(gp_Pnt(-10.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  FaceRevolveSpec two = spec_of(top, beside, kPi / 2.0);
  two.angle2 = kPi / 4.0;
  CHECK(throws_with([&] { revolve_face(*block, two); }, refused));
  FaceRevolveSpec up_to = spec_of(top, beside, 0.0);
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(-10.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0));
  up_to.target = plane;
  CHECK(throws_with([&] { revolve_face(*block, up_to); }, refused));
  // Leaning by a fifth of a radian: the turn times the face's first moment
  // about the line x = -10, by the part of the axis along the face.
  const double lean = 0.2;
  const gp_Ax1 leaning(gp_Pnt(-10.0, 0.0, 20.0), gp_Dir(0.0, std::sin(lean), std::cos(lean)));
  const double swept = 0.5 * std::sin(lean) * 60.0 * 40.0 * (30.0 + 10.0);
  CHECK_NEAR_TOL(volume_of(*revolve_face(*block, spec_of(top, leaning, 0.5))), swept, 1e-4);
}

// Up to an object (mitcad#5751).

// The upper piece of a split tube turned by `angle` about the line through
// (0, 0, 70) along X (Move's rotation of the reported design).
ShapePtr turned_about_split_edge(const Shape& shape, double angle) {
  Affine map;
  const double c = std::cos(angle);
  const double s = std::sin(angle);
  map.linear = {{{1.0, 0.0, 0.0}, {0.0, c, -s}, {0.0, s, c}}};
  map.translation = {0.0, 70.0 * s, 70.0 * (1.0 - c)};
  return move_shape(shape, map);
}

// The reported case (MitCad Cloud report #2202): a hollow rectangular tube
// (60 x 64 outside, 36 x 42 inside from (12, 12)) split at z = 70, its
// upper piece turned by 37 degrees about the split face's edge on the X
// axis line at z = 70, the lower piece's split face (which touches the
// axis along that edge) turned up to the upper piece's facing end: the
// wedge between them, the same solid as the face turned by the angle
// itself (Pappus: the angle times the face's first moment about the
// axis), its far cap on the upper piece's end. The same at 30 degrees, up
// to the end's plane continued past its edges and up to the upper piece as
// a body. The bodies stay as they were.
void test_split_tube_up_to_the_turned_end() {
  Region ring = rectangle(1, 0, 0, 60, 64);
  ring.loops.push_back(rectangle(5, 12, 12, 36, 42).loops.front());
  const ShapePtr lower = extrude("F2", {ring}, 0, 70);
  const ShapePtr upright = extrude("F4", {ring}, 70, 130);
  const std::string face = end_cap("F2", 1);
  const std::string end = face_name("F3", "end", face);
  const gp_Ax1 axis(gp_Pnt(0.0, 0.0, 70.0), gp_Dir(1.0, 0.0, 0.0));
  // The face's first moment about the axis (its distance from it is y).
  const double moment = 60.0 * 64.0 * 32.0 - 36.0 * 42.0 * 33.0;
  const double centre = moment / (60.0 * 64.0 - 36.0 * 42.0);
  for (const double degrees : {37.0, 30.0}) {
    const double angle = degrees * kPi / 180.0;
    const ShapePtr upper = turned_about_split_edge(*upright, angle);
    FaceRevolveSpec spec = spec_of(face, axis, 0.0);
    Target facing;
    facing.kind = Target::Kind::Face;
    facing.body = upper;
    facing.face = start_cap("F4", 1);
    spec.target = facing;
    const ShapePtr bend = revolve_face(*lower, spec);
    CHECK(BRepCheck_Analyzer(bend->occt()).IsValid());
    CHECK_NEAR(volume_of(*bend), angle * moment);
    CHECK(faces_named(*bend, face_name("F3", "start", face)) == 1);
    CHECK(faces_named(*bend, end) == 1);
    CHECK(face_middle(*bend, end).Distance(gp_Pnt(30.0, centre * std::cos(angle),
                                                   70.0 + centre * std::sin(angle))) < 1e-6);
    CHECK(faces_named(*bend, face_name("F3", "unreached", face)) == 0);
    // The angle control: the same solid.
    const ShapePtr by_angle = revolve_face(*lower, spec_of(face, axis, angle));
    CHECK_NEAR(volume_of(*by_angle), volume_of(*bend));
    // Up to the upper piece as a body: its first face reached is that end.
    Target body;
    body.kind = Target::Kind::Body;
    body.body = upper;
    spec.target = body;
    CHECK_NEAR(volume_of(*revolve_face(*lower, spec)), angle * moment);
  }
  CHECK_NEAR(volume_of(*lower), (60.0 * 64.0 - 36.0 * 42.0) * 70.0);
}

// The block's side at y = 0 (touching the X axis along its edge) turned
// about the X axis (from +z towards -y) up to the plane through the axis at
// 60 degrees: a sixth of the cylinder of radius 20. About the line at
// z = -5 up to a block below z = -5, as a body, as its top face and as the
// top's plane: a quarter of the ring of radii 5 and 25 each time. Up to a
// plane the turn never reaches and a block beside it: refused in words, as
// are a second angle and an offset with a target.
void test_up_to_plane_face_and_body() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const std::string face = side("F2", 1, 0);
  const double a = kPi / 3.0;
  FaceRevolveSpec spec = spec_of(face, kXAxis, 0.0);
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, -std::cos(a), -std::sin(a)));
  spec.target = plane;
  const ShapePtr sixth = revolve_face(*block, spec);
  CHECK(BRepCheck_Analyzer(sixth->occt()).IsValid());
  CHECK_NEAR(volume_of(*sixth), kPi / 6.0 * 20.0 * 20.0 * 60.0);
  CHECK(face_middle(*sixth, face_name("F3", "end", face))
            .Distance(gp_Pnt(30.0, -10.0 * std::sin(a), 10.0 * std::cos(a))) < 1e-6);

  const gp_Ax1 lower(gp_Pnt(0.0, 0.0, -5.0), gp_Dir(1.0, 0.0, 0.0));
  const ShapePtr below = extrude("F5", {rectangle(1, -10, -40, 80, 38)}, -30, -5);
  const double quarter = kPi / 4.0 * (25.0 * 25.0 - 5.0 * 5.0) * 60.0;
  FaceRevolveSpec down = spec_of(face, lower, 0.0);
  Target body;
  body.kind = Target::Kind::Body;
  body.body = below;
  down.target = body;
  CHECK_NEAR(volume_of(*revolve_face(*block, down)), quarter);
  Target top;
  top.kind = Target::Kind::Face;
  top.body = below;
  top.face = end_cap("F5", 1);
  down.target = top;
  CHECK_NEAR(volume_of(*revolve_face(*block, down)), quarter);
  Target top_plane;
  top_plane.plane = gp_Pln(gp_Pnt(0.0, 0.0, -5.0), gp_Dir(0.0, 0.0, 1.0));
  down.target = top_plane;
  CHECK_NEAR(volume_of(*revolve_face(*block, down)), quarter);

  // Never reached: a plane far above, a block far beside the turn.
  Target far_plane;
  far_plane.plane = gp_Pln(gp_Pnt(0.0, 0.0, 100.0), gp_Dir(0.0, 0.0, 1.0));
  down.target = far_plane;
  CHECK(throws_with([&] { revolve_face(*block, down); }, "does not cut across the whole profile"));
  Target beside;
  beside.kind = Target::Kind::Body;
  beside.body = extrude("F6", {rectangle(1, 200, 0, 20, 20)}, 0, 20);
  down.target = beside;
  CHECK(throws_with([&] { revolve_face(*block, down); }, "does not cut across the whole profile"));

  down.target = top;
  down.target->offset = 1.0;
  CHECK(throws_with([&] { revolve_face(*block, down); }, "one side and no offset"));
  down.target->offset = 0.0;
  down.angle2 = 0.5;
  CHECK(throws_with([&] { revolve_face(*block, down); }, "one side and no offset"));
  CHECK(block->face_count() == 6);
}

// A face across the axis (mitcad#5888, MitCad Cloud report #2269: a split
// channel whose outer wall leans a little past the edge its piece turns
// about).

// The shape turned by `angle` about the line through (0, 0, z) along X.
ShapePtr turned_about_x(const Shape& shape, double angle, double z) {
  Affine map;
  const double c = std::cos(angle);
  const double s = std::sin(angle);
  map.linear = {{{1.0, 0.0, 0.0}, {0.0, c, -s}, {0.0, s, c}}};
  map.translation = {0.0, z * s, z * (1.0 - c)};
  return move_shape(shape, map);
}

// The block's side at y = 0 (z from 0 to 20) about the line z = 5 along X,
// which crosses it, 15 mm of the face on one side and 5 on the other: each
// part turns on its own side, so a quarter turn is a quarter of the
// cylinder of radius 15 and one of radius 5, 60 long, as two sides
// (a quarter and an eighth) are; a full turn and half a turn are refused,
// naming the overhang. Up to the plane through the axis at 60 degrees
// (from +z towards -y), which each part reaches after 60 degrees on its
// own side: a sixth of each cylinder. Up to a plate whose face lies on the
// ray at 200 degrees: the part below the axis reaches it after 20 degrees,
// the one above only after 200, where the parts would overlap: refused.
void test_face_across_the_axis() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const std::string face = side("F2", 1, 0);
  const gp_Ax1 axis(gp_Pnt(0.0, 0.0, 5.0), gp_Dir(1.0, 0.0, 0.0));
  const double squares = 15.0 * 15.0 + 5.0 * 5.0;
  double x0, y0, z0, x1, y1, z1;

  const ShapePtr quarter = revolve_face(*block, spec_of(face, axis, kPi / 2.0));
  CHECK(BRepCheck_Analyzer(quarter->occt()).IsValid());
  CHECK_NEAR(volume_of(*quarter), kPi / 4.0 * squares * 60.0);
  // From +z towards -y above the axis, from -z towards +y below it.
  bounds(quarter->occt(), x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(y0, -15.0, 1e-7);
  CHECK_NEAR_TOL(y1, 5.0, 1e-7);
  CHECK_NEAR_TOL(z0, 0.0, 1e-7);
  CHECK_NEAR_TOL(z1, 20.0, 1e-7);
  // The caps of the two parts meet only along the axis line, where four
  // faces meet: each cap is two pieces of its name (#0, #1), which
  // find_faces gives together.
  CHECK(!quarter->find_faces(face_name("F3", "start", face)).empty());
  CHECK(!quarter->find_faces(face_name("F3", "end", face)).empty());
  FaceRevolveSpec two = spec_of(face, axis, kPi / 2.0);
  two.angle2 = kPi / 4.0;
  CHECK_NEAR(volume_of(*revolve_face(*block, two)), 3.0 * kPi / 8.0 * squares * 60.0);
  CHECK(throws_with([&] { revolve_face(*block, spec_of(face, axis, 2.0 * kPi)); },
                    "the face reaches 5\xC2\xA0mm past the revolve axis; it can only turn less than half a turn"));
  CHECK(throws_with([&] { revolve_face(*block, spec_of(face, axis, kPi)); },
                    "the face reaches 5\xC2\xA0mm past the revolve axis"));
  two.angle1 = 3.0 * kPi / 4.0;
  CHECK(throws_with([&] { revolve_face(*block, two); }, "the face reaches 5\xC2\xA0mm past the revolve axis"));

  // Up to the plane through the axis at 60 degrees.
  const double a = kPi / 3.0;
  FaceRevolveSpec up_to = spec_of(face, axis, 0.0);
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0.0, 0.0, 5.0), gp_Dir(0.0, -std::cos(a), -std::sin(a)));
  up_to.target = plane;
  const ShapePtr sixth = revolve_face(*block, up_to);
  CHECK(BRepCheck_Analyzer(sixth->occt()).IsValid());
  CHECK_NEAR(volume_of(*sixth), kPi / 6.0 * squares * 60.0);
  CHECK(sixth->find_faces(face_name("F3", "unreached", face)).empty());
  CHECK_NEAR(volume_of(*revolve_face(*block, spec_of(face, axis, a))), volume_of(*sixth));

  // Up to the plate x in [-10, 70], y in [-1, 0], z from the axis to 35,
  // turned 200 degrees about the axis.
  Target plate;
  plate.kind = Target::Kind::Body;
  plate.body = turned_about_x(*extrude("F6", {rectangle(1, -10, -1, 80, 1)}, 5, 35), 200.0 * kPi / 180.0, 5.0);
  up_to.target = plate;
  CHECK(throws_with([&] { revolve_face(*block, up_to); },
                    "the face reaches 5\xC2\xA0mm past the revolve axis, and the turn up to the object is half a turn"));
  CHECK(block->face_count() == 6);
}

// The reported case in short (MitCad Cloud report #2269): a 60 x 41 block
// from y = -1 to 40, split at z = 70, its upper piece turned by 23 or 30
// degrees about the line through (0, 0, 70) along X, which crosses the
// split faces 1 mm from their edge at y = -1. The lower piece's split face
// turned up to the upper piece's facing end: the parts on each side of
// the axis reach it after the same angle, the wedge of both (the angle
// times the sum of the parts' squared reaches over two, times 60); the
// angle control gives the same solid. The bodies stay as they were.
void test_split_block_across_the_axis() {
  const Region outline = rectangle(1, 0, -1, 60, 41);
  const ShapePtr lower = extrude("F2", {outline}, 0, 70);
  const ShapePtr upright = extrude("F4", {outline}, 70, 130);
  const std::string face = end_cap("F2", 1);
  const gp_Ax1 axis(gp_Pnt(0.0, 0.0, 70.0), gp_Dir(1.0, 0.0, 0.0));
  for (const double degrees : {23.0, 30.0}) {
    const double angle = degrees * kPi / 180.0;
    const double wedge = angle / 2.0 * (40.0 * 40.0 + 1.0 * 1.0) * 60.0;
    FaceRevolveSpec spec = spec_of(face, axis, 0.0);
    Target facing;
    facing.kind = Target::Kind::Face;
    facing.body = turned_about_x(*upright, angle, 70.0);
    facing.face = start_cap("F4", 1);
    spec.target = facing;
    const ShapePtr bend = revolve_face(*lower, spec);
    CHECK(BRepCheck_Analyzer(bend->occt()).IsValid());
    CHECK_NEAR(volume_of(*bend), wedge);
    // (Caps in pieces at the axis line, as above.)
    CHECK(!bend->find_faces(face_name("F3", "start", face)).empty());
    CHECK(!bend->find_faces(face_name("F3", "end", face)).empty());
    CHECK(bend->find_faces(face_name("F3", "unreached", face)).empty());
    const ShapePtr by_angle = revolve_face(*lower, spec_of(face, axis, angle));
    CHECK(BRepCheck_Analyzer(by_angle->occt()).IsValid());
    CHECK_NEAR(volume_of(*by_angle), wedge);
  }
  CHECK_NEAR(volume_of(*lower), 60.0 * 41.0 * 70.0);
}

} // namespace

void face_revolve_tests() {
  guarded("test_block_side_turned", test_block_side_turned);
  guarded("test_annular_face_keeps_its_hole", test_annular_face_keeps_its_hole);
  guarded("test_refusals", test_refusals);
  guarded("test_axis_square_to_the_face", test_axis_square_to_the_face);
  guarded("test_split_tube_up_to_the_turned_end", test_split_tube_up_to_the_turned_end);
  guarded("test_up_to_plane_face_and_body", test_up_to_plane_face_and_body);
  guarded("test_face_across_the_axis", test_face_across_the_axis);
  guarded("test_split_block_across_the_axis", test_split_block_across_the_axis);
}

} // namespace test
