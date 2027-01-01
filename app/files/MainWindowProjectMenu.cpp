// SPDX-License-Identifier: MIT
// The File menu of mitcad#2628 in the window: File › Project named after
// the current project and its kind ("Project: Garden (MitCad Cloud)"), with
// New Project… and Open… only while there is none; its one Sync and Open in
// Browser for every kind of project (files/ProjectMenu.hpp: a Git project's
// remote, a MitCad Cloud project's newer versions, uploads and page);
// Close Project; and the other kinds of file Export… hands over to their
// commands (a snapshot of the view, the timeline as a script, the open
// drawing's formats).
#include "../MainWindow.hpp"

#include <utility>

#include <QAction>
#include <QDir>
#include <QList>
#include <QMenu>
#include <QMenuBar>
#include <QPointer>
#include <QVariant>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../cloud/CloudController.hpp"
#include "../framework/CommandRegistry.hpp"
#include "ProjectMenu.hpp"
#include "RemoteController.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// Whether `path` is `folder` or inside it.
bool atOrInsideFolder(const QString& path, const QString& folder) {
  const QString a = QDir::cleanPath(path);
  const QString b = QDir::cleanPath(folder);
#ifdef _WIN32
  const Qt::CaseSensitivity cs = Qt::CaseInsensitive;
#else
  const Qt::CaseSensitivity cs = Qt::CaseSensitive;
#endif
  return a.compare(b, cs) == 0 || a.startsWith(b + QLatin1Char('/'), cs);
}

// The menu among `menu` and its submenus (as they are now: a refilled
// menu's old submenus may still wait for their deletion) by its object's
// name.
QMenu* submenuNamed(QMenu* menu, const QString& name) {
  if (menu == nullptr) {
    return nullptr;
  }
  for (QAction* action : menu->actions()) {
    if (QMenu* submenu = action->menu()) {
      if (submenu->objectName() == name) {
        return submenu;
      }
      if (QMenu* inner = submenuNamed(submenu, name)) {
        return inner;
      }
    }
  }
  return nullptr;
}

const char* const kProjectPlace = "menu/FILE/PROJECT";

} // namespace

void MainWindow::registerProjectMenuCommands() {
  // Close Project (mitcad#2628): the project's designs close, as Close
  // closes a design (its changes asked about), and no window keeps it: the
  // Projects panel no longer lists it.
  CommandDef close;
  close.id = QStringLiteral("file.close_project");
  close.name = tr("Close Project");
  close.icon = QStringLiteral("close");
  close.tooltip = tr("Closes the project's designs; the Projects panel no longer lists it");
  close.kind = CommandDef::Kind::Action;
  close.mode = CommandDef::Mode::Any;
  close.keywords = {QStringLiteral("project"), QStringLiteral("close"), QStringLiteral("folder"),
                    QStringLiteral("projects panel")};
  close.run = [this] { closeProject(); };
  close.enabled = [this] { return m_project.isProject(); };
  close.disabledReason = [] { return tr("no project is open"); };
  m_registry->add(close);
  // Export Drawing Pack… (mitcad#3493, files/MainWindowDrawingPack.cpp).
  m_registry->add(drawingPackCommand());
}

void MainWindow::syncProject() {
  const bool cloudOn = m_cloud != nullptr && m_cloud->enabled();
  switch (projectmenu::syncWay(m_project.kind, cloudOn)) {
  case projectmenu::SyncWay::Git:
    // The remote's newer versions taken and this computer's sent (Check
    // for Newer Versions folded in): as Sync has always done.
    m_remote->sync();
    return;
  case projectmenu::SyncWay::MitCadCloud:
    qInfo().noquote() << QStringLiteral("Sync: MitCad Cloud project %1: newer versions, then the waiting uploads")
                             .arg(logname::project(m_project.name()));
    m_cloud->pullNow();
    m_cloud->retryNow();
    return;
  case projectmenu::SyncWay::None:
    break;
  }
  const QString why = projectmenu::syncRefusal(m_project.kind, cloudOn);
  qInfo().noquote() << QStringLiteral("Sync: nothing to sync (%1)").arg(why);
  showHint(tr("Nothing to sync: %1.").arg(why));
}

void MainWindow::openProjectInBrowser() {
  const bool cloudOn = m_cloud != nullptr && m_cloud->enabled();
  if (m_project.kind == ProjectState::Kind::MitCadCloud && cloudOn) {
    m_cloud->openProjectPage();
    return;
  }
  if (m_project.kind == ProjectState::Kind::Cloud) {
    m_remote->openInBrowser();
    return;
  }
  qInfo().noquote() << QStringLiteral("Open in Browser: the project has no web page");
  showHint(tr("A Local project has no web page: its versions are on this computer."));
}

