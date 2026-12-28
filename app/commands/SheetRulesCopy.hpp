// SPDX-License-Identifier: MIT
// A design's sheet rules and the libraries (mitcad#6984, GitHub
// mitcad/Mitcad#1968; reference/sheet-metal.md, "The Sheet Rules Library"):
// their definition and Copy to, for the Browser's rules row as well as the
// Sheet Rules Library window. Outside the namespace `cmd`, whose name the
// Browser's own helper function has.
#pragma once

#include <QJsonObject>
#include <QString>

namespace mitcad {

class CommandContext;
class DocumentHost;

// A place of the model's (`project`, `user`, `built_in`) as the interface
// names it: placeName's "This project", "My library", "Built-in".
QString sheetRulesPlaceName(const QString& library);

// The definition of the design's rules `uid`; empty while it cannot be read.
QJsonObject sheetRulesDefinition(const CommandContext& context, const QString& uid);

// Copy to › My library or This project (`library`) of the design's rules
// `uid`, with the values they have now; false when it was refused.
bool copySheetRulesToLibrary(DocumentHost& host, const QString& uid, const QString& library);

} // namespace mitcad
