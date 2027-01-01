// SPDX-License-Identifier: MIT
// The Projects panel in the window (mitcad#145): its dock (Docked) or card
// (Floating), View > Projects, File > New Design, and what the panel asks
// for: opening a design, New Design, New Folder, renaming, moving and
// deleting designs, other files and folders (the core's new_design,
// create_folder, move and delete, each a version, sent as Save's versions
// are), other files opened with the system's app, added and their changes
// recorded (add_files, record; mitcad#2204), Version
// History, Project Settings and Sync Now of a project, Add Existing Project
// Folder. The panel lists the open projects only (mitcad#2469): every
// window tells its current project (updateOpenProjects) to OpenProjects,
// whose change every window's panel follows. A design dragged onto the 3D
// view is inserted there as a component (mitcad#2428; several selected
// designs together, mitcad#5418; dropProjectDesigns in
// files/MainWindowFiles.cpp). The panel itself is projects/ProjectsPanel.
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <algorithm>
#include <functional>
#include <utility>
#include <vector>

#include <QAction>
#include <QApplication>
#include <QDesktopServices>
#include <QDir>
#include <QDockWidget>
#include <QEvent>
#include <QFileDialog>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QLabel>
#include <QMenu>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QSettings>
#include <QSignalBlocker>
#include <QTimer>
#include <QToolButton>
#include <QUrl>
#include <QtLogging>

#include "../browser/BrowserController.hpp"
#include "../browser/BrowserPanel.hpp"
#include "../cloud/CloudController.hpp"
#include "../cloud/CloudDialogs.hpp"
#include "../cloud/CloudSpaces.hpp"
#include "../files/Autosave.hpp"
#include "../files/CloudAddress.hpp"
#include "../files/LiveController.hpp"
#include "../files/LockController.hpp"
#include "../files/NewDesignMaterial.hpp"
#include "../files/NewDesignPreset.hpp"
#include "../files/OwnDesignPresets.hpp"
#include "../files/ProjectIndicator.hpp"
#include "../files/ProjectSettings.hpp"
#include "../files/Projects.hpp"
#include "../files/RemoteController.hpp"
#include "../files/RemoteTask.hpp"
#include "../files/StartGroups.hpp"
#include "../files/StartPage.hpp"
#include "../files/VersionQueue.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/InitialFolder.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/Json.hpp"
#include "../framework/NewDesignName.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/WaitCursor.hpp"
#include "../report/ReportCenter.hpp"
#include "OpenProjects.hpp"
#include "PickerNewFolder.hpp"
#include "ProjectPicker.hpp"
#include "ProjectsPanel.hpp"
#include "ProjectsTree.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// Whether `path` is `folder` or inside it.
bool atOrInside(const QString& path, const QString& folder) {
  const QString a = QDir::cleanPath(path);
  const QString b = QDir::cleanPath(folder);
#ifdef _WIN32
  const Qt::CaseSensitivity cs = Qt::CaseInsensitive;
#else
  const Qt::CaseSensitivity cs = Qt::CaseSensitive;
#endif
  return a.compare(b, cs) == 0 || a.startsWith(b + QLatin1Char('/'), cs);
}

// Calls `closed` when the dock is closed by its own close button (a close
// event; the window hides its docks without one).
class DockCloseWatcher : public QObject {
public:
  DockCloseWatcher(QDockWidget* dock, std::function<void()> closed) : QObject(dock), m_closed(std::move(closed)) {
    dock->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == parent() && event->type() == QEvent::Close) {
      m_closed();
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<void()> m_closed;
};

} // namespace

// ---------------------------------------------------------------------------
// Commands

void MainWindow::registerProjectsPanelCommands() {
  CommandDef panel;
  panel.id = QStringLiteral("view.projects");
  panel.name = tr("Projects");
  panel.icon = QStringLiteral("new-project");
  panel.tooltip = tr("Shows or hides the Projects panel: your projects, their folders and designs");
  panel.kind = CommandDef::Kind::Action;
  panel.mode = CommandDef::Mode::Any;
  panel.duringCommands = true;
  panel.keywords = {QStringLiteral("projects"), QStringLiteral("panel"), QStringLiteral("designs"),
                    QStringLiteral("folders"), QStringLiteral("files")};
  panel.run = [this] { setProjectsPanelShown(!projectsPanelShown(), true); };
  m_registry->add(panel);
  CommandDef design;
  design.id = QStringLiteral("file.new_design");
  design.name = tr("Quick New");
  design.icon = QStringLiteral("add");
  design.tooltip = tr("A new design in the current project's selected folder, or an untitled one");
  design.kind = CommandDef::Kind::Action;
  design.mode = CommandDef::Mode::Any;
  // New and New Design are one command (mitcad#175).
  design.shortcut = QKeySequence(QKeySequence::New);
  design.keywords = {QStringLiteral("design"), QStringLiteral("part"),     QStringLiteral("project"),
                     QStringLiteral("folder"), QStringLiteral("new"),      QStringLiteral("untitled"),
                     QStringLiteral("document"), QStringLiteral("blank")};
  // The preset asked unless one is remembered (mitcad#3547).
  design.run = [this] { quickNewDesign(); };
  m_registry->add(design);
  design.id = QStringLiteral("file.new_with_preset");
  design.name = tr("New Design…");
  design.shortcut = QKeySequence();
  design.tooltip = tr("Creates a Hybrid, Assembly or Component design");
  design.run = [this] { chooseNewDesignPreset(); };
  m_registry->add(design);
}

// ---------------------------------------------------------------------------
// The panel, its dock or card

void MainWindow::createProjectsPanel() {
  if (m_projectsPanel != nullptr) {
    return;
  }
  ProjectsPanel::Host host;
  host.session = [this] { return m_autosave != nullptr ? m_autosave->session() : QString(); };
  host.openDesign = [this] { return m_filePath; };
  host.currentRoot = [this] { return m_project.isProject() ? m_project.root : QString(); };
  host.currentRemote = [this] { return m_remote != nullptr ? m_remote->indicatorState() : ProjectIndicator::Remote(); };
  host.openProjects = [] { return OpenProjects::instance().roots(); };
  host.showForNaming = [this](bool on) { showProjectsForNaming(on); };
  // A design dragged onto the 3D view (mitcad#2428, files/MainWindowFiles.cpp).
  host.viewTakesDesign = [this](const QPoint& global) { return viewTakesProjectDesign(global); };
  host.designDroppedOnView = [this](const QStringList& paths, const QPoint& global) {
    dropProjectDesigns(paths, global);
  };
  // The panel's New Design asks the preset as Quick New does (mitcad#3547).
  // In the project it is made in, whose design policy comes first
  // (mitcad#4973).
  host.chooseDesignPreset = [this](const QString& root) { return newDesignPresetChoice(false, root); };
  m_projectsPanel = new ProjectsPanel(std::move(host));
  ProjectsPanel* panel = m_projectsPanel;
  // Queued: the panel's menus, editors and drags end before a dialog shows.
  // A queued call comes in a job's wait too: what reads or replaces a
  // design goes on once the job has ended (mitcad#6319).
  const Qt::ConnectionType queued = Qt::QueuedConnection;
  const auto readable = [this](std::function<void()> call) { onceReadable(*this, this, std::move(call))(); };
  connect(panel, &ProjectsPanel::openRequested, this,
          [this, readable](const QStringList& paths) { readable([this, paths] { openPanelDesigns(paths); }); }, queued);
  connect(panel, &ProjectsPanel::newDesignRequested, this,
          [this, readable](const QString& root, const QString& path, const QString& preset) {
            readable([this, root, path, preset] { createDesignInProject(root, path, preset); });
          }, queued);
  connect(panel, &ProjectsPanel::newFolderRequested, this,
          [this](const QString& root, const QString& path) { createFolderInProject(root, path); }, queued);
  connect(panel, &ProjectsPanel::moveRequested, this,
          [this, readable](const QString& root, const QString& from, const QString& to, bool folder) {
            readable([this, root, from, to, folder] { moveInProject(root, from, to, folder); });
          },
          queued);
  connect(panel, &ProjectsPanel::deleteRequested, this,
          [this, readable](const QString& root, const QString& path, bool folder) {
            readable([this, root, path, folder] { deleteInProject(root, path, folder); });
          },
          queued);
  connect(panel, &ProjectsPanel::duplicateRequested, this,
          [this](const QString& root, const QString& path) { duplicateDesign(root, path); }, queued);
  connect(panel, &ProjectsPanel::moveToProjectRequested, this,
          [this, readable](const QString& root, const QString& path, const QString& toRoot, const QString& toFolder) {
            readable([this, root, path, toRoot, toFolder] { moveDesignToProject(root, path, toRoot, toFolder); });
          },
          queued);
  connect(panel, &ProjectsPanel::versionHistoryRequested, this,
          [this, readable](const QString& root, const QString& path) {
            readable([this, root, path] { panelVersionHistory(root, path); });
          },
          queued);
  // A copy of a design as a MitCad Cloud project of its own (mitcad#2470).
  connect(panel, &ProjectsPanel::publishDesignRequested, this,
          [this, readable](const QString& path) { readable([this, path] { publishDesignToCloud(path); }); }, queued);
  connect(panel, &ProjectsPanel::showInFolderRequested, this, [](const QString& folder) {
    qInfo().noquote() << QStringLiteral("Projects panel: show in folder %1").arg(folder);
    openExternalUrl(QUrl::fromLocalFile(folder));
  });
  connect(panel, &ProjectsPanel::projectSettingsRequested, this,
          [this](const QString& root) { panelProjectSettings(root); }, queued);
  connect(panel, &ProjectsPanel::syncRequested, this,
          [this, readable](const QString& root) {
            readable([this, root] { panelProjectAction(root, QStringLiteral("file.sync")); });
          },
          queued);
  // Open Project of a project without versions (its menu entry, or a
  // double-click on its row) browses as Open Project… does (mitcad#5824):
  // an older one gets its history and shows on the Start page with its
  // designs, none loaded and the window's design and current project kept;
  // one inside another repository opens with a design, as before.
  connect(panel, &ProjectsPanel::openProjectRequested, this,
          [this, readable](const QString& root) {
            qInfo().noquote() << QStringLiteral("Projects panel: Open Project of %1").arg(root);
            readable([this, root] { browseProjectFolder(root); });
          },
          queued);
  connect(panel, &ProjectsPanel::commandRequested, this, [this](const QString& id) { trigger(id); }, queued);
  connect(panel, &ProjectsPanel::addFolderRequested, this,
          [this, readable] { readable([this] { addExistingProjectFolder(); }); }, queued);
  connect(panel, &ProjectsPanel::removeProjectRequested, this,
          [this, readable](const QString& root) { readable([this, root] { removeProject(root); }); }, queued);
  // A MitCad Cloud project deleted there (mitcad#2468), with the Start
  // page's question; its working copy stays a folder here.
  connect(
      panel, &ProjectsPanel::deleteFromCloudRequested, this,
      [this](const QString& root, const QString& id, const QString& name) {
        CloudSpaces* cloud = m_cloud != nullptr ? m_cloud->spaces() : nullptr;
        if (cloud == nullptr || !StartGroups::confirmProjectDelete(this, name, root)) {
          return;
        }
        qInfo().noquote() << QStringLiteral("Projects panel: deleting %1 from MitCad Cloud")
                                 .arg(logname::project(name));
        QPointer<MainWindow> self(this);
        cloud->remove(id, [self, name](const QString& error, bool) {
          if (self == nullptr) {
            return;
          }
          if (!error.isEmpty()) {
            self->showError(error);
            return;
          }
          qInfo().noquote() << QStringLiteral("Projects panel: deleted %1 from MitCad Cloud")
                                   .arg(logname::project(name));
          self->showHint(tr("%1 is deleted from MitCad Cloud; its folder stays on this computer.").arg(name));
          self->refreshProjectsPanel();
        });
      },
      queued);
  // Other files of a project (mitcad#2204).
  connect(panel, &ProjectsPanel::openFileRequested, this, [this](const QString& path) { openProjectFile(path); },
          queued);
  connect(panel, &ProjectsPanel::addFilesRequested, this,
          [this](const QString& root, const QString& folder, const QStringList& files) {
            addFilesToProject(root, folder, files);
          },
          queued);
  connect(panel, &ProjectsPanel::recordRequested, this,
          [this](const QString& root, const QString& path) { recordProjectFiles(root, path); }, queued);
  // The hint goes with the drag (mitcad#6692); a message that came in its
  // place meanwhile stays, as with a component's drag hint (showDragHint).
  connect(panel, &ProjectsPanel::dropHintChanged, this, [this, shown = QString()](const QString& hint) mutable {
    if (!hint.isEmpty()) {
      showHint(hint);
    } else if (!shown.isEmpty() && m_statusLabel->text() == shown) {
      showHint(QString());
    }
    shown = hint;
  });
  connect(panel, &ProjectsPanel::statusMessage, this, [this](const QString& message, bool error) {
    if (error) {
      showError(message);
    } else {
      showHint(message);
    }
  });
  // Read again when the window gets the focus back (files changed by
  // another program, another Mitcad or git), and after versions went out
  // or came in; the current project's sync state as the indicator's.
  connect(qApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
    if (state == Qt::ApplicationActive) {
      refreshProjectsPanel();
    }
  });
  // The open projects (mitcad#2469): every window's panel follows a
  // project opened or closed in any window or tab; a tab opened, closed
  // or moved changes what the windows have.
  connect(&OpenProjects::instance(), &OpenProjects::changed, this, [this] { refreshProjectsPanel(); });
  // One connection for the process, not one per window: a window that goes
  // is no receiver of the windows' change.
  static QPointer<WindowManager> watched;
  if (WindowManager* manager = WindowManager::instance(); manager != nullptr && watched != manager) {
    watched = manager;
    connect(manager, &WindowManager::windowsChanged, &OpenProjects::instance(), [] { updateOpenProjects(nullptr); });
  }
  connect(m_remote, &RemoteController::stateChanged, panel, &ProjectsPanel::updateMarks);
  connect(m_remote, &RemoteController::versionsSent, this, [this] { refreshProjectsPanel(); });
  if (QAction* action = m_registry->action(QStringLiteral("view.projects"))) {
    action->setCheckable(true);
    addPanelEntry(action, 0); // View › Panels › Projects (mitcad#1975)
  }
}

