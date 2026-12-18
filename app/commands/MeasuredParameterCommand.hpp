// SPDX-License-Identifier: MIT
#pragma once

// Measured Parameter (mitcad#4708, GitHub mitcad/Mitcad#1590; reference/parameters.md
// and app/COMMANDS.md, "Measured Parameter"): the panel that edits the
// feature Make Parameter… in Measure adds.

#include "../framework/Command.hpp"

namespace mitcad {

// Its picks (Selection 1, and Selection 2 for a distance or an angle) and
// the value kept, the parameter's name and value shown read-only. Hidden
// in the UI (CommandDef::hiddenInUi): Measure's Make Parameter… makes the
// feature; Edit Feature in the timeline opens this.
CommandDef measuredParameterCommand();

} // namespace mitcad
