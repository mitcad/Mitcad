// SPDX-License-Identifier: MIT
#pragma once

// Frame Plate (mitcad#7286): the Build tab's Connect command that puts base
// plates, end plates, splice plates and gussets on the members of a steel
// frame (app/command-notes/frame-plate.md). Registered after End Cap by
// registerBuildCommands.

#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

CommandDef buildFramePlateCommand(DocumentHost& host, const CommandContext& context);

} // namespace mitcad
