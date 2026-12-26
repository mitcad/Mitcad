// SPDX-License-Identifier: MIT
#pragma once

namespace mitcad {

// When the command walk (TestDriverWalk.cpp) closes what a walked command
// or context menu opened (mitcad#5989, mitcad#7042), in ms since the walk's
// first look at it, after the command's own start returned or in the event
// loop of the dialog it opened. The walk never closes while the model
// computes (a panel's first preview starts with the panel).

// One that shows something the walk closes (a panel, a popup, a dialog, a
// window) is closed this long after it: the panel's own fit to its content,
// 50 ms after it opens, and the frame with it have run. Not after the log is
// quiet: the lines that the panel logs of its layout 100 ms after it opened
// held each panel open for another 100 ms (mitcad#7042).
constexpr long long kWalkShownMs = 60;
// One that has only logged a line may still show its window (once a list is
// read): it has this long, and until the log has been quiet for
// kWalkQuietMs.
constexpr long long kWalkLoggedMs = 150;
constexpr long long kWalkQuietMs = 100;
// One that neither shows nor logs anything has this long.
constexpr long long kWalkSettleMs = 400;

// Whether the walked item has had its time: `shown`, whether it shows
// something the walk closes; `logged`, whether a line was logged since it
// was started; `since`, the time since the walk's first look; `quiet`, how
// long no line was logged.
constexpr bool walkSettled(bool shown, bool logged, long long since, long long quiet) {
  if (since >= kWalkSettleMs) {
    return true;
  }
  if (shown) {
    return since >= kWalkShownMs;
  }
  return logged && since >= kWalkLoggedMs && quiet >= kWalkQuietMs;
}

} // namespace mitcad
