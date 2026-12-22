// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <vector>

#include <QJsonArray>
#include <QString>
#include <QStringList>

#include "../framework/NoticeLevel.hpp"

namespace mitcad::sketch {

// The model's texts the Sketch Palette shows, in the interface language
// (mitcad#5922, docs/translations.md "The model's messages"). The model
// writes them in English; the palette compares and logs the English and
// shows `shown(english)`, modelMessage in the application, a catalogue of
// their own in the tests.
using ShownText = std::function<QString(const QString& english)>;

// A solve notice as the palette lists it (mitcad#1040, mitcad#1992).
struct PaletteNotice {
  NoticeLevel level = NoticeLevel::Information;
  QString english; // the model's text, as the log and the UI tests read it
  QString shown;   // as the palette shows it
  QString target;  // the constraint a link selects, or empty
};

// The sketch query's `notices` the palette lists: an error not (the status
// says it), a warning not when `warnings` lists it already (compared in
// English, before it is translated), each message as `shown` gives it.
std::vector<PaletteNotice> paletteNotices(const QJsonArray& notices, const QStringList& warnings,
                                          const ShownText& shown);

// A warning of the palette's list as it shows it: `shown` of its English,
// in the acknowledged warning's words when `acknowledged` (mitcad#3956).
QString paletteWarningText(const QString& english, bool acknowledged, const ShownText& shown);

} // namespace mitcad::sketch
