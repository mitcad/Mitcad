// SPDX-License-Identifier: MIT
// A card in the view's upper right corner beside or below the orientation cube
// (framework/CubeNest.hpp, mitcad#8158): it stays where it is while its height
// changes by a line or two.
#include "UnitTests.hpp"
#include "framework/CubeNest.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cube_nest.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cardBesideCube;

void steadyTests() {
  // 200 px below the cube, 500 from the rows down: less than half.
  CHECK(!cardBesideCube(190, 200, 500, false));
  CHECK(cardBesideCube(210, 200, 500, false));
  // Up there a preview takes a line away and gives it back: it stays.
  CHECK(cardBesideCube(190, 200, 500, true));
  CHECK(cardBesideCube(210, 200, 500, true));
  // Folded sections leave a small card: below the cube again.
  CHECK(!cardBesideCube(140, 200, 500, true));
  // A window tall enough keeps every card below it, whatever it was before.
  CHECK(!cardBesideCube(900, 300, 500, false) && !cardBesideCube(900, 300, 500, true));
}

} // namespace

int cubeNestTests() {
  failures = 0;
  steadyTests();
  return failures;
}
MITCAD_UNIT_TEST(cubeNestTests);
