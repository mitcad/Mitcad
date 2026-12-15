// SPDX-License-Identifier: MIT
// The Sharp shell's refusal where the cavity has left the small parts solid
// and the geometry kernel's inward offset of the rest of the body then fails
// (mitcad#4550's left_solid_error, run by mitcad#4884).
//
// No real body is known that still reaches this refusal: the stress items
// that did now build (mitcad#4820). The body here is one whose small part
// the cavity leaves solid (geometry.shell_dome_edge's frustum with a dome on
// its top, mitcad#4369), and the offset fails for a known cause: run with
// MITCAD_TEST_OCCT_CRASH="shell and cavity offsets", the kernel's offset of
// the shell and the first inward offset of each cavity crash as a
// segmentation fault inside them would, with OCCT's crash handlers installed
// as the application installs them. The cavity takes the dome away (it is no
// higher than twice the wall), its offset of the frustum crashes, and no
// later step of the cavity offsets the body again. The only corner whose
// inside walls do not meet is the dome's foot, whose part was already left
// solid, so the refusal says what stopped the cavity: the parts left solid
// and that the inward offset of the rest crashes, painting the dome. Nothing
// is built.

#include <cstdio>
#include <exception>
#include <stdexcept>
#include <string>

#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A cone frustum 50 across at the bottom, 20 at the top and 50 high, with a
// ball 4 across centred on its top joined to it (as geometry.shell_dome_edge).
ShapePtr domed_frustum() {
  PrimitiveSpec cone;
  cone.feature = "F1";
  cone.kind = PrimitiveKind::Cone;
  cone.a = 25.0;
  cone.b = 10.0;
  cone.c = 50.0;
  PrimitiveSpec ball;
  ball.feature = "F2";
  ball.kind = PrimitiveKind::Sphere;
  ball.frame.origin = gp_Pnt(0.0, 0.0, 50.0);
  ball.a = 2.0;
  const BooleanResult joined = boolean(BooleanOp::Join, {primitive(cone).get()}, *primitive(ball));
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

void test_refusal_names_the_parts_left_solid() {
  const ShapePtr body = domed_frustum();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 1.2;
  try {
    const ShapePtr result = shell("F3", *body, spec);
    std::fprintf(stderr, "the shell was built (%s), not refused\n", result ? "a shape" : "nothing");
    CHECK(false);
  } catch (const std::invalid_argument& error) {
    std::fprintf(stderr, "refused before the offset: %s\n", error.what());
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string said = error_message(error.what());
    const std::string all = error.what();
    std::printf("said: %s\n", said.c_str());
    std::printf("all: %s\n", all.c_str());
    // In words: the parts left solid, and how the offset of the rest failed.
    CHECK(said.find("shell failed; the small parts no thicker than the wall are left solid") != std::string::npos);
    CHECK(said.find("the geometry kernel's inward offset of the rest of the body crashes") != std::string::npos);
    CHECK(said.find("so the inside of the wall cannot be built") != std::string::npos);
    // Not the corner at the dome's foot, whose part was already left solid.
    CHECK(said.find("inside walls that do not meet") == std::string::npos);
    // No names in the words; the detail names the dome's faces for agents.
    CHECK(said.find("F2:") == std::string::npos);
    CHECK(all.find("(left solid: the parts of faces F2:") != std::string::npos);
    CHECK(all.find("each corner whose inside walls do not meet has a face of them") != std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_left_solid_refusal) {
  // OCCT's handlers, which turn the crash into an exception, as the
  // application installs them at its start.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_refusal_names_the_parts_left_solid", test::test_refusal_names_the_parts_left_solid);
  if (test::failures == 0) {
    std::puts("test_shell_left_solid_refusal: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