void MainWindow::dockProjectsPanel(QDockWidget* below) {
  createProjectsPanel();
  if (m_projectsPanel == nullptr) {
    return;
  }
  auto* dock = new QDockWidget(tr("Projects"), this);
  dock->setObjectName(QStringLiteral("projectsDock"));
  dock->setWidget(m_projectsPanel);
  addDockWidget(Qt::LeftDockWidgetArea, dock);
  // Above the browser, in the same column: the view keeps its width (the
  // Configuration dock goes between them, mitcad#1020).
  splitDockWidget(dock, below, Qt::Vertical);
  m_projectsContainer = dock;
  m_projectsPanel->watchContainer(dock);
  const bool shown = projectsPanelShownAtStart();
  if (QAction* action = m_registry->action(QStringLiteral("view.projects"))) {
    action->setChecked(shown);
  }
  dock->setVisible(shown);
  // Its width as the user left it (mitcad#529): remembered when a drag of
  // its edge rests, restored once the window is laid out.
  connect(m_projectsPanel, &ProjectsPanel::dockWidthChosen, this, [](int width) {
    ProjectsSettings settings = ProjectsSettings::load();
    if (settings.dockWidth != width) {
      settings.dockWidth = width;
      settings.save();
      qInfo().noquote() << QStringLiteral("Projects panel: dock width %1 remembered").arg(width);
    }
  });
  // Not over a kept arrangement of the docks (mitcad#2070).
  TestSync::singleShot(100, this, [this] {
    if (!m_dockStateRestored) {
      restoreProjectsDockWidth();
    }
  });
  // The user's choice (mitcad#2082): the dock closed with its own button,
  // or shown or hidden from the window's menu of its panels, as View >
  // Projects. Not while the window closes or goes (its docks hide with it).
  new DockCloseWatcher(dock, [this] {
    if (isVisible()) {
      setProjectsPanelShown(false, true);
    }
  });
  connect(dock->toggleViewAction(), &QAction::triggered, this, [this](bool on) {
    if (isVisible()) {
      setProjectsPanelShown(on, true);
    }
  });
  // Shown or hidden by the window (the Start page, a drawing, the Render
  // workspace, a kept arrangement of the docks): View > Projects' tick
  // follows, and nothing is remembered (mitcad#2082: such a hide was saved
  // as the user's choice).
  connect(dock->toggleViewAction(), &QAction::toggled, this, [this](bool on) {
    if (QAction* action = m_registry->action(QStringLiteral("view.projects"));
        action != nullptr && action->isChecked() != on) {
      const QSignalBlocker blocker(action);
      action->setChecked(on);
    }
  });
}

void MainWindow::addProjectsCard() {
  createProjectsPanel();
  if (m_projectsPanel == nullptr || m_floating == nullptr) {
    return;
  }
  auto* card = new GlassCard;
  card->setObjectName(QStringLiteral("projectsDock"));
  card->setTitle(tr("Projects"));
  card->setCollapsible(true);
  // Hides the panel, as the dock's close button and View › Panels ›
  // Projects do (mitcad#8049); the chevron only folds the card to its title.
  QToolButton* close = cardHeaderButton(QStringLiteral("projectsClose"), QStringLiteral("dismiss"), 16,
                                        tr("Hide the Projects panel"));
  connect(close, &QToolButton::clicked, this, [this] {
    qDebug().noquote() << QStringLiteral("Projects panel: closed by its button");
    setProjectsPanelShown(false, true);
  });
  card->addHeaderWidget(close);
  card->setContent(m_projectsPanel, QMargins(6, 0, 6, 8));
  // Its width dragged by its right edge and remembered (mitcad#529).
  card->setWidthAdjustable(ProjectsPanel::kMinimumCardWidth);
  const int remembered = ProjectsSettings::load().cardWidth;
  if (remembered > 0) {
    qInfo().noquote() << QStringLiteral("Projects panel: card width %1 (remembered)").arg(remembered);
  }
  connect(card, &GlassCard::widthChosen, this, [card] {
    // As the layout placed it (within the view).
    ProjectsSettings settings = ProjectsSettings::load();
    settings.cardWidth = card->slot().width();
    settings.save();
    qInfo().noquote() << QStringLiteral("Projects panel: card width %1 remembered").arg(settings.cardWidth);
  });
  const bool shown = projectsPanelShownAtStart();
  // Above the browser's card (FloatingLayout stacks the upper left cards),
  // sharing the left column with it (mitcad#1020: no cap of its own; it
  // had 40 % of the view).
  m_floating->addCard(card, FloatingLayout::Anchor::TopLeft,
                      {remembered > 0 ? std::max(remembered, ProjectsPanel::kMinimumCardWidth) : 260,
                       [panel = m_projectsPanel] { return panel->contentHeight(); }, 1.0, shown});
  connect(m_projectsPanel, &ProjectsPanel::contentHeightChanged, m_floating, &FloatingLayout::requestLayout);
  // Folded and unfolded by its chevron or for a name typed in it
  // (mitcad#1268).
  connect(card, &GlassCard::collapsedChanged, this, [card](bool now) {
    // Also emitted when the header changes: only a change is logged.
    if (card->property("loggedCollapsed").toBool() != now) {
      card->setProperty("loggedCollapsed", now);
      qInfo().noquote() << (now ? QStringLiteral("Projects panel: card collapsed")
                                : QStringLiteral("Projects panel: card expanded"));
    }
  });
  // Where the chevron and the close button are, for UI tests: "Projects
  // panel chevron at x,y" (main window coordinates) when it moved.
  const auto logPlace = [](QToolButton* button, const QString& what) {
    new PlaceWatcher(button, [button, what, logged = QString()]() mutable {
      if (!uiPlacesLogged() || !button->isVisible()) {
        return;
      }
      const QPoint at = GlassCard::mapToHost(button, button->rect().center());
      const QString line = QStringLiteral("Projects panel %1 at %2,%3").arg(what).arg(at.x()).arg(at.y());
      if (line != logged) {
        logged = line;
        qDebug().noquote() << line;
      }
    });
  };
  if (auto* chevron = card->findChild<QToolButton*>(QStringLiteral("cardChevron"))) {
    logPlace(chevron, QStringLiteral("chevron"));
  }
  logPlace(close, QStringLiteral("close"));
  m_projectsContainer = card;
  m_projectsPanel->watchContainer(card);
  if (QAction* action = m_registry->action(QStringLiteral("view.projects"))) {
    action->setChecked(shown);
  }
}

bool MainWindow::projectsPanelShownAtStart() const {
  const ProjectsSettings settings = ProjectsSettings::load();
  if (m_titleRow != nullptr) {
    // The top bar of Windows and Linux (mitcad#1990), one choice for both
    // layouts (mitcad#2082; the Docked layout's older choice, panelShown,
    // is not read there): hidden until it is shown.
    if (settings.panelShownTopBar.has_value()) {
      qInfo().noquote() << QStringLiteral("Projects panel at the start: %1 (as chosen)")
                               .arg(*settings.panelShownTopBar ? QStringLiteral("shown") : QStringLiteral("hidden"));
      return *settings.panelShownTopBar;
    }
    qInfo().noquote() << QStringLiteral("Projects panel at the start: hidden (no choice yet in this layout)");
    return false;
  }
  if (settings.panelShown.has_value()) {
    qInfo().noquote() << QStringLiteral("Projects panel at the start: %1 (as chosen)")
                             .arg(*settings.panelShown ? QStringLiteral("shown") : QStringLiteral("hidden"));
    return *settings.panelShown;
  }
  // No choice yet: hidden (owner 31.10.2026, mitcad#1020: File > Open from
  // Project does the same job; mitcad#151 showed it when there was a
  // project to list). Logged with whether there is one.
  const bool any = anyProjectConfigured(settings.known, projectsDirectory(), settings.hidden);
  qInfo().noquote() << (any ? QStringLiteral("Projects panel at the start: hidden (no choice yet, projects configured)")
                            : QStringLiteral("Projects panel at the start: hidden (no choice yet, no projects)"));
  return false;
}

