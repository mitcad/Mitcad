// SPDX-License-Identifier: MIT
// The timed parts noted on a UI test driver's step (mitcad#5772,
// framework/StepTimings.hpp): no note without a part of at least 50 ms;
// the costliest first, of two equal the first added; a part timed more than
// once with its count; at most six parts.
#include "UnitTests.hpp"
#include "framework/StepTimings.hpp"

#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "step_timings.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using Part = mitcad::StepTimings::Part;

mitcad::StepTimings::Part part(const char* name, qint64 milliseconds, int count = 1) {
  return Part{QString::fromLatin1(name), milliseconds, count};
}

} // namespace

int stepTimingsTests() {
  using mitcad::StepTimings;
  failures = 0;
  // Nothing, or only short parts: no note.
  CHECK(StepTimings::note({}).isEmpty());
  CHECK(StepTimings::note({part("hover", 12, 4), part("frame", 49, 3)}).isEmpty());

  // The costliest first; a part of several times with its count; the short
  // ones left out.
  CHECK(StepTimings::note({part("display", 640, 3), part("hover", 20, 9), part("open", 2104)}) ==
        QStringLiteral(" (timed: open 2104 ms; display 640 ms, 3 times)"));

  // Of two equal parts the one added first; a part of exactly 50 ms shown.
  CHECK(StepTimings::note({part("joint holder query", 50), part("command pick", 50)}) ==
        QStringLiteral(" (timed: joint holder query 50 ms; command pick 50 ms)"));

  // At most six parts: the six costliest.
  std::vector<Part> many;
  for (int i = 1; i <= 8; ++i) {
    many.push_back(Part{QStringLiteral("part %1").arg(i), 100 * i, 1});
  }
  CHECK(StepTimings::note(many) == QStringLiteral(" (timed: part 8 800 ms; part 7 700 ms; part 6 600 ms; "
                                                  "part 5 500 ms; part 4 400 ms; part 3 300 ms)"));

  // Every part, however short, in the order given (MITCAD_TEST_STEP_PARTS,
  // mitcad#6552).
  CHECK(StepTimings::listed({}).isEmpty());
  CHECK(StepTimings::listed({part("hover", 0, 2), part("frame over the kept scene", 3), part("open", 2104)}) ==
        QStringLiteral("hover 0 ms, 2 times; frame over the kept scene 3 ms; open 2104 ms"));
  return failures;
}
MITCAD_UNIT_TEST(stepTimingsTests);
