// SPDX-License-Identifier: MIT
//
// What a screen check says of the main window (platform/PresentDiagnostics.hpp,
// "Screen check" in the session log): whether the screen shows the image the
// window drew.
//
// The screen says nothing about the window where other windows are in front
// of it, so a window that is covered gets "unknown", and the check has to
// look again once the window comes to the front (mitcad#7299). MitCad takes a
// while to start, and a user who works in another program meanwhile covers
// the new window: a report's log of a white window had "unknown (other
// windows cover 15 of 15 points)" as its only verdict, with 4 % of the screen
// white, so another program was in front; the user then brought the white
// window to the front, and nothing looked at it again.
//
// Plain Qt Core, so that the decision is tested on every platform (app.unit,
// tests/screen_verdict.cpp).
#pragma once

#include <QString>

namespace mitcad::present {

// The share of differing cells up to which the screen shows the window's
// frame, and from which it shows another image (percent).
constexpr int kPresentedPercent = 10;
constexpr int kNotPresentedPercent = 35;

// What a check found.
struct ScreenFindings {
  // The window's own image could be made to compare with.
  bool ownImage = true;
  // The points of the client area looked at, those where the window itself
  // is on top, and those where another window of MitCad is (a dialog, a
  // panel of its own); another program's window is on the rest.
  int points = 0;
  int ours = 0;
  int mitcads = 0;
  // The share of the grid where the screen differs from the window's own
  // image (percent).
  int differingPercent = 0;
};

struct ScreenVerdict {
  // "presented", "not presented (…)", "partly presented" or "unknown (…)".
  QString text;
  // Other windows kept the check from a verdict: look again once the window
  // comes to the front.
  bool lookAgain = false;
};

inline ScreenVerdict screenVerdict(const ScreenFindings& found) {
  if (!found.ownImage) {
    return {QStringLiteral("unknown (the window's own image could not be made)"), false};
  }
  const int covered = found.points - found.ours;
  if (covered > 0) {
    // Whatever the covering windows show differs at most where they are:
    // more than that is the window's own part of the screen.
    const int coveredPercent = found.points > 0 ? (covered * 100 + found.points - 1) / found.points : 100;
    if (found.ours > 0 && found.differingPercent >= kNotPresentedPercent + coveredPercent) {
      return {QStringLiteral("not presented (the screen shows another image, also beside the windows that cover "
                             "%1 of %2 points)")
                  .arg(covered)
                  .arg(found.points),
              false};
    }
    const QString whose = found.mitcads == 0         ? QStringLiteral("other programs' windows")
                          : found.mitcads == covered ? QStringLiteral("other windows of MitCad")
                                                     : QStringLiteral("other programs' and MitCad's other windows");
    return {QStringLiteral("unknown (%1 cover %2 of %3 points; checked again when the window comes to the front)")
                .arg(whose)
                .arg(covered)
                .arg(found.points),
            true};
  }
  if (found.differingPercent <= kPresentedPercent) {
    return {QStringLiteral("presented"), false};
  }
  if (found.differingPercent >= kNotPresentedPercent) {
    return {QStringLiteral("not presented (the screen shows another image)"), false};
  }
  return {QStringLiteral("partly presented"), false};
}

} // namespace mitcad::present