bool MainWindow::projectsPanelShown() const {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeUi) return m_nativeProjectsShown;
#endif
  if (m_projectsContainer == nullptr) {
    return false;
  }
  if (auto* card = qobject_cast<GlassCard*>(m_projectsContainer)) {
    return card->isShown();
  }
  return !m_projectsContainer->isHidden();
}

void MainWindow::setProjectsPanelShown(bool shown, bool remember) {
  if (m_projectsContainer == nullptr) {
    return;
  }
  if (remember) {
    ProjectsSettings settings = ProjectsSettings::load();
    // The top bar keeps a choice of its own (mitcad#1990), the same in
    // both layouts (mitcad#2082).
    std::optional<bool>& chosen = m_titleRow != nullptr ? settings.panelShownTopBar : settings.panelShown;
    if (!chosen.has_value() || *chosen != shown) {
      chosen = shown;
      settings.save();
      qInfo().noquote() << QStringLiteral("Projects panel: %1 at the next start")
                               .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
    }
  }
  if (QAction* action = m_registry->action(QStringLiteral("view.projects"))) {
    const QSignalBlocker blocker(action);
    action->setChecked(shown);
  }
  if (shown == projectsPanelShown()) {
    return;
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeUi) {
    m_nativeProjectsShown = shown;
    m_projectsPanel->setNativePresented(shown);
    refreshNativeProjects();
    return;
  }
#endif
  if (auto* card = qobject_cast<GlassCard*>(m_projectsContainer)) {
    card->setVisible(shown);
    m_floating->requestLayout();
  } else {
    m_projectsContainer->setVisible(shown);
    if (shown) {
      // A third of the column, the browser the rest.
      if (auto* browser = findChild<QDockWidget*>(QStringLiteral("browserDock"))) {
        auto* dock = static_cast<QDockWidget*>(m_projectsContainer);
        QTimer::singleShot(0, this, [this, dock, browser] {
          const int total = dock->height() + browser->height();
          resizeDocks({dock, browser}, {total / 3, total - total / 3}, Qt::Vertical);
          restoreProjectsDockWidth();
        });
      }
    }
  }
  qInfo().noquote() << QStringLiteral("Projects panel: %1").arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  // The browser below it moved: where its rows are now (UI tests).
  TestSync::singleShot(150, this, [this] {
    if (m_controller != nullptr) {
      m_controller->browser()->logLayout();
    }
  });
}

void MainWindow::restoreProjectsDockWidth() {
  auto* dock = qobject_cast<QDockWidget*>(m_projectsContainer);
  const int width = ProjectsSettings::load().dockWidth;
  if (dock == nullptr || width <= 0 || dock->isHidden() || dock->isFloating()) {
    return;
  }
  // The column it shares with the browser's dock takes the width.
  resizeDocks({dock}, {std::max(width, ProjectsPanel::kMinimumCardWidth)}, Qt::Horizontal);
  qInfo().noquote() << QStringLiteral("Projects panel: dock width %1 restored").arg(width);
}

void MainWindow::showProjectInPanel(const QString& root) {
  if (m_projectsPanel == nullptr || root.isEmpty()) {
    return;
  }
  setProjectsPanelShown(true, true);
  m_projectsPanel->reveal(root);
}

void MainWindow::updateOpenProjects(MainWindow* self) {
  // Each window's project while it has a design open (its file in the
  // project, or an empty project's untitled design); a loose design's
  // window has none, nor a window closed to the Start page.
  QList<MainWindow*> windows;
  if (WindowManager* manager = WindowManager::instance()) {
    windows = manager->windows();
  }
  if (windows.isEmpty() && self != nullptr) {
    windows << self; // a window of its own (no window manager)
  }
  QStringList open;
  for (MainWindow* window : std::as_const(windows)) {
    open << (window->hasDesign() && window->m_project.isProject() ? window->m_project.root : QString());
  }
  OpenProjects::instance().setOpen(open);
}

void MainWindow::refreshProjectsPanel() {
  if (m_projectsPanel != nullptr) {
    m_projectsPanel->updateMarks();
    m_projectsPanel->refresh();
  }
}

QString MainWindow::projectsPanelFolder() const {
  if (m_projectsPanel == nullptr || !m_project.hasHistory()) {
    return {};
  }
  const QString root = m_projectsPanel->selectedRoot();
  if (root.isEmpty() || !sameFolderPath(root, m_project.root)) {
    return {};
  }
  return QDir::cleanPath(QDir(root).filePath(m_projectsPanel->selectedFolder()));
}

// ---------------------------------------------------------------------------
// New Design

std::optional<QString> MainWindow::newDesignPresetChoice(bool always, const QString& root) {
  // The project's design policy first (mitcad#4973): it decides before the
  // user's own default preset, which is not used in the project.
  const QString project = !root.isEmpty() ? root : m_project.hasHistory() ? m_project.root : QString();
  const ProjectDesignPolicy policy = projectDesignPolicyAt(project);
  if (policy.present) {
    QString chosen;
    const std::optional<NewDesignPresetOffer> offer = projectPresetOffer(policy, &chosen);
    if (!offer) {
      qInfo().noquote() << QStringLiteral("New Design preset: %1 (the project's design policy)").arg(chosen);
      return chosen;
    }
    qInfo().noquote() << QStringLiteral("New Design preset question of the project's design policy: %1; default %2")
                             .arg(offer->presets.join(QStringLiteral(", ")), offer->defaultPreset);
    const std::optional<NewDesignPresetAnswer> answer = askNewDesignPreset(this, *offer);
    if (!answer) {
      qInfo().noquote() << QStringLiteral("New Design preset: canceled");
      return std::nullopt;
    }
    qInfo().noquote() << QStringLiteral("New Design preset: %1 (asked, the project's design policy)")
                             .arg(answer->preset);
    return answer->preset;
  }
  if (!always) {
    if (const std::optional<QString> remembered = rememberedDesignPreset()) {
      qInfo().noquote() << QStringLiteral("New Design preset: %1 (remembered)").arg(*remembered);
      return remembered;
    }
  }
  const std::optional<NewDesignPresetAnswer> answer = askNewDesignPreset(this);
  if (!answer) {
    // Nothing made, the preference as it was.
    qInfo().noquote() << QStringLiteral("New Design preset: canceled");
    return std::nullopt;
  }
  if (answer->remember) {
    // The default from now on; Preferences › Design puts the question
    // back (Ask every time).
    GeneralSettings general = GeneralSettings::load();
    general.newDesignPreset = answer->preset;
    general.save();
  }
  qInfo().noquote() << QStringLiteral("New Design preset: %1 (%2)")
                           .arg(answer->preset,
                                answer->remember ? QStringLiteral("asked, remembered") : QStringLiteral("asked"));
  return answer->preset;
}

void MainWindow::chooseNewDesignPreset() {
  if (const std::optional<QString> preset = newDesignPresetChoice(true)) {
    newDesign(*preset);
  }
}

void MainWindow::quickNewDesign() {
  if (const std::optional<QString> preset = newDesignPresetChoice(false)) {
    newDesign(*preset);
  }
}

void MainWindow::newDesign(const QString& preset) {
  // From the Start page while it shows a project with versions whose
  // folder can be written (mitcad#5750): that project and folder are where
  // the new design goes. The current project's: named there in the
  // Projects panel, as always. Another project's (or with none current):
  // an untitled design, whose first save offers that project and folder in
  // the project picker to confirm or change.
  std::pair<QString, QString> shown = startPageProjectPlace();
  if (!shown.first.isEmpty()) {
    const QFileInfo place(shown.second.isEmpty() ? shown.first : QDir(shown.first).filePath(shown.second));
    if (!place.isDir() || !place.isWritable()) {
      qInfo().noquote() << QStringLiteral("New Design: the Start page's %1 cannot be written, not offered")
                               .arg(place.absoluteFilePath());
      shown = {};
    }
  }
  const bool shownCurrent = !shown.first.isEmpty() && m_project.hasHistory() && sameFolderPath(shown.first, m_project.root);
  if (!shown.first.isEmpty() && !shownCurrent) {
    qInfo().noquote() << QStringLiteral("New Design: an untitled design; its first save offers %1%2")
                             .arg(shown.first, shown.second.isEmpty()
                                                   ? QString()
                                                   : QStringLiteral(", folder %1").arg(logname::file(shown.second)));
    if (MainWindow* made = newDocument(preset)) {
      made->m_newWorkPlace = shown;
    }
    return;
  }
  if (!m_project.hasHistory()) {
    // New and New Design are one command (mitcad#175): without a current
    // project an untitled design, as New was.
    qInfo().noquote() << QStringLiteral("New Design: no project, an untitled design");
    // With its file at once where Preferences say so (mitcad#8218); the
    // Start action's, which MitCad makes itself, waits for its first change.
    if (m_startActionNewDesign) {
      newDocument(preset);
    } else {
      newDocument(preset, [](MainWindow* made) {
        if (made->modelBusy()) {
          made->whenIdle(made, [made] { made->saveNewDesignAtOnce(); });
        } else {
          made->saveNewDesignAtOnce();
        }
      });
    }
    return;
  }
  const QString root = m_project.root;
  QString folder = shown.second;
  if (!shownCurrent && m_projectsPanel != nullptr) {
    // The panel's selected folder when it is the current project's.
    const QString selected = m_projectsPanel->selectedRoot();
    const ProjectRow* row = m_projectsPanel->project(selected);
    const bool usable =
        row != nullptr && (row->kind == ProjectRow::Kind::Local || row->kind == ProjectRow::Kind::Cloud);
    if (usable && sameFolderPath(selected, root)) {
      folder = m_projectsPanel->selectedFolder();
    }
  }
  qInfo().noquote() << QStringLiteral("New Design: in %1%2")
                           .arg(root, folder.isEmpty() ? QString()
                                                       : QStringLiteral(", folder %1").arg(logname::file(folder)));
  if (m_projectsPanel != nullptr) {
    // From the Start page (mitcad#4613): the page hides the panel, so the
    // name would be typed out of sight. The design view comes back first,
    // as a click on the design's tab brings it, and with it the panel as it
    // was (and, after the last design closed to the page, the project in
    // the panel's list again); the naming then shows and restores that
    // state. The project, folder and preset are taken above, before it.
    leaveStartPageForDesign(QStringLiteral("New Design in a project"));
    // Named in place in the panel, which is shown for it and put back
    // afterwards (showProjectsForNaming, mitcad#1268).
    m_projectsPanel->startNewDesign(root, folder, preset);
    return;
  }
  // Without the panel: the name asked. Both frontends have it; the AppKit
  // one names the design in its native outline (mitcad#816).
  bool accepted = false;
  const QString pattern = newDesignNameFrom(GeneralSettings::load().newDesignName, newDesignTime());
  const QString proposed =
      pattern.isEmpty() ? tr("Design1") : freeDesignName(pattern, namesTakenIn(QDir(root).filePath(folder)));
  QString name = dialogText(this, tr("New Design"), tr("The new design's name:"), proposed, &accepted).trimmed();
  if (!accepted || name.isEmpty()) {
    qInfo().noquote() << QStringLiteral("New Design cancelled");
    return;
  }
  if (!name.endsWith(QStringLiteral(".mitcad"), Qt::CaseInsensitive)) {
    name += QStringLiteral(".mitcad");
  }
  createDesignInProject(root, joinPath(folder, name), preset);
}

