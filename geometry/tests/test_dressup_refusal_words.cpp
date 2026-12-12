// SPDX-License-Identifier: MIT
// The words of a fillet's or chamfer's refusal where it is wider than a
// face beside its edge (dressup.cpp, worded_failure; mitcad#4111): the
// narrow face's words stand first and the geometry kernel's own text goes
// into the detail only, whether the kernel's text is placed (in words of
// its own, mitcad#1819) or raw ("ChFi3d_Builder:only 2 faces" stood before
// the narrow face's words in GitHub #1431's refusal) or a bare exception's
// class name (mitcad#4337). The refusal of a
// convex and a concave dressup meeting in a sharp corner stands as it is
// (mitcad#3776, mitcad#3385), and a result the kernel left open is the
// narrow face's words alone.

#include <cstdio>
#include <string>

#include "../src/dressup_words.hpp"
#include "check.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const std::string kNarrow = "the fillet is wider than the face beside its edge and would take that face away, but "
                            "cannot meet the face beyond it";

std::string where() { return placed_error(kNarrow, "face F2:side(c1) is narrower than the fillet", {}); }

bool starts_with(const std::string& text, const std::string& start) { return text.compare(0, start.size(), start) == 0; }

void test_raw_kernel_text_goes_to_the_detail() {
  const std::string said = detail::worded_failure("ChFi3d_Builder:only 2 faces", where());
  const std::string message = error_message(said);
  CHECK(starts_with(message, kNarrow));
  CHECK(message.find("ChFi3d_") == std::string::npos);
  CHECK(said.find("the geometry kernel: ChFi3d_Builder:only 2 faces") != std::string::npos);

  // (The opening clause the import reads stays first.)
  const std::string opened = detail::worded_failure("fillet failed; BRep_API: command not done", where());
  CHECK(starts_with(error_message(opened), "fillet failed; " + kNarrow));
  CHECK(error_message(opened).find("BRep_API") == std::string::npos);
  CHECK(opened.find("the geometry kernel: BRep_API: command not done") != std::string::npos);

  const std::string chamfer = detail::worded_failure("chamfer: ChFi3d_Builder:only 2 faces", where());
  CHECK(starts_with(error_message(chamfer), "chamfer: " + kNarrow));
  CHECK(error_message(chamfer).find("ChFi3d_") == std::string::npos);
}

void test_placed_kernel_text_goes_to_the_detail() {
  const std::string kernel = placed_error("fillet failed; no ball of the radius touches both faces",
                                          "edge E{F1:top|F1:side} at its start", {});
  const std::string said = detail::worded_failure(kernel, where());
  CHECK(starts_with(error_message(said), "fillet failed; " + kNarrow));
  CHECK(said.find("the geometry kernel: no ball of the radius touches both faces") != std::string::npos);
}

// The kernel's bare exception, a class's name and nothing else (mitcad#4337:
// "TopOpeBRepDS_DataStructure::Point; the fillet is wider than ..." stood
// on the reporter's screen in 0.86.0): the narrow face's words first, the
// class's name in the detail only.
void test_bare_kernel_exception_goes_to_the_detail() {
  const std::string said = detail::worded_failure("TopOpeBRepDS_DataStructure::Point", where());
  const std::string message = error_message(said);
  CHECK(starts_with(message, kNarrow));
  CHECK(message.find("::") == std::string::npos);
  CHECK(message.find("TopOpeBRepDS") == std::string::npos);
  CHECK(said.find("the geometry kernel: TopOpeBRepDS_DataStructure::Point") != std::string::npos);
}

void test_other_refusals_stand() {
  const std::string open = "the fillet would leave the body open: the geometry kernel's result is not a closed solid";
  CHECK(starts_with(error_message(detail::worded_failure(open, where())), kNarrow));
  const std::string corner =
      placed_error("the fillet cannot be built at a vertex where a convex edge and a concave edge meet at a sharp "
                   "corner of the face between them",
                   "vertex V{F1:top|F1:side|F2:wall}", {});
  CHECK(detail::worded_failure(corner, where()) == corner);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_refusal_words) {
  test::guarded("test_raw_kernel_text_goes_to_the_detail", test::test_raw_kernel_text_goes_to_the_detail);
  test::guarded("test_placed_kernel_text_goes_to_the_detail", test::test_placed_kernel_text_goes_to_the_detail);
  test::guarded("test_bare_kernel_exception_goes_to_the_detail",
                test::test_bare_kernel_exception_goes_to_the_detail);
  test::guarded("test_other_refusals_stand", test::test_other_refusals_stand);
  if (test::failures == 0) {
    std::puts("test_dressup_refusal_words: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
