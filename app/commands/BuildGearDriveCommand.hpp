// SPDX-License-Identifier: MIT
#pragma once

// Gear Drive (mitcad#2608): the Build tab's Profile command that places a
// planetary set, a gear train, a rack and pinion or a bevel pair as
// components on joints with motion links, and opens again on a drive
// whose member was selected (app/COMMANDS.md, "Gear Drive"). Registered by
// registerBuildCommands.

#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

CommandDef buildGearDriveCommand(DocumentHost& host, const CommandContext& context);

} // namespace mitcad
