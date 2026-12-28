// SPDX-License-Identifier: MIT
// File › Revert (mitcad#6256, GitHub mitcad/Mitcad#1859): the unsaved
// changes dropped and the design's file read again into the same window,
// after a warning. The open is loadDesign's, as any other: the design is
// replaced only once its file was read and computed, so a file that cannot
// be read leaves the open design and its autosave as they were.
#include "../MainWindow.hpp"

#include <QFileInfo>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QScopeGuard>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/OpenSteps.hpp"
#include "FileCommands.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

RevertState MainWindow::revertState() const {
  RevertState state;
  // Edit in Place (mitcad#2321): the mark is the linked design's, the file
  // the assembly's.
  state.inPlace = m_inPlaceHolder.has_value();
  state.readOnly = windowReadOnly();
  state.hasFile = !m_filePath.isEmpty();
  // The title's mark, which updateWindowTitle keeps; it refreshes Revert's
  // state too.
  state.modified = isWindowModified();
  return state;
}

bool MainWindow::confirmRevert() {
  const QString name = documentName();
  qInfo().noquote() << QStringLiteral("Revert question: %1").arg(logname::design(name));
  QMessageBox box(QMessageBox::Warning, tr("Revert"), tr("Revert %1 to its last-saved state?").arg(name),
                  QMessageBox::NoButton, this);
  box.setObjectName(QStringLiteral("revertQuestion"));
  box.setInformativeText(tr("All changes made since the last save will be lost. Undo cannot bring them back."));
  QPushButton* revert = box.addButton(tr("&Revert"), QMessageBox::DestructiveRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(cancel);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  return box.clickedButton() == revert;
}

void MainWindow::revertDocument() {
  if (!revertState().available()) {
    return;
  }
  const QString path = m_filePath;
  if (!confirmRevert()) {
    qInfo().noquote() << QStringLiteral("Revert: canceled");
    return;
  }
  readSavedAgain(path);
}

void MainWindow::readSavedAgain(const QString& path) {
  // A command that computes ends first, as for Close and Open.
  if (deferForNativeCommand([this, path] { readSavedAgain(path); })) {
    return;
  }
  // The window may have turned read-only or taken another design while the
  // question was open.
  if (m_filePath != path || !revertState().available()) {
    qInfo().noquote() << QStringLiteral("Revert: %1 can no longer be reverted").arg(path);
    return;
  }
  // Changes made in place to a linked design and kept (mitcad#2527) are
  // that design's: asked about, as before every other open.
  if (!settleInPlaceEdits()) {
    qInfo().noquote() << QStringLiteral("Revert: canceled");
    return;
  }
  const QString name = documentName();
  const bool linkedSource = m_openedAsLinkedSource;
  const QString document = m_mcpDocumentId; // another one for each document installed
  const QPointer<MainWindow> guard = this;
  QString error;
  bool read = false;
  if (!QFileInfo(path).isFile()) {
    error = tr("The file does not exist.");
  } else {
    // The view stays where it is: the same design again.
    m_keepView = true;
    const auto restore = qScopeGuard([guard] {
      if (guard) {
        guard->m_keepView = false;
      }
    });
    if (const QString failure = runOpenStep(QStringLiteral("reverting %1").arg(name),
                                            [&] { read = settleInPlaceForOpen(path, error) && loadDesign(path, error); });
        !failure.isEmpty()) {
      error = failure;
      read = false;
    }
  }
  if (!guard) {
    return;
  }
  if (!read) {
    if (error.isEmpty()) {
      return; // canceled: loadDesign said so
    }
    qWarning().noquote() << QStringLiteral("Could not revert %1: %2").arg(path, logname::text(error));
    QString message = tr("Could not revert %1:\n%2").arg(name, error);
    if (m_mcpDocumentId == document) {
      message += QLatin1Char('\n') + tr("The design stays open with its unsaved changes.");
    }
    sheetCritical(this, tr("Revert"), message);
    return;
  }
  // Opened by Open Linked Design: Save still names the shared source.
  if (linkedSource) {
    m_openedAsLinkedSource = true;
    updateWindowTitle();
  }
  qInfo().noquote() << QStringLiteral("Reverted %1 to its saved state").arg(m_filePath);
  // Not over a warning of the open (a linked file, fields not read).
  if (m_statusIsHint) {
    showHint(tr("Reverted %1 to its last-saved state.").arg(name));
  }
}

} // namespace mitcad
