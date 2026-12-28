// SPDX-License-Identifier: MIT
// A shell whose offset by the geometry kernel failed and that goes on with
// its cavity tells the failure it stands at to what stops its thread
// (CancelSource::failed_so_far, mitcad#7098): given up at a time limit, it
// failed with the time alone, not with why. The offset's failure and a
// cavity that waits until it is stopped are asked for with
// MITCAD_TEST_OCCT_REFUSES="shell offset, cavity hangs", on a plain block.
//
//  - The failure told is the one the shell fails with where the cavity
//    builds nothing ("shell"), but for the cavity in its detail; stopped
//    then, the shell throws Cancelled.
//  - What was told is taken back when the shell ends, stopped or built.

#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

void refuse(const char* what) {
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", what);
#else
  if (what[0] == '\0') {
    unsetenv("MITCAD_TEST_OCCT_REFUSES");
  } else {
    setenv("MITCAD_TEST_OCCT_REFUSES", what, 1);
  }
#endif
}

// Keeps what it is told, and asks to stop once a failure is.
class UntilFailed final : public CancelSource {
public:
  bool cancel_requested() const noexcept override { return !told.empty() && !told.front().empty(); }
  void failed_so_far(const std::string& failure) const noexcept override { told.push_back(failure); }

  mutable std::vector<std::string> told;
};

// What the block's 1 mm shell with its top removed fails with; empty when it
// is built.
std::string refusal() {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.a = 40.0;
  block.b = 30.0;
  block.c = 20.0;
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = 1.0;
  try {
    shell("F2", *primitive(block), spec);
  } catch (const Cancelled&) {
    return "cancelled";
  } catch (const std::exception& error) {
    return error.what();
  }
  return {};
}

void test_failure_told_before_the_cavity() {
  refuse("shell");
  const std::string failed = refusal();
  refuse("shell offset, cavity hangs");
  UntilFailed source;
  std::string stopped;
  {
    const CancelScope scope(source);
    stopped = refusal();
  }
  refuse("");
  CHECK(stopped == "cancelled");
  CHECK(source.told.size() == 2 && source.told.back().empty());
  if (!source.told.empty()) {
    std::fprintf(stderr, "told: %s\n", source.told.front().c_str());
    CHECK(error_message(source.told.front()).compare(0, 13, "shell failed;") == 0);
    CHECK(error_message(source.told.front()) == error_message(failed));
  }
}

void test_a_shell_that_builds_tells_no_failure() {
  UntilFailed source;
  const CancelScope scope(source);
  CHECK(refusal().empty());
  for (const std::string& told : source.told) {
    CHECK(told.empty());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_failure_noted) {
  test::guarded("test_failure_told_before_the_cavity", test::test_failure_told_before_the_cavity);
  test::guarded("test_a_shell_that_builds_tells_no_failure", test::test_a_shell_that_builds_tells_no_failure);
  if (test::failures == 0) {
    std::puts("test_shell_failure_noted: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
