// SPDX-License-Identifier: MIT
// Move Parting Line (mitcad#5972, MitCad Cloud report #2298): a draft about
// a fixed plane whose faces keep their size at their far end and lean out
// towards the plane, instead of keeping it at the plane.
//
// On an 88 x 88 x 12 mm block (x and y from -44 to 44, z from 0 to 12) its
// sides at x = +-44 are drafted 3 degrees about the XZ plane (y = 0, the
// pull along +Y):
//
// - Symmetric without the option, as before: the sides stay at +-44 at
//   y = 0 and narrow to +-(44 - 44 tan 3) at y = +-44.
// - Symmetric with it: +-44 at y = +-44 and +-(44 + 44 tan 3) = +-46.306 at
//   y = 0, the reporter's hand-drawn outline (corners at x = +-44, y = +-44
//   and points at x = +-46.30594228845 on the X axis); one valid solid, no
//   step face.
// - Two Sides, 3 and 5 degrees: each side keeps +-44 at its far end; at
//   y = 0 the pull side reaches +-(44 + 44 tan 3), the other +-(44 + 44
//   tan 5): a step face `<feature>:step` in the plane between them.
// - Symmetric about the plane y = 10 (unequal lengths, 34 and 54 mm): a
//   step at y = 10, each side at +-44 at its far end.
// - One Side: about the far end along the pull direction, y = 44: +-44
//   there, +-(44 + 88 tan 3) at y = -44.
// - The option with fixed edges is refused in words.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const double kAngle = 3.0 * kPi / 180.0;
const double kAngle2 = 5.0 * kPi / 180.0;
const double kHalf = 44.0;
const double kHeight = 12.0;
// mm: where a corner is.
const double kAt = 1e-6;

ShapePtr block() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(-kHalf, -kHalf, 0.0);
  spec.kind = PrimitiveKind::Box;
  spec.a = 2.0 * kHalf;
  spec.b = 2.0 * kHalf;
  spec.c = kHeight;
  return primitive(spec);
}

// The block's sides at x = +-44 (side1 out along +X, side3 along -X)
// drafted about the plane y = `at` (normal +Y, the pull direction).
DraftSpec sides_spec(double at = 0.0) {
  DraftSpec spec;
  spec.faces = {"F1:side1", "F1:side3"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, at, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  spec.angle = kAngle;
  return spec;
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The largest |x| of the body's corners at y = `y`, or -1 where none is.
double half_width_at(const Shape& shape, double y) {
  double widest = -1.0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    if (std::abs(p.Y() - y) <= kAt) {
      widest = std::max(widest, std::abs(p.X()));
    }
  }
  return widest;
}

// The faces named `<feature>:step`, pieces too.
std::vector<int> steps(const Shape& shape, const std::string& feature) {
  const std::string step = feature + ":step";
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      if (name.compare(0, step.size(), step) == 0) {
        found.push_back(i);
        break;
      }
    }
  }
  return found;
}

// Each step face lies in the plane y = `y`.
void check_steps_in_plane(const Shape& shape, const std::vector<int>& found, double y) {
  for (const int f : found) {
    const BRepAdaptor_Surface surface(shape.face(f));
    CHECK(surface.GetType() == GeomAbs_Plane);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    CHECK_NEAR_TOL(std::abs(plane.Axis().Direction().Y()), 1.0, 1e-9);
    CHECK(std::abs(plane.Location().Y() - y) <= kAt);
  }
}

void check_body(const Shape& shape) {
  CHECK(BRepCheck_Analyzer(shape.occt()).IsValid());
  CHECK(solid_count(shape) == 1);
}

void test_symmetric_as_before() {
  const ShapePtr body = block();
  DraftSpec spec = sides_spec();
  spec.angle2 = kAngle;
  const ShapePtr result = draft("F9", *body, spec);
  check_body(*result);
  CHECK_NEAR_TOL(half_width_at(*result, 0.0), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, kHalf), kHalf - kHalf * std::tan(kAngle), 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, -kHalf), kHalf - kHalf * std::tan(kAngle), 1e-9);
  CHECK_NEAR_TOL(volume(*result), kHeight * (4.0 * kHalf * kHalf - 2.0 * kHalf * kHalf * std::tan(kAngle)), 1e-9);
}

void test_symmetric_keeps_the_far_ends() {
  const ShapePtr body = block();
  DraftSpec spec = sides_spec();
  spec.angle2 = kAngle;
  spec.move_parting_line = true;
  const ShapePtr result = draft("F9", *body, spec);
  check_body(*result);
  CHECK_NEAR_TOL(half_width_at(*result, kHalf), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, -kHalf), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, 0.0), kHalf + kHalf * std::tan(kAngle), 1e-9);
  // The reporter's hand-drawn outline: its points on the X axis.
  CHECK(std::abs(half_width_at(*result, 0.0) - 46.30594228845385) <= kAt);
  CHECK_NEAR_TOL(volume(*result), kHeight * (4.0 * kHalf * kHalf + 2.0 * kHalf * kHalf * std::tan(kAngle)), 1e-9);
  // The sides grew alike: they meet at the plane, no step.
  CHECK(steps(*result, "F9").empty());
  CHECK(!result->find_faces("F1:side1#0").empty());
  CHECK(!result->find_faces("F1:side1#1").empty());
  CHECK(!result->find_faces("F1:top").empty());
}

