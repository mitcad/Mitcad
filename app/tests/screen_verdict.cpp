// SPDX-License-Identifier: MIT
// The verdict of a screen check of the main window (mitcad#7299,
// platform/ScreenVerdict.hpp): "not presented" when the screen shows another
// image than the window's own, "unknown" only while other windows are in
// front of it, and then the check looks again.
#include "UnitTests.hpp"
#include "platform/ScreenVerdict.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "screen_verdict.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::present::ScreenVerdict verdictOf(int ours, int mitcads, int differingPercent) {
  mitcad::present::ScreenFindings found;
  found.points = 15;
  found.ours = ours;
  found.mitcads = mitcads;
  found.differingPercent = differingPercent;
  return mitcad::present::screenVerdict(found);
}

} // namespace

int screenVerdictTests() {
  using namespace mitcad::present;
  failures = 0;

  // The report's session: another program in front at the check after the
  // start, so no verdict yet, but the check looks again.
  const ScreenVerdict covered = verdictOf(0, 0, 93);
  CHECK(covered.text == QStringLiteral("unknown (other programs' windows cover 15 of 15 points; checked again when the "
                                       "window comes to the front)"));
  CHECK(covered.lookAgain);
  // Then the white window in front, 93 % unlike its own image.
  const ScreenVerdict white = verdictOf(15, 0, 93);
  CHECK(white.text == QStringLiteral("not presented (the screen shows another image)"));
  CHECK(!white.lookAgain);

  // The window in front: by the share that differs.
  CHECK(verdictOf(15, 0, 0).text == QStringLiteral("presented"));
  CHECK(verdictOf(15, 0, kPresentedPercent).text == QStringLiteral("presented"));
  CHECK(verdictOf(15, 0, kPresentedPercent + 1).text == QStringLiteral("partly presented"));
  CHECK(verdictOf(15, 0, kNotPresentedPercent - 1).text == QStringLiteral("partly presented"));
  CHECK(verdictOf(15, 0, kNotPresentedPercent).text == QStringLiteral("not presented (the screen shows another image)"));
  CHECK(!verdictOf(15, 0, 0).lookAgain);

  // Partly covered (3 of 15 points, 20 %): more differs than the covering
  // windows can account for, or not.
  const ScreenVerdict beside = verdictOf(12, 0, 93);
  CHECK(beside.text.startsWith(QStringLiteral("not presented (")));
  CHECK(!beside.lookAgain);
  CHECK(verdictOf(12, 0, 54).lookAgain);
  CHECK(verdictOf(12, 0, 55).text.startsWith(QStringLiteral("not presented (")));
  // An image that agrees under a covering window proves nothing.
  CHECK(verdictOf(12, 0, 0).text.startsWith(QStringLiteral("unknown (")));
  // No point of the window's own: never a verdict.
  CHECK(verdictOf(0, 0, 100).lookAgain);

  // Whose windows are in front.
  CHECK(verdictOf(12, 3, 20).text.startsWith(QStringLiteral("unknown (other windows of MitCad cover 3 of 15 points")));
  CHECK(verdictOf(10, 3, 20).text.startsWith(
      QStringLiteral("unknown (other programs' and MitCad's other windows cover 5 of 15 points")));

  // Nothing to compare with: no verdict, and another look would not help.
  ScreenFindings none;
  none.ownImage = false;
  none.points = 15;
  none.ours = 15;
  CHECK(screenVerdict(none).text == QStringLiteral("unknown (the window's own image could not be made)"));
  CHECK(!screenVerdict(none).lookAgain);

  return failures;
}

MITCAD_UNIT_TEST(screenVerdictTests);
