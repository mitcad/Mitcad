// SPDX-License-Identifier: MIT
#pragma once

// The checks of the geometry tests: plain ones keep the build free of test
// frameworks. This header names none of MitCad's own, so that the port's
// tests (port/port_test.hpp), which test OCCT alone, are not compiled again
// when a header of the geometry changes (mitcad#6631; the light check
// geometry-test-headers holds it so). check.hpp adds the regions and names.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>

// windows.h (which OCCT headers such as OSD_Parallel.hxx bring in on Windows)
// defines near and far as empty macros, which would break near() below in
// every test that includes an OCCT header first.
#ifdef near
#undef near
#endif
#ifdef far
#undef far
#endif

namespace test {

inline int failures = 0;

inline void check(bool condition, const char* expression, const char* file, int line) {
  if (!condition) {
    std::fprintf(stderr, "%s:%d: check failed: %s\n", file, line, expression);
    ++failures;
  }
}

#define CHECK(expr) ::test::check((expr), #expr, __FILE__, __LINE__)

inline constexpr double kPi = 3.14159265358979323846;

inline bool near(double a, double b, double relative = 1e-6) {
  return std::abs(a - b) <= relative * std::max(1.0, std::abs(b));
}

// A check of near(a, b, relative) that prints both values when it fails.
inline void check_near(double a, double b, double relative, const char* expression,
                       const char* file, int line) {
  if (!near(a, b, relative)) {
    std::fprintf(stderr, "%s:%d: check failed: %s: %.9g != %.9g\n", file, line, expression, a, b);
    ++failures;
  }
}

#define CHECK_NEAR(a, b) ::test::check_near((a), (b), 1e-6, #a " ~ " #b, __FILE__, __LINE__)
#define CHECK_NEAR_TOL(a, b, relative)                                                             \
  ::test::check_near((a), (b), (relative), #a " ~ " #b, __FILE__, __LINE__)

// Runs a test function; an exception it throws counts as a failure. With
// MITCAD_TEST_ONLY set, only the tests whose names contain it run. A test
// that takes a second or more prints its time, so that a run's output
// shows where a part's time goes (mitcad#870).
template <class F>
void guarded(const char* name, F&& f) {
  std::string only;
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TEST_ONLY") == 0 && value != nullptr) {
    only = value;
    std::free(value);
  }
#else
  if (const char* value = std::getenv("MITCAD_TEST_ONLY")) {
    only = value;
  }
#endif
  if (!only.empty() && std::string(name).find(only) == std::string::npos) {
    return;
  }
  const auto start = std::chrono::steady_clock::now();
  try {
    f();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: unexpected error: %s\n", name, error.what());
    ++failures;
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  if (seconds >= 1.0) {
    std::printf("%s: %.1f s\n", name, seconds);
    // Written out at once: a test killed at its time limit then still shows
    // the times of the parts that ended (stdout into a pipe is buffered,
    // mitcad#4976).
    std::fflush(stdout);
  }
}

template <class F>
bool throws_with(F&& f, const char* text) {
  try {
    f();
  } catch (const std::exception& error) {
    if (std::string(error.what()).find(text) != std::string::npos) {
      return true;
    }
    std::fprintf(stderr, "unexpected error: %s\n", error.what());
    return false;
  }
  std::fprintf(stderr, "no error, expected: %s\n", text);
  return false;
}

// Removed by a fillet of radius r along one straight 90-degree edge, per unit length.
inline double fillet_loss(double r) { return r * r - kPi * r * r / 4.0; }

} // namespace test
