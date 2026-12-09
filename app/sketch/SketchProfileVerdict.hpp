// SPDX-License-Identifier: MIT
// What Show Unconstrained Profile Curves (mitcad#3859, SketchReveal.cpp)
// says, from how the sketch's one solve ended: a sketch whose constraints
// conflict or whose solve failed never says that its profile curves are
// fully constrained (mitcad#3915). Plain Qt Core; read by the unit test
// sketch_profile_verdict.
#pragma once

#include <QString>

namespace mitcad::sketch {

// How the sketch's one solve ended, as the `sketch` query tells it.
enum class ProfileSolve {
  Solved,
  // Its `conflicts` are not empty.
  Conflicting,
  // Not solved, or solved with an error, without conflicts.
  Failed,
};

// The solve's end from the query's `solved`, `error` and whether its
// `conflicts` are empty; a conflict is told before a failure.
ProfileSolve profileSolveOf(bool solved, const QString& error, bool conflicts);

// The word of the UI tests' log line: "solved", "conflicts" or "not solved".
QString profileSolveWord(ProfileSolve solve);

// The status bar's message, in words without ids: `profileCurves` of the
// sketch, `selected` of them not fully constrained, `sketchFullyConstrained`
// whether nothing of the sketch can move. Only a solved sketch says that all
// profile curves are fully constrained.
QString unconstrainedProfileMessage(int profileCurves, int selected, ProfileSolve solve, bool sketchFullyConstrained);

} // namespace mitcad::sketch
