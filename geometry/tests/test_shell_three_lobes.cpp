// SPDX-License-Identifier: MIT
// A three-lobed body shelled 2 mm inside with its flat end open (mitcad#2699,
// GitHub mitcad/Mitcad#803).
//
// The body (three_lobes.hpp): three domed rods of radius 11, their axes
// 9.352797 from the z axis 120 degrees apart, joined; the flat end at
// z = 35.5 is removed.
//
// As it is, with sharp corners: the three domes meet in a point on the z
// axis, where the inside of the wall would need a corner of the three domes'
// surfaces moved 2 mm in. Those are spheres of radius 9 about centres
// 9.352797 from the axis: they have no point in common, so the inside of the
// wall has no corner to meet in there. The geometry kernel built an open,
// wrong wall (and the cavity none); the shell now fails saying that the
// inside walls of the faces meeting at a corner do not meet there, and that
// the Rounded shell type rounds that corner. With Rounded, the wall is
// built.
//
// After the valleys are rounded with 5 (Fillet2: the three straight valleys
// and the three arcs between the domes, meeting at that point in a corner
// patch), the wall is built both ways. The kernel's wall there had two
// vertices 0.14 micrometres apart where one corner of a face of the inside
// should be, so that two faces' wires did not close and its checker
// rejected the wall; such a gap of at most a micrometre is closed now
// (with_wire_gaps_closed).
//
// Each wall built: one valid closed solid, its volume between 80 % and 100 %
// of the kept faces' area times the wall (the inside is smaller than the
// outside), the inside of the wall named after the feature.

#include <algorithm>
#include <cstdio>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "three_lobes.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using namespace test::three_lobes;

constexpr double kWall = 2.0;

ShellSpec inside_wall(const Shape& body, bool rounded) {
  ShellSpec spec;
  spec.faces = flat_end(body);
  spec.inside = kWall;
  spec.rounded = rounded;
  spec.tangent_chain = true;
  return spec;
}

// The area of the faces of `body` but the flat end.
double kept_area(const Shape& body) {
  const std::vector<std::string> open = flat_end(body);
  double area = 0.0;
  for (int f = 0; f < body.face_count(); ++f) {
    const NameList& names = body.face_names(f);
    if (!names.empty() && std::find(open.begin(), open.end(), names.front()) != open.end()) {
      continue;
    }
    area += area_of(body.face(f));
  }
  return area;
}

void check_wall(const char* label, const Shape& body, bool rounded) {
  const ShellSpec spec = inside_wall(body, rounded);
  CHECK(!spec.faces.empty());
  ShapePtr result;
  try {
    result = shell("F6", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", label, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(closed_solid(result->occt()));
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", label, note.c_str());
  }
  const double wall = volume_of(result->occt());
  const double outside = kept_area(body) * kWall;
  std::printf("%s: wall %.6f, kept area times the wall %.6f\n", label, wall, outside);
  CHECK(wall > 0.8 * outside);
  CHECK(wall < outside);
  CHECK(holds_face_starting(*result, "F6:offset("));
}

void test_sharp_inside_wall_refused_where_the_domes_meet() {
  const Lobes made = lobes();
  CHECK(made.body != nullptr);
  if (!made.body) {
    return;
  }
  const ShellSpec spec = inside_wall(*made.body, false);
  CHECK(!spec.faces.empty());
  try {
    const ShapePtr result = shell("F6", *made.body, spec);
    std::fprintf(stderr, "sharp: the shell was built (%.6f), not refused\n",
                 result ? volume_of(result->occt()) : -1.0);
    CHECK(false);
  } catch (const std::invalid_argument& error) {
    std::fprintf(stderr, "sharp: refused before the offset: %s\n", error.what());
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string said = error_message(error.what());
    std::printf("sharp: %s\n", said.c_str());
    CHECK(said.find("inside walls that do not meet there") != std::string::npos);
    CHECK(said.find("cannot keep that corner sharp") != std::string::npos);
    CHECK(said.find("Rounded shell type") != std::string::npos);
    // (The faces there for agents: the three domes.)
    const std::string all = error.what();
    CHECK(all.find("the corner of faces") != std::string::npos);
  }
}

void test_rounded_inside_wall_of_the_three_lobes() {
  const Lobes made = lobes();
  CHECK(made.body != nullptr);
  if (made.body) {
    check_wall("rounded", *made.body, true);
  }
}

// The body with its six valley edges rounded with 5 (Fillet2), or null.
ShapePtr valleys_rounded(const Shape& body) {
  FilletSet set;
  for (const double degrees : {60.0, 180.0, 300.0}) {
    const std::string line = valley_line(body, degrees);
    const std::string arc = valley_arc(body, degrees);
    CHECK(!line.empty());
    CHECK(!arc.empty());
    if (line.empty() || arc.empty()) {
      return nullptr;
    }
    set.edges.push_back(line);
    set.edges.push_back(arc);
  }
  set.radius = 5.0;
  try {
    ShapePtr rounded = fillet("F5", body, {set});
    CHECK(rounded != nullptr && closed_solid(rounded->occt()));
    return rounded;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the valleys' rounding failed: %s\n", error.what());
    CHECK(false);
  }
  return nullptr;
}

void test_inside_wall_after_the_valleys_rounded() {
  const Lobes made = lobes();
  CHECK(made.body != nullptr);
  if (!made.body) {
    return;
  }
  const ShapePtr rounded = valleys_rounded(*made.body);
  if (!rounded) {
    return;
  }
  check_wall("valleys rounded, sharp", *rounded, false);
  check_wall("valleys rounded, rounded", *rounded, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_three_lobes) {
  test::guarded("test_sharp_inside_wall_refused_where_the_domes_meet",
                test::test_sharp_inside_wall_refused_where_the_domes_meet);
  test::guarded("test_rounded_inside_wall_of_the_three_lobes", test::test_rounded_inside_wall_of_the_three_lobes);
  test::guarded("test_inside_wall_after_the_valleys_rounded", test::test_inside_wall_after_the_valleys_rounded);
  if (test::failures == 0) {
    std::puts("test_shell_three_lobes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
