// SPDX-License-Identifier: MIT
// Simulation is experimental: see ExperimentalNotice.hpp.
#include "ExperimentalNotice.hpp"

#include "../framework/Command.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>

namespace mitcad::simulate {
namespace {

InputDef noticeRow(const QString& text, NoticeLevel level) {
  return noteInput(
      QStringLiteral("experimental"),
      [text, level](const CommandState&) {
        InputNote note;
        note.notice = text;
        note.noticeLevel = level;
        return note;
      },
      nullptr);
}

} // namespace

QString experimentalText() {
  return QCoreApplication::translate(
      "SimulationNotice", "MitCad Simulate is experimental: its results can be wrong. Do not size a real part, wing or "
                          "machine by them alone. Check them by hand or with another program.");
}

QString experimentalAircraftText() {
  return QCoreApplication::translate(
      "SimulationNotice", "MitCad Simulate is experimental: its results can be wrong. Do not size a real aircraft by "
                          "them alone. Check them by hand or with another program.");
}

QString experimentalLine() {
  return QCoreApplication::translate("SimulationNotice", "Experimental: check these results");
}

InputDef experimentalBox() { return noticeRow(experimentalText(), NoticeLevel::Warning); }

InputDef experimentalNote(const QString& answer) {
  return noticeRow(experimentalLine(), NoticeLevel::Information).withVisible([answer](const CommandState& state) {
    const QJsonObject results = state.object(answer);
    const QJsonValue rows = results.value(QStringLiteral("rows"));
    return !results.isEmpty() && results.value(QStringLiteral("solved")).toBool(true) &&
           !results.contains(QStringLiteral("why")) && (!rows.isArray() || !rows.toArray().isEmpty());
  });
}

} // namespace mitcad::simulate
