// SPDX-License-Identifier: MIT
// File › Project › Export Drawing Pack… (mitcad#3493, app/COMMANDS.md
// "Export Drawing Pack"): the project's designs listed in the dialog
// (files/DrawingPackDialog.hpp); a design checked there is read without a
// window, as its saved file or a saved version, and computed as a job of
// this window's worker (files/DrawingPack.hpp), and kept until the dialog
// closes, so that what it offered, what is written and what Retry Failed
// writes again come from the same reading. Nothing changes a design: the
// designs read are copies that are never saved. The planar faces selected
// in this window, when its design is in the project, are offered as Face
// DXFs of that design; every design read offers its bodies' planar faces
// as well (mitcad#3531), whether it is open in a window or not.
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <algorithm>
#include <map>
#include <optional>

#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QSettings>
#include <QtLogging>

#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "DrawingPack.hpp"
#include "DrawingPackDialog.hpp"
#include "Projects.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

CommandDef MainWindow::drawingPackCommand() {
  CommandDef def;
  def.id = QStringLiteral("file.export_drawing_pack");
  def.name = tr("Export Drawing Pack…");
  def.icon = QStringLiteral("export");
  def.tooltip = tr("Writes chosen designs' STEP, 3MF, drawing PDF and DXF files into one folder");
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Any;
  def.keywords = {QStringLiteral("drawing pack"), QStringLiteral("pack prefix"), QStringLiteral("bulk export"),
                  QStringLiteral("batch export"), QStringLiteral("deliverables"), QStringLiteral("step"),
                  QStringLiteral("3mf"),          QStringLiteral("pdf"),         QStringLiteral("dxf"),
                  QStringLiteral("flat pattern"), QStringLiteral("project")};
  def.run = [this] { exportDrawingPack(); };
  def.enabled = [this] { return m_project.isProject(); };
  def.disabledReason = [] { return tr("no project is open"); };
  return def;
}

