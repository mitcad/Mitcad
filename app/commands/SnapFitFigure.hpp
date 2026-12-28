// SPDX-License-Identifier: MIT
// The Snap Fit's figures in the Plastic Feature panel (mitcad#6982, GitHub
// mitcad/Mitcad#1963; app/COMMANDS.md, "Figures in panels"): the arm with
// the size each field sets, and the window in the mating body with its
// clearance. Plain Qt Core and Gui, without the model, so that a unit test
// reads them.
#pragma once

#include "framework/NoteFigure.hpp"

namespace mitcad::cmd {

// The arm on its wall from the side, with Length, Thickness, Catch Depth
// and Catch Length, and from the front, with Width.
NoteFigure snapFitFigure();

// The catch in its window, cut through both: the clearance round it, and
// what follows for the window (its length and depth, for reference).
NoteFigure snapWindowFigure();

} // namespace mitcad::cmd
