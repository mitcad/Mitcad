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
// Whether an operation makes bodies of its own, in components or not: New
// Body, New Component and, of each selected area, New Bodies and New
// Components (mitcad#7513). The others change bodies.
bool operationMakesBodies(const QString& operation);
// `operation`, and `participants` where bodies are picked for one that
// changes bodies.
void addOperation(QJsonObject& def, const CommandState& state);

} // namespace mitcad::cmd