void MainWindow::exportDrawingPack() {
  if (!m_project.isProject()) {
    qInfo().noquote() << QStringLiteral("Export Drawing Pack: no project is open");
    showHint(tr("Export Drawing Pack is for an open project."));
    return;
  }
  const QString root = m_project.root;
  QStringList paths;
  for (const QJsonValue& value : inspectFolder(root).value(QStringLiteral("designs")).toArray()) {
    paths << value.toObject().value(QStringLiteral("path")).toString();
  }
  std::sort(paths.begin(), paths.end(),
            [](const QString& a, const QString& b) { return a.compare(b, Qt::CaseInsensitive) < 0; });
  if (paths.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Export Drawing Pack: %1 has no designs").arg(root);
    showHint(tr("The project %1 has no designs to export.").arg(m_project.name()));
    return;
  }
  const QDir project(root);
  // The designs open with unsaved changes: their saved files are what the
  // pack exports, and the dialog says so.
  QList<MainWindow*> windows;
  if (m_windowManager != nullptr) {
    windows = m_windowManager->windows();
  }
  if (!windows.contains(this)) {
    windows << this;
  }
  QVector<DrawingPackDesign> designs;
  for (const QString& path : std::as_const(paths)) {
    DrawingPackDesign design;
    design.path = path;
    const QString file = QDir::cleanPath(project.filePath(path));
    for (const MainWindow* window : std::as_const(windows)) {
      if (window->hasDesign() && !window->m_filePath.isEmpty() && sameFolderPath(window->m_filePath, file) &&
          window->isModified()) {
        design.unsaved = true;
      }
    }
    designs.append(design);
  }
  // The planar faces selected in this window, of its saved design in the
  // project.
  QVector<pack::PickedFace> faces;
  const QString own = m_filePath.isEmpty() ? QString() : QDir::cleanPath(project.relativeFilePath(m_filePath));
  if (!own.isEmpty() && !own.startsWith(QLatin1String("../")) && paths.contains(own)) {
    for (const SelectionItem& item : std::as_const(m_selection)) {
      if (item.kind == SelectKind::Face && item.geometry == QLatin1String("plane")) {
        faces.append({own, item.owner, item.name, item.occurrence});
      }
    }
  }

  // The designs read, by path and version, until the dialog closes.
  std::map<QString, rust::Box<Document>> read;
  const auto keyOf = [](const QString& path, const QString& version) { return path + QLatin1Char('\n') + version; };
  std::optional<rust::Box<Project>> history;
  if (m_project.hasHistory()) {
    history = versionedProject(root);
  }

  DrawingPackHost host;
  host.versions = [&history, &project](const QString& path) {
    QVector<DrawingPackVersion> versions;
    if (!history) {
      return versions;
    }
    try {
      const QJsonObject request{{QStringLiteral("cmd"), QStringLiteral("history")},
                                {QStringLiteral("path"), QDir::cleanPath(project.filePath(path))}};
      const QJsonObject answer = parseObject((*history)->command(rustStr(compactJson(request))));
      for (const QJsonValue& value : answer.value(QStringLiteral("versions")).toArray()) {
        const QJsonObject version = value.toObject();
        if (version.value(QStringLiteral("blob")).isNull()) {
          continue; // the version that deleted it
        }
        const QString summary = version.value(QStringLiteral("summary")).toString();
        //: Export Drawing Pack's Version column: %1 the version's date, %2 its description.
        versions.append({version.value(QStringLiteral("id")).toString(),
                         tr("%1 %2").arg(version.value(QStringLiteral("date")).toString().left(16), summary)});
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Export Drawing Pack: the versions of %1 could not be read: %2")
                                  .arg(path, logname::text(modelText(e)));
    }
    return versions;
  };
  host.read = [this, &read, &root, &keyOf](const QString& path, const QString& version, QJsonObject& survey,
                                            QString& error) {
    const QString key = keyOf(path, version);
    const QString name = QFileInfo(path).fileName();
    try {
      std::optional<rust::Box<Document>> made;
      QJsonObject answer;
      const auto found = read.find(key);
      const bool done = runJob(QStringLiteral("export drawing pack"), tr("Reading %1").arg(name), [&](ModelJob& job) {
        if (found != read.end()) {
          answer = pack::survey(*found->second, path);
          return;
        }
        rust::Box<Document> document = pack::readDesign(root, path, version, &job.control());
        answer = pack::survey(*document, path);
        made.emplace(std::move(document));
      });
      if (!done) {
        error.clear();
        return false;
      }
      if (made) {
        read.erase(key);
        read.emplace(key, std::move(*made));
      }
      survey = answer;
      return true;
    } catch (const std::exception& e) {
      error = tr("Could not read %1: %2").arg(name, modelMessage(errorText(e)));
      return false;
    }
  };
  host.name = [](QVector<pack::Output>& outputs, const QString& prefix, const QString& stamp, const QString& folder) {
    return pack::nameOutputs(outputs, prefix, stamp, folder);
  };
  host.write = [this, &read, &keyOf](const QString& path, const QString& version, QVector<pack::Output*>& outputs,
                                     const QString& folder, const pack::Options& options) {
    const auto found = read.find(keyOf(path, version));
    if (found == read.end()) {
      for (pack::Output* output : outputs) {
        output->state = pack::Output::State::Failed;
        output->error = QStringLiteral("the design was not read");
      }
      return true;
    }
    Document& document = *found->second;
    bool stopped = false;
    try {
      const bool done =
          runJob(QStringLiteral("export drawing pack"), tr("Writing the files of %1").arg(QFileInfo(path).fileName()),
                 [&](ModelJob& job) {
                   const AttachedJob attached(document, job);
                   pack::writeOutputs(document, outputs, folder, options);
                   stopped = job.control().is_cancelled();
                 });
      return done && !stopped;
    } catch (const std::exception& e) {
      for (pack::Output* output : outputs) {
        if (output->state != pack::Output::State::Written) {
          output->state = pack::Output::State::Failed;
          output->error = modelText(e);
        }
      }
      return true;
    }
  };
  host.chooseFolder = [this](const QString& start) {
    return dialogDirectory(this, tr("Export Drawing Pack"), start);
  };

  QSettings settings;
  pack::Options options;
  options.schema = settings.value(QStringLiteral("drawingPack/schema"), options.schema).toString();
  options.refinement = settings.value(QStringLiteral("drawingPack/refinement"), options.refinement).toString();
  const QString stamp = pack::stamp(QDateTime::currentDateTime());
  DrawingPackDialog dialog(m_project.name(), designs, faces, dialogFolder(DialogGroup::Export), stamp, host, this);
  dialog.setChoices(settings.value(QStringLiteral("drawingPack/prefix")).toString(),
                    settings.value(QStringLiteral("drawingPack/dated"), true).toBool(), options);
  prepareModal(&dialog);
  execDialog(&dialog);
  // The choices for the next pack; the folder when something was written.
  settings.setValue(QStringLiteral("drawingPack/prefix"), dialog.prefix());
  settings.setValue(QStringLiteral("drawingPack/dated"), dialog.dated());
  settings.setValue(QStringLiteral("drawingPack/schema"), dialog.options().schema);
  settings.setValue(QStringLiteral("drawingPack/refinement"), dialog.options().refinement);
  int written = 0;
  for (const pack::Output& output : dialog.outputs()) {
    if (output.state == pack::Output::State::Written) {
      ++written;
    }
  }
  if (written > 0) {
    rememberDialogFolder(DialogGroup::Export, QDir(dialog.folder()).filePath(QStringLiteral("pack")));
    showHint(tr("Exported %n file(s) of the drawing pack to %1.", nullptr, written)
                 .arg(QDir::toNativeSeparators(dialog.folder())));
  }
  qInfo().noquote() << QStringLiteral("Export Drawing Pack closed: %1 file(s) written").arg(written);
}

} // namespace mitcad
