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
// changes bodies. A new Join or Intersect without picks lists the bodies that
// the view showed when the panel opened, if it hid any (mitcad#8054,
// framework/ShownTargets.hpp), without those in `used`, which the feature
// itself takes (Thicken's surfaces); an empty list then, when none is left,
// is refused by the session (CommandSession::buildDefinition).
void addOperation(QJsonObject& def, const CommandState& state, const QJsonArray& used = {});

} // namespace mitcad::cmd
