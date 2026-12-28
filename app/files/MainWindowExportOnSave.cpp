// SPDX-License-Identifier: MIT
// Export on Save (mitcad#7241, app/command-notes/export-on-save.md): the
// window that sets it (Design Settings › Export on Save in the Browser,
// Manage › Design), the files written after a save the user made
// (ExportOnSaveWriter), what the status bar says of them, the wait at
// closing, and an agent's save that asks for them.
#include "../MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <optional>
#include <utility>

#include <QAbstractButton>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPointer>
#include <QProgressDialog>
#include <QPushButton>
#include <QSettings>
#include <QStringList>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/MessageBand.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/AgentFolders.hpp"
#include "../mcp/LogNames.hpp"
#include "ExportOnSave.hpp"
#include "ExportOnSaveDialog.hpp"
#include "ExportOnSaveText.hpp"
#include "ExportOnSaveWriter.hpp"
#include "FileDialogs.hpp"
#include "Projects.hpp"

namespace mitcad {
namespace {

// What raises the status bar's messages here: the next save takes the last
// one, with its buttons, away (closeMessageSource).
QString messageSource() { return QStringLiteral("export-on-save"); }

QJsonObject queryOf(const char* name) { return {{QStringLiteral("query"), QLatin1String(name)}}; }

QStringList stringsOf(const QJsonValue& value) {
  QStringList texts;
  const QJsonArray entries = value.toArray();
  for (const QJsonValue& entry : entries) {
    texts << entry.toString();
  }
  return texts;
}

// The formats of the setting this MitCad writes, each with its options.
QJsonObject knownFormats(const QJsonObject& setting) {
  const QJsonObject all = setting.value(QStringLiteral("formats")).toObject();
  QJsonObject known;
  for (const QString& format : export_on_save::formats()) {
    if (all.contains(format)) {
      known.insert(format, all.value(format));
    }
  }
  return known;
}

// A line for each file, for the log and the UI tests: "Export on Save:
// step written: /…/Bracket.step", "stl failed (folder_missing): …".
void logAnswer(const QJsonObject& answer) {
  const QJsonArray files = answer.value(QStringLiteral("files")).toArray();
  for (const QJsonValue& value : files) {
    const QJsonObject file = value.toObject();
    const QString code = str(file, "why"); // a word of the model's, no text of the system's
    qInfo().noquote() << QStringLiteral("Export on Save: %1 %2%3: %4")
                             .arg(str(file, "format"), str(file, "status"),
                                  code.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(code),
                                  logname::file(str(file, "path")));
    if (const QString detail = str(file, "detail"); !detail.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Export on Save detail: %1").arg(logname::text(detail));
    }
  }
}

} // namespace

// ---------------------------------------------------------------------------
// The setting

void MainWindow::editExportOnSave() { showExportOnSave(false); }

void MainWindow::showExportOnSave(bool writeNow) {
  if (m_inPlaceHolder) {
    showHint(tr("Finish Edit in Place first: Export on Save is set in the design's own tab."));
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QJsonObject setting;
  try {
    setting = queryObject(queryOf("export_on_save"));
  } catch (const std::exception& e) {
    showError(errorText(e));
    return;
  }
  ExportOnSaveSetup setup;
  setup.design = m_filePath;
  if (!m_filePath.isEmpty()) {
    const ProjectState place = projectOfFile(m_filePath);
    setup.workingCopy = place.kind == ProjectState::Kind::MitCadCloud;
    setup.project = place.isProject() && !setup.workingCopy ? place.root : QString();
  }
  setup.formats = knownFormats(setting);
  {
    const QSettings settings;
    setup.place = {setting.value(QStringLiteral("folder")).toObject(),
                   m_filePath.isEmpty() ? m_exportFolderUnsaved : export_on_save::chosenFolder(settings, m_filePath)};
    setup.lastFolder = export_on_save::lastFolder(settings);
  }
  const export_on_save::FolderPlace before = setup.place;
  const QJsonObject formatsBefore = setup.formats;
  setup.startOptions = [](const QString& format) { return exportStartOptions(format); };
  setup.askOptions = [this](QWidget* parent, const QString& format, const QJsonObject& options) {
    return askExportOptions(parent, format, options, !m_snapshot.occurrences.isEmpty(),
                            format == QStringLiteral("3mf") ? exportPlates() : ExportPlates(), exportFrames());
  };
  setup.askFolder = [](QWidget* parent, const QString& start) {
    return dialogDirectory(parent, tr("Folder for Export on Save"), start);
  };
  ExportOnSaveDialog dialog(std::move(setup), this);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const export_on_save::FolderPlace& place = dialog.place();
  // One undo step for what the design keeps; a folder of this computer
  // never goes into it.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_export_on_save")}};
  const QJsonObject formats = dialog.formats();
  if (formats != formatsBefore) {
    command.insert(QStringLiteral("formats"), formats);
  }
  if (place.folder != before.folder) {
    command.insert(QStringLiteral("folder"), place.folder);
  }
  if (command.size() > 1 && !runModelCommand(command)) {
    return;
  }
  if (place.chosen != before.chosen) {
    QSettings settings;
    export_on_save::setChosenFolder(settings, m_filePath, place.chosen);
    if (m_filePath.isEmpty()) {
      m_exportFolderUnsaved = place.chosen; // kept with the design's first save
    }
  }
  qInfo().noquote() << QStringLiteral("Export on Save: %1")
                           .arg(export_on_save::formatsText(formats.keys()));
  if (writeNow && !formats.isEmpty() && !m_filePath.isEmpty()) {
    // Opened from a file that could not be written: the design is still as
    // it was saved, or the next save writes it.
    if (isModified()) {
      showHint(tr("The next save writes the files."));
    } else {
      exportAfterSave(m_filePath, m_filePath);
    }
  }
}

// ---------------------------------------------------------------------------
// The files of a save

QJsonObject MainWindow::exportOnSaveRequest(const QString& path, const QStringList& formats, bool& folderWanted) const {
  const ProjectState place = projectOfFile(path);
  const bool workingCopy = place.kind == ProjectState::Kind::MitCadCloud;
  const QSettings settings;
  const QString chosen = export_on_save::chosenFolder(settings, path);
  // A MitCad Cloud working copy is no folder the user sees: never written
  // to, whatever the design says.
  folderWanted = workingCopy && chosen.isEmpty();
  QJsonObject request;
  if (place.isProject() && !workingCopy) {
    request.insert(QStringLiteral("project"), place.root);
  }
  if (!chosen.isEmpty()) {
    request.insert(QStringLiteral("folder"), chosen);
  }
  if (formats.contains(QStringLiteral("3mf"))) {
    // The parts in the colors the view shows, as File › Export writes them.
    request.insert(QStringLiteral("colors"), appearanceColors(QStringList()));
  }
  return request;
}

void MainWindow::exportAfterSave(const QString& path, const QString& previous) {
  if (previous.isEmpty()) {
    // The folder chosen before the design had a file.
    if (const QString chosen = std::exchange(m_exportFolderUnsaved, QString()); !chosen.isEmpty()) {
      QSettings settings;
      export_on_save::forget(settings, path);
      export_on_save::setChosenFolder(settings, path, chosen);
    }
  } else if (!sameFolderPath(previous, path)) {
    // Save As: the setting came along; the folder and the files known at
    // this name were not this design's.
    QSettings settings;
    export_on_save::forget(settings, path);
  }
  // An agent's save writes the files only when it asks (mcpSave).
  if (m_mcpRequestActive) {
    return;
  }
  try {
    const Document& document = idleDocument();
    if (!document.exports_on_save()) {
      return;
    }
    closeMessageSource(messageSource()); // the last save's
    const QStringList formats =
        stringsOf(queryObject(queryOf("export_on_save")).value(QStringLiteral("written")));
    bool folderWanted = false;
    const QJsonObject request = exportOnSaveRequest(path, formats, folderWanted);
    if (folderWanted) {
      exportOnSaveEnded(path, export_on_save::folderNotChosen(formats));
      return;
    }
    if (m_exportOnSave == nullptr) {
      m_exportOnSave = new ExportOnSaveWriter(
          [](const QString& design) {
            const QSettings settings;
            return export_on_save::writtenFiles(settings, design);
          },
          this);
      connect(m_exportOnSave, &ExportOnSaveWriter::finished, this, &MainWindow::exportOnSaveEnded);
    }
    m_exportOnSave->write(document, path, request);
  } catch (const std::exception& e) {
    // The design is saved; only its files are not written.
    qWarning().noquote() << QStringLiteral("Export on Save: %1").arg(logname::text(modelText(e)));
    showWarning(tr("The design is saved. Its exports were not written: %1").arg(modelMessage(errorText(e))));
  }
}

void MainWindow::exportOnSaveEnded(const QString& design, const QJsonObject& answer) {
  logAnswer(answer);
  {
    QSettings settings;
    export_on_save::noteWritten(settings, design, answer);
  }
  m_exportOnSaveAnswer = answer; // closing says it itself (finishExportOnSave)
  if (!m_exportOnSaveClosing) {
    tellExportOnSave(design, answer);
  }
}

void MainWindow::tellExportOnSave(const QString& design, const QJsonObject& answer) {
  const export_on_save::Outcome outcome = export_on_save::outcomeOf(answer, design);
  if (outcome.text.isEmpty()) {
    return;
  }
  if (!outcome.problem()) {
    // Quietly: a message that waits, and a command's own hint, stay.
    if ((m_session || isProblem(m_statusLevel)) && m_messages != nullptr) {
      m_messages->post(outcome.text, NoticeLevel::Hint);
    } else {
      showHint(outcome.text);
    }
    return;
  }
  const auto ofThisDesign = [this, design] { return !m_filePath.isEmpty() && sameFolderPath(m_filePath, design); };
  MessageButton folder;
  folder.label = tr("Folder…");
  folder.tooltip = tr("Opens Export on Save, where the folder is chosen");
  folder.run = [this, ofThisDesign] {
    if (ofThisDesign()) {
      showExportOnSave(true);
    }
  };
  if (!outcome.foreign.isEmpty()) {
    showActionStatus(outcome.text, NoticeLevel::Warning, tr("Replace"),
                     [this, design, answer] { replaceForeignExports(design, answer); }, messageSource(),
                     tr("Replaces what is there now and on each later save"), folder);
    return;
  }
  MessageButton details;
  details.label = tr("Details");
  details.tooltip = tr("Shows each file that was not written, and why");
  // Details answers the message, whose buttons go with it: the window it
  // opens has Folder… too.
  details.run = [this, text = outcome.details, chooseFolder = folder.run] {
    QMessageBox box(QMessageBox::Warning, tr("Export on Save"), text, QMessageBox::Ok, this);
    const QAbstractButton* other = box.addButton(tr("Folder…"), QMessageBox::ActionRole);
    box.setDefaultButton(QMessageBox::Ok);
    box.setEscapeButton(QMessageBox::Ok);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() == other) {
      chooseFolder();
    }
  };
  showActionStatus(outcome.text, NoticeLevel::Warning, folder.label, folder.run, messageSource(), folder.tooltip,
                   details);
}

bool MainWindow::replaceForeignExports(const QString& design, const QJsonObject& answer) {
  {
    QSettings settings;
    export_on_save::allowReplacing(settings, design, answer);
  }
  try {
    if (m_exportOnSave != nullptr && m_exportOnSave->replaceForeign(design)) {
      return true;
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Export on Save: %1").arg(logname::text(modelText(e)));
  }
  showHint(tr("The next save writes the files."));
  return false;
}

void MainWindow::finishExportOnSave() {
  const auto running = [this] { return m_exportOnSave != nullptr && m_exportOnSave->running(); };
  m_exportOnSaveClosing = true;
  bool again = running() || !m_exportOnSaveAnswer.isEmpty();
  while (again) {
    again = false;
    if (running()) {
      QProgressDialog dialog(tr("Writing the exports of %1 before it closes…\nSkip leaves the files of the save "
                                "before this one.")
                                 .arg(documentName()),
                             tr("&Skip"), 0, 0, this);
      dialog.setObjectName(QStringLiteral("exportOnSaveClosing"));
      dialog.setWindowTitle(tr("Export on Save"));
      dialog.setWindowModality(Qt::WindowModal);
      prepareProgressDialog(&dialog);
      dialog.setMinimumDuration(300);
      bool skipped = false;
      connect(&dialog, &QProgressDialog::canceled, &dialog, [&skipped] { skipped = true; });
      qInfo().noquote() << QStringLiteral("Export on Save: closing waits for the files");
      waitDialogUntil([&] { return skipped || !running(); });
      dialog.reset();
      if (skipped) {
        qInfo().noquote() << QStringLiteral("Export on Save: skipped at closing");
        m_exportOnSaveAnswer = QJsonObject();
        letExportOnSaveGo();
        break;
      }
    }
    // The status bar goes with the window, so what went wrong is said here.
    const QJsonObject answer = std::exchange(m_exportOnSaveAnswer, QJsonObject());
    const export_on_save::Outcome outcome = export_on_save::outcomeOf(answer, m_filePath);
    if (!outcome.problem()) {
      break;
    }
    if (outcome.foreign.isEmpty()) {
      sheetWarning(this, tr("Export on Save"), outcome.text + QStringLiteral("\n\n") + outcome.details);
      break;
    }
    QMessageBox box(QMessageBox::Question, tr("Export on Save"), outcome.text, QMessageBox::NoButton, this);
    box.setInformativeText(tr("The design is saved either way."));
    const QAbstractButton* replace = box.addButton(tr("&Replace"), QMessageBox::AcceptRole);
    box.setDefaultButton(box.addButton(tr("&Keep"), QMessageBox::RejectRole));
    prepareModal(&box);
    execDialog(&box);
    again = box.clickedButton() == replace && replaceForeignExports(m_filePath, answer);
  }
  m_exportOnSaveClosing = false;
}

void MainWindow::letExportOnSaveGo() {
  if (m_exportOnSave != nullptr) {
    m_exportOnSave->letGo(); // deletes itself
    m_exportOnSave = nullptr;
  }
}

// ---------------------------------------------------------------------------
// An agent's save

QJsonObject MainWindow::exportSavedForAgent(bool overwrite) {
  // The design is saved whatever becomes of its files: a reason, never a
  // refusal of the save. The reasons go to the agent, in English.
  const auto notExported = [](const QString& reason) { return QJsonObject{{QStringLiteral("error"), reason}}; };
  try {
    if (!idleDocument().exports_on_save()) {
      return {{QStringLiteral("files"), QJsonArray()}};
    }
    if (autosaveMarker() >= 0) {
      return notExported(QStringLiteral("Finish the sketch before exporting: editing it rolls the later features back."));
    }
    if (m_exportOnSave != nullptr && m_exportOnSave->running()) {
      return notExported(QStringLiteral("The files of an earlier save are still being written: save again in a moment."));
    }
    const QStringList formats =
        stringsOf(queryObject(queryOf("export_on_save")).value(QStringLiteral("written")));
    bool folderWanted = false;
    QJsonObject command = exportOnSaveRequest(m_filePath, formats, folderWanted);
    if (folderWanted) {
      return notExported(QStringLiteral("The design has no folder for its files on this computer: the user chooses it "
                                        "in Export on Save."));
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("write_export_on_save"));
    command.insert(QStringLiteral("design"), m_filePath);
    {
      const QSettings settings;
      command.insert(QStringLiteral("written"), export_on_save::writtenFiles(settings, m_filePath));
    }
    command.insert(QStringLiteral("replace"), overwrite);
    // Where they would go, checked as model_export's path before any is
    // written. MitCad's own files of the last save are replaced; another
    // file only with overwrite, which the model sees to.
    QJsonObject plan = command;
    plan.insert(QStringLiteral("plan"), true);
    QJsonObject planned;
    if (!runCommand(plan, &planned)) {
      return notExported(m_lastModelError);
    }
    const QJsonArray files = planned.value(QStringLiteral("files")).toArray();
    for (const QJsonValue& value : files) {
      const QString path = str(value.toObject(), "path");
      if (path.isEmpty()) {
        continue; // it has no folder: the write says why
      }
      // A folder kept in the design may not be there yet: the one it is
      // made in counts.
      const QFileInfo info(path);
      QString folder = info.absolutePath();
      while (!QFileInfo(folder).isDir() && QFileInfo(folder).absolutePath() != folder) {
        folder = QFileInfo(folder).absolutePath();
      }
      QString reason;
      if (mcp::agentOutputPath(QDir(folder).filePath(info.fileName()), true, reason).isEmpty()) {
        return notExported(reason);
      }
    }
    QJsonObject answer;
    if (!runCommand(command, &answer)) {
      return notExported(m_lastModelError);
    }
    logAnswer(answer);
    QSettings settings;
    export_on_save::noteWritten(settings, m_filePath, answer);
    return answer;
  } catch (const std::exception& e) {
    return notExported(modelText(e));
  }
}

} // namespace mitcad
