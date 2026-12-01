// SPDX-License-Identifier: MIT
// The time scale of a slower machine for the C++ tests (mitcad#2683).
//
// MITCAD_TEST_TIME_SCALE, a whole number from 1 to 100 (1 when unset or
// empty), says how many times longer than on the usual machines the tests
// may take on the machine that runs them. A test that checks its own speed
// checks against its limit times this factor, so that a slower machine's
// full check does not fail on its speed alone; the failure message says
// which limit applied:
//
//   CHECK(mitcad::test_time::within(seconds, 8.0, "the check of the face"));
//
// prints, when the check fails, "the check of the face took 9.512 s, over
// its limit of 8 s (8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)".
// The value is parsed as the Rust tests' helper (core/test-time) parses it;
// a value it does not take throws (std::invalid_argument) with the reason.
// The ctests' timeouts, the corpus children's time limit and the check
// script's limits take the same factor (docs/development.md, "A slower
// machine").
#pragma once

#include <cstdio>
#include <cstdlib>
#include <stdexcept>
#include <string>

namespace mitcad::test_time {

inline constexpr const char* kVariable = "MITCAD_TEST_TIME_SCALE";
inline constexpr int kMax = 100;

// The factor a value of the variable gives: 1 for none or an empty one;
// throws std::invalid_argument for anything but a whole number from 1 to
// kMax written without a sign, spaces or leading zeros.
inline int parse(const char* value) {
  if (value == nullptr || *value == '\0') {
    return 1;
  }
  int n = 0;
  bool ok = *value != '0';
  for (const char* c = value; ok && *c != '\0'; ++c) {
    ok = *c >= '0' && *c <= '9' && n <= kMax;
    if (ok) {
      n = n * 10 + (*c - '0');
    }
  }
  if (!ok || n < 1 || n > kMax) {
    throw std::invalid_argument(std::string(kVariable) + " must be a whole number from 1 to " +
                                std::to_string(kMax) + ", not \"" + value + "\"");
  }
  return n;
}

// The variable's value in this process's environment, empty when unset.
inline std::string environment_value() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, kVariable) == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv(kVariable);
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// The factor of this process's environment, read once; throws as parse.
inline int factor() {
  static const int read = parse(environment_value().c_str());
  return read;
}

// A limit as written in a test, in seconds, times the factor.
inline double limit(double written) { return written * factor(); }

// Seconds as a short number: 8, 0.25, 1.5.
inline std::string seconds_text(double seconds) {
  char text[32];
  std::snprintf(text, sizeof text, "%g", seconds);
  return text;
}

// Empty when `seconds` is under the limit as written times `scale`, else
// the message that names what took how long and which limit applied.
inline std::string over_limit(double seconds, double written, int scale, const std::string& what) {
  const double applied = written * scale;
  if (seconds < applied) {
    return {};
  }
  char took[32];
  std::snprintf(took, sizeof took, "%.3f", seconds);
  return what + " took " + took + " s, over its limit of " + seconds_text(applied) + " s (" +
         seconds_text(written) + " s times the time scale " + std::to_string(scale) + " of " + kVariable + ")";
}

// Whether `seconds` is under the limit as written times the factor of the
// environment; when not, prints which limit applied (to stderr).
inline bool within(double seconds, double written, const std::string& what) {
  const std::string message = over_limit(seconds, written, factor(), what);
  if (!message.empty()) {
    std::fprintf(stderr, "%s\n", message.c_str());
  }
  return message.empty();
}

} // namespace mitcad::test_time
