// SPDX-License-Identifier: MIT
// A Rounded shell refused with no face painted, where a face narrower than
// the wall meets an inside edge, paints that face and says why in words
// (mitcad#5367 Wanted 4: a reporter's body of a plate, a loft, a ball and a
// cylinder joined, whose Rounded wall was refused "the geometry kernel cannot
// join the offsets of the faces into the inside of the wall" or "the shell
// produced an invalid shape" with nothing painted).
//
// The body: a plate 40 x 40 x 2 with a block 37 x 37 x 18 joined on its top,
// 1.5 in from each side, so that the plate's top is a ring 1.5 wide round
// the block's foot (a face narrower than a 2 mm wall, meeting the block's
// sides along inside edges). Shelled 2 inside with the block's top removed.
// The test runs with MITCAD_TEST_OCCT_REFUSES=shell: the geometry kernel's
// offset fails without a message and the cavity is not built, so the shell
// is refused "the geometry kernel cannot join the offsets ..." with no place
// (no crease that fades to a smooth join).
//  - Rounded: the refusal says that the wall's rounding reaches past the
//    painted faces, which are narrower than the wall, and paints the ring
//    (the plate's top); the kernel's own words stay in the detail.
//  - Sharp: the refusal is as before (none of those words).
// And a block 40 x 40 x 20 with one upright edge rounded 0.5 (a convex
// rounding tighter than a 2 mm wall, meeting no inside edge), shelled 2
// inside with its top removed, Rounded, refused so too: the refusal says
// that the painted faces vanish in the wall and paints the rounding, not
// the block's flat faces.

#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr const char* kNarrowWords = "narrower than the wall where they meet an inside edge";
constexpr const char* kVanishingWords = "cannot close up the inside of the wall at the painted faces";

ShapePtr plate_with_block() {
  PrimitiveSpec plate;
  plate.feature = "F1";
  plate.kind = PrimitiveKind::Box;
  plate.a = 40.0;
  plate.b = 40.0;
  plate.c = 2.0;
  PrimitiveSpec block;
  block.feature = "F2";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(1.5, 1.5, 2.0);
  block.a = 37.0;
  block.b = 37.0;
  block.c = 18.0;
  const BooleanResult joined = boolean(BooleanOp::Join, {primitive(plate).get()}, *primitive(block));
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

// The name of the body's edge whose middle lies nearest `p`.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  return best;
}

// The block 40 x 40 x 20 with its upright edge at (40, 40) rounded 0.5.
ShapePtr block_with_tight_rounding() {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.a = 40.0;
  block.b = 40.0;
  block.c = 20.0;
  const ShapePtr box = primitive(block);
  try {
    return fillet("F2", *box, std::vector<std::string>{edge_near(*box, gp_Pnt(40.0, 40.0, 10.0))}, 0.5);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounding failed: %s\n", error.what());
  }
  return nullptr;
}

// The shell's refusal (empty where it was built).
std::string refusal(const Shape& body, bool rounded, const char* removed = "F2:top") {
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = 2.0;
  spec.rounded = rounded;
  try {
    const ShapePtr wall = shell("F3", body, spec);
    std::fprintf(stderr, "the %s shell was built (%s), not refused\n", rounded ? "Rounded" : "Sharp",
                 wall ? "a shape" : "nothing");
    return {};
  } catch (const std::exception& error) {
    return error.what();
  }
}

void test_rounded_paints_the_narrow_face() {
  const ShapePtr body = plate_with_block();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string all = refusal(*body, true);
  const std::string said = error_message(all);
  std::printf("Rounded said: %s\n", said.c_str());
  std::printf("Rounded all: %s\n", all.c_str());
  CHECK(said.rfind("shell failed; ", 0) == 0);
  CHECK(said.find("Rounded") != std::string::npos);
  CHECK(said.find(kNarrowWords) != std::string::npos);
  // In words only: no names in the message.
  CHECK(said.find("F1:") == std::string::npos);
  CHECK(said.find("F2:") == std::string::npos);
  // The ring (the plate's top) painted; the kernel's words in the detail.
  CHECK(all.find("{\"kind\":\"face\",\"name\":\"F1:top") != std::string::npos);
  CHECK(all.find("cannot join the offsets of the faces") != std::string::npos);
  // Not the block's sides: they are as tall as the block.
  CHECK(all.find("{\"kind\":\"face\",\"name\":\"F2:") == std::string::npos);
}

void test_sharp_as_before() {
  const ShapePtr body = plate_with_block();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string all = refusal(*body, false);
  const std::string said = error_message(all);
  std::printf("Sharp said: %s\n", said.c_str());
  CHECK(said.rfind("shell failed; ", 0) == 0);
  CHECK(said.find(kNarrowWords) == std::string::npos);
}

void test_rounded_paints_the_vanishing_face() {
  const ShapePtr body = block_with_tight_rounding();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string all = refusal(*body, true, "F1:top");
  const std::string said = error_message(all);
  std::printf("Rounded (tight rounding) said: %s\n", said.c_str());
  std::printf("Rounded (tight rounding) all: %s\n", all.c_str());
  CHECK(said.rfind("shell failed; ", 0) == 0);
  CHECK(said.find(kVanishingWords) != std::string::npos);
  CHECK(said.find("curves more tightly than it") != std::string::npos);
  CHECK(said.find("F1:") == std::string::npos);
  CHECK(said.find("F2:") == std::string::npos);
  // The rounding painted, none of the block's flat faces; the kernel's
  // words in the detail.
  CHECK(all.find("{\"kind\":\"face\",\"name\":\"F2:") != std::string::npos);
  CHECK(all.find("{\"kind\":\"face\",\"name\":\"F1:") == std::string::npos);
  CHECK(all.find("cannot join the offsets of the faces") != std::string::npos);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_narrow_refusal) {
  test::guarded("test_rounded_paints_the_narrow_face", test::test_rounded_paints_the_narrow_face);
  test::guarded("test_sharp_as_before", test::test_sharp_as_before);
  test::guarded("test_rounded_paints_the_vanishing_face", test::test_rounded_paints_the_vanishing_face);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_narrow_refusal: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
