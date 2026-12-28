// SPDX-License-Identifier: MIT
// The sheet rules of the libraries in the sheet commands (mitcad#6984,
// GitHub mitcad/Mitcad#1968; reference/sheet-metal.md, "The Sheet Rules
// Library"): the Rules choices list them under their place, the Sheet Rules
// panel starts from them, and the Sheet Rules Library window
// (files/SheetRulesLibraryDialog) names them the same.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QVector>

#include "CommandSupport.hpp"
#include "SheetRulesCopy.hpp"

namespace mitcad::cmd {

// Rules of a library as a choice offers them.
struct LibraryRules {
  QString key;     // the choice's value: `library:<place>:<id>`
  QString library; // project, user or built_in, as the model's commands name it
  QString id;
  QString name;
  QString shownName; // sheetRulesShownName
  int version = 0;
  bool forMaterial = false; // for the material of the sheet to come
  QJsonObject rules;        // the values, lengths in millimetres
};

// The name of library rules as lists and choices show it: a built-in one's
// material in the interface language, else the name.
QString sheetRulesShownName(const QString& library, const QString& category, const QString& name);
// The allowance's method in words, with a K-factor's value: "K 0.33",
// "Bend Table".
QString sheetRulesAllowanceText(const QJsonObject& rules);

// The project's folder, whose library is This project; empty outside one.
QString sheetRulesProject(const CommandContext& context);

// Reads the libraries again, as a panel starts: rules made or changed in
// the window are offered at the next start. `body`: the body the sheet is
// made of, whose material's rules come first; without it the material of
// new bodies.
void readSheetRulesLibrary(const CommandContext& context, const QString& body = QString());
// The libraries' rules as options, each place under its heading, in it those
// for the sheet's material first; empty without any. Read again when `body`
// is another than read for.
Choices libraryRulesChoices(const CommandContext& context, const QString& body = QString());

// Whether a choice's value names library rules.
bool isLibraryRules(const QString& choice);
// The rules it names, as last read; null when there are none.
const LibraryRules* libraryRulesOf(const QString& choice);
// The rules it names as a definition's `rules`: `{"library_rules":
// {"library", "id", "project"}}`, which the model replaces by their copy.
QJsonObject libraryRulesValue(const QString& choice, const CommandContext& context);
// Their name for a description's log line.
QString libraryRulesName(const QString& choice);

// Library rules with their lengths as the panel's texts ("1.5 mm").
QJsonObject rulesAsTexts(const QJsonObject& rules);

} // namespace mitcad::cmd
