// SPDX-License-Identifier: MIT
// What Show Unconstrained Profile Curves says of a sketch whose constraints
// conflict or whose solve failed (mitcad#3915, a follow-up of mitcad#3859):
// it reports the conflict or the failure and never says that all profile
// curves are fully constrained. The flags are those the `sketch` query
// gives such a sketch (core/model-tests/sketch-constraints,
// sketch_profile_unconstrained_solve_3915_tests.rs): `solved` false, an
// `error`, `conflicts` for a conflict and none for a failed solve, and no
// profile curve fully constrained.
#include "UnitTests.hpp"
#include "sketch/SketchProfileVerdict.hpp"

#include <cstdio>
#include <initializer_list>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_profile_verdict.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::ProfileSolve;
using mitcad::sketch::profileSolveOf;
using mitcad::sketch::profileSolveWord;
using mitcad::sketch::unconstrainedProfileMessage;

bool saysAllConstrained(const QString& message) {
  return message.startsWith(QStringLiteral("All profile curves are fully constrained"));
}

// The query's flags read as the solve's end: a conflict before a failure.
void solveStateTests() {
  const QString none;
  const QString conflictError = QStringLiteral("a length can't hold with another length of the sketch");
  const QString rangeError = QStringLiteral("d1 must be greater than zero, got -5");
  CHECK(profileSolveOf(true, none, false) == ProfileSolve::Solved);
  // The conflicting sketch: not solved, an error and its conflicts.
  CHECK(profileSolveOf(false, conflictError, true) == ProfileSolve::Conflicting);
  // Conflicts alone are a conflict too.
  CHECK(profileSolveOf(true, none, true) == ProfileSolve::Conflicting);
  // The failed solve: not solved, an error, no conflicts.
  CHECK(profileSolveOf(false, rangeError, false) == ProfileSolve::Failed);
  CHECK(profileSolveOf(false, none, false) == ProfileSolve::Failed);
  CHECK(profileSolveOf(true, rangeError, false) == ProfileSolve::Failed);
  // The UI tests' log words.
  CHECK(profileSolveWord(ProfileSolve::Solved) == QStringLiteral("solved"));
  CHECK(profileSolveWord(ProfileSolve::Conflicting) == QStringLiteral("conflicts"));
  CHECK(profileSolveWord(ProfileSolve::Failed) == QStringLiteral("not solved"));
}

// The conflicting sketch of the model test: two profile lines, neither
// fully constrained after the conflict, so both are selected and the
// message says the constraints conflict.
void conflictTests() {
  const ProfileSolve solve = profileSolveOf(false, QStringLiteral("the lengths can't hold"), true);
  const QString both = unconstrainedProfileMessage(2, 2, solve, false);
  CHECK(both.startsWith(QStringLiteral("Selected 2 profile curve")));
  CHECK(both.contains(QStringLiteral("the sketch's constraints conflict, so others may not be fully constrained")));
  CHECK(!saysAllConstrained(both));
  // Nothing flagged free (a conflict that kept the flags): still not "all
  // fully constrained", whatever the sketch's degrees of freedom say.
  for (const bool fully : {false, true}) {
    const QString nothing = unconstrainedProfileMessage(2, 0, solve, fully);
    CHECK(nothing == QStringLiteral("Nothing selected: the sketch's constraints conflict, so whether the profile "
                                    "curves are fully constrained is not known."));
    CHECK(!saysAllConstrained(nothing));
  }
}

// The failed solve of the model test (a length below zero): the same
// selection, the message says the sketch did not solve.
void failureTests() {
  const ProfileSolve solve =
      profileSolveOf(false, QStringLiteral("d1 must be greater than zero, got -5"), false);
  const QString both = unconstrainedProfileMessage(2, 2, solve, false);
  CHECK(both.startsWith(QStringLiteral("Selected 2 profile curve")));
  CHECK(both.contains(QStringLiteral("the sketch did not solve, so others may not be fully constrained")));
  CHECK(!both.contains(QStringLiteral("conflict")));
  CHECK(!saysAllConstrained(both));
  for (const bool fully : {false, true}) {
    const QString nothing = unconstrainedProfileMessage(2, 0, solve, fully);
    CHECK(nothing == QStringLiteral("Nothing selected: the sketch did not solve, so whether the profile curves are "
                                    "fully constrained is not known."));
    CHECK(!saysAllConstrained(nothing));
  }
}

// The solved cases as mitcad#3859 has them, and a sketch without profile
// curves, which says so whatever the solve.
void solvedTests() {
  CHECK(unconstrainedProfileMessage(4, 0, ProfileSolve::Solved, true) ==
        QStringLiteral("All profile curves are fully constrained."));
  CHECK(unconstrainedProfileMessage(4, 0, ProfileSolve::Solved, false) ==
        QStringLiteral("All profile curves are fully constrained; construction geometry or points can still move."));
  const QString one = unconstrainedProfileMessage(1, 1, ProfileSolve::Solved, false);
  CHECK(one.startsWith(QStringLiteral("Selected 1 profile curve")));
  CHECK(one.endsWith(QStringLiteral("not fully constrained.")));
  for (const ProfileSolve solve : {ProfileSolve::Solved, ProfileSolve::Conflicting, ProfileSolve::Failed}) {
    CHECK(unconstrainedProfileMessage(0, 0, solve, false) ==
          QStringLiteral("Nothing selected: the sketch has no profile curves, only construction geometry or points."));
  }
}

} // namespace

int sketchProfileVerdictTests() {
  failures = 0;
  solveStateTests();
  conflictTests();
  failureTests();
  solvedTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchProfileVerdictTests);
