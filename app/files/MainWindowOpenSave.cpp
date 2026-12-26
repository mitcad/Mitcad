// SPDX-License-Identifier: MIT
// One Open and one Save As (mitcad#2628): File › Open…'s places (This
// computer, Projects, MitCad Cloud while it is on, Git address) with
// Read-only, and File › Save As…'s places (This computer, a project,
// MitCad Cloud while it is on), the dialogs of files/PlaceDialogs.hpp. Each
// place hands over to what did that job before: the system's file dialog,
// Open Project, Open from Project's browser, Open from MitCad Cloud, the
// git address's dialog, Save to Project's picker, and Publish Design to
// MitCad Cloud's untitled path. The older commands stay for the command
// search, MCP and shortcuts (app/COMMANDS.md, "Open and Save As").
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <functional>
#include <optional>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QJsonObject>
#include <QMessageBox>
#include <QVector>
#include <QtLogging>

#include "../cloud/CloudController.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../projects/ProjectsTree.hpp"
#include "Autosave.hpp"
#include "FileFormats.hpp"
#include "PlaceDialogs.hpp"
#include "ProjectDialogs.hpp"
#include "RecentDesigns.hpp"
#include "RemoteTask.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

// ---------------------------------------------------------------------------
// Open…

void MainWindow::openDocument(const QString& given) {
  if (deferForNativeCommand([this, given] { openDocument(given); })) {
    return;
  }
  // Replacing this design (no window manager, or Open in the current
  // window, mitcad#1172) asks about its changes before anything is chosen,
  // as Open always did; otherwise the design stays open and nothing is
  // asked.
  const bool replacing = m_windowManager == nullptr || GeneralSettings::load().openInCurrentWindow;
  if (replacing && !maybeSaveBeforeOpen()) {
    return;
  }
  OpenPlacesOptions options;
  options.place = given;
  options.cloudOn = m_cloud != nullptr && m_cloud->enabled();
  options.folder = dialogFolder(DialogGroup::Open);
  for (const RecentDesign& design : recent::load()) {
    if (!design.missing && options.recent.size() < recent::kRecentCount) {
      options.recent << design.path;
    }
  }
  // The projects MitCad knows and the projects folder's, read on a thread
  // as the project browser reads them.
  const QString session = m_autosave != nullptr ? m_autosave->session() : QString();
  options.readProjects = [this, session](std::function<void(const QVector<ProjectRow>&)> fill) {
    const ProjectsSettings settings = ProjectsSettings::load();
    const QStringList known = settings.known;
    const QStringList hidden = settings.hidden;
    const QString folder = projectsDirectory();
    RemoteTask* task = RemoteTask::custom(
        QStringLiteral("project_tree"),
        [known, folder, hidden, session](const SyncControl&) { return readProjects(known, folder, hidden, session); },
        this);
    connect(task, &RemoteTask::finished, this, [task, fill = std::move(fill)] {
      const QJsonObject answer = task->answer();
      task->deleteLater();
      fill(projectRows(answer));
    });
    task->start();
  };
  options.icon = [](const QString& name) { return themeIcon(name); };
  const std::optional<OpenPlacesChoice> choice = askOpenPlace(this, options);
  if (!choice) {
    return;
  }
  switch (choice->action) {
  case OpenPlacesChoice::Action::File:
    rememberDialogFolder(DialogGroup::Open, choice->path);
    openChosenFile(choice->path, replacing, choice->readOnly);
    return;
  case OpenPlacesChoice::Action::Browse:
    openFromComputer(choice->readOnly, true);
    return;
  case OpenPlacesChoice::Action::Project:
    // Its designs on the Start page; one opens when chosen (mitcad#5750).
    browseProjectFolder(choice->root);
    return;
  case OpenPlacesChoice::Action::Design:
    if (!m_filePath.isEmpty() && sameFolderPath(choice->path, m_filePath) && !choice->readOnly) {
      qInfo().noquote() << QStringLiteral("Open: %1 is open already").arg(choice->path);
      return;
    }
    openChosenFile(choice->path, replacing, choice->readOnly);
    return;
  case OpenPlacesChoice::Action::BrowseProjects:
    openFromProject();
    return;
  case OpenPlacesChoice::Action::ProjectFolder: {
    const QString folder = dialogDirectory(this, tr("Open Project"), projectsDirectory());
    if (folder.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Open Project cancelled");
      return;
    }
    browseProjectFolder(folder);
    return;
  }
  case OpenPlacesChoice::Action::Cloud:
    if (m_cloud != nullptr) {
      m_cloud->openFromCloud();
    }
    return;
  case OpenPlacesChoice::Action::Git: {
    OpenFromCloudOptions git;
    git.url = choice->url;
    openFromCloud(git, false);
    return;
  }
  }
}

// ---------------------------------------------------------------------------
// Save As…

