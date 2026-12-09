// SPDX-License-Identifier: MIT
#pragma once

// The Hole panel's lists whose options follow other inputs
// (commands/HoleCommands.cpp, InputDef::withChoices), header only so that
// app.unit reads them (tests/hole_choice_labels.cpp). The panel shows such
// a list's labels as they are given (mitcad#3938): the command's own words
// are translated here, in the context Choice where the catalogues have
// them. (The User Preset row, whose presets keep the names the user typed:
// holePresetChoices, HolePresets.hpp, mitcad#3934.)

#include <QCoreApplication>
#include <QPair>
#include <QString>
#include <QVector>

namespace mitcad::cmd {

// The placement choice's name of a placement kept as it was (`type`:
// `face_offsets`, `cylinder_offset`, `plane`, else the earlier positions).
inline QString holeKeptPlacementName(const QString& type) {
  if (type == QStringLiteral("face_offsets")) {
    return QCoreApplication::translate("Choice", "From Two Edges");
  }
  if (type == QStringLiteral("cylinder_offset")) {
    return QCoreApplication::translate("Choice", "Along a Shaft");
  }
  if (type == QStringLiteral("plane")) {
    return QCoreApplication::translate("Choice", "On a Plane");
  }
  return QCoreApplication::translate("Choice", "Earlier Positions");
}

// The Placement row: by a pick or from a sketch's points; a hole made
// before with a placement kept as it was (`kept` true, of `keptType`)
// offers it too (mitcad#733).
inline QVector<QPair<QString, QString>> holePlacementChoices(bool kept, const QString& keptType) {
  QVector<QPair<QString, QString>> options{
      {QStringLiteral("face"), QCoreApplication::translate("Choice", "By Pick")},
      {QStringLiteral("sketch"), QCoreApplication::translate("Choice", "From Sketch")}};
  if (kept) {
    options.append({QStringLiteral("positions"), holeKeptPlacementName(keptType)});
  }
  return options;
}

} // namespace mitcad::cmd