// ---------------------------------------------------------------------------
// What the panel asks for

std::optional<QJsonObject> MainWindow::projectWrite(const QString& root, QJsonObject command, const QString& title,
                                                    QJsonObject* refused) {
  const QString name = command.value(QStringLiteral("cmd")).toString();
  // Busy until the answer is here (mitcad#8188): the window takes no input
  // meanwhile. A dialog on the way (the sync's, the author's) has the arrow.
  WaitCursor busy(QStringLiteral("project %1").arg(name), WaitCursor::Nesting::Join);
  const bool current = m_project.hasHistory() && sameFolderPath(m_project.root, root);
  // A sync moves the project's branch: the change waits for it, as Save
  // does (another project's too: a design's edit lock closed in the
  // background syncs it, mitcad#1895).
  m_remote->waitForBranch(current ? QString() : root);
  QJsonObject answer;
  try {
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    const std::optional<QString> author = versionAuthor(*project);
    if (!author) {
      qInfo().noquote() << QStringLiteral("Projects panel: %1 cancelled (no author)").arg(name);
      return std::nullopt;
    }
    command.insert(QStringLiteral("author"), *author);
    // Sent below as a saved version is.
    command.insert(QStringLiteral("push"), false);
    if (m_autosave != nullptr) {
      // Whose edit locks are this window's.
      command.insert(QStringLiteral("session"), m_autosave->session());
    }
    // Aside (mitcad#1895): the window keeps painting while the version is
    // recorded; sending it is the background's work below.
    answer = projectCommandAside(root, command);
  } catch (const std::exception& e) {
    const QString message = tr("%1 failed: %2").arg(title, errorText(e));
    // The words may hold a folder's or a file's name, which a report's log
    // must not show (mcp/LogNames.hpp, mitcad#7043); the refusal's too.
    qWarning().noquote() << QStringLiteral("Projects panel: %1 failed: %2").arg(name, logname::text(errorText(e)));
    busy.release();
    sheetWarning(this, title, message);
    return std::nullopt;
  }
  const QString cls = errorClassOf(answer);
  if (!cls.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 refused (%2): %3")
                             .arg(name, cls, logname::text(errorMessageOf(answer)));
    if (refused != nullptr) {
      *refused = answer;
    } else {
      busy.release();
      sheetWarning(this, title, errorMessageOf(answer));
    }
    return std::nullopt;
  }
  if (command.value(QStringLiteral("dry_run")).toBool()) {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 is possible").arg(name);
    return answer; // nothing was written, so nothing is sent
  }
  const QString commit = answer.value(QStringLiteral("commit")).toString();
  qInfo().noquote() << QStringLiteral("Projects panel: %1 recorded%2")
                           .arg(name, commit.isEmpty() ? QStringLiteral(" (no new version)")
                                                       : QStringLiteral(" as %1").arg(commit.left(7)));
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(warning.toString()));
  }
  if (current) {
    // Sent at once (unless turned off), as Save's versions are.
    m_remote->versionRecorded(root);
  } else {
    sendPanelProjectVersions(root);
  }
  return answer;
}

void MainWindow::sendPanelProjectVersions(const QString& root) {
  const ProjectRow* row = m_projectsPanel != nullptr ? m_projectsPanel->project(root) : nullptr;
  bool cloud = row != nullptr && row->kind == ProjectRow::Kind::Cloud;
  if (row == nullptr) {
    // Not in the panel (mitcad#2469: it lists the open projects only, and
    // the project picker's New Folder writes in any project): what the
    // folder is, read here (no network).
    const ProjectState state = projectOfInspection(inspectFolder(root));
    cloud = state.kind == ProjectState::Kind::Cloud && sameFolderPath(state.root, root);
  }
  if (!cloud || !RemoteSettings::load().autoPush) {
    return;
  }
  // Another Cloud project's version: sent in the background, in the
  // project's version queue (mitcad#1895).
  qInfo().noquote() << QStringLiteral("Projects panel: sending the versions of %1").arg(root);
  RemoteTask* task = RemoteTask::command(root, {{QStringLiteral("cmd"), QStringLiteral("push")}}, this);
  connect(task, &RemoteTask::finished, this, [this, task, root] {
    const QJsonObject pushed = task->answer();
    task->deleteLater();
    const QString failure = errorClassOf(pushed);
    qInfo().noquote() << (failure.isEmpty() ? QStringLiteral("Projects panel: sent the versions of %1").arg(root)
                                            : QStringLiteral("Projects panel: the versions of %1 wait (%2): %3")
                                                  .arg(root, failure, logname::text(errorMessageOf(pushed))));
    refreshProjectsPanel();
  });
  task->start();
}

void MainWindow::createDesignInProject(const QString& root, const QString& path, const QString& preset) {
  const bool replacing = m_windowManager == nullptr || GeneralSettings::load().openInCurrentWindow;
  if (replacing && !maybeSave()) {
    qInfo().noquote() << QStringLiteral("New Design cancelled");
    return;
  }
  const QString file = QDir::cleanPath(QDir(root).filePath(path));
  // The open design's versions are sent and its edit lock released before
  // the new design is made (mitcad#175): a release that needs a choice
  // (Resolve Sync, Keep Lock) keeps the design and makes nothing.
  const bool wasReadOnly = windowReadOnly();
  if (replacing && !m_locks->designClosing(file, false)) {
    qInfo().noquote() << QStringLiteral("New Design cancelled");
    return;
  }
  // In the default units for new designs (Preferences > General,
  // mitcad#1036): the file is made in them, and opens in them.
  const QString units = GeneralSettings::load().newDesignUnits;
  QJsonObject refused;
  const std::optional<QJsonObject> answer =
      projectWrite(root,
                   {{QStringLiteral("cmd"), QStringLiteral("new_design")},
                    {QStringLiteral("path"), path},
                    {QStringLiteral("units"), units},
                    {QStringLiteral("preset"), preset},
                    // The preferences' sketch display (mitcad#3618).
                    {QStringLiteral("sketch_display"), newDesignSketchDisplay()},
                    // Ground first component (mitcad#6033).
                    {QStringLiteral("ground_first"), GeneralSettings::load().groundFirstComponent},
                    // Default material (mitcad#6570).
                    {QStringLiteral("material"), newDesignMaterialKey()}},
                   tr("New Design"), &refused);
  refreshProjectsPanel();
  if (!answer) {
    // Refused: the open design stays, and takes its lock again; a name
    // that is there already is typed again in the panel (mitcad#1268).
    if (replacing) m_locks->designOpened(m_filePath, wasReadOnly);
    projectNameRefused(root, path, QString(), tr("New Design"), refused);
    return;
  }
  qInfo().noquote() << QStringLiteral("New Design: made %1 in %2").arg(logname::file(file), units);
  QString error;
  // With its Component1 active, as the file stores it (mitcad#844): its
  // first sketch and feature go into it, as in the untitled new design.
  // In this window it replaces the design already asked about above: no
  // second question, which could leave the new design made but unopened
  // (mitcad#1317).
  m_openingNewDesign = true;
  MainWindow* target = m_windowManager != nullptr ? m_windowManager->openFile(this, file, error, replacing) : nullptr;
  const bool opened = m_windowManager != nullptr ? target != nullptr : openFile(file, error);
  m_openingNewDesign = false;
  if (!opened) {
    if (replacing) m_locks->designOpened(m_filePath, wasReadOnly); // the open design stays
    if (!error.isEmpty()) {
      sheetWarning(this, tr("New Design"), tr("Could not open %1:\n%2").arg(QDir::toNativeSeparators(file), error));
    }
    return;
  }
  (target != nullptr ? target : this)->showHint(tr("%1 is a new design of %2: every save records a version.")
               .arg(QFileInfo(file).fileName(), QFileInfo(root).fileName()));
  (target != nullptr ? target : this)->showNewDesignMaterialNotice();
}

bool MainWindow::createFolderInProject(const QString& root, const QString& path, QString* nameRefused) {
  QJsonObject refused;
  const std::optional<QJsonObject> answer = projectWrite(
      root, {{QStringLiteral("cmd"), QStringLiteral("create_folder")}, {QStringLiteral("path"), path}},
      tr("New Folder"), &refused);
  refreshProjectsPanel();
  if (answer) {
    showHint(tr("The folder %1 is in %2.").arg(path, QFileInfo(root).fileName()));
    return true;
  }
  // The Start page's New Folder… (mitcad#5961) asks the name again itself
  // with the refusal; other refusals are told here.
  const QString cls = errorClassOf(refused);
  if (nameRefused != nullptr && (cls == QLatin1String("exists") || cls == QLatin1String("invalid_path"))) {
    *nameRefused = errorMessageOf(refused);
  } else {
    projectNameRefused(root, path, QString(), tr("New Folder"), refused);
  }
  return false;
}

void MainWindow::offerNewFolder(ProjectPickerOptions& options) {
  const QPointer<MainWindow> self(this);
  options.makeFolder = [self](const QString& root, const QString& path) {
    ProjectFolderMade made;
    if (!self) {
      return made;
    }
    QJsonObject refused;
    const std::optional<QJsonObject> answer = self->projectWrite(
        root, {{QStringLiteral("cmd"), QStringLiteral("create_folder")}, {QStringLiteral("path"), path}},
        MainWindow::tr("New Folder"), &refused);
    // The panel shows the folder, also when the picker is cancelled.
    self->refreshProjectsPanel();
    made.made = answer.has_value();
    if (!made.made) {
      made.errorClass = errorClassOf(refused);
      made.message = errorMessageOf(refused);
    }
    return made;
  };
}

QList<MainWindow*> MainWindow::documentWindows() const {
  if (m_windowManager != nullptr) {
    return m_windowManager->windows();
  }
  QList<MainWindow*> documents;
  for (QWidget* widget : QApplication::topLevelWidgets()) {
    if (auto* window = qobject_cast<MainWindow*>(widget)) {
      documents.append(window);
    }
  }
  return documents;
}