bool MainWindow::saveAsPlace() {
  if (m_session && (m_nativeUi || modelBusy())) {
    showHint(tr("Finish the current command before saving."));
    return false;
  }
  // Edit in Place (mitcad#2321): the window's design is the linked source
  // with the assembly around it, and Save writes the source; no place is
  // offered for it (mitcad#4278).
  if (m_inPlaceHolder) {
    qInfo().noquote() << QStringLiteral("Save As: refused during Edit in Place of %1")
                             .arg(logname::file(QFileInfo(m_inPlaceFile).fileName()));
    showHint(tr("Finish Edit in Place first: Save writes %1.").arg(QFileInfo(m_inPlaceFile).fileName()));
    return false;
  }
  // A design of a project starts at A project (the project picker as Save
  // As had it, mitcad#176), any other at This computer.
  const std::pair<QString, QString> projectPlace = saveAsProjectPlace();
  SaveAsPlacesOptions options;
  options.place = projectPlace.first.isEmpty() ? QString() : QStringLiteral("projects");
  options.cloudOn = m_cloud != nullptr && m_cloud->enabled() && !m_noDesign;
  options.name = documentName();
  const QString fileName = m_filePath.isEmpty() ? documentName() + QStringLiteral(".mitcad") : documentName();
  options.path = QDir(dialogFolder(DialogGroup::Open)).filePath(fileName);
  options.icon = [](const QString& name) { return themeIcon(name); };
  const std::optional<SaveAsPlacesChoice> choice = askSaveAsPlace(this, options);
  if (!choice) {
    return false;
  }
  switch (choice->action) {
  case SaveAsPlacesChoice::Action::File: {
    const QString path = choice->path;
    const QFileInfo info(path);
    if (!QFileInfo(info.absolutePath()).isDir()) {
      sheetWarning(this, tr("Save As"),
                   tr("The folder %1 does not exist.").arg(QDir::toNativeSeparators(info.absolutePath())));
      return false;
    }
    // Another file there is replaced only when the user says so, as the
    // system's dialog asks.
    const bool own = !m_filePath.isEmpty() && sameFolderPath(path, m_filePath) && !windowReadOnly();
    if (info.exists() && !own &&
        sheetQuestion(this, tr("Save As"),
                      tr("%1 already exists. Replace it?").arg(QDir::toNativeSeparators(path)),
                      QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
      qInfo().noquote() << QStringLiteral("Save As: %1 not replaced").arg(path);
      return false;
    }
    rememberDialogFolder(DialogGroup::Open, path);
    if (!writeFile(path)) {
      return false;
    }
    showDesignInPanel(path);
    return true;
  }
  case SaveAsPlacesChoice::Action::Browse:
    return saveAsFile();
  case SaveAsPlacesChoice::Action::Project:
    // In a project: its picker (Another Folder… the file dialog); else Save
    // to Project's, with New Project….
    return projectPlace.first.isEmpty() ? saveToProject() : saveAs();
  case SaveAsPlacesChoice::Action::Cloud:
    return saveAsToCloud();
  }
  return false;
}

bool MainWindow::saveAsToCloud() {
  // Not the linked source with the assembly around it (mitcad#4278).
  if (m_inPlaceHolder) {
    qInfo().noquote() << QStringLiteral("Save As: refused during Edit in Place of %1")
                             .arg(logname::file(QFileInfo(m_inPlaceFile).fileName()));
    showHint(tr("Finish Edit in Place first: Save writes %1.").arg(QFileInfo(m_inPlaceFile).fileName()));
    return false;
  }
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    showHint(tr("MitCad Cloud is off: turn it on in Preferences › MitCad Cloud."));
    return false;
  }
  if (m_noDesign) {
    return false;
  }
  if (!m_cloud->signedIn()) {
    m_cloud->signIn();
    if (!m_cloud->signedIn()) {
      return false;
    }
  }
  // The design as the window has it now, written for the publish card as
  // an untitled design's is; once its project is made the window saves the
  // design there (savePublishedCopy), and the file it came from stays.
  const QString from = m_filePath;
  const QString staged = stageUntitledDesign();
  if (staged.isEmpty()) {
    return false;
  }
  saveDesignPreview(staged, designPreviewImage());
  qInfo().noquote() << QStringLiteral("Save As: MitCad Cloud, %1 staged as %2")
                           .arg(from.isEmpty() ? logname::design(documentName()) : from,
                                logname::file(QFileInfo(staged).fileName()));
  const StartRequest request =
      showStartPublishCard(QDir::cleanPath(QFileInfo(staged).absoluteFilePath()), true, from);
  if (request != StartRequest::Shown) {
    QDir(QFileInfo(staged).absolutePath()).removeRecursively();
    if (request == StartRequest::Unavailable) {
      showHint(tr("Save As to MitCad Cloud needs the Start page, which this window does not have."));
    }
    return false;
  }
  return true;
}

} // namespace mitcad
