// SPDX-License-Identifier: MIT
// A fillet or chamfer up to 0.1 % larger than fits (mitcad#8032). Where the
// geometry kernel fails at the size asked for, the dressup is tried again
// 0.1 % smaller, for a size that takes a face away exactly; a size a little
// larger than fits was then built with one that does: a block of 20 rounded
// on all its edges by 10.01, and a cylinder of radius 10 and height 30 whose
// top rim is rounded by 10.01, with 9.99999.
//
//   - at 10.01 both are refused, in words with the largest radius that fits,
//     the face without the room painted; at 10 both are built with the
//     volumes of a radius of 10 (a ball; the cylinder under a half ball);
//   - an asymmetric fillet of 10.01 and 10.01 on the block's four top edges,
//     and a chamfer 0.05 % wider than the top face leaves room for, on those
//     edges and on the cylinder's rim, never come out smaller than asked;
//     the rim's is refused with the distance that fits.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1.0e-10, true);
  return props.Mass();
}

// The region extruded as F1 from z = 0 to `height`.
ShapePtr prism(const Region& region, double height) {
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = height;
  return mitcad::geometry::extrude(spec);
}

ShapePtr block() {
  Region region = rectangle_region(0, 0, 20, 20);
  region.name = "r{c1,c2,c3,c4}";
  for (std::size_t i = 0; i < 4; ++i) {
    region.loops[0].segments[i].name = "c" + std::to_string(i + 1);
  }
  return prism(region, 20);
}

ShapePtr cylinder() {
  Region region = circle_region(0, 0, 10);
  region.name = "r{c1}";
  region.loops[0].segments[0].name = "c1";
  return prism(region, 30);
}

bool bears(const NameList& names, const std::string& name) {
  return std::find(names.begin(), names.end(), name) != names.end();
}

// The edges of the face `name`, or of the whole body where it is empty.
std::vector<std::string> edges_of(const Shape& body, const std::string& name) {
  std::vector<std::string> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    const bool on_face = (faces[0] >= 0 && bears(body.face_names(faces[0]), name)) ||
                         (faces[1] >= 0 && bears(body.face_names(faces[1]), name));
    if (name.empty() || on_face) {
      found.push_back(body.edge_name(e));
    }
  }
  return found;
}

const std::string kRimFace = "F1:end(r{c1})";

// The error of what `build` refuses; empty where it builds.
template <class Build>
std::string refusal_of(const char* what, Build&& build) {
  try {
    const ShapePtr made = build();
    std::printf("%s: built, volume %.6f\n", what, volume_of(*made));
    return {};
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what, error_message(error.what()).c_str());
    return error.what();
  }
}

// Refused in words that give `fits`, without names, a face painted.
void check_refused(const std::string& error, const std::string& fits) {
  const std::string message = error_message(error);
  CHECK(message.find(fits) != std::string::npos);
  CHECK(message.find("E{") == std::string::npos);
  CHECK(message.find("F1:") == std::string::npos);
  CHECK(error.find("{\"kind\":\"face\",\"name\":\"F1:") != std::string::npos);
}

void test_block_rounded_all_round() {
  const ShapePtr body = block();
  const std::vector<std::string> edges = edges_of(*body, "");
  CHECK(edges.size() == 12);
  const std::string error = refusal_of("block, 10.01", [&] { return fillet("F2", *body, edges, 10.01); });
  check_refused(error, "at most 10 mm fits");
  const ShapePtr ball = fillet("F2", *body, edges, 10.0);
  CHECK(BRepCheck_Analyzer(ball->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*ball), 4000.0 / 3.0 * kPi, 2.0e-8);
}

void test_cylinder_rim_rounded() {
  const ShapePtr body = cylinder();
  const std::vector<std::string> rim = edges_of(*body, kRimFace);
  CHECK(rim.size() == 1);
  const std::string error = refusal_of("cylinder, 10.01", [&] { return fillet("F2", *body, rim, 10.01); });
  check_refused(error, "at most 10 mm fits");
  const ShapePtr dome = fillet("F2", *body, rim, 10.0);
  CHECK(BRepCheck_Analyzer(dome->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(*dome), 2000.0 * kPi + 2000.0 / 3.0 * kPi, 2.0e-8);
}

// What `build` makes is not smaller than asked: refused, or built without
// saying that it is.
template <class Build>
void check_never_smaller(const char* what, Build&& build) {
  try {
    const ShapePtr made = build();
    std::printf("%s: built, volume %.6f\n", what, volume_of(*made));
    for (const std::string& info : made->infos()) {
      std::printf("  %s\n", info.c_str());
      CHECK(info.find("smaller than asked") == std::string::npos);
    }
    for (const auto& note : made->notes()) {
      CHECK(note.find("smaller than asked") == std::string::npos);
    }
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what, error_message(error.what()).c_str());
  }
}

void test_asymmetric_and_chamfers() {
  const ShapePtr body = block();
  const std::vector<std::string> top = edges_of(*body, "F1:end(r{c1,c2,c3,c4})");
  CHECK(top.size() == 4);
  FilletSet round;
  round.edges = top;
  round.size = FilletSize::Asymmetric;
  round.radius = 10.01;
  round.radius2 = 10.01;
  check_never_smaller("block's top, asymmetric 10.01", [&] { return fillet("F2", *body, {round}); });
  ChamferSpec wide;
  wide.distance = 10.005;
  check_never_smaller("block's top, chamfer 10.005", [&] { return chamfer("F2", *body, top, wide); });
  const ShapePtr boss = cylinder();
  const std::vector<std::string> rim = edges_of(*boss, kRimFace);
  const std::string error =
      refusal_of("cylinder, chamfer 10.005", [&] { return chamfer("F2", *boss, rim, wide); });
  check_refused(error, "at most 10 mm fits");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_larger_than_fits) {
  test::guarded("a block rounded all round", test::test_block_rounded_all_round);
  test::guarded("a cylinder's rim rounded", test::test_cylinder_rim_rounded);
  test::guarded("an asymmetric fillet and chamfers", test::test_asymmetric_and_chamfers);
  if (test::failures == 0) {
    std::puts("test_fillet_larger_than_fits: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