bool MainWindow::moveInProject(const QString& root, const QString& from, const QString& to, bool folder,
                               QString* nameRefused) {
  const bool rename = from.section(QLatin1Char('/'), 0, -2) == to.section(QLatin1Char('/'), 0, -2);
  QJsonArray openDesigns;
  QJsonArray modifiedDesigns;
  std::vector<std::pair<QPointer<MainWindow>, QString>> windows;
  QString canonicalRoot = QFileInfo(root).canonicalFilePath();
  if (canonicalRoot.isEmpty()) {
    canonicalRoot = QFileInfo(root).absoluteFilePath();
  }
  for (MainWindow* window : documentWindows()) {
    if (window->m_filePath.isEmpty()) {
      continue;
    }
    openDesigns.append(window->m_filePath);
    QString identity = QFileInfo(window->m_filePath).canonicalFilePath();
    if (identity.isEmpty()) {
      identity = QFileInfo(window->m_filePath).absoluteFilePath();
    }
    // Resolve aliases while the old file still exists. A modal author
    // prompt may close another window, so keep a guarded pointer.
    windows.emplace_back(QPointer<MainWindow>(window), QDir::cleanPath(identity));
    if (window->isModified()) {
      modifiedDesigns.append(window->m_filePath);
    }
  }
  QJsonObject refused;
  const std::optional<QJsonObject> answer = projectWrite(
      root,
      {{QStringLiteral("cmd"), QStringLiteral("move")}, {QStringLiteral("from"), from}, {QStringLiteral("to"), to},
       {QStringLiteral("open_designs"), openDesigns}, {QStringLiteral("modified_designs"), modifiedDesigns}},
      rename ? tr("Rename") : tr("Move"), &refused);
  if (!answer) {
    // A rename's name typed again in the panel (mitcad#1268), or where the
    // caller asks it (the Start page's Rename…, mitcad#5673); a drag's
    // refusal is told.
    const QString cls = errorClassOf(refused);
    if (rename && nameRefused != nullptr &&
        (cls == QLatin1String("exists") || cls == QLatin1String("invalid_path"))) {
      *nameRefused = errorMessageOf(refused);
    } else if (rename) {
      projectNameRefused(root, to, from, tr("Rename"), refused);
    } else if (!errorClassOf(refused).isEmpty()) {
      sheetWarning(this, tr("Move"), errorMessageOf(refused));
    }
  }
  if (answer) {
    // The rows at once, in every window, before the loop hands out the
    // clicks it kept back: a stale row would open the old path (mitcad#8188).
    for (MainWindow* window : documentWindows()) {
      if (window->m_startPage != nullptr) {
        window->m_startPage->entryMoved(root, from, to);
      }
      if (window->m_projectsPanel != nullptr) {
        window->m_projectsPanel->entryMoved(root, from, to);
      }
    }
    // Every window follows a moved design, so a later Save cannot
    // recreate the old filename from another window's stale path.
    QSettings settings;
    for (const QJsonValue& value : answer->value(QStringLiteral("moved")).toArray()) {
      const QJsonObject moved = value.toObject();
      const QString was = QDir::cleanPath(QDir(canonicalRoot).filePath(moved.value(QStringLiteral("from")).toString()));
      const QString now = QDir::cleanPath(QDir(root).filePath(moved.value(QStringLiteral("to")).toString()));
      // The folder it was first saved in goes along (mitcad#7912).
      initial_folder::noteMoved(settings, was, now);
      for (const auto& [window, identity] : windows) {
        if (window && sameFolderPath(was, identity)) {
          window->openDesignMoved(now);
        }
      }
    }
    showHint(rename ? tr("Renamed %1 to %2.").arg(from, to)
                    : tr("Moved %1 to %2.").arg(from, to.section(QLatin1Char('/'), 0, -2).isEmpty()
                                                         ? QFileInfo(root).fileName()
                                                         : to.section(QLatin1Char('/'), 0, -2)));
  }
  Q_UNUSED(folder);
  refreshProjectsPanel();
  return answer.has_value();
}

void MainWindow::showProjectsForNaming(bool on) {
  if (m_projectsContainer == nullptr) {
    return;
  }
  auto* card = qobject_cast<GlassCard*>(m_projectsContainer);
  if (on) {
    if (!m_projectsNaming.active) {
      m_projectsNaming.active = true;
      m_projectsNaming.hidden = !projectsPanelShown();
      m_projectsNaming.collapsed = card != nullptr && card->isCollapsed();
    }
    if (!projectsPanelShown()) {
      // Not the user's choice for the next start.
      setProjectsPanelShown(true, false);
      qInfo().noquote() << QStringLiteral("Projects panel: shown for naming");
    }
    if (card != nullptr && card->isCollapsed()) {
      card->setCollapsed(false);
      qInfo().noquote() << QStringLiteral("Projects panel: expanded for naming");
    }
    if (auto* dock = qobject_cast<QDockWidget*>(m_projectsContainer)) {
      dock->raise(); // in front of a dock it shares tabs with
    }
    return;
  }
  if (!m_projectsNaming.active) {
    return;
  }
  const ProjectsNamingState was = m_projectsNaming;
  m_projectsNaming = ProjectsNamingState();
  if (card != nullptr && was.collapsed && !card->isCollapsed()) {
    card->setCollapsed(true);
    qInfo().noquote() << QStringLiteral("Projects panel: collapsed again after naming");
  }
  if (was.hidden && projectsPanelShown()) {
    setProjectsPanelShown(false, false);
    qInfo().noquote() << QStringLiteral("Projects panel: hidden again after naming");
  }
}

void MainWindow::projectNameRefused(const QString& root, const QString& path, const QString& from,
                                    const QString& title, const QJsonObject& refused) {
  const QString cls = errorClassOf(refused);
  if (cls.isEmpty()) {
    return; // cancelled, or failed and told already
  }
  const QString message = errorMessageOf(refused);
  const bool aboutTheName = cls == QLatin1String("exists") || cls == QLatin1String("invalid_path");
  if (aboutTheName && m_projectsPanel != nullptr && m_projectsPanel->nameRefused(root, path, from, message)) {
    // No sheet: the name is typed again where it was (mitcad#1268).
    showError(message);
    return;
  }
  sheetWarning(this, title, message);
}

void MainWindow::openDesignMoved(const QString& path) {
  const QString from = m_filePath;
  m_filePath = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  m_renamedFrom.clear();
  if (const std::optional<rust::Box<Project>> project = versionedProject(m_filePath)) {
    // What Save compares the file with.
    rememberVersionBase(**project, m_filePath);
  }
  updateWindowTitle();
  addRecentFile(m_filePath);
  qInfo().noquote() << QStringLiteral("Projects panel: the open design follows: %1 -> %2").arg(from, m_filePath);
  // Its edit lock: the old path's released, the new path's taken.
  m_locks->designSaved(m_filePath);
  scheduleFileWatch(); // the moved file (mitcad#5170)
  updateVersionStatus();
}

bool MainWindow::deleteInProject(const QString& root, const QString& path, bool folder, const ProjectRow* listed) {
  const QString absolute = QDir::cleanPath(QDir(root).filePath(path));
  const bool open = !m_filePath.isEmpty() && (folder ? atOrInside(m_filePath, absolute) : sameFolderPath(m_filePath, absolute));
  // What the panel knows of the designs that go; it lists the open projects
  // only, so of another project what the caller read (mitcad#6695).
  int designs = 0;
  QStringList unrecorded;
  const ProjectRow* row = m_projectsPanel != nullptr ? m_projectsPanel->project(root) : nullptr;
  if (row == nullptr) {
    row = listed;
  }
  if (row != nullptr) {
    for (const ProjectDesignRow& design : row->designs) {
      if (design.path == path || (folder && design.path.startsWith(path + QLatin1Char('/')))) {
        ++designs;
        if (design.changed) {
          unrecorded << design.path;
        }
      }
    }
    // Other files (mitcad#2204): new or changed ones are lost too.
    for (const ProjectFileRow& file : row->files) {
      if ((file.path == path || (folder && file.path.startsWith(path + QLatin1Char('/')))) &&
          (!file.recorded || file.changed)) {
        unrecorded << file.path;
      }
    }
  }
  const QString name = folder ? path : QFileInfo(path).fileName();
  QMessageBox box(QMessageBox::Warning, tr("Delete"),
                  folder ? tr("Delete the folder %1 and the %n design(s) in it?", nullptr, designs).arg(name)
                         : tr("Delete %1?").arg(name),
                  QMessageBox::Cancel, this);
  QStringList info{tr("It leaves the project as a new version; the project's history keeps it.")};
  if (!unrecorded.isEmpty()) {
    info << tr("Changes that no version holds are lost: %1.").arg(unrecorded.join(QStringLiteral(", ")));
  }
  if (open) {
    info << (isModified() || titleBlockChanged()
                 ? tr("%1 is open: it closes, and its unsaved changes are lost.").arg(documentName())
                 : tr("%1 is open: it closes.").arg(documentName()));
  }
  box.setInformativeText(info.join(QStringLiteral("\n\n")));
  QPushButton* remove = box.addButton(tr("&Delete"), QMessageBox::DestructiveRole);
  box.setDefaultButton(QMessageBox::Cancel);
  qInfo().noquote() << QStringLiteral("Delete dialog: %1 (%2 designs%3%4)")
                           .arg(logname::file(path))
                           .arg(designs)
                           .arg(open ? QStringLiteral(", open") : QString(),
                                unrecorded.isEmpty() ? QString() : QStringLiteral(", changes no version holds"));
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != remove) {
    qInfo().noquote() << QStringLiteral("Delete cancelled");
    return false;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("delete")}, {QStringLiteral("path"), path}};
  QJsonObject refused;
  std::optional<QJsonObject> answer = projectWrite(root, command, tr("Delete"), &refused);
  if (!answer && errorClassOf(refused) == QLatin1String("local_changes")) {
    // Changes no version holds, which the panel did not know of: asked.
    const QMessageBox::StandardButton anyway = sheetWarning(
        this, tr("Delete"),
        tr("%1\n\nDelete all the same? Those changes are lost.").arg(errorMessageOf(refused)),
        QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel);
    qInfo().noquote() << QStringLiteral("Delete: changes no version holds: %1")
                             .arg(anyway == QMessageBox::Yes ? QStringLiteral("deleted all the same")
                                                             : QStringLiteral("cancelled"));
    if (anyway == QMessageBox::Yes) {
      command.insert(QStringLiteral("force"), true);
      answer = projectWrite(root, command, tr("Delete"));
    }
  } else if (!answer && !errorClassOf(refused).isEmpty()) {
    sheetWarning(this, tr("Delete"), errorMessageOf(refused));
  }
  if (answer && open) {
    // The deleted design closes; the window keeps the project.
    if (installEmptyDocument(QString())) {
      qInfo().noquote() << QStringLiteral("Projects panel: closed the deleted design %1").arg(absolute);
    }
  }
  if (answer) {
    showHint(tr("Deleted %1: the project's history keeps it.").arg(name));
  }
  refreshProjectsPanel();
  return answer.has_value();
}

// ---------------------------------------------------------------------------
// Other files of a project (mitcad#2204)

