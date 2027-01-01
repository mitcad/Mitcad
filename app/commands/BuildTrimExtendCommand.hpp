// SPDX-License-Identifier: MIT
#pragma once

// Trim/Extend (mitcad#8196): the BUILD tab's MODIFY command that cuts the
// ends of several profiles to one face, or a gap short of it
// (app/command-notes/trim-extend.md). Registered after Ends by
// registerBuildCommands.

#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

CommandDef buildTrimExtendCommand(DocumentHost& host, const CommandContext& context);

} // namespace mitcad
