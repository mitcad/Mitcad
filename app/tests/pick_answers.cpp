// SPDX-License-Identifier: MIT
// A pick asks each displayed object once (mitcad#6227, view/PickAnswers.hpp):
// the narrow face's rule asks for the body of every hit for every face, and
// over a dense assembly each answer went through every object shown. The
// work is counted here, not timed.
#include "UnitTests.hpp"
#include "view/PickAnswers.hpp"

#include <array>
#include <cstddef>
#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_answers.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int pickAnswersTests() {
  failures = 0;
  // Forty objects, each two of them standing for one body (a body and its
  // selection overlay), and 1200 hits on them, compared hit by hit as the
  // narrow face's rule does for some faces.
  std::array<int, 40> objects{};
  std::array<const int*, 1200> hits{};
  for (std::size_t i = 0; i < hits.size(); ++i) {
    hits[i] = &objects[i % objects.size()];
  }
  int asked = 0;
  mitcad::PickAnswers<int, const int*> bodies;
  const auto bodyOf = [&](const int* object) {
    return bodies.of(object, [&] {
      ++asked;
      const auto index = static_cast<std::size_t>(object - objects.data());
      return static_cast<const int*>(&objects[index - index % 2]);
    });
  };
  bool right = true;
  for (std::size_t face = 0; face < 10; ++face) {
    for (std::size_t i = 0; i < hits.size(); ++i) {
      const bool same = (i % objects.size()) / 2 == face / 2;
      right = right && (bodyOf(hits[i]) == bodyOf(hits[face])) == same;
    }
  }
  CHECK(right);
  CHECK(asked == static_cast<int>(objects.size()));

  // The next pick asks again: the scene may have changed since.
  bodies.clear();
  CHECK(bodyOf(hits[3]) == &objects[2]);
  CHECK(asked == static_cast<int>(objects.size()) + 1);

  // An object with no answer (an overlay that covers nothing) is not asked
  // again, nor is no object at all.
  int nothing = 0;
  mitcad::PickAnswers<int, const int*> covers;
  const auto none = [&nothing]() -> const int* {
    ++nothing;
    return nullptr;
  };
  for (int i = 0; i < 3; ++i) {
    CHECK(covers.of(&objects[0], none) == nullptr);
    CHECK(covers.of(nullptr, none) == nullptr);
  }
  CHECK(nothing == 2);
  return failures;
}
MITCAD_UNIT_TEST(pickAnswersTests);
