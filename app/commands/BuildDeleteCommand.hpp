// SPDX-License-Identifier: MIT
#pragma once

// Delete (mitcad#7845): the BUILD tab's last button. Components, bodies and
// Build operations picked by clicks and deleted in one undo step
// (app/command-notes/build-delete.md).

#include <functional>

#include <QJsonObject>
#include <QString>

#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

CommandDef buildDeleteCommand(DocumentHost& host, const CommandContext& context);

namespace build {

// A Build operation of the `build_operations` query in words: "Connection:
// Standard (Post, Beam)", "Mount: Bracket × 3", "Miter: Rail, Stile".
QString operationText(const QJsonObject& operation);

} // namespace build
} // namespace mitcad
