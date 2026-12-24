// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

namespace mitcad {

// How a ribbon page's groups fit a narrow window: the one rule of the Qt
// ribbon (Ribbon::fitPage) and the AppKit ribbon (NativeMacWindow's
// layoutRibbon, mitcad#1357). From the right, so that the tab's first
// groups (Create, Modify) stay in sight the longest, Create the longest;
// by the groups' places in the default layout, not where the user moved
// them (mitcad#1998: Inspect moved after Modify still collapses before
// Assemble and Construct), as `rank` gives them.
// In each group the commands the user pinned fold first, the last one
// first (mitcad#1111: a pinned command never hides its group's own
// buttons); the group collapses to its name only when its own buttons do
// not fit either, and only when it gets narrower that way (a group whose
// buttons fit under its name is no wider with them, mitcad#696). A group
// of pinned buttons only collapses once they have all folded.
// A kept group (mitcad#6479: the Simulate tabs' Solve) takes its turn after
// every other group and only its pinned buttons fold: its own buttons stay
// in sight. What does not fit even so is the caller's (the »).
struct RibbonFitGroup {
  bool collapsible = false; // it has buttons (its own or pinned) to hide
  int ownButtons = 0;       // its buttons before the user's pins
  int collapsedWidth = 0;   // its name alone
  // Its turn to fold: the highest first (its place in the default layout's
  // order of the tab's groups); -1 its place in `groups`.
  int rank = -1;
  bool keep = false; // its own buttons never collapse
  // Its width with its own buttons and its first k pinned buttons shown,
  // k = 0 .. its pins (the last one is its full width).
  std::vector<int> widths;
};

struct RibbonFit {
  std::vector<bool> collapsed; // per group: its name alone
  std::vector<int> shown;      // per group: its pinned buttons shown, from the left
};

// `fixed` is the width of what is not a collapsible group (the margins,
// the gaps, the groups without buttons), `available` the room.
RibbonFit fitRibbonGroups(const std::vector<RibbonFitGroup>& groups, int fixed, int available);

} // namespace mitcad
