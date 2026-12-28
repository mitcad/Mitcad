// SPDX-License-Identifier: MIT
#pragma once

// What the operation rows (operationInputs, CommandSupport.hpp) put into a
// definition, without the rest of what the commands share, so that a unit
// test links it (mitcad#7196).

#include <QJsonArray>
#include <QJsonObject>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

QJsonArray bodyUids(const Selection& items);
// `operation`, and `participants` where bodies are picked for one that
// changes bodies.
void addOperation(QJsonObject& def, const CommandState& state);

} // namespace mitcad::cmd
