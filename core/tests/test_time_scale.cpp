// SPDX-License-Identifier: MIT
// The C++ tests' time scale of a slower machine (mitcad#2683,
// tools/test-bundle/test_time_scale.hpp):
//   test_core_bridge time_scale <expected factor>
// with MITCAD_TEST_TIME_SCALE unset (expected 1) and set to 3 (expected 3)
// by its two ctests: the factor of the environment, the values the parser
// takes and refuses, the limit and the message that names it.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <stdexcept>
#include <string>

#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace {

int failures = 0;

void check(bool condition, const std::string& what) {
  if (!condition) {
    std::fprintf(stderr, "check failed: %s\n", what.c_str());
    ++failures;
  }
}

bool refused(const char* value) {
  try {
    mitcad::test_time::parse(value);
  } catch (const std::invalid_argument& error) {
    const std::string expected =
        std::string("MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"") + value + "\"";
    if (error.what() == expected) {
      return true;
    }
    std::fprintf(stderr, "unexpected message: %s\n", error.what());
  }
  return false;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(time_scale) {
  namespace tt = mitcad::test_time;
  if (argc < 2) {
    std::fprintf(stderr, "usage: time_scale <expected factor>\n");
    return 2;
  }
  const int expected = std::atoi(argv[1]);

  // Unset or empty: 1; a whole number from 1 to 100: itself.
  check(tt::parse(nullptr) == 1, "unset is 1");
  check(tt::parse("") == 1, "empty is 1");
  check(tt::parse("1") == 1, "1");
  check(tt::parse("3") == 3, "3");
  check(tt::parse("100") == 100, "100");
  for (const char* bad : {"0", "101", "1000", "03", "1.5", "-2", "+2", " 3", "3 ", "three", "99999999999"}) {
    check(refused(bad), std::string("refused: ") + bad);
  }

  // The factor of this process's environment, as the ctest set it.
  check(tt::factor() == expected, "the environment's factor is " + std::string(argv[1]) + ", not " +
                                      std::to_string(tt::factor()));
  check(tt::limit(8.0) == 8.0 * expected, "the limit of 8 s times the factor");
  check(tt::within(0.0, 8.0, "nothing"), "no time is within the limit");
  check(tt::within(8.0 * expected - 0.5, 8.0, "almost the limit"), "under the scaled limit");

  // Over the limit: the message names what took how long and the limit.
  check(tt::over_limit(7.9, 8.0, 1, "the check").empty(), "under the limit");
  check(tt::over_limit(9.5, 8.0, 1, "the face's check") ==
            "the face's check took 9.500 s, over its limit of 8 s "
            "(8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)",
        "the message with the factor 1");
  check(tt::over_limit(20.0, 8.0, 3, "the check").empty(), "within 8 s times 3");
  check(tt::over_limit(0.8, 0.25, 3, "the boxing") ==
            "the boxing took 0.800 s, over its limit of 0.75 s "
            "(0.25 s times the time scale 3 of MITCAD_TEST_TIME_SCALE)",
        "the message with the factor 3");
  // The clock of a speed check (W-145): of ten seconds in which the process
  // had a processor for three, three count; work on several threads counts as
  // the wall clock has it; without a processor clock the wall clock decides.
  {
    using tt::WorkClock;
    const auto later = [](double wall, double processor) {
      WorkClock::time_point at;
      at.wall += std::chrono::duration_cast<std::chrono::steady_clock::duration>(std::chrono::duration<double>(wall));
      at.processor = processor;
      return at;
    };
    const auto near = [](WorkClock::duration took, double seconds) { return std::abs(took.count() - seconds) < 1e-6; };
    check(near(later(11.0, 4.0) - later(1.0, 1.0), 3.0), "a wait for a processor does not count");
    check(near(later(11.0, 41.0) - later(1.0, 1.0), 10.0), "several threads count as the wall clock");
    check(near(later(11.0, -1.0) - later(1.0, -1.0), 10.0), "the wall clock where there is no other");
    // It goes on while the process works.
    const WorkClock::time_point start = WorkClock::now();
    const auto wall = std::chrono::steady_clock::now();
    volatile double sum = 0.0;
    while ((WorkClock::now() - start).count() < 0.02 &&
           std::chrono::steady_clock::now() - wall < std::chrono::seconds(20)) {
      for (int i = 0; i < 10000; ++i) {
        sum = sum + i;
      }
    }
    check((WorkClock::now() - start).count() >= 0.02, "the clock goes on with the process's work");
  }

  return failures == 0 ? 0 : 1;
}
