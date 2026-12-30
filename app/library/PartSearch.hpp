// SPDX-License-Identifier: MIT
#pragma once

// What a component search asks for (mitcad#7930;
// app/command-notes/library-search-language.md): the words of the search
// field may be of the interface's language beside English ones, which the
// model's search knows by itself (library_search, library_match). MitCad
// Cloud does not: it is asked for their English words too.
// The unit test part_picker_data reads both.

#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/Language.hpp"

namespace mitcad {

// The library command `name` that searches for `text` in the language.
QJsonObject searchQuestion(const char* name, const QString& text, const QString& language = interfaceLanguage());

// The searches that MitCad Cloud is asked for in place of the field's text.
struct CloudSearches {
  QString text;        // the user's words
  QStringList english; // what they are in English, a question each
};
// Those of an answer to a search question, for the corrected words when it
// has them.
CloudSearches cloudSearches(const QJsonObject& answer);

} // namespace mitcad
