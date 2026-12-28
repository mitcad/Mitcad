// SPDX-License-Identifier: MIT
#pragma once

// Inspect › Tolerance Stack (mitcad#7237, app/command-notes/
// tolerance-stack.md): a chain of dimensions in one direction, each with its
// tolerance, that open or close a gap. The panel shows the gap by the worst
// case, by statistics and by a simulation while the inputs change, and the
// chain as arrows over the view; OK keeps it in the Analysis folder.

#include <QJsonObject>

namespace mitcad {

class CommandContext;
class CommandState;
struct Built;
struct CommandDef;

// The panel's inputs as a tolerance stack's definition
// (reference/construction-measure.md, "Tolerance stack"), or what is
// missing or wrong with the input it is about.
Built toleranceStackDefinition(const CommandState& state);

// The inputs of a kept stack: what it was picked from that is gone is left
// to be picked again, and said.
void loadToleranceStack(const QJsonObject& analysis, CommandState& state, const CommandContext& context);

CommandDef toleranceStackCommand(const CommandContext& context);

} // namespace mitcad
