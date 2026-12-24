// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonObject>
#include <QString>
#include <QStringList>

// The MitCad symbol library's names and groups in the program's language
// (mitcad#6225, app/COMMANDS.md "The Symbol Library"). The set itself is the
// model's (core/drafting/src/symbols/standard/*.txt), in English; its texts
// are listed here so that they are translated as every other text of the
// UI. The unit test symbol_library checks the list against the set.
namespace mitcad::symbols {

// Every English name and group level listed.
QStringList symbolTexts();
// A name or a group level as shown: translated, or as it is when it is not
// MitCad's own.
QString shownSymbolText(const QString& english);
// A group's path as shown ("Electrical/Switching": each level translated).
QString shownSymbolGroup(const QString& group);
// The English texts with what is shown for them, for the `symbols` query's
// search (`shown`); only those that differ.
QJsonObject shownSymbolTexts();
// A library as the UI names it: This Design, My Library, MitCad.
QString symbolLibraryTitle(const QString& library);

} // namespace mitcad::symbols