void test_two_sides_meet_with_a_step() {
  const ShapePtr body = block();
  DraftSpec spec = sides_spec();
  spec.angle2 = kAngle2;
  spec.move_parting_line = true;
  const ShapePtr result = draft("F9", *body, spec);
  check_body(*result);
  CHECK_NEAR_TOL(half_width_at(*result, kHalf), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, -kHalf), kHalf, 1e-9);
  // At y = 0 the wider side's corners: the other side's at 5 degrees.
  CHECK_NEAR_TOL(half_width_at(*result, 0.0), kHalf + kHalf * std::tan(kAngle2), 1e-9);
  const double grown = kHalf * kHalf * (std::tan(kAngle) + std::tan(kAngle2));
  CHECK_NEAR_TOL(volume(*result), kHeight * (4.0 * kHalf * kHalf + grown), 1e-9);
  const std::vector<int> found = steps(*result, "F9");
  CHECK(!found.empty());
  check_steps_in_plane(*result, found, 0.0);
  // The step's corners: both sides' widths at the plane.
  bool narrow = false;
  for (TopExp_Explorer it(result->occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    narrow = narrow || (std::abs(p.Y()) <= kAt && std::abs(std::abs(p.X()) - (kHalf + kHalf * std::tan(kAngle))) <= kAt);
  }
  CHECK(narrow);
}

void test_unequal_lengths_meet_with_a_step() {
  const ShapePtr body = block();
  const double at = 10.0;
  DraftSpec spec = sides_spec(at);
  spec.angle2 = kAngle;
  spec.move_parting_line = true;
  const ShapePtr result = draft("F9", *body, spec);
  check_body(*result);
  CHECK_NEAR_TOL(half_width_at(*result, kHalf), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, -kHalf), kHalf, 1e-9);
  // 54 mm below the plane, 34 above it.
  CHECK_NEAR_TOL(half_width_at(*result, at), kHalf + (kHalf + at) * std::tan(kAngle), 1e-9);
  const double grown = ((kHalf - at) * (kHalf - at) + (kHalf + at) * (kHalf + at)) * std::tan(kAngle);
  CHECK_NEAR_TOL(volume(*result), kHeight * (4.0 * kHalf * kHalf + grown), 1e-9);
  const std::vector<int> found = steps(*result, "F9");
  CHECK(!found.empty());
  check_steps_in_plane(*result, found, at);
}

void test_one_side_about_the_far_end_along_the_pull() {
  const ShapePtr body = block();
  DraftSpec spec = sides_spec();
  spec.move_parting_line = true;
  const ShapePtr result = draft("F9", *body, spec);
  check_body(*result);
  CHECK_NEAR_TOL(half_width_at(*result, kHalf), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*result, -kHalf), kHalf + 2.0 * kHalf * std::tan(kAngle), 1e-9);
  CHECK_NEAR_TOL(volume(*result), kHeight * (4.0 * kHalf * kHalf + 4.0 * kHalf * kHalf * std::tan(kAngle)), 1e-9);
  CHECK(steps(*result, "F9").empty());
  CHECK(!result->find_faces("F1:side1").empty());
  CHECK(!result->find_faces("F1:side3").empty());
  // Flipped, about the far end along -Y: +-44 at y = -44.
  spec.flip = true;
  const ShapePtr flipped = draft("F9", *body, spec);
  check_body(*flipped);
  CHECK_NEAR_TOL(half_width_at(*flipped, -kHalf), kHalf, 1e-9);
  CHECK_NEAR_TOL(half_width_at(*flipped, kHalf), kHalf + 2.0 * kHalf * std::tan(kAngle), 1e-9);
}

void test_refused_with_fixed_edges() {
  const ShapePtr body = block();
  DraftSpec spec = sides_spec();
  spec.faces = {"F1:side1"};
  spec.fixed_edges = {"E{F1:side1|F1:bottom}"};
  spec.move_parting_line = true;
  bool refused = false;
  try {
    draft("F9", *body, spec);
  } catch (const std::invalid_argument& error) {
    refused = std::string(error.what()).find("cannot move the parting line") != std::string::npos;
    if (!refused) {
      std::printf("  refused otherwise: %s\n", error.what());
    }
  }
  CHECK(refused);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_move_parting_line) {
  test::guarded("symmetric as before", test::test_symmetric_as_before);
  test::guarded("symmetric keeps the far ends", test::test_symmetric_keeps_the_far_ends);
  test::guarded("two sides meet with a step", test::test_two_sides_meet_with_a_step);
  test::guarded("unequal lengths meet with a step", test::test_unequal_lengths_meet_with_a_step);
  test::guarded("one side about the far end along the pull", test::test_one_side_about_the_far_end_along_the_pull);
  test::guarded("refused with fixed edges", test::test_refused_with_fixed_edges);
  if (test::failures == 0) {
    std::puts("test_draft_move_parting_line: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
