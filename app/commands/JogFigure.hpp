// SPDX-License-Identifier: MIT
// The Jog panel's figure (mitcad#7240, app/command-notes/jog.md): the step
// from its side with the distance its Offset is by what it is measured
// between. Plain Qt Core and Gui, without the model, so that a unit test
// reads it.
#pragma once

#include <QString>

#include "framework/NoteFigure.hpp"

namespace mitcad::cmd {

// The step's section with its offset measured `measure` ("outside",
// "inside", "overall"); no figure for another.
NoteFigure jogFigure(const QString& measure);

} // namespace mitcad::cmd
