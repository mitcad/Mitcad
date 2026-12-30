// SPDX-License-Identifier: MIT
// The tabs of the CAM panels (CommandDef::tabs): the same few names, icons
// and order on every milling operation, so that a setting is found in the
// same place on each. Only which tab an input is on: no input, value,
// default or order of the rows changes.
#pragma once

#include "framework/Command.hpp"

namespace mitcad::cam {

// A milling operation: Geometry, Tool, Heights, Passes, Moves, by the
// section of each input (operationSectionOf); Setup and Name stay above.
void tabOperationPanel(CommandDef& def);

// New Setup: Part, Stock, Zero, Machine, Program.
void tabSetupPanel(CommandDef& def);

// New Pattern: Copies, Order.
void tabPatternPanel(CommandDef& def);

// Router Edge: an operation's tabs.
void tabRouterEdgePanel(CommandDef& def);

} // namespace mitcad::cam