void MainWindow::duplicateDesign(const QString& root, const QString& path) {
  const QString title = tr("Duplicate Design");
  const QString source = QDir::cleanPath(QDir(root).filePath(path));
  const QFileInfo info(source);
  const QString name = info.fileName();
  // The copy's place and name: the project picker as Save Copy As has it,
  // the design's own folder and the first free name proposed.
  ProjectPickerOptions options;
  options.title = title;
  options.text = tr("The project and the folder for the copy of %1, and its name there:").arg(name);
  options.acceptText = tr("&Duplicate");
  options.otherText = tr("&Another Folder…");
  options.root = root;
  options.folder = folderInProject(root, info.absolutePath());
  options.name = freeCopyName(info.completeBaseName(),
                              info.absoluteDir().entryList(QDir::AllEntries | QDir::Hidden | QDir::NoDotAndDotDot));
  offerNewFolder(options);
  const std::optional<ProjectPickerResult> picked = pickInProjects(this, options);
  QString chosen = picked && !picked->other ? picked->path : QString();
  if (picked && picked->other) {
    QFileDialog dialog(this, title, dialogStartFolder(DialogGroup::SaveCopy, info.absolutePath()),
                       tr("MitCad designs (*.mitcad)"));
    prepareFileDialog(&dialog);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setDefaultSuffix(QStringLiteral("mitcad"));
    dialog.selectFile(options.name + QStringLiteral(".mitcad"));
    if (execDialog(&dialog) == QDialog::Accepted && !dialog.selectedFiles().isEmpty()) {
      chosen = dialog.selectedFiles().constFirst();
    }
  }
  if (chosen.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Duplicate Design cancelled");
    return;
  }
  const QString target = QDir::cleanPath(QFileInfo(chosen).absoluteFilePath());
  // A file dialog may name a design in use: nothing is written over it.
  QList<MainWindow*> windows{this};
  if (m_windowManager != nullptr) {
    windows = m_windowManager->windows();
  }
  const bool open = std::any_of(windows.cbegin(), windows.cend(), [&target](const MainWindow* window) {
    return window != nullptr && !window->m_filePath.isEmpty() && sameFolderPath(window->m_filePath, target);
  });
  if (open || sameFolderPath(source, target)) {
    qInfo().noquote() << QStringLiteral("Duplicate Design refused: %1 is in use").arg(logname::file(target));
    sheetInformation(this, title,
                     open ? tr("%1 is open: choose another name or folder for the copy.").arg(QFileInfo(target).fileName())
                          : tr("%1 is the design itself: choose another name or folder for the copy.").arg(name));
    return;
  }
  // Linked designs outside the copy's project: asked before anything is
  // written (mitcad#6383).
  const QByteArray from = source.toUtf8();
  const QByteArray to = target.toUtf8();
  const auto failed = [&](const QString& why) {
    qWarning().noquote() << QStringLiteral("Projects panel: duplicate failed: %1").arg(logname::text(why));
    sheetWarning(this, title, tr("%1 failed: %2").arg(title, why));
  };
  QStringList linked;
  try {
    runAside(QStringLiteral("designs_to_bring"),
             [&] { linked = pathList(designs_to_bring_from(rustStr(from), rustStr(to))); });
  } catch (const std::exception& e) {
    failed(errorText(e));
    return;
  }
  const std::optional<bool> bring = askBringLinked(this, title, linked, target);
  if (!bring) {
    qInfo().noquote() << QStringLiteral("Duplicate Design cancelled");
    return;
  }
  qInfo().noquote() << QStringLiteral("Projects panel: duplicate %1 to %2")
                           .arg(joinPath(root, path), logname::file(target));
  copyDesignFile(source, target, *bring, false, [&](VersionRecord&) {
    qInfo().noquote() << QStringLiteral("Projects panel: duplicated %1 as %2")
                             .arg(joinPath(root, path), logname::file(target));
  });
}

bool MainWindow::copyDesignFile(const QString& source, const QString& target, bool bring, bool moving,
                                const std::function<void(VersionRecord& status)>& written) {
  const QString title = moving ? tr("Move to Project") : tr("Duplicate Design");
  const QString name = QFileInfo(source).fileName();
  const QByteArray from = source.toUtf8();
  const QByteArray to = target.toUtf8();
  const auto failed = [&](const QString& why) {
    qWarning().noquote() << QStringLiteral("Projects panel: %1 failed: %2")
                                .arg(moving ? QStringLiteral("move to project") : QStringLiteral("duplicate"),
                                     logname::text(why));
    sheetWarning(this, title, tr("%1 failed: %2").arg(title, why));
  };
  // Where the copy goes: in a project with versions its author is known
  // before anything is written, and a sync of the project's branch ends
  // first, as for the panel's other writes.
  const ProjectState place = projectOfFile(target);
  std::optional<rust::Box<Project>> project;
  QString author;
  if (place.hasHistory()) {
    m_remote->waitForBranch(isCurrentProject(place) ? QString() : place.root);
    QString why;
    project = versionedProject(target, &why);
    if (!project) {
      failed(why);
      return false;
    }
    const std::optional<QString> known = versionAuthor(**project);
    if (!known) {
      qInfo().noquote() << (moving ? QStringLiteral("Move to Project cancelled")
                                   : QStringLiteral("Duplicate Design cancelled"));
      return false;
    }
    author = *known;
  }
  // The saved file, read and written aside: the window keeps painting.
  CopiedDesignFiles copied{};
  try {
    runAside(QStringLiteral("duplicate_design"),
             [&] { copied = duplicate_design(rustStr(from), rustStr(to), bring); });
  } catch (const std::exception& e) {
    failed(errorText(e));
    refreshProjectsPanel();
    return false;
  }
  VersionRecord status;
  status.status = tr("Duplicated %1 as %2.").arg(name, QDir::toNativeSeparators(target));
  if (project) {
    // The copy's first version, with the linked designs brought along. The
    // project a design comes from is not named: this one may be shared with
    // others.
    const QString shown = QDir(place.root).relativeFilePath(target);
    status = recordVersion(**project, target, QStringList{target} + pathList(copied.brought),
                           moving ? tr("Add %1: moved from another project").arg(shown)
                                  : tr("Add %1: a copy of %2").arg(shown, name),
                           author);
  }
  written(status);
  finishDesignCopy(target, copied, status, project.has_value());
  // Selected where the panel lists its project (it lists the open ones).
  if (m_projectsPanel != nullptr && place.isProject() && m_projectsPanel->project(place.root) != nullptr) {
    m_projectsPanel->revealDesign(place.root, QDir(place.root).relativeFilePath(target));
  }
  return true;
}

void MainWindow::moveDesignToProject(const QString& root, const QString& path, const QString& toRoot,
                                     const QString& toFolder, const std::function<void(const QString& file)>& moved) {
  const QString title = tr("Move to Project");
  const QString source = QDir::cleanPath(QDir(root).filePath(path));
  const QString name = QFileInfo(source).fileName();
  const auto cancelled = [] { qInfo().noquote() << QStringLiteral("Move to Project cancelled"); };
  const auto failed = [&](const QString& why) {
    qWarning().noquote() << QStringLiteral("Projects panel: move to project failed: %1").arg(logname::text(why));
    sheetWarning(this, title, tr("%1 failed: %2").arg(title, why));
  };
  // The windows with the design open, closed below: once no job holds their
  // models (mitcad#6319).
  QList<MainWindow*> all{this};
  if (m_windowManager != nullptr) {
    all = m_windowManager->windows();
  }
  QList<QPointer<MainWindow>> windows;
  for (MainWindow* window : std::as_const(all)) {
    if (window == nullptr || window->m_filePath.isEmpty() || !sameFolderPath(window->m_filePath, source)) {
      continue;
    }
    if (window->modelHeld()) {
      window->whenIdle(this, [this, root, path, toRoot, toFolder, moved] {
        moveDesignToProject(root, path, toRoot, toFolder, moved);
      });
      return;
    }
    windows << QPointer<MainWindow>(window);
  }
  // Whether the design may leave its project (someone else's edit lock, no
  // version possible now), before anything is asked or written. What no
  // version holds is not lost: the copy has the file as it is.
  const QJsonObject remove{{QStringLiteral("cmd"), QStringLiteral("delete")},
                           {QStringLiteral("path"), path},
                           {QStringLiteral("force"), true}};
  QJsonObject check = remove;
  check.insert(QStringLiteral("dry_run"), true);
  QJsonObject refused;
  if (!projectWrite(root, check, title, &refused)) {
    if (!errorClassOf(refused).isEmpty()) {
      sheetWarning(this, title, errorMessageOf(refused));
    }
    return;
  }
  // Its place: the drag's, else asked as Duplicate Design asks it, another
  // project selected at first.
  QString targetRoot = toRoot;
  QString target = QDir::cleanPath(QDir(toRoot).filePath(joinPath(toFolder, name)));
  if (toRoot.isEmpty()) {
    ProjectPickerOptions options;
    options.title = title;
    options.text = tr("The project and the folder that %1 moves to, and its name there:").arg(name);
    options.acceptText = tr("&Move");
    options.lastRoot = root;
    options.name = QFileInfo(source).completeBaseName();
    offerNewFolder(options);
    const std::optional<ProjectPickerResult> picked = pickInProjects(this, options);
    if (!picked || picked->path.isEmpty()) {
      cancelled();
      return;
    }
    targetRoot = picked->root;
    target = QDir::cleanPath(QFileInfo(picked->path).absoluteFilePath());
  }
  if (sameFolderPath(targetRoot, root)) {
    // A place in its own project: the move a drag there does.
    const QString to = QDir(root).relativeFilePath(target);
    if (to != path && moveInProject(root, path, to, false) && moved) {
      moved(target);
    }
    return;
  }
  if (QFileInfo::exists(target)) {
    qInfo().noquote() << QStringLiteral("Move to Project refused: %1 is there already").arg(logname::file(target));
    sheetWarning(this, title,
                 tr("%1 is already in that folder. Rename one of the two designs, then move it.")
                     .arg(QFileInfo(target).fileName()));
    return;
  }
  // The designs that use it here, named before it goes.
  const QByteArray from = source.toUtf8();
  const QByteArray to = target.toUtf8();
  QStringList linking;
  try {
    runAside(QStringLiteral("designs_linking"), [&] { linking = pathList(designs_linking(rustStr(from))); });
  } catch (const std::exception& e) {
    failed(errorText(e));
    return;
  }
  for (QString& file : linking) {
    file = QDir(root).relativeFilePath(file);
  }
  const auto shownName = [](const ProjectState& project, const QString& folder) {
    return project.kind == ProjectState::Kind::MitCadCloud && !project.cloudProject.isEmpty()
               ? project.cloudProject
               : CloudController::shownProjectName(folder, project.remoteUrl);
  };
  const ProjectState place = projectOfFile(target);
  const QString fromName = shownName(projectOfFile(source), root);
  const QString toName = shownName(place, targetRoot);
  const QString folder = dirOf(QDir(targetRoot).relativeFilePath(target));
  QMessageBox box(linking.isEmpty() ? QMessageBox::Question : QMessageBox::Warning, title,
                  folder.isEmpty() ? tr("Move %1 to the project %2?").arg(name, toName)
                                   : tr("Move %1 to the folder %2 of the project %3?").arg(name, folder, toName),
                  QMessageBox::Cancel, this);
  box.setObjectName(QStringLiteral("moveToProject"));
  QStringList info{tr("It leaves %1 as a new version; that project's history keeps it. In %2 it starts a version "
                      "history of its own.")
                       .arg(fromName, toName)};
  if (!linking.isEmpty()) {
    constexpr int kNamed = 8;
    const auto count = static_cast<int>(linking.size());
    QString listed = linking.mid(0, kNamed).join(QStringLiteral(", "));
    if (count > kNamed) {
      listed = tr("%1 and %n more", nullptr, count - kNamed).arg(listed);
    }
    info << tr("%n design(s) in %1 use it: %2. They no longer follow it after the move: their components keep the "
               "bodies saved with them and do not update.",
               nullptr, count)
                .arg(fromName, listed);
  }
  if (!windows.isEmpty()) {
    info << tr("%1 is open: it closes.").arg(name);
  }
  box.setInformativeText(info.join(QStringLiteral("\n\n")));
  QPushButton* move = box.addButton(tr("&Move"), QMessageBox::AcceptRole);
  if (linking.isEmpty()) {
    box.setDefaultButton(move);
  } else {
    box.setDefaultButton(QMessageBox::Cancel);
  }
  qInfo().noquote() << QStringLiteral("Move to Project dialog: %1 to %2; linked by %3%4")
                           .arg(logname::file(path), logname::file(target),
                                linking.isEmpty() ? QStringLiteral("none")
                                                  : logname::file(linking).join(QStringLiteral(", ")),
                                windows.isEmpty() ? QString() : QStringLiteral("; open"));
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != move) {
    cancelled();
    return;
  }
  // Unsaved changes asked first: the copy is made from the saved file.
  for (const QPointer<MainWindow>& window : std::as_const(windows)) {
    if (window && !window->maybeSave()) {
      cancelled();
      return;
    }
  }
  // The designs it links in this project: come along, or their bodies stay.
  QStringList linked;
  try {
    runAside(QStringLiteral("designs_to_bring"),
             [&] { linked = pathList(designs_to_bring_from(rustStr(from), rustStr(to))); });
  } catch (const std::exception& e) {
    failed(errorText(e));
    return;
  }
  const std::optional<bool> bring = askBringLinked(this, title, linked, target);
  if (!bring) {
    cancelled();
    return;
  }
  for (const QPointer<MainWindow>& window : std::as_const(windows)) {
    if (!window) {
      continue;
    }
    // The Start page stays where the move was asked there.
    const bool kept = window->m_keepStartPage;
    window->m_keepStartPage = kept || window->startPageShown();
    const bool closed = window->installEmptyDocument(QString());
    if (window) {
      window->m_keepStartPage = kept;
    }
    if (!closed) {
      cancelled();
      return;
    }
    qInfo().noquote() << QStringLiteral("Move to Project: closed %1").arg(source);
  }
  qInfo().noquote() << QStringLiteral("Projects panel: move %1 to %2")
                           .arg(joinPath(root, path), logname::file(target));
  bool gone = false;
  copyDesignFile(source, target, *bring, true, [&](VersionRecord& status) {
    if (place.hasHistory() && !status.preserved) {
      // No version of the copy: the original is not taken away.
      status.status = tr("%1 is copied, and it stays in %2 too: %3").arg(name, fromName, status.failure);
      status.problem = true;
      return;
    }
    QJsonObject why;
    if (!projectWrite(root, remove, title, &why)) {
      const QString reason = errorMessageOf(why);
      status.status = reason.isEmpty()
                          ? tr("%1 is copied, but the original could not be deleted.").arg(name)
                          : tr("%1 is copied, but the original could not be deleted: %2").arg(name, reason);
      status.problem = true;
      return;
    }
    gone = true;
    if (!status.problem) {
      status.status = tr("Moved %1 to %2.").arg(name, toName);
    }
    qInfo().noquote() << QStringLiteral("Projects panel: moved %1 to %2")
                             .arg(joinPath(root, path), logname::file(target));
  });
  if (gone && moved) {
    moved(target);
  }
}

