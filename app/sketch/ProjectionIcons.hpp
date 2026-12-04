// SPDX-License-Identifier: MIT
#pragma once

// The icons of the sketch's projection commands (mitcad#3342, GitHub
// mitcad/Mitcad#1123): each its own drawing, apart from one another and from
// the project symbol (`project`, the top bar's project indicator and the
// project lists). The command registry, the menus that offer a command
// directly (the Browser's and the timeline's Project Again) and the sketch's
// step list take the icon from here, so that a command looks the same
// wherever it is offered.

namespace mitcad::projectionicons {

// Project: a body over the plane, its edges carried down onto it.
constexpr const char* kProject = "sketch-project";
// Project Again: the plane and the projected curve under the turning arrow.
constexpr const char* kProjectAgain = "sketch-project-again";
// Clean Up Projections: a projected curve's repeat on the plane taken away.
constexpr const char* kCleanUpProjections = "sketch-clean-up-projections";
// Clean Up Stale Projections: a curve its body moved away from, taken away.
constexpr const char* kCleanUpStaleProjections = "sketch-clean-up-stale-projections";

} // namespace mitcad::projectionicons
