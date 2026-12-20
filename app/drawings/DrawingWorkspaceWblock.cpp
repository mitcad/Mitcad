// SPDX-License-Identifier: MIT
// Write Block of 2D drafting (mitcad#5223, app/COMMANDS.md "2D drafting:
// Write Block"): the Drawing tab's Write Block… starts the command line's
// Write Block (wblock) as typed, on the drawing's selection; its source
// steps stay on the command line (Block, Objects or Entire drawing, until
// the owner settles a dialog of its own), and where it asks for the file
// the system's save dialog asks for it, its file types the DXF versions as
// DXF with Model and Layouts… offers them: the path chosen is given to the
// command, the save dialog's own replace question stands for the command's,
// and the file type chosen is its DXF version.
#include "DrawingWorkspace.hpp"

#include <QDebug>
#include <QDir>
#include <QJsonObject>
#include <QTimer>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "DraftCommandLine.hpp"

namespace mitcad::drawings {
namespace {

// The command's id and the prompts of its steps the save dialog answers,
// as the model writes them (core/drafting/src/command/wblock_cmd.rs).
constexpr char kWblock[] = "wblock";
constexpr char kFilePrompt[] = "File name and path";
constexpr char kReplacePrompt[] = "A file of that name is there. Replace it";
constexpr char kVersionPrompt[] = "DXF version";
// The version the writer writes a drawing not read from a file in, which
// the save dialog offers first (app/framework/Dialogs.cpp).
constexpr char kNewDxfVersion[] = "AC1027";

} // namespace

void DrawingWorkspace::writeBlock() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  // Another command running ends first, as a command typed over it
  // would not start.
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  m_writeBlockByDialog = true;
  m_writeBlockFileChosen = false;
  m_writeBlockVersion.clear();
  qDebug().noquote() << QStringLiteral("Write Block started from the Drawing tab: %1").arg(m_drawing);
  m_draftLine->giveText(QString::fromLatin1(kWblock));
}

void DrawingWorkspace::writeBlockAsked(const QJsonObject& response) {
  if (!m_writeBlockByDialog) {
    return;
  }
  // Ended, ended by Esc or another command: the entry's run is over.
  if (response.value(QStringLiteral("command")).toString() != QLatin1String(kWblock)) {
    m_writeBlockByDialog = false;
    return;
  }
  const QString prompt = response.value(QStringLiteral("prompt")).toObject().value(QStringLiteral("prompt")).toString();
  // Answered after the response is shown: the dialog and the inputs are
  // not given from inside the command line's own response.
  if (prompt == QLatin1String(kFilePrompt)) {
    QTimer::singleShot(0, this, [this] { askWriteBlockFile(); });
  } else if (prompt == QLatin1String(kReplacePrompt) && m_writeBlockFileChosen) {
    QTimer::singleShot(0, this, [this] { giveWriteBlockAnswer(kReplacePrompt, QStringLiteral("yes")); });
  } else if (prompt == QLatin1String(kVersionPrompt) && m_writeBlockFileChosen) {
    QTimer::singleShot(0, this, [this] { giveWriteBlockAnswer(kVersionPrompt, m_writeBlockVersion); });
  }
}

void DrawingWorkspace::askWriteBlockFile() {
  if (!m_writeBlockByDialog || m_draftLine->runningCommand() != QLatin1String(kWblock) ||
      m_draftLine->promptText() != QLatin1String(kFilePrompt)) {
    return;
  }
  const QString suggested =
      QDir(dialogStartFolder(DialogGroup::Export, QDir::homePath())).filePath(m_name + QStringLiteral(".dxf"));
  // The DXF version as the dialog's file type (docs/ui-conventions.md "A
  // file's form in its save dialog"): the drawing's own first.
  QString offered = m_answer.value(QStringLiteral("drafting_dxf_version")).toString();
  QString version = offered;
  const QString path = dialogSaveDxfVersion(this, tr("Write Block"), suggested, version);
  if (path.isEmpty()) {
    // The dialog closed unsaved: the command ends, nothing written.
    m_writeBlockByDialog = false;
    m_draftLine->cancel();
    return;
  }
  if (offered.isEmpty()) {
    offered = QString::fromLatin1(kNewDxfVersion);
  }
  rememberDialogFolder(DialogGroup::Export, path);
  const QString name = dxfVersionName(version);
  m_writeBlockVersion = version != offered && !name.isEmpty() ? name : QStringLiteral("own");
  m_writeBlockFileChosen = true;
  qDebug().noquote() << QStringLiteral("Write Block file: %1, DXF %2")
                            .arg(QDir::toNativeSeparators(path), dxfVersionLabel(version));
  m_draftLine->giveText(path);
}

void DrawingWorkspace::giveWriteBlockAnswer(const char* prompt, const QString& answer) {
  if (!m_writeBlockByDialog || m_draftLine->runningCommand() != QLatin1String(kWblock) ||
      m_draftLine->promptText() != QLatin1String(prompt)) {
    return;
  }
  m_draftLine->giveText(answer);
}

} // namespace mitcad::drawings
