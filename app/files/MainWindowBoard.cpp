// SPDX-License-Identifier: MIT
// Insert Board (mitcad#2648, app/COMMANDS.md "Circuit boards"): a
// printed circuit board's .kicad_pcb file linked into the design as a
// component with its footprints' components (insert_board), from Insert ›
// Insert Board…, File › Import and a drop; File › Open of a board makes a
// new design holding it (MainWindowFiles.cpp, startImportedDocument).
// Board Options… of a linked board reads it again with other options
// (mitcad#2847, set_board_options).

#include "../MainWindow.hpp"

#include <exception>
#include <optional>

#include <QDebug>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "BoardInsert.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::registerBoardCommand() {
  CommandDef board;
  board.id = QStringLiteral("insert.board");
  board.name = tr("Insert Board…");
  board.icon = QStringLiteral("insert-board");
  board.tooltip = tr("Links a circuit board from its .kicad_pcb file with its components");
  board.kind = CommandDef::Kind::Action;
  board.mode = CommandDef::Mode::Model;
  board.keywords = {QStringLiteral("pcb"),     QStringLiteral("kicad"),   QStringLiteral("kicad_pcb"),
                    QStringLiteral("circuit"), QStringLiteral("board"),   QStringLiteral("electronics"),
                    QStringLiteral("printed circuit board")};
  board.run = [this] { insertBoard(); };
  m_registry->add(board);
}

void MainWindow::insertBoard() {
  const QString path =
      dialogOpenFileName(this, tr("Insert Board"), dialogFolder(DialogGroup::Import),
                         tr("Circuit boards (*.kicad_pcb *.KICAD_PCB);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  QString error;
  if (!importBoard(path, true, &error) && !error.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Could not insert %1: %2").arg(path, logname::text(error));
    sheetWarning(this, tr("Insert Board"), tr("Could not insert %1:\n%2").arg(QDir::toNativeSeparators(path), error));
  }
}

bool MainWindow::importBoard(const QString& path, bool interactive, QString* error) {
  if (!canChangeModel()) {
    *error = changeBlockedReason();
    return false;
  }
  BoardChoice choice = savedBoardChoice();
  if (interactive) {
    const std::optional<BoardChoice> chosen = askBoardInsert(this, path);
    if (!chosen) {
      error->clear();
      return false;
    }
    choice = *chosen;
  }
  // Relative to the design's folder once it is saved, so that the link is
  // followed from there (as Insert Component's).
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(editedDesignFile()).absolutePath();
  QJsonObject result;
  if (!runModelCommand(boardCommand(QFileInfo(path).absoluteFilePath(), choice, base), &result)) {
    *error = m_lastError;
    return false;
  }
  logBoardInserted(path, result);
  showHint(boardInsertedHint(path, result));
  return true;
}

void MainWindow::editBoardOptions(const QString& component, const QString& name) {
  // Board Options… (mitcad#2847): the options a linked board is read with
  // (board_options), chosen again in the dialog and the board read again
  // with them (set_board_options, one undo step `Board Options of <name>`).
  // As Update Link: the board's file is followed from the design's folder,
  // so a design not saved yet is not read again (the model refuses it).
  if (m_filePath.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Board Options of %1: the design is not saved").arg(logname::file(name));
    showWarning(tr("Save the design first: a linked board is read again from the design's folder."));
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QJsonObject answer;
  try {
    answer = queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("board_options")},
                                     {QStringLiteral("component"), component}});
  } catch (const std::exception& e) {
    showError(tr("Could not read the options of %1: %2").arg(name, errorText(e)));
    return;
  }
  const std::optional<BoardChoice> chosen =
      askBoardOptions(this, name, answer.value(QStringLiteral("file")).toString(), boardChoiceOf(answer));
  if (!chosen) {
    return;
  }
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(editedDesignFile()).absolutePath();
  QJsonObject result;
  if (!runModelCommand(boardOptionsCommand(component, *chosen, base), &result)) {
    return; // the model's refusal is shown
  }
  const bool changed = result.value(QStringLiteral("changed")).toBool();
  QStringList lines;
  for (const QJsonValue& message : result.value(QStringLiteral("messages")).toArray()) {
    lines << message.toString();
    qInfo().noquote() << QStringLiteral("Board: %1").arg(logname::text(message.toString()));
  }
  qInfo().noquote() << QStringLiteral("Board Options of %1: %2, %3 line(s)")
                           .arg(logname::file(name),
                                changed ? QStringLiteral("read again") : QStringLiteral("unchanged"))
                           .arg(lines.size());
  // The copper or silkscreen layers that could not be built (mitcad#3161),
  // as Insert Board says them.
  for (const QString& line : linkedBoardLayersLeftOutLines(result, name)) {
    qWarning().noquote() << logname::text(line);
  }
  QString hint = changed ? tr("Read %1 again with the new options.").arg(name)
                         : tr("%1 is read with these options already.").arg(name);
  const QString layers = boardLayersLeftOutText(result.value(QStringLiteral("layers_left_out")).toArray());
  if (!layers.isEmpty()) {
    hint += QLatin1Char(' ') + layers;
  }
  showHint(hint);
}

} // namespace mitcad
