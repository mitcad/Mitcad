// SPDX-License-Identifier: MIT
// A draft about a sloped face of an extruded outline (mitcad#3597), on the
// reported arm rebuilt from its description: an outline of a base 70 wide
// at y = 0 and two straight sides tangent to a tip arc of radius 14.5 about
// (0, 60), extruded 55 up and split by the plane z = 50 - y tan 15 (Split
// Body); its sides drafted 7 degrees about the lower piece's sloped top
// (the pull from that face into the material, 15 degrees off the
// extrusion). The tip is a cylinder whose axis runs 15 degrees off the pull
// direction: the tangent chain took it for a rounding and tried to take it
// away, and the kernel's draft could not tilt it (with the tangent chain
// off it refused without saying why). With port patch 3597 it is a side of
// the wall, drafted from its section by the sloped top as the straight
// sides are, and both sides match.
//
// The volumes, x bounds and side areas expected here are those of OCCT's
// own draft command on the same bodies in the OCCT lab with the patch
// (case 3597-draft-sides-about-a-sloped-top, six significant digits).
//
// Controls: the same sides drafted about the bottom and about the uncut
// prism's flat top (the pull along the extrusion, as before); the arm made
// as a block's common part with the prism, drafted about the block's bottom
// face; and the sloped pocket: the arm's part above the slope cut out of a
// block, its four walls drafted about the sloped floor. Refusals in words:
// a rod lying across the pull direction, a cone whose axis runs 15 degrees
// off it.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/tool.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const double kSlope = 15.0 * kPi / 180.0;
const double kAngle = 7.0 * kPi / 180.0;

// The arm's outline, moved `dy` along y: base c1, right side c2, tip arc c3,
// left side c4.
Region outline(double dy) {
  const double r = 14.5;
  const gp_Pnt2d centre(0.0, 60.0 + dy);
  const double d = std::hypot(35.0, 60.0);
  const double a1 = std::atan2(-60.0, 35.0) + std::acos(r / d);
  const double a2 = kPi - a1;
  const gp_Pnt2d right(centre.X() + r * std::cos(a1), centre.Y() + r * std::sin(a1));
  const gp_Pnt2d left(-right.X(), right.Y());
  const auto line = [](const std::string& name, const gp_Pnt2d& from, const gp_Pnt2d& to) {
    Segment s;
    s.name = name;
    s.kind = SegmentKind::Line;
    s.start = from;
    s.end = to;
    return s;
  };
  Segment tip;
  tip.name = "c3";
  tip.kind = SegmentKind::Arc;
  tip.center = centre;
  tip.radius = r;
  tip.start_angle = a1;
  tip.end_angle = a2;
  Region region;
  region.name = "r{arm}";
  region.loops.push_back(Loop{{line("c1", gp_Pnt2d(-35.0, dy), gp_Pnt2d(35.0, dy)),
                               line("c2", gp_Pnt2d(35.0, dy), right), tip, line("c4", left, gp_Pnt2d(-35.0, dy))}});
  return region;
}

ShapePtr arm(double dy = 0.0) {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {outline(dy)};
  spec.start = 0.0;
  spec.end = 55.0;
  return extrude(spec);
}

// The plane z = 50 - (y - dy) tan 15, its normal up the slope's outside.
gp_Pln slope(double dy = 0.0) {
  return gp_Pln(gp_Pnt(0.0, dy, 50.0), gp_Dir(0.0, std::sin(kSlope), std::cos(kSlope)));
}

// The arm's pieces below and above the sloped plane (Split Body, F3).
std::vector<ShapePtr> split_arm(double dy = 0.0) {
  const std::vector<ShapePtr> pieces = split_body("F3", *arm(dy), Tool::of_plane(slope(dy)));
  CHECK(pieces.size() == 2);
  return pieces;
}

double area_of(const Shape& shape, const std::string& name) {
  const std::vector<int> faces = shape.find_faces(name);
  CHECK(faces.size() == 1);
  if (faces.size() != 1) {
    return 0.0;
  }
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.face(faces.front()), props);
  return props.Mass();
}

std::pair<double, double> x_bounds(const Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape.occt(), box, false, false);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {x0, x1};
}

// The draft, or null with its error in `error`.
ShapePtr drafted(const ShapePtr& body, const std::vector<std::string>& faces, const std::string& plane,
                 double angle, bool tangent_chain, std::string* error = nullptr) {
  DraftSpec spec;
  spec.faces = faces;
  spec.plane = Tool::of_face(body, plane);
  spec.angle = angle;
  spec.tangent_chain = tangent_chain;
  try {
    return draft("F4", *body, spec);
  } catch (const std::exception& e) {
    std::printf("draft refused: %s\n", e.what());
    if (error != nullptr) {
      *error = e.what();
    }
    return nullptr;
  }
}

