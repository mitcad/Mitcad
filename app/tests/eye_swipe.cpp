// SPDX-License-Identifier: MIT
// The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): what a
// swipe does with each row it passes (rows of mixed states end in the first
// row's new state; rows dimmed by Isolate, hidden by an occurrence above or
// following Show When are left), its undo step's name, each row passed
// once, its log lines and the scrolling at the rows' edges. Through the
// real UI: tools/ui-browser-test.sh, "Eye swipe".
#include "UnitTests.hpp"
#include "browser/EyeSwipe.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "eye_swipe.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::eye_swipe;

Row row(bool shown) {
  Row made;
  made.shown = shown;
  return made;
}

} // namespace

int eyeSwipeTests() {
  // Mixed states: a swipe that hides sets the shown rows, leaves the
  // hidden ones; one that shows the other way round.
  CHECK(pass(row(true), false) == Pass::Set);
  CHECK(pass(row(false), false) == Pass::Already);
  CHECK(pass(row(false), true) == Pass::Set);
  CHECK(pass(row(true), true) == Pass::Already);
  // Dimmed by Isolate or hidden by an occurrence above: left, whichever way.
  Row isolated = row(false);
  isolated.isolatedOut = true;
  CHECK(pass(isolated, true) == Pass::Isolated);
  CHECK(pass(isolated, false) == Pass::Isolated);
  Row underHidden = row(false);
  underHidden.hiddenWithParent = true;
  CHECK(pass(underHidden, true) == Pass::HiddenWithParent);
  CHECK(pass(underHidden, false) == Pass::HiddenWithParent);
  // Show When: left to its condition when it would change, else already so.
  Row conditioned = row(true);
  conditioned.followsCondition = true;
  CHECK(pass(conditioned, false) == Pass::Condition);
  CHECK(pass(conditioned, true) == Pass::Already);

  // The undo step's name, as Hide/Show's.
  CHECK(label({Kind::Body, Kind::Body}) == Label::Bodies);
  CHECK(label({Kind::Occurrence, Kind::Occurrence}) == Label::Components);
  CHECK(label({Kind::Body, Kind::Occurrence}) == Label::Selection);
  CHECK(label({Kind::Other}) == Label::Selection);
  CHECK(label({}) == Label::Selection);

  // Each row once; moving back keeps it as set; the first row is passed.
  Passed passed;
  passed.start(QStringLiteral("body:F2.b0@"));
  CHECK(passed.contains(QStringLiteral("body:F2.b0@")));
  CHECK(passed.take({QStringLiteral("body:F2.b0@"), QStringLiteral("body:F3.b0@")}) ==
        QStringList{QStringLiteral("body:F3.b0@")});
  CHECK(passed.take({QStringLiteral("body:F4.b0@"), QStringLiteral("body:F3.b0@"), QString()}) ==
        QStringList{QStringLiteral("body:F4.b0@")});
  CHECK(passed.take({QStringLiteral("body:F3.b0@"), QStringLiteral("body:F2.b0@")}).isEmpty());
  passed.start(QStringLiteral("body:F3.b0@"));
  CHECK(!passed.contains(QStringLiteral("body:F2.b0@")));

  // The log lines.
  CHECK(endLine(QStringLiteral("Root/Bodies/Pin 1"), false,
                {QStringLiteral("Pin 2"), QStringLiteral("Pin 3"), QStringLiteral("Pin 4")}, {}) ==
        QStringLiteral("Eye swipe Root/Bodies/Pin 1: hidden 3 (Pin 2, Pin 3, Pin 4)"));
  CHECK(endLine(QStringLiteral("Root/Bodies/Pin 1"), true, {}, {QStringLiteral("Pin 5")}) ==
        QStringLiteral("Eye swipe Root/Bodies/Pin 1: shown 0; left 1 (Pin 5)"));
  CHECK(takenBackLine(QStringLiteral("Root/Bodies/Pin 1"), 4) ==
        QStringLiteral("Eye swipe Root/Bodies/Pin 1: taken back 4"));

  // Scrolling at the edges of a 300 px viewport with a 20 px band.
  CHECK(scrollDirection(-15, 300, 20) == -1);
  CHECK(scrollDirection(5, 300, 20) == -1);
  CHECK(scrollDirection(150, 300, 20) == 0);
  CHECK(scrollDirection(290, 300, 20) == 1);
  CHECK(scrollDirection(340, 300, 20) == 1);
  // A short viewport keeps its middle still.
  CHECK(scrollDirection(15, 45, 20) == 0);
  CHECK(scrollDirection(10, 0, 20) == 0);
  return failures;
}
MITCAD_UNIT_TEST(eyeSwipeTests);
