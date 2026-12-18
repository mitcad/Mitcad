// SPDX-License-Identifier: MIT
// Movement levels of components (mitcad#5279): the window's level, its
// ceiling (the root's design policy and a read-only window), how it drops
// with the ceiling and comes back to the level chosen, the cycle among the
// allowed levels, the refusals in words and the indicator's text.
#include "UnitTests.hpp"
#include "motion/MovementLevels.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "movement_levels.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::MovementLevel;
using mitcad::MovementLevels;

void namesTests() {
  CHECK(mitcad::movementLevelId(MovementLevel::Play) == QStringLiteral("play"));
  CHECK(mitcad::movementLevelId(MovementLevel::Joints) == QStringLiteral("joints"));
  CHECK(mitcad::movementLevelId(MovementLevel::Full) == QStringLiteral("full"));
  CHECK(mitcad::movementLevelFromId(QStringLiteral("free")) == MovementLevel::Full);
  CHECK(mitcad::movementLevelFromId(QStringLiteral("joints")) == MovementLevel::Joints);
  CHECK(!mitcad::movementLevelFromId(QStringLiteral("fast")).has_value());
  CHECK(mitcad::movementLevelOfPolicy(QString()) == MovementLevel::Full);
  CHECK(mitcad::movementLevelOfPolicy(QStringLiteral("free")) == MovementLevel::Full);
  CHECK(mitcad::movementLevelOfPolicy(QStringLiteral("play")) == MovementLevel::Play);
  CHECK(mitcad::movementLevelCommand(MovementLevel::Joints) == QStringLiteral("assemble.mode_joints"));
  CHECK(mitcad::movementLevelName(MovementLevel::Full) == QStringLiteral("Full"));
}

void newWindowTests() {
  // Nothing limits it: Full, as before, and the indicator shows nothing.
  MovementLevels levels;
  CHECK(levels.level() == MovementLevel::Full);
  CHECK(levels.indicatorText().isEmpty());
  // A design whose policy keeps moves along joints opens at Joints.
  MovementLevels joints;
  CHECK(joints.setLimits(false, MovementLevel::Joints));
  CHECK(joints.level() == MovementLevel::Joints);
  CHECK(joints.indicatorText() == QStringLiteral("Mode: Joints"));
  // A read-only window opens at Play.
  MovementLevels readOnly;
  readOnly.setLimits(true, MovementLevel::Full);
  CHECK(readOnly.level() == MovementLevel::Play);
}

void ceilingTests() {
  MovementLevels levels;
  CHECK(levels.choose(MovementLevel::Joints));
  CHECK(levels.level() == MovementLevel::Joints);
  // The lock lost: down to Play; back at Joints once editing again.
  CHECK(levels.setLimits(true, MovementLevel::Full));
  CHECK(levels.level() == MovementLevel::Play);
  CHECK(levels.setLimits(false, MovementLevel::Full));
  CHECK(levels.level() == MovementLevel::Joints);
  // Full chosen, the policy tightened to joints and relaxed again.
  CHECK(levels.choose(MovementLevel::Full));
  CHECK(levels.setLimits(false, MovementLevel::Joints));
  CHECK(levels.level() == MovementLevel::Joints);
  CHECK(!levels.setLimits(false, MovementLevel::Joints));
  CHECK(levels.setLimits(false, MovementLevel::Full));
  CHECK(levels.level() == MovementLevel::Full);
  // The policy keeps no moves: only Play.
  levels.setLimits(false, MovementLevel::Play);
  CHECK(levels.level() == MovementLevel::Play);
  CHECK(!levels.allowed(MovementLevel::Joints));
}

void choiceTests() {
  MovementLevels levels;
  levels.setLimits(false, MovementLevel::Joints);
  // The policy keeps Full out: not taken, and said why.
  CHECK(!levels.choose(MovementLevel::Full));
  CHECK(levels.chosen() == MovementLevel::Full); // the first choice, unchanged
  CHECK(levels.refusal(MovementLevel::Full).contains(QStringLiteral("only along their joints")));
  CHECK(levels.refusal(MovementLevel::Joints).isEmpty());
  levels.setLimits(false, MovementLevel::Play);
  CHECK(levels.refusal(MovementLevel::Joints).contains(QStringLiteral("keeps no moves")));
  // Read-only alone keeps Joints out: kept as chosen, taken once editing.
  MovementLevels readOnly;
  readOnly.setLimits(true, MovementLevel::Full);
  CHECK(readOnly.choose(MovementLevel::Play) == false); // already Play
  CHECK(!readOnly.choose(MovementLevel::Joints));
  CHECK(readOnly.chosen() == MovementLevel::Joints);
  CHECK(readOnly.refusal(MovementLevel::Joints).contains(QStringLiteral("read-only")));
  CHECK(readOnly.refusal(MovementLevel::Play).isEmpty());
  CHECK(readOnly.setLimits(false, MovementLevel::Full));
  CHECK(readOnly.level() == MovementLevel::Joints);
}

void cycleTests() {
  MovementLevels levels;
  CHECK(levels.next() == MovementLevel::Play);
  levels.choose(MovementLevel::Play);
  CHECK(levels.next() == MovementLevel::Joints);
  levels.choose(MovementLevel::Joints);
  CHECK(levels.next() == MovementLevel::Full);
  // Among the allowed levels only.
  levels.setLimits(false, MovementLevel::Joints);
  CHECK(levels.next() == MovementLevel::Play);
  levels.setLimits(true, MovementLevel::Joints);
  CHECK(levels.next() == MovementLevel::Play); // the only one
}

} // namespace

int movementLevelsTests() {
  failures = 0;
  namesTests();
  newWindowTests();
  ceilingTests();
  choiceTests();
  cycleTests();
  return failures;
}
MITCAD_UNIT_TEST(movementLevelsTests);
