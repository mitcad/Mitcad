// SPDX-License-Identifier: MIT
// What Show Unconstrained Profile Curves says (mitcad#3859, mitcad#3915).
#include "SketchProfileVerdict.hpp"

#include <QCoreApplication>

namespace mitcad::sketch {

ProfileSolve profileSolveOf(bool solved, const QString& error, bool conflicts) {
  if (conflicts) {
    return ProfileSolve::Conflicting;
  }
  return !solved || !error.isEmpty() ? ProfileSolve::Failed : ProfileSolve::Solved;
}

QString profileSolveWord(ProfileSolve solve) {
  switch (solve) {
  case ProfileSolve::Conflicting:
    return QStringLiteral("conflicts");
  case ProfileSolve::Failed:
    return QStringLiteral("not solved");
  case ProfileSolve::Solved:
    break;
  }
  return QStringLiteral("solved");
}

QString unconstrainedProfileMessage(int profileCurves, int selected, ProfileSolve solve, bool sketchFullyConstrained) {
  // The texts keep the context they had in SketchController, so that their
  // translations stay.
  if (profileCurves == 0) {
    return QCoreApplication::translate(
        "mitcad::sketch::SketchController",
        "Nothing selected: the sketch has no profile curves, only construction geometry or points.");
  }
  if (solve == ProfileSolve::Conflicting) {
    return selected == 0
               ? QCoreApplication::translate("mitcad::sketch::SketchController",
                                             "Nothing selected: the sketch's constraints conflict, so whether the "
                                             "profile curves are fully constrained is not known.")
               : QCoreApplication::translate("mitcad::sketch::SketchController",
                                             "Selected %n profile curve(s) that are not fully constrained; the "
                                             "sketch's constraints conflict, so others may not be fully "
                                             "constrained either.",
                                             nullptr, selected);
  }
  if (solve == ProfileSolve::Failed) {
    return selected == 0
               ? QCoreApplication::translate("mitcad::sketch::SketchController",
                                             "Nothing selected: the sketch did not solve, so whether the profile "
                                             "curves are fully constrained is not known.")
               : QCoreApplication::translate("mitcad::sketch::SketchController",
                                             "Selected %n profile curve(s) that are not fully constrained; the "
                                             "sketch did not solve, so others may not be fully constrained either.",
                                             nullptr, selected);
  }
  if (selected == 0) {
    return sketchFullyConstrained
               ? QCoreApplication::translate("mitcad::sketch::SketchController",
                                             "All profile curves are fully constrained.")
               : QCoreApplication::translate("mitcad::sketch::SketchController",
                                             "All profile curves are fully constrained; construction geometry or "
                                             "points can still move.");
  }
  return QCoreApplication::translate("mitcad::sketch::SketchController",
                                     "Selected %n profile curve(s) that are not fully constrained.", nullptr,
                                     selected);
}

} // namespace mitcad::sketch
