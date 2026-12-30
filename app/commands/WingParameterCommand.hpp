// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

#include "../framework/Command.hpp"

namespace mitcad {

// Wing Parameter (mitcad#7785, app/command-notes/wing-parameter.md): a value
// of a Wing or a Wing Structure (its span, area, mass, …) kept by the feature
// Measured Parameter; also the panel that edits such a one.
CommandDef wingParameterCommand();

// The parameter of an edited feature with its value as Edit Parameters shows
// it: the read-only line of this panel and of Measured Parameter's.
QString measuredParameterLine(const QString& parameter, const CommandContext& context);

} // namespace mitcad
