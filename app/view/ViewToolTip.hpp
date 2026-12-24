// SPDX-License-Identifier: MIT
// The tooltips MitCad shows itself over the 3D view (mitcad#4105): a sketch
// dimension's or an inactive constraint's, a shown dimension's, a
// measurement readout row's, a comment pin's, the Center of Mass marker's,
// the 3D print checks' hovers and a manipulator arrow's. One place for them
// all, so that each tip
//   - closes as soon as the pointer leaves the hovered item's area (Qt hides
//     a tip given an area once the pointer moves out of it), and
//   - never takes the pointer: its window lets the pointer through, so a
//     click where the tip is reaches the view under it as if the tip were
//     not there (before, the press went to the tip, which closed, and the
//     click selected nothing). Where the system animates its tooltips
//     (Windows' default), Qt shows a picture of the tip first and the tip
//     after it: both let the pointer through (mitcad#6350).
// The tips' texts and delays are the callers' own, as before. The Browser's
// row tips (its badges, buttons and cut names) go through it too, kept on
// their row: they had the same fault.
#pragma once

#include <QString>

class QPoint;
class QRect;
class QWidget;

namespace mitcad {

// Shows `text` as a tooltip of `view` (the 3D view) at `global` (screen
// pixels) for the item whose area in `view`'s pixels is `area`: the tip
// closes once the pointer leaves `area`. An empty `area` stands for the
// pointer's own place: the tip then closes once the pointer moves a few
// pixels, and the next rest asks for it again (a face's hover, where the
// item under the pointer has no small outline). An empty `text` hides the
// shown tip, as QToolTip::hideText() does.
void showViewToolTip(const QPoint& global, const QString& text, QWidget* view, const QRect& area);

// The half size of the pointer's own place for an empty `area`, in pixels.
constexpr int kViewToolTipPointerReach = 4;

// Whether the tooltip shown now, and the picture of it Qt animates it in
// with, let the pointer through to what is under them (false when neither
// is shown); for the unit test.
bool shownToolTipPassesPointer();

// Where the platform gives a press at `global` (screen pixels) when the
// shown tooltip lies there, for the UI tests (mitcad#4105): on Windows the
// system's own hit test (WindowFromPoint, which passes over a window
// transparent to hit tests, as the pointer's press does), with the tip
// window's styles, or, in a session whose windows the system all reports
// invisible (session 0, over SSH) and so passes over, the same order and
// styles read window by window; elsewhere the tip window's input flag
// (Qt::WindowTransparentForInput), which Qt turns into the platform's.
struct ToolTipPress {
  enum class Goes {
    NoTip,     // no tooltip lies at the point
    ToTip,     // the tooltip's window takes the press
    Through,   // the press goes to `window`, under the tip
    Elsewhere, // another window takes it
  };
  Goes goes = Goes::NoTip;
  QString how; // how it was found out, and what was found, for the log
};
ToolTipPress pressOverShownToolTip(const QPoint& global, QWidget* window);

} // namespace mitcad