void MainWindow::closeProject() {
  if (!m_project.isProject()) {
    qInfo().noquote() << QStringLiteral("Close Project: no project is open");
    showHint(tr("Close Project is for an open project."));
    return;
  }
  const QString root = m_project.root;
  const QString name = m_project.name();
  QList<MainWindow*> windows;
  if (m_windowManager != nullptr) {
    windows = m_windowManager->windows();
  }
  if (!windows.contains(this)) {
    windows << this;
  }
  // The windows with a design of the project, or the project as theirs.
  QList<QPointer<MainWindow>> targets;
  bool othersOpen = false;
  for (MainWindow* window : std::as_const(windows)) {
    const bool design = window->hasDesign() && !window->m_filePath.isEmpty() && atOrInsideFolder(window->m_filePath, root);
    const bool current = window->m_project.isProject() && sameFolderPath(window->m_project.root, root);
    if (design || current) {
      targets << window;
    } else if (window->hasDesign()) {
      othersOpen = true;
    }
  }
  qInfo().noquote() << QStringLiteral("Close Project: %1 (%2 window(s))").arg(root).arg(targets.size());
  // Each design closes as Close closes it, its changes asked about; a
  // cancelled question stops here. This window stays, on the Start page,
  // unless designs of other projects are open.
  int closed = 0;
  for (const QPointer<MainWindow>& window : std::as_const(targets)) {
    if (window == nullptr) {
      continue;
    }
    const bool wasDesign = window->hasDesign();
    const bool keep = !othersOpen && window == this;
    const bool done = (keep || m_windowManager == nullptr) ? window->closeToStartPage()
                                                           : m_windowManager->closeWindow(window);
    if (!done) {
      qInfo().noquote() << QStringLiteral("Close Project cancelled at the question about changes");
      return;
    }
    if (wasDesign) {
      ++closed;
    }
  }
  // No window keeps the project as its own: it leaves the Projects panel.
  for (const QPointer<MainWindow>& window : std::as_const(targets)) {
    if (window != nullptr && window->m_project.isProject() && sameFolderPath(window->m_project.root, root)) {
      window->setCurrentProject(ProjectState(), false);
    }
  }
  updateOpenProjects(this);
  qInfo().noquote() << QStringLiteral("Close Project: closed %1 (%2 design(s))").arg(logname::project(name))
                           .arg(closed);
  showHint(tr("The project %1 is closed.").arg(name));
}

void MainWindow::updateProjectMenu() {
  QMenu* file = menuBar()->findChild<QMenu*>(QStringLiteral("fileMenu"), Qt::FindDirectChildrenOnly);
  QMenu* project = submenuNamed(file, QStringLiteral("fileProjectMenu"));
  if (project == nullptr) {
    return; // not built yet, or the user's layout emptied it
  }
  const QString title =
      projectmenu::title(m_project.kind, m_project.name(), !m_project.unfollowedRemotes.isEmpty());
  if (project->title() != title) {
    project->setTitle(title);
    const QString name = m_project.name().remove(QLatin1Char('&'));
    QString logged = QString(title).remove(QLatin1Char('&'));
    if (!name.isEmpty()) {
      logged.replace(name, logname::project(name));
    }
    qInfo().noquote() << QStringLiteral("Project menu: %1").arg(logged);
  }
  // With no project: New Project… and Open… only (entries of this menu's
  // own, the shared actions stay where they are); with one, the layout's.
  const bool none = !m_project.isProject();
  const QVariant shown = project->property("mitcadNoProject");
  if (shown.isValid() && shown.toBool() == none) {
    return;
  }
  project->setProperty("mitcadNoProject", none);
  project->clear();
  if (none) {
    const std::pair<const char*, QString> entries[] = {{"file.new_project", tr("New Pro&ject…")},
                                                       {"file.open", tr("&Open…")}};
    for (const auto& [id, text] : entries) {
      QAction* action = project->addAction(text);
      action->setMenuRole(QAction::NoRole);
      const QString command = QString::fromLatin1(id);
      connect(action, &QAction::triggered, this, [this, command] { trigger(command); });
    }
    return;
  }
  if (const std::vector<LayoutEntry>* entries = commandLayout().entries(QString::fromLatin1(kProjectPlace))) {
    fillLayoutMenu(project, *entries, QString::fromLatin1(kProjectPlace));
  }
}

QVector<QPair<QString, QString>> MainWindow::otherExports() const {
  QVector<QPair<QString, QString>> others;
  const auto offered = [this](const QString& id) {
    const CommandDef* def = m_registry->find(id);
    return def != nullptr && m_registry->action(id) != nullptr && isAvailable(*def);
  };
  // The open drawing's formats first (its PDF the type Export… starts at).
  if (drawingOpen()) {
    const std::pair<const char*, QString> drawing[] = {
        {"drawing.export_pdf", tr("Drawing as PDF (*.pdf)")},
        {"drawing.export_svg", tr("Drawing as SVG (*.svg)")},
        {"drawing.export_dxf", tr("Drawing as DXF (*.dxf)")},
        {"drawing.export_dwg", tr("Drawing as DWG (*.dwg)")},
        {"drawing.export_drafting_dxf", tr("Drawing's model and layouts as DXF (*.dxf)")},
        {"drawing.export_drafting_dwg", tr("Drawing's model and layouts as DWG (*.dwg)")}};
    for (const auto& [id, text] : drawing) {
      if (offered(QString::fromLatin1(id))) {
        others.append({QString::fromLatin1(id), text});
      }
    }
  }
  if (offered(QStringLiteral("view.export_snapshot"))) {
    others.append({QStringLiteral("view.export_snapshot"), tr("Snapshot of the view (*.png)")});
  }
  // Export Turntable… beside the snapshot (mitcad#2523).
  if (offered(QStringLiteral("view.export_turntable"))) {
    others.append({QStringLiteral("view.export_turntable"), tr("Turntable of the view (*.mp4 *.webm *.png)")});
  }
  if (offered(QStringLiteral("file.export_script"))) {
    others.append({QStringLiteral("file.export_script"), tr("Timeline as a script (*.json)")});
  }
  return others;
}

} // namespace mitcad
