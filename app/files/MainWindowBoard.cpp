// SPDX-License-Identifier: MIT
// Insert Board (mitcad#2648, app/COMMANDS.md "Circuit boards"): a
// printed circuit board's .kicad_pcb file linked into the design as a
// component with its footprints' components (insert_board), from Insert ›
// Insert Board…, File › Import and a drop; File › Open of a board makes a
// new design holding it (MainWindowFiles.cpp, startImportedDocument).

#include "../MainWindow.hpp"

#include <QDebug>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>

#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "BoardInsert.hpp"

namespace mitcad {

void MainWindow::registerBoardCommand() {
  CommandDef board;
  board.id = QStringLiteral("insert.board");
  board.name = tr("Insert Board…");
  board.icon = QStringLiteral("insert-component");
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
    qWarning().noquote() << QStringLiteral("Could not insert %1: %2").arg(path, error);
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
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absolutePath();
  QJsonObject result;
  if (!runModelCommand(boardCommand(QFileInfo(path).absoluteFilePath(), choice, base), &result)) {
    *error = m_lastError;
    return false;
  }
  qInfo().noquote() << boardInsertedLine(path, result);
  for (const QJsonValue& message : result.value(QStringLiteral("messages")).toArray()) {
    qInfo().noquote() << QStringLiteral("Board: %1").arg(message.toString());
  }
  showHint(boardInsertedHint(path, result));
  return true;
}

} // namespace mitcad
