// SPDX-License-Identifier: MIT
#pragma once

// The result lines of Kerf Cuts' and Bend Board's panels, from what their
// previews report. Each line is one whole translated text whose placeholders
// are only names, numbers and sizes (docs/development.md, "Code
// conventions"), and a size has a nonbreaking space before its unit
// (docs/ui/words.md, "Values and keys").

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::cmd {

// The design's length unit: its name ("mm", "in") and its size in mm.
struct ResultUnit {
  QString name;
  double millimetres = 1.0;
};

// One bend of the `bend_board` report, by the name of its Kerf Cuts.
QString bendResultLine(const QJsonObject& bend, const QString& kerfCuts, const ResultUnit& unit);

// The `kerf_cuts` report's layout, a line for each thing it says.
QStringList kerfCutsResultLines(const QJsonObject& layout, const ResultUnit& unit);

} // namespace mitcad::cmd
