// SPDX-License-Identifier: MIT
#pragma once

// Insert Board (mitcad#2648, app/COMMANDS.md "Circuit boards"): the
// choices a `.kicad_pcb` board is linked with, the dialog that asks them,
// the insert_board command they make and the log line of its answer.

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// Which holes are drilled (all, mounting, none), whether the outer copper
// and the silkscreen come in as thin bodies, whether stand-ins come in for
// footprints without a 3D model that can be read and whether the parts
// left out of the bill of materials come in with their models
// (mitcad#3193); remembered as import/boardHoles, import/boardCopper,
// import/boardSilkscreen, import/boardStandIns and import/boardBomExcluded.
struct BoardChoice {
  QString holes = QStringLiteral("all");
  bool copper = false;
  bool silkscreen = false;
  bool standIns = true;
  bool bomExcluded = false;
};

// Whether a path names a board file (.kicad_pcb).
bool isBoardFile(const QString& path);

// The choices made last (the defaults the first time).
BoardChoice savedBoardChoice();

// The Insert Board dialog for `file`: Holes, Copper, Silkscreen, Stand-ins,
// Parts left out of the BOM and Insert; the choices made, remembered, or
// none when cancelled.
std::optional<BoardChoice> askBoardInsert(QWidget* parent, const QString& file);

// The insert_board command of `file` (an absolute path) with `choice`;
// `base` the design file's folder, or empty for a design not saved yet.
QJsonObject boardCommand(const QString& file, const BoardChoice& choice, const QString& base);

// Board Options (mitcad#2847): the dialog of the linked board `name`,
// read from `file` (its name), starting from its options `current`
// (object name `boardOptions`: Holes, Copper, Silkscreen, Stand-ins, Parts
// left out of the BOM, OK); the choices made, or none when canceled. Not
// remembered: Insert Board's choices stay.
std::optional<BoardChoice> askBoardOptions(QWidget* parent, const QString& name, const QString& file,
                                           const BoardChoice& current);

// The choices of the `board_options` query's answer, or of the
// `components` query's `board` (the defaults where it says nothing).
BoardChoice boardChoiceOf(const QJsonObject& options);

// The set_board_options command of the linked board `component` with
// `choice`; `base` the design file's folder, or empty.
QJsonObject boardOptionsCommand(const QString& component, const BoardChoice& choice, const QString& base);

// The log line of insert_board's answer: `Inserted board <file> as <name>:
// <n> component(s), <h> hole(s), <b> box(es)`.
QString boardInsertedLine(const QString& file, const QJsonObject& result);

// The status bar's line about it: what came in, how many footprints a box
// stands for, and the copper or silkscreen layers that could not be built
// and are left out (mitcad#3009).
QString boardInsertedHint(const QString& file, const QJsonObject& result);

// Its log: the line above, each of its messages, and a warning for each
// layer left out.
void logBoardInserted(const QString& file, const QJsonObject& result);

// The words of the layers left out (`layers_left_out` keys): "2 layers
// could not be built and are left out: the top copper, the bottom
// silkscreen (the log says why)."; empty when there are none.
QString boardLayersLeftOutText(const QJsonArray& keys);

// The log's warnings about the layers a linked board read again left out
// (mitcad#3161), one per layer: of `update_link`'s or `update_links`'s
// answer (each board with its name and keys) or of `set_board_options`'s
// (the keys of the one board, named `board`).
QStringList linkedBoardLayersLeftOutLines(const QJsonObject& result, const QString& board = QString());

} // namespace mitcad
