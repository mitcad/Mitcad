// SPDX-License-Identifier: MIT
#pragma once

// Insert Board (mitcad#2648, app/COMMANDS.md "Circuit boards"): the
// choices a `.kicad_pcb` board is linked with, the dialog that asks them,
// the insert_board command they make and the log line of its answer.

#include <optional>

#include <QJsonObject>
#include <QString>

class QWidget;

namespace mitcad {

// Which holes are drilled (all, mounting, none) and whether the outer
// copper and the silkscreen come in as thin bodies; remembered as
// import/boardHoles, import/boardCopper and import/boardSilkscreen.
struct BoardChoice {
  QString holes = QStringLiteral("all");
  bool copper = false;
  bool silkscreen = false;
};

// Whether a path names a board file (.kicad_pcb).
bool isBoardFile(const QString& path);

// The choices made last (the defaults the first time).
BoardChoice savedBoardChoice();

// The Insert Board dialog for `file`: Holes, Copper, Silkscreen and
// Insert; the choices made, remembered, or none when cancelled.
std::optional<BoardChoice> askBoardInsert(QWidget* parent, const QString& file);

// The insert_board command of `file` (an absolute path) with `choice`;
// `base` the design file's folder, or empty for a design not saved yet.
QJsonObject boardCommand(const QString& file, const BoardChoice& choice, const QString& base);

// The log line of insert_board's answer: `Inserted board <file> as <name>:
// <n> component(s), <h> hole(s), <b> box(es)`.
QString boardInsertedLine(const QString& file, const QJsonObject& result);

// The status bar's line about it: what came in, and how many footprints a
// box stands for.
QString boardInsertedHint(const QString& file, const QJsonObject& result);

} // namespace mitcad