// A valid single solid of the volume, its x bounds symmetric at `x`, its
// straight sides of `side` each.
void check_symmetric(const ShapePtr& made, double volume, double x, double side) {
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  const double v = mass_properties(*made).volume;
  std::printf("volume %.3f (expected %.0f)\n", v, volume);
  CHECK_NEAR_TOL(v, volume, 1.0);
  const auto [x0, x1] = x_bounds(*made);
  std::printf("x %.4f .. %.4f\n", x0, x1);
  CHECK_NEAR_TOL(x0, -x, 1e-3);
  CHECK_NEAR_TOL(x1, x, 1e-3);
  const double right = area_of(*made, "F2:side(c2)");
  const double left = area_of(*made, "F2:side(c4)");
  std::printf("sides %.4f %.4f\n", right, left);
  CHECK_NEAR_TOL(right, side, 0.01);
  CHECK_NEAR_TOL(left, right, 1e-6 * side);
}

// Whether the tip, drafted about a plane its axis does not run square to,
// is no cylinder any more (the side drafted from its section).
bool tip_drafted(const Shape& made) {
  const std::vector<int> tip = made.find_faces("F2:side(c3)");
  return tip.size() == 1 && BRepAdaptor_Surface(made.face(tip.front()), false).GetType() != GeomAbs_Cylinder;
}

// The person's text of an error: the message before its places' line.
std::string said(const std::string& error) { return error.substr(0, error.find(kPlacedTail)); }

// Case B: both straight sides selected, the tangent chain on.
void test_sides_with_the_tangent_chain() {
  const ShapePtr body = split_arm().front();
  const ShapePtr made = drafted(body, {"F2:side(c2)", "F2:side(c4)"}, "F3:split", kAngle, true);
  check_symmetric(made, 112786, 35.0, 2646.83);
  CHECK(made && tip_drafted(*made));
  // Outward: the sides widen toward the bottom.
  check_symmetric(drafted(body, {"F2:side(c2)", "F2:side(c4)"}, "F3:split", -kAngle, true), 143680, 37.111,
                  2691.91);
  // One side takes the chain along, the other side too.
  check_symmetric(drafted(body, {"F2:side(c2)"}, "F3:split", kAngle, true), 112786, 35.0, 2646.83);
}

// Case A: the tangent chain off, the sides and the tip selected; one side
// alone is refused in words (the kernel drafts the whole chain).
void test_sides_and_tip_selected() {
  const ShapePtr body = split_arm().front();
  const ShapePtr made = drafted(body, {"F2:side(c2)", "F2:side(c4)", "F2:side(c3)"}, "F3:split", kAngle, false);
  check_symmetric(made, 112786, 35.0, 2646.83);
  CHECK(made && tip_drafted(*made));
  std::string error;
  CHECK(drafted(body, {"F2:side(c2)"}, "F3:split", kAngle, false, &error) == nullptr);
  CHECK(said(error).find("is tangent to a drafted face") != std::string::npos);
  CHECK(said(error).find("F2:") == std::string::npos);
  CHECK(error.find("\"places\":[{\"kind\":\"face\"") != std::string::npos);
}

// The controls: about the bottom and about the uncut prism's flat top, the
// pull along the extrusion; the tip stays a cylinder's draft (a cone).
void test_controls_along_the_extrusion() {
  const ShapePtr body = split_arm().front();
  const ShapePtr xy = drafted(body, {"F2:side(c2)", "F2:side(c4)"}, "F2:start(r{arm})", kAngle, true);
  check_symmetric(xy, 124047, 35.0, 2808.40);
  const ShapePtr whole = arm();
  check_symmetric(drafted(whole, {"F2:side(c2)", "F2:side(c4)"}, "F2:start(r{arm})", kAngle, true), 153508, 35.0,
                  3702.77);
  const ShapePtr flat = drafted(whole, {"F2:side(c2)", "F2:side(c4)"}, "F2:end(r{arm})", kAngle, true);
  check_symmetric(flat, 153508, 35.0, 3702.77);
  if (flat) {
    const std::vector<int> tip = flat->find_faces("F2:side(c3)");
    CHECK(tip.size() == 1 && BRepAdaptor_Surface(flat->face(tip.front()), false).GetType() == GeomAbs_Cone);
  }
}

