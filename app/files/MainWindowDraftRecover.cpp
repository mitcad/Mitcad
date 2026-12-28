// SPDX-License-Identifier: MIT
// Recover of a damaged DXF or DWG file (mitcad#5229, app/COMMANDS.md "2D
// drafting: Recover of a damaged drawing file"): File › Open of a .dxf or
// .dwg that the reader refuses asks whether to recover it (a Question
// dialog with the reader's reason, Recover or Cancel), and Recover typed on
// the drafting command line names such a file. Either opens the file as
// File › Open does, a new design, with the model's `recover`: the DXF file
// read here (drafting_import_dxf), the .dwg in the import process
// (drafting_import_dwg). The file itself is never written; saving the new
// design is the user's. What was mended is said once on the status line,
// where each fault was goes to the log (drawings/DraftRecoverReport).
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <QDebug>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonValue>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QRegularExpression>
#include <QTimer>

#include "../drawings/DraftRecoverReport.hpp"
#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/OpenSteps.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

bool MainWindow::offerDraftRecover(const QString& path, const QString& error) {
  if (!drawings::isDraftRecoverable(path)) {
    return false;
  }
  const QString name = QFileInfo(path).fileName();
  qInfo().noquote() << QStringLiteral("Recover offered for %1: %2")
                           .arg(logname::file(name), logname::text(error.simplified()));
  // A question (docs/ui-conventions.md "Messages and severity"): the
  // reader's reason, what Recover does, and the action's word.
  QMessageBox box(QMessageBox::Question, tr("Recover"), tr("Could not open %1.").arg(name), QMessageBox::Cancel,
                  this);
  // The reader's reason in words, without where in the file it was (UI
  // conventions, Recover: a line or an offset goes to the log alone,
  // mitcad#5347), as a sentence.
  QString reason = error.simplified();
  reason.remove(QRegularExpression(QStringLiteral("^DXF line [0-9]+:\\s*")));
  while (reason.endsWith(QLatin1Char('.'))) {
    reason.chop(1);
  }
  const QString said = reason.isEmpty() ? tr("The file is damaged.") : tr("The file is damaged: %1.").arg(reason);
  box.setInformativeText(tr("%1\n\nRecover reads what can be read of the file into a new design and fixes the "
                            "defects Audit finds. The file itself is not changed.")
                             .arg(said));
  QPushButton* recover = box.addButton(tr("Recover"), QMessageBox::AcceptRole);
  box.setDefaultButton(recover);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != recover) {
    qInfo().noquote() << QStringLiteral("Recover declined for %1").arg(logname::file(name));
    return true;
  }
  qInfo().noquote() << QStringLiteral("Recover taken for %1").arg(logname::file(name));
  // After the dialog has gone: the open shows its own progress.
  const QPointer<MainWindow> guard = this;
  QTimer::singleShot(0, this, [guard, path] {
    if (guard) {
      guard->openDrawingRecovered(path);
    }
  });
  return true;
}

void MainWindow::openDrawingRecovered(const QString& path) {
  const QPointer<MainWindow> guard = this;
  const QString name = QFileInfo(path).fileName();
  // A new design, as File › Open makes one: this window's when it opens
  // files in place, after its changes are asked about.
  const bool replacing = m_windowManager == nullptr || GeneralSettings::load().openInCurrentWindow;
  if (replacing && !maybeSaveBeforeOpen()) {
    return;
  }
  if (!guard) {
    return;
  }
  // The open that follows (this window's or a new one's) reads it with
  // Recover: a .dxf file here, a .dwg in the import process.
  drawings::markDraftRecover(path);
  qInfo().noquote() << QStringLiteral("Recovering %1").arg(logname::file(name));
  QString error;
  bool opened = false;
  if (const QString failure = runOpenStep(QStringLiteral("recovering %1").arg(name), [&] {
        opened = m_windowManager != nullptr ? m_windowManager->openFile(this, path, error, replacing) != nullptr
                                            : openFile(path, error);
      });
      !failure.isEmpty()) {
    error = failure;
    opened = false;
  }
  if (!opened) {
    // (Not taken by an open that failed first.)
    drawings::takeDraftRecover(path);
  }
  if (!guard || opened || error.isEmpty()) {
    return;
  }
  const QString file = QDir::toNativeSeparators(path);
  const QString said = tr("Could not recover %1:\n%2");
  const QString message = said.arg(file, error);
  qWarning().noquote() << said.arg(logname::file(file), logname::text(error));
  sheetCritical(this, tr("Recover"), message);
}

QString MainWindow::noteDraftRecovered(const QString& name, const QJsonObject& answer) {
  const QJsonObject recovered = answer.value(QStringLiteral("recovered")).toObject();
  if (recovered.isEmpty()) {
    return QString();
  }
  // The model's summary and where each fault was: for the log and the UI
  // tests, never for the status line.
  qInfo().noquote() << drawings::draftRecoverLog(logname::file(name), recovered);
  for (const QJsonValue& detail : recovered.value(QStringLiteral("details")).toArray()) {
    qInfo().noquote() << QStringLiteral("Recover detail: %1").arg(detail.toString());
  }
  return drawings::draftRecoverMessage(name, recovered);
}

void MainWindow::connectDraftRecover() {
  connect(m_drawingWorkspace, &drawings::DrawingWorkspace::recoverRequested, this, [this](const QString& path) {
    // After the command line's response: the open may ask about this
    // design's changes.
    const QPointer<MainWindow> guard = this;
    QTimer::singleShot(0, this, [guard, path] {
      if (guard) {
        guard->openDrawingRecovered(path);
      }
    });
  });
}

} // namespace mitcad
