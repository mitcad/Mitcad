// SPDX-License-Identifier: MIT
// The shell's words where Tangent Chain carries the removed face over the
// body, and its warning that the wall is thinner than given (mitcad#3070).
//
// A cylinder 40 across and 30 high:
// - with both rims rounded, every face is joined to its top through smooth
//   edges: a shell removing the top with Tangent Chain is refused in words
//   that name Tangent Chain and tell to turn it off (before, "the shell
//   cannot remove every face of the body" only); with Tangent Chain off the
//   top alone goes and the shell builds;
// - with its top rim rounded and its bottom rim bevelled, Tangent Chain
//   carries the removed top over the rounding and the side (three of the
//   five faces): a shell the geometry kernel and the cavity both refuse
//   (MITCAD_TEST_OCCT_REFUSES=shell) says the chain took most of the faces
//   and to turn it off, the faces left painted and the shell's own failure
//   in the detail; with Tangent Chain off the same refusal does not speak
//   of the chain.
// The warning's amounts (shell_cavity.hpp): a wall less than a hundredth
// thinner than given is no thinning, and the amounts never read
// "(0.00 mm less)".

#include <array>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

void set_environment(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  if (value[0] == '\0') {
    unsetenv(name);
  } else {
    setenv(name, value, 1);
  }
#endif
}

ShapePtr cylinder() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 20.0;
  spec.c = 30.0;
  return primitive(spec);
}

// The name of the rim between the cylinder's side and its face `end`;
// empty when there is none.
std::string rim(const Shape& body, const std::string& end) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0) {
      continue;
    }
    bool side = false;
    bool at_end = false;
    for (const int f : faces) {
      for (const std::string& name : body.face_names(f)) {
        side = side || name == "F1:side0";
        at_end = at_end || name == end;
      }
    }
    if (side && at_end) {
      return body.edge_name(e);
    }
  }
  return {};
}

ShellSpec top_removed(bool tangent_chain) {
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = 1.0;
  spec.tangent_chain = tangent_chain;
  return spec;
}

void test_chain_over_every_face() {
  const ShapePtr body = cylinder();
  const std::string top = rim(*body, "F1:top");
  const std::string bottom = rim(*body, "F1:bottom");
  CHECK(!top.empty());
  CHECK(!bottom.empty());
  const ShapePtr rounded = fillet("F2", *body, std::vector<std::string>{top, bottom}, 3.0);
  std::string said;
  try {
    shell("F3", *rounded, top_removed(true));
  } catch (const std::invalid_argument& error) {
    said = error.what();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "other error: %s\n", error.what());
  }
  std::fprintf(stderr, "every face: %s\n", said.c_str());
  const std::string message = error_message(said);
  CHECK(message.find("cannot remove every face") != std::string::npos);
  CHECK(message.find("Tangent Chain") != std::string::npos);
  CHECK(message.find("turn Tangent Chain off") != std::string::npos);
  CHECK(message.find("F1:") == std::string::npos);
  CHECK(said.find("1 of the body's 5 faces picked") != std::string::npos);

  // Only the top: a cup with rounded rims.
  try {
    const ShapePtr cup = shell("F3", *rounded, top_removed(false));
    CHECK(cup != nullptr);
    CHECK(cup && BRepCheck_Analyzer(cup->occt()).IsValid());
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the top alone: %s\n", error.what());
    CHECK(false);
  }
}

void test_chain_over_most_faces() {
  const ShapePtr body = cylinder();
  const std::string top = rim(*body, "F1:top");
  CHECK(!top.empty());
  const ShapePtr rounded = fillet("F2", *body, std::vector<std::string>{top}, 3.0);
  const std::string bottom = rim(*rounded, "F1:bottom");
  CHECK(!bottom.empty());
  ChamferSpec bevel;
  bevel.distance = 2.0;
  const ShapePtr body2 = chamfer("F3", *rounded, std::vector<std::string>{bottom}, bevel);
  CHECK(body2->face_count() == 5);
  set_environment("MITCAD_TEST_OCCT_REFUSES", "shell");
  std::string chained;
  try {
    shell("F4", *body2, top_removed(true));
  } catch (const std::exception& error) {
    chained = error.what();
  }
  std::string alone;
  try {
    shell("F4", *body2, top_removed(false));
  } catch (const std::exception& error) {
    alone = error.what();
  }
  set_environment("MITCAD_TEST_OCCT_REFUSES", "");
  std::fprintf(stderr, "most faces: %s\nthe top alone: %s\n", chained.c_str(), alone.c_str());
  const std::string message = error_message(chained);
  CHECK(message.find("shell failed") != std::string::npos);
  CHECK(message.find("most of the body's faces") != std::string::npos);
  CHECK(message.find("turn Tangent Chain off") != std::string::npos);
  CHECK(message.find("F1:") == std::string::npos);
  // The counts, the faces left and the shell's own failure for agents.
  CHECK(chained.find("3 of the body's 5 faces removed, 1 picked") != std::string::npos);
  CHECK(chained.find("\"F1:bottom\"") != std::string::npos);
  CHECK(chained.find("the shell failed with: shell failed;") != std::string::npos);
  // Without the chain the shell's own refusal.
  CHECK(!alone.empty());
  CHECK(error_message(alone).find("Tangent Chain") == std::string::npos);
}

// Whether the amount before " mm less)" has a digit other than 0.
bool shows(const std::string& amounts) {
  const std::size_t end = amounts.find(" mm less)");
  const std::size_t start = amounts.rfind('(', end);
  if (end == std::string::npos || start == std::string::npos) {
    return false;
  }
  return amounts.substr(start + 1, end - start - 1).find_first_of("123456789") != std::string::npos;
}

void test_thinning_amounts() {
  // A few nanometres beside a tiny bevel is no thinning; a hundredth is.
  CHECK(!detail::wall_thinner(0.4 - 0.00002, 0.4));
  CHECK(!detail::wall_thinner(1.99, 2.0));
  CHECK(detail::wall_thinner(1.97, 2.0));
  CHECK(detail::wall_thinner(0.39, 0.4));
  CHECK(!detail::wall_thinner(2.0, 2.0));
  CHECK(detail::thinning_amounts(1.5, 0.5) == ": down to 1.50 mm (0.50 mm less)");
  CHECK(detail::thinning_amounts(0.396, 0.004) == ": down to 0.396 mm (0.004 mm less)");
  for (const double wall : {0.06, 0.4, 2.0, 3.0}) {
    const double shortfall = 0.01 * wall;
    const std::string amounts = detail::thinning_amounts(wall - shortfall, shortfall);
    if (!shows(amounts)) {
      std::fprintf(stderr, "wall %g: %s\n", wall, amounts.c_str());
    }
    CHECK(shows(amounts));
    CHECK(amounts.find("(0.00 mm less)") == std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_tangent_chain_words) {
  test::guarded("test_chain_over_every_face", test::test_chain_over_every_face);
  test::guarded("test_chain_over_most_faces", test::test_chain_over_most_faces);
  test::guarded("test_thinning_amounts", test::test_thinning_amounts);
  if (test::failures == 0) {
    std::puts("test_shell_tangent_chain_words: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