void MainWindow::openProjectFile(const QString& path) {
  if (!QFileInfo::exists(path)) {
    // Gone since the rows were read: said, and they are read again
    // (as openPanelDesign).
    qInfo().noquote() << QStringLiteral("Projects panel: the file of a row is gone, reading again");
    refreshProjectsPanel();
    sheetWarning(this, tr("Open"),
                 tr("%1 could not be opened: the file is no longer there. It was renamed, moved or deleted.")
                     .arg(QDir::toNativeSeparators(path)));
    return;
  }
  bool opened = false;
  if (qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") != 0) {
    // UI tests: handed over and logged, nothing opened on the desktop;
    // MITCAD_TEST_OPEN_FILE_FAILS=1 stands for a system without an app.
    opened = qEnvironmentVariableIntValue("MITCAD_TEST_OPEN_FILE_FAILS") == 0;
    qInfo().noquote() << QStringLiteral("Open file with the system's app (test, not opened): %1").arg(path);
  } else {
    opened = QDesktopServices::openUrl(QUrl::fromLocalFile(path));
  }
  if (opened) {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 handed to the system's app").arg(path);
    return;
  }
  qWarning().noquote() << QStringLiteral("Projects panel: the system could not open %1").arg(path);
  sheetWarning(this, tr("Open"),
               tr("%1 could not be opened: the system has no app for files of this type, or the app did not "
                  "start.")
                   .arg(QDir::toNativeSeparators(path)));
}

std::optional<QJsonObject> MainWindow::projectWriteLarge(const QString& root, QJsonObject command,
                                                         const QString& title) {
  QJsonObject refused;
  std::optional<QJsonObject> answer = projectWrite(root, command, title, &refused);
  if (answer) {
    return answer;
  }
  const QString cls = errorClassOf(refused);
  if (cls != QLatin1String("too_large")) {
    if (!cls.isEmpty()) {
      sheetWarning(this, title, errorMessageOf(refused));
    }
    return std::nullopt;
  }
  // The core names the files first ("scan.zip is larger than 100 MiB: ...").
  const QString names = errorMessageOf(refused).section(QLatin1Char(':'), 0, 0);
  QMessageBox box(QMessageBox::Warning, title, names + QLatin1Char('.'), QMessageBox::Cancel, this);
  box.setInformativeText(tr("Hosting services such as GitHub refuse files over 100 MiB, so a Git project may not "
                            "be able to send this version, and the project's history keeps every copy of a file "
                            "for good. Record it anyway?"));
  QPushButton* anyway = box.addButton(tr("Record Anyway"), QMessageBox::AcceptRole);
  box.setDefaultButton(QMessageBox::Cancel);
  qInfo().noquote() << QStringLiteral("Large files dialog: %1").arg(logname::file(names));
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != anyway) {
    qInfo().noquote() << QStringLiteral("Large files: not recorded");
    return std::nullopt;
  }
  qInfo().noquote() << QStringLiteral("Large files: recorded anyway");
  command.insert(QStringLiteral("allow_large"), true);
  return projectWrite(root, command, title);
}

bool MainWindow::addFilesToProject(const QString& root, const QString& folder, QStringList files) {
  if (files.isEmpty()) {
    files = dialogOpenFileNames(this, tr("Add Files"));
    if (files.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Add Files cancelled");
      return false;
    }
  }
  QJsonArray list;
  for (const QString& file : std::as_const(files)) {
    list.append(QFileInfo(file).absoluteFilePath());
  }
  qInfo().noquote() << QStringLiteral("Add Files: %1 to %2").arg(logname::file(files).join(QStringLiteral(", ")),
                                                                  joinPath(root, folder));
  const std::optional<QJsonObject> answer =
      projectWriteLarge(root,
                        {{QStringLiteral("cmd"), QStringLiteral("add_files")},
                         {QStringLiteral("folder"), folder},
                         {QStringLiteral("files"), list}},
                        tr("Add Files"));
  refreshProjectsPanel();
  if (answer) {
    const QJsonArray added = answer->value(QStringLiteral("added")).toArray();
    showHint(tr("Added %n file(s) to %1 as a new version.", nullptr, static_cast<int>(added.size()))
                 .arg(folder.isEmpty() ? QFileInfo(root).fileName() : folder));
  }
  return answer.has_value();
}

void MainWindow::recordProjectFiles(const QString& root, const QString& path) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("record")}};
  if (!path.isEmpty()) {
    command.insert(QStringLiteral("path"), path);
  }
  const std::optional<QJsonObject> answer = projectWriteLarge(root, command, tr("Record Changes"));
  refreshProjectsPanel();
  if (answer) {
    const int recorded = static_cast<int>(answer->value(QStringLiteral("recorded")).toArray().size());
    showHint(recorded == 0 ? tr("No changes to record.")
                           : tr("Recorded the changes of %n file(s) as a new version.", nullptr, recorded));
  }
}

void MainWindow::openPanelDesign(const QString& path) {
  if (!m_filePath.isEmpty() && sameFolderPath(path, m_filePath)) {
    qInfo().noquote() << QStringLiteral("Projects panel: %1 is open already").arg(path);
    return;
  }
  if (!QFileInfo::exists(path)) {
    // Gone since the rows were read: the open below says so, and they are
    // read again.
    qInfo().noquote() << QStringLiteral("Projects panel: the file of a row is gone, reading again");
    refreshProjectsPanel();
  }
  openPath(path);
}

void MainWindow::openPanelDesigns(const QStringList& paths) {
  if (paths.isEmpty()) {
    return;
  }
  // The current row's design. Without a window manager one window shows one
  // design: that one.
  const QString front = paths.last();
  if (paths.size() == 1 || m_windowManager == nullptr) {
    openPanelDesign(front);
    return;
  }
  if (deferForNativeCommand([this, paths] { openPanelDesigns(paths); })) {
    return;
  }
  const bool inPlace = GeneralSettings::load().openInCurrentWindow;
  // A design open already comes forward and replaces nothing.
  const bool replacing = inPlace && m_windowManager->findByPath(front) == nullptr;
  if (replacing && !maybeSaveBeforeOpen()) {
    qInfo().noquote() << QStringLiteral("Projects panel: the open of %1 designs is cancelled").arg(paths.size());
    return;
  }
  if (std::any_of(paths.cbegin(), paths.cend(), [](const QString& path) { return !QFileInfo::exists(path); })) {
    // As in openPanelDesign: each open below says its own failure.
    qInfo().noquote() << QStringLiteral("Projects panel: the file of a row is gone, reading again");
    refreshProjectsPanel();
  }
  const QPointer<MainWindow> guard = this;
  // Replaced right after the question: the opens of the others let input
  // through, and a change made meanwhile would be lost unasked.
  if (replacing) {
    openChosenFile(front, true, false);
  }
  for (const QString& path : paths.first(paths.size() - 1)) {
    if (!guard) {
      return;
    }
    if (!inPlace) {
      openChosenFile(path, false, false);
      continue;
    }
    QString error;
    if (m_windowManager->openFileBeside(this, path, error, true) == nullptr && !error.isEmpty() && guard) {
      sheetWarning(this, tr("MitCad"), tr("Could not open %1:\n%2").arg(QDir::toNativeSeparators(path), error));
    }
  }
  if (!guard) {
    return;
  }
  if (replacing) {
    m_windowManager->present(m_windowManager->findByPath(front));
  } else {
    openChosenFile(front, false, false);
  }
}

void MainWindow::panelVersionHistory(const QString& root, const QString& path) {
  const QString file = QDir::cleanPath(QDir(root).filePath(path));
  if (!QFileInfo::exists(file)) {
    refreshProjectsPanel(); // gone since the rows were read: said below
  }
  // A design that is not open stays so (mitcad#8207).
  showVersionHistory(file);
}