// The arm as a block's common part with the prism: its top and bottom are
// the block's faces; drafted about the block's bottom.
void test_arm_cut_from_a_block() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(-50.0, -10.0, 0.0);
  spec.a = 100.0;
  spec.b = 100.0;
  spec.c = 55.0;
  const ShapePtr block = primitive(spec);
  const ShapePtr prism = arm();
  const BooleanResult common = boolean(BooleanOp::Intersect, {block.get()}, *prism);
  CHECK(common.pieces.size() == 1);
  if (common.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = common.pieces.front().shape;
  CHECK(body->find_faces("F1:bottom").size() == 1);
  check_symmetric(drafted(body, {"F2:side(c2)", "F2:side(c4)"}, "F1:bottom", kAngle, true), 153508, 35.0,
                  3702.77);
}

// The sloped pocket: the arm's part above the slope (moved 10 along y) cut
// out of a block 100 x 140 x 55, its four walls drafted about the floor.
void test_sloped_pocket() {
  const ShapePtr upper = split_arm(10.0).back();
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(-50.0, -10.0, 0.0);
  spec.a = 100.0;
  spec.b = 140.0;
  spec.c = 55.0;
  const ShapePtr block = primitive(spec);
  const BooleanResult cut = boolean(BooleanOp::Cut, {block.get()}, *upper);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const ShapePtr pocket = cut.pieces.front().shape;
  const std::vector<std::string> walls = {"F2:side(c1)", "F2:side(c2)", "F2:side(c3)", "F2:side(c4)"};
  const std::pair<double, double> cases[] = {{kAngle, 726474.0}, {-kAngle, 719538.0}};
  for (const auto& [angle, volume] : cases) {
    const ShapePtr made = drafted(pocket, walls, "F3:split", angle, true);
    CHECK(made != nullptr);
    if (!made) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
    const double v = mass_properties(*made).volume;
    std::printf("pocket volume %.3f (expected %.0f)\n", v, volume);
    CHECK_NEAR_TOL(v, volume, 1.0);
    const double right = area_of(*made, "F2:side(c2)");
    CHECK_NEAR_TOL(area_of(*made, "F2:side(c4)"), right, 1e-6 * right);
  }
}

// Faces the draft cannot tilt are refused in words, the face as the place.
void test_refusals_in_words() {
  // A rod of radius 5, 40 long, lying along x: its side runs across the
  // pull direction (up).
  PrimitiveSpec rod;
  rod.feature = "F1";
  rod.kind = PrimitiveKind::Cylinder;
  rod.frame.origin = gp_Pnt(0.0, 0.0, 10.0);
  rod.frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  rod.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  rod.a = 5.0;
  rod.c = 40.0;
  const ShapePtr lying = primitive(rod);
  DraftSpec spec;
  spec.faces = {"F1:side0"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 0.0, 1.0)));
  spec.angle = kAngle;
  std::string error;
  try {
    draft("F2", *lying, spec);
  } catch (const std::exception& e) {
    error = e.what();
  }
  std::printf("rod: %s\n", error.c_str());
  CHECK(said(error).find("a cylinder whose axis runs 90 degrees off the pull direction") != std::string::npos);
  CHECK(said(error).find("a fixed plane square to the cylinder's axis drafts it") != std::string::npos);
  CHECK(said(error).find("F1:") == std::string::npos);
  CHECK(error.find("{\"kind\":\"face\",\"name\":\"F1:side0\"}") != std::string::npos);

  // A cone frustum about z drafted about a plane tilted 15 degrees.
  PrimitiveSpec cone;
  cone.feature = "F1";
  cone.kind = PrimitiveKind::Cone;
  cone.a = 10.0;
  cone.b = 5.0;
  cone.c = 20.0;
  const ShapePtr frustum = primitive(cone);
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, std::sin(kSlope), std::cos(kSlope))));
  error.clear();
  try {
    draft("F2", *frustum, spec);
  } catch (const std::exception& e) {
    error = e.what();
  }
  std::printf("cone: %s\n", error.c_str());
  CHECK(said(error).find("a cone whose axis runs 15 degrees off the pull direction") != std::string::npos);
  CHECK(said(error).find("a fixed plane square to the cone's axis drafts it") != std::string::npos);
  CHECK(error.find("{\"kind\":\"face\",\"name\":\"F1:side0\"}") != std::string::npos);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_about_sloped_top) {
  test::guarded("sides with the tangent chain", test::test_sides_with_the_tangent_chain);
  test::guarded("sides and tip selected", test::test_sides_and_tip_selected);
  test::guarded("controls along the extrusion", test::test_controls_along_the_extrusion);
  test::guarded("arm cut from a block", test::test_arm_cut_from_a_block);
  test::guarded("sloped pocket", test::test_sloped_pocket);
  test::guarded("refusals in words", test::test_refusals_in_words);
  if (test::failures == 0) {
    std::puts("test_draft_about_sloped_top: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