void MainWindow::panelProjectAction(const QString& root, const QString& id) {
  if (!(m_project.isProject() && sameFolderPath(m_project.root, root))) {
    // Another project: it opens first (its last design, as Open Project).
    openProjectFolder(root, true);
    if (!(m_project.isProject() && sameFolderPath(m_project.root, root))) {
      return;
    }
  }
  trigger(id);
}

void MainWindow::panelProjectSettings(const QString& root) {
  if ((m_project.hasHistory() || m_project.kind == ProjectState::Kind::MitCadCloud) &&
      sameFolderPath(m_project.root, root)) {
    // The current project: as File > Project Settings, with its remote
    // work, edit locks and live updates (a MitCad Cloud project's with its
    // Rights…, mitcad#2628).
    qInfo().noquote() << QStringLiteral("Projects panel: Project Settings of the current project %1").arg(root);
    trigger(QStringLiteral("file.project_settings"));
    return;
  }
  const ProjectRow* row = m_projectsPanel != nullptr ? m_projectsPanel->project(root) : nullptr;
  if (row != nullptr && row->kind == ProjectRow::Kind::MitCadCloud) {
    // Another MitCad Cloud project (mitcad#2628): its Storage and Rights….
    qInfo().noquote() << QStringLiteral("Projects panel: Project Settings of %1 (not the current project)").arg(root);
    ProjectSettingsHost cloudHost;
    cloudHost.rights = [root](QWidget* parent) { showCloudRights(parent, root, QString()); };
    // Copies: the panel may refresh its rows while the dialog is open.
    const QString name = row->name;
    const QString space = row->cloudSpace;
    showMitCadCloudProjectSettings(this, root, name, space, cloudHost);
    return;
  }
  if (row == nullptr || (row->kind != ProjectRow::Kind::Local && row->kind != ProjectRow::Kind::Cloud)) {
    qInfo().noquote() << QStringLiteral("Projects panel: no Project Settings for %1").arg(root);
    return;
  }
  // Another project: its settings without opening it (the open design
  // stays). This window runs no remote work, edit locks or live updates
  // for it, so there is nothing to settle or stop first.
  qInfo().noquote() << QStringLiteral("Projects panel: Project Settings of %1 (not the current project)").arg(root);
  const QString url = row->remoteUrl;
  ProjectSettingsHost host;
  host.projectChanged = [this] { refreshProjectsPanel(); };
  host.settle = [](const QString&) { return true; };
  host.versionRecorded = [this, root] { sendPanelProjectVersions(root); };
  host.sync = [this, root] { panelProjectAction(root, QStringLiteral("file.sync")); };
  host.openInBrowser = [url] {
    const QString page = addressWebPage(url);
    if (!page.isEmpty()) {
      openExternalUrl(QUrl(page));
    }
  };
  host.status = [this, root] { return m_projectsPanel != nullptr ? m_projectsPanel->stateText(root) : QString(); };
  host.settingsChanged = [this, root](const QJsonObject&) {
    refreshProjectsPanel();
    followProjectPolicy(root); // the design policy (mitcad#4973)
  };
  host.testBroker = [this](QWidget* parent, const QString& broker, const QString& prefix) {
    m_live->testBroker(parent, broker, prefix);
  };
  host.removeProject = [this, root] { removeProject(root); };
  // The Storage's MitCad Cloud choice while it is on (mitcad#2628).
  if (mitcadCloudOn()) {
    host.moveToMitCadCloud = [this, root] { moveProjectToMitCadCloud(root); };
  }
  mitcad::showProjectSettings(this, root, host);
  refreshProjectsPanel();
}

void MainWindow::addExistingProjectFolder() {
  const QString folder = dialogDirectory(this, tr("Add Existing Project Folder"), projectsDirectory());
  if (folder.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Add Existing Project Folder cancelled");
    return;
  }
  const ProjectState state = projectOfInspection(inspectFolder(folder));
  if (state.isProject()) {
    // Remembered, and opened (mitcad#2469): the panel lists the open
    // projects; the design open here stays unless designs open in the
    // current window (Open Project's rule).
    ProjectsSettings::remember(state.root);
    qInfo().noquote() << QStringLiteral("Projects panel: added %1").arg(state.root);
    openProjectFolder(state.root, true);
    showProjectInPanel(state.root);
    return;
  }
  qInfo().noquote() << QStringLiteral("Add Existing Project Folder: %1 is no project").arg(folder);
  QMessageBox box(QMessageBox::Question, tr("Add Existing Project Folder"),
                  tr("%1 is not a MitCad project.").arg(QDir::toNativeSeparators(folder)), QMessageBox::Cancel, this);
  box.setInformativeText(tr("Make It a Project makes it one in New Project: the designs in it become the project's."));
  QPushButton* make = box.addButton(tr("&Make It a Project…"), QMessageBox::AcceptRole);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == make) {
    openProjectFolder(folder, true);
  }
}

// ---------------------------------------------------------------------------
// Remove Project (mitcad#1562)

void MainWindow::removeProject(const QString& root) {
  const QString name = QFileInfo(root).fileName();
  // What would happen, as the core reads the folder: nothing changes yet.
  const QJsonObject plan = projectsCommand({{QStringLiteral("cmd"), QStringLiteral("remove_project")},
                                            {QStringLiteral("dir"), root},
                                            {QStringLiteral("dry_run"), true}});
  if (!errorClassOf(plan).isEmpty()) {
    qInfo().noquote() << QStringLiteral("Remove Project refused (%1): %2")
                             .arg(errorClassOf(plan), logname::text(errorMessageOf(plan)));
    sheetWarning(this, tr("Remove Project"), errorMessageOf(plan));
    return;
  }
  // The windows with a design of the project open, or the project as theirs.
  QList<MainWindow*> windows;
  if (WindowManager* manager = WindowManager::instance()) {
    windows = manager->windows();
  }
  if (!windows.contains(this)) {
    windows << this;
  }
  // Each of them is read, and closed below: once no job holds any of their
  // models (mitcad#6319; another window's job lets this one's input through).
  for (MainWindow* window : std::as_const(windows)) {
    if (window->modelHeld()) {
      window->whenIdle(this, [this, root] { removeProject(root); });
      return;
    }
  }
  QStringList open;
  for (MainWindow* window : windows) {
    if (!window->m_filePath.isEmpty() && atOrInside(window->m_filePath, root)) {
      open << window->documentName();
    }
  }
  const QString fate = plan.value(QStringLiteral("repository")).toString();
  const int designs = plan.value(QStringLiteral("designs")).toInt();
  const int versions = plan.value(QStringLiteral("versions")).toInt();
  QStringList rewritten;
  for (const QJsonValue& path : plan.value(QStringLiteral("rewritten")).toArray()) {
    rewritten << path.toString();
  }
  QStringList files;
  for (const QString& key : {QStringLiteral("removed"), QStringLiteral("edited")}) {
    for (const QJsonValue& path : plan.value(key).toArray()) {
      files << path.toString();
    }
  }
  const QString remote = plan.value(QStringLiteral("remote")).toObject().value(QStringLiteral("url")).toString();

  QMessageBox box(QMessageBox::Warning, tr("Remove Project"), tr("Remove the project %1?").arg(name),
                  QMessageBox::Cancel, this);
  QStringList info{tr("The folder %1 stays with its %n design(s) and other files: it is no longer a project.",
                      nullptr, designs)
                       .arg(QDir::toNativeSeparators(root))};
  if (fate == QLatin1String("removed")) {
    info << tr("Its version history (%n version(s)) is deleted: older versions and deleted designs cannot be "
               "brought back.",
               nullptr, versions);
  } else if (fate == QLatin1String("kept")) {
    info << tr("The folder was a git repository before the project: it keeps its history, and a new version takes "
               "the project's files out.");
  }
  if (!remote.isEmpty()) {
    info << tr("Only this computer's copy stops being a project: the repository at %1 is not changed.").arg(remote);
  }
  if (!rewritten.isEmpty()) {
    info << tr("%n design(s) keeping data in the project are first saved as single files: %1.", nullptr,
               static_cast<int>(rewritten.size()))
                .arg(rewritten.join(QStringLiteral(", ")));
  }
  if (!files.isEmpty()) {
    info << tr("MitCad's files are removed: %1.").arg(files.join(QStringLiteral(", ")));
  }
  if (!open.isEmpty()) {
    info << tr("Open designs of the project close: %1.").arg(open.join(QStringLiteral(", ")));
  }
  box.setInformativeText(info.join(QStringLiteral("\n\n")));
  QPushButton* remove = box.addButton(tr("&Remove Project"), QMessageBox::DestructiveRole);
  box.setDefaultButton(QMessageBox::Cancel);
  qInfo().noquote() << QStringLiteral("Remove Project dialog: %1 (%2 designs, history %3%4)")
                           .arg(root)
                           .arg(designs)
                           .arg(fate, open.isEmpty() ? QString() : QStringLiteral(", %1 open").arg(open.size()));
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != remove) {
    qInfo().noquote() << QStringLiteral("Remove Project cancelled");
    return;
  }
  // Its designs close (their changes saved or not, as asked), and no window
  // keeps it as its project: its remote work and edit locks end first.
  for (MainWindow* window : windows) {
    if (!window->m_filePath.isEmpty() && atOrInside(window->m_filePath, root) && !window->maybeSave()) {
      qInfo().noquote() << QStringLiteral("Remove Project cancelled at the question about changes");
      return;
    }
  }
  for (MainWindow* window : windows) {
    if (!window->m_filePath.isEmpty() && atOrInside(window->m_filePath, root)) {
      const QString path = window->m_filePath;
      if (window->installEmptyDocument(QString())) {
        qInfo().noquote() << QStringLiteral("Remove Project: closed %1").arg(path);
      }
    }
    if (window->m_project.isProject() && sameFolderPath(window->m_project.root, root)) {
      window->setCurrentProject(ProjectState(), false);
    }
  }
  const QJsonObject answer =
      projectsCommand({{QStringLiteral("cmd"), QStringLiteral("remove_project")}, {QStringLiteral("dir"), root}});
  if (!errorClassOf(answer).isEmpty()) {
    qInfo().noquote() << QStringLiteral("Remove Project failed (%1): %2")
                             .arg(errorClassOf(answer), logname::text(errorMessageOf(answer)));
    sheetWarning(this, tr("Remove Project"), errorMessageOf(answer));
    refreshProjectsPanel();
    return;
  }
  ProjectsSettings::forget(root);
  qInfo().noquote() << QStringLiteral("Remove Project: removed %1 (history %2, %3 designs stay)")
                           .arg(root, answer.value(QStringLiteral("repository")).toString())
                           .arg(answer.value(QStringLiteral("designs")).toInt());
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    qInfo().noquote() << QStringLiteral("Remove Project: warning: %1").arg(logname::text(warning.toString()));
  }
  showHint(tr("%1 is no longer a project; its designs stay in the folder.").arg(name));
  for (MainWindow* window : windows) {
    window->refreshProjectsPanel();
  }
}

} // namespace mitcad
