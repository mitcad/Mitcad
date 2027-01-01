// SPDX-License-Identifier: MIT
// The Start tab (mitcad#1258, GitHub mitcad/Mitcad#125; app/COMMANDS.md
// "The Start tab", files/StartPage.hpp): the ribbon's START tab before
// SOLID, BUILD and MAKE shows the Start page over the 3D view, with the
// window's cards (or docks) hidden while it is there; the page at launch
// by its Show start page at launch; a save's preview of the design; the
// projects' browser's session and state icons (mitcad#1301).
#include "MainWindow.hpp"

#include <algorithm>
#include <stdexcept>
#include <utility>

#include <QBuffer>
#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QDockWidget>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QMessageBox>
#include <QPointer>
#include <QSaveFile>
#include <QSettings>
#include <QStringList>
#include <QTabBar>
#include <QToolBar>
#include <QUrl>
#include <QWindow>
#include <QtLogging>

#include "DocumentFrame.hpp"
#include "OcctViewer.hpp"
#include "WindowManager.hpp"
#include "cloud/CloudClient.hpp"
#include "cloud/CloudConsent.hpp"
#include "cloud/CloudController.hpp"
#include "cloud/CloudDialogs.hpp"
#include "cloud/CloudSpaces.hpp"
#include "cloud/PublishSuggest.hpp"
#include "framework/AppSettings.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/FloatingLayout.hpp"
#include "framework/InputTurn.hpp"
#include "framework/MessageBand.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/PaintWatch.hpp"
#include "framework/Ribbon.hpp"
#include "framework/TestSync.hpp"
#include "framework/TitleBar.hpp"
#include "files/Autosave.hpp"
#include "files/BackgroundSync.hpp"
#include "files/FileFormats.hpp"
#include "files/NewDesignMaterial.hpp"
#include "files/ProjectDialogs.hpp"
#include "files/ProjectIndicator.hpp"
#include "files/ProjectSettings.hpp"
#include "files/Projects.hpp"
#include "files/RecentDesigns.hpp"
#include "files/RemoteController.hpp"
#include "files/StartAction.hpp"
#include "files/StartPage.hpp"
#include "projects/ProjectRowText.hpp"
#include "projects/ProjectsPanel.hpp"
#include "projects/ProjectsTree.hpp"
#include "report/ReportCenter.hpp"
#include "tutorials/TutorialChoice.hpp"

#include "platform/PresentDiagnostics.hpp"
#include "mcp/LogNames.hpp"

#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeMacWindow.hpp"
#endif

namespace mitcad {
namespace {

const QString kStartTab = QStringLiteral("START");

// Where the toolbar panel is once the Start page is left (mitcad#2031),
// for "Toolbar panel after the Start page: ...": "shown at x,y wxh (Floating;
// the window exposed, platform xcb)", or "not shown (<layout>: <why>; ...)":
// the panel or a parent of it hidden, its parts hidden (`partsHidden`, the
// Floating row's), no size, outside the window. The window's exposure and
// the platform tell a panel that is placed but not on the screen (a window
// not exposed yet).
QString toolbarPanelState(const QWidget* panel, const QString& layout, bool partsHidden) {
  if (panel == nullptr) {
    return QStringLiteral("not shown (%1: no toolbar panel)").arg(layout);
  }
  const QWidget* top = panel->window();
  const QWindow* handle = top->windowHandle();
  const QString window = QStringLiteral("%1, platform %2")
                             .arg(handle == nullptr  ? QStringLiteral("the window has no native window")
                                  : handle->isExposed() ? QStringLiteral("the window exposed")
                                                        : QStringLiteral("the window not exposed"),
                                  QGuiApplication::platformName());
  if (!panel->isVisible()) {
    QString hidden = QStringLiteral("the window");
    for (const QWidget* widget = panel; widget != nullptr && widget != top; widget = widget->parentWidget()) {
      if (widget->isHidden()) {
        hidden = widget->objectName().isEmpty() ? QString::fromLatin1(widget->metaObject()->className())
                                                : widget->objectName();
        break;
      }
    }
    return QStringLiteral("not shown (%1: %2 hidden; %3)").arg(layout, hidden, window);
  }
  if (partsHidden) {
    return QStringLiteral("not shown (%1: its parts hidden; %2)").arg(layout, window);
  }
  const QRect place(panel->mapTo(top, QPoint(0, 0)), panel->size());
  if (place.isEmpty()) {
    return QStringLiteral("not shown (%1: no size; %2)").arg(layout, window);
  }
  if (!place.intersects(top->rect())) {
    return QStringLiteral("not shown (%1: outside the window at %2,%3; %4)")
        .arg(layout)
        .arg(place.x())
        .arg(place.y())
        .arg(window);
  }
  return QStringLiteral("shown at %1,%2 %3x%4 (%5; %6)")
      .arg(place.x())
      .arg(place.y())
      .arg(place.width())
      .arg(place.height())
      .arg(layout, window);
}

// The issue list of the tracker the reports go to (a template's address
// without its form: ".../issues/new?title={title}" is ".../issues").
QString issueList() {
  QString tracker = ReportCenter::issueTracker();
  if (tracker.contains(QLatin1Char('{'))) {
    tracker = tracker.section(QLatin1Char('?'), 0, 0);
    if (tracker.endsWith(QLatin1String("/new"))) {
      tracker.chop(4);
    }
  }
  return tracker;
}

} // namespace

void MainWindow::createStartPage() {
  if (m_startPage != nullptr) {
    return;
  }
  StartPage::Host host;
  host.trigger = [this](const QString& id) { trigger(id); };
  host.shortcutText = [this](const QString& id) {
    const QList<QKeySequence> keys = m_registry->effectiveShortcuts(id);
    return keys.isEmpty() ? QString() : keys.constFirst().toString(QKeySequence::NativeText);
  };
  // Resources' rows named and drawn by their commands' definitions
  // (mitcad#5576).
  host.commandLook = [this](const QString& id) {
    const CommandDef* def = m_registry->find(id);
    return def != nullptr ? StartCommandLook{def->name, def->icon} : StartCommandLook{};
  };
  host.open = [this](const QString& path) {
    // A card's design in a report's recent actions, without its name
    // (mitcad#3565; New Design is its command's line).
    if (m_reports != nullptr) {
      m_reports->noteAction(QStringLiteral("start page open design"));
    }
    if (!QFileInfo::exists(path)) {
      // Gone since the page read it: the open below says so, and the
      // projects are read again (mitcad#8188).
      qInfo().noquote() << QStringLiteral("Start page: the file of a card is gone, reading again");
      m_startPage->reloadProjects();
    }
    openPath(path);
  };
  // A context menu of the page in a report's recent actions, by its kind
  // (mitcad#7207).
  const auto menuShown = [this](const QString& kind) {
    if (m_reports != nullptr) {
      m_reports->noteAction(QStringLiteral("start page context menu %1").arg(kind));
    }
  };
  host.menuShown = menuShown;
  host.canOpen = [](const QString& path) { return fileKind(path) != FileKind::None; };
  host.drop = [this](const QStringList& paths) { openDropped(paths); };
  host.defaultUnits = [] { return GeneralSettings::load().newDesignUnits; };
  host.openUrl = [](const QString& url) { openExternalUrl(QUrl(url)); };
  // The workspace tabs, or the toolbar that holds them: the Floating
  // toolbar panel on Windows and Linux (mitcad#1990), the Docked toolbar
  // (its tab row alone over the page, or hidden: updateStartToolbar,
  // mitcad#2082). The page starts right below it.
  host.tabBar = [this]() -> QWidget* {
    if (m_ribbon == nullptr) {
      return nullptr;
    }
    const bool toolbar = m_ribbon->isPanel() || m_ribbon->presentation() == Ribbon::Presentation::Classic;
    return toolbar ? static_cast<QWidget*>(m_ribbon) : m_ribbon->tabBar();
  };
  // The Floating layout's message band over the view's bottom (mitcad#1042):
  // the page's footer keeps above it.
  host.bottomBar = [this]() -> QWidget* {
    return m_floating != nullptr ? m_floating->findChild<QWidget*>(QStringLiteral("messageBandCard")) : nullptr;
  };
  // The AppKit message band is no Qt widget: the room the view's overlays
  // keep free at its bottom, which counts the band while it shows
  // (NativeMacWindow's layoutOverlays, mitcad#1358).
  if (m_nativeUi) {
    host.bottomInset = [this] { return m_viewer->overlayInsets().bottom(); };
  }
  // The projects' browser (mitcad#1301): the projects read with this run's
  // edit-lock session, their state icons as the Projects panel's (the
  // current project's remote as the remote work knows it).
  host.session = [this] { return m_autosave != nullptr ? m_autosave->session() : QString(); };
  host.projectMarks = [this](const ProjectRow& row) {
    if (m_remote != nullptr && m_project.isProject() && sameRoot(row.root, m_project.root)) {
      const ProjectIndicator::Remote remote = m_remote->indicatorState();
      return projectMarks(row, remote.ahead >= 0 ? remote.ahead : row.ahead,
                          remote.behind >= 0 ? remote.behind : row.behind, remote.problem, remote.conflict);
    }
    // Another project: what its background sync left, in words (mitcad#2348).
    return backgroundMarks(row);
  };
  host.projectsListed = [](const QVector<ProjectRow>& projects, bool shown) {
    BackgroundSync::instance().setProjects(projects, shown);
  };
  // The MitCad Cloud card (mitcad#2322): the service's address, the
  // account signed in and whether the cloud is connected as the app's own
  // identity (reports without an account); the card follows the account as
  // it changes. Read when the card is filled: the window's cloud is made
  // after its toolbar. No card at all while MitCad Cloud is not available
  // (mitcad#2988, cloud/CloudConsent.hpp): no cloudService.
  if (cloudAvailable()) {
    host.cloudService = [this] { return m_cloud != nullptr ? m_cloud->service() : QString(); };
  }
  host.cloudAccount = [this] {
    return m_cloud != nullptr && m_cloud->signedIn() ? m_cloud->accountName() : QString();
  };
  host.cloudAppIdentity = [this] { return m_cloud != nullptr && m_cloud->installation(); };
  host.cloudNotices = [this] { return m_reports != nullptr ? m_reports->unreadNotices() : 0; };
  // The card's activity (mitcad#2347): the window's cloud's.
  host.activity = [this]() -> CloudActivity* { return m_cloud != nullptr ? m_cloud->activity() : nullptr; };
  // The Community row's gallery (mitcad#2335): the window's cloud's.
  host.community = [this]() -> CloudCommunity* { return m_cloud != nullptr ? m_cloud->community() : nullptr; };
  // A publication's Open (mitcad#2978): read-only in a tab of its own.
  host.openCommunity = [this](const community::Publication& publication, const QString& licence,
                              const QString& design, std::function<void(const QString&)> done) {
    openCommunityPublication(publication, licence, design, std::move(done));
  };
  // The project groups (mitcad#2336): the window's cloud's spaces, and the
  // add card's and the rows' actions as the window's commands do them.
  host.spaces = [this]() -> CloudSpaces* { return m_cloud != nullptr ? m_cloud->spaces() : nullptr; };
  host.projectMade = [this](const QString& root, const QJsonObject& answer) {
    if (projectReplacesDesign() && !maybeSave()) {
      return;
    }
    NewProjectResult result;
    result.kind = NewProjectResult::Kind::Created;
    result.folder = root;
    result.answer = answer;
    handleNewProject(result, QString());
  };
  host.projectCloned = [this](const QString& root) {
    if (!projectReplacesDesign() || maybeSave()) {
      openProjectFolder(root, false);
    }
  };
  host.openProjectFolder = [this](const QString& folder) {
    if (!projectReplacesDesign() || maybeSave()) {
      openProjectFolder(folder, false);
    }
  };
  // More Options…: back to the design, then New Project's dialog as before
  // the card (Git or MitCad Cloud storage, a shared folder, the local
  // settings).
  host.newProjectDialog = [this] {
    leaveStartPageForDesign();
    if (projectReplacesDesign() && !maybeSave()) {
      return;
    }
    NewProjectOptions options;
    // Its Storage offers MitCad Cloud while it is on (mitcad#2628).
    options.mitcadCloud = mitcadCloudOn();
    handleNewProject(askNewProject(this, options), QString());
  };
  // The add card's move form (mitcad#2486), as Project Settings' storage
  // change and cloud.move_project (mitcad#2628).
  host.moveToCloud = [this](const QString& root) { moveProjectToMitCadCloud(root); };
  host.removeFromList = [this](const QString& root) {
    ProjectsSettings::forget(root);
    qInfo().noquote() << QStringLiteral("Start page: removed %1 from the list").arg(root);
    showHint(tr("%1 is no longer listed; its folder stays as it is. Open Project brings it back.")
                 .arg(QFileInfo(root).fileName()));
    refreshProjectsPanel();
  };
  host.removeWorkingCopy = [this](const QString& root, const QString& name) { removeCloudWorkingCopy(root, name); };
  // A local project's Rename… (mitcad#6695): Project Settings' Display
  // name, shown in every window's Projects panel.
  host.renameProject = [this](const QString& root, const QString& name, QString* problem) {
    const QJsonObject answer = setProjectDisplayName(root, name);
    if (!errorClassOf(answer).isEmpty()) {
      *problem = errorMessageOf(answer);
      return false;
    }
    qInfo().noquote() << QStringLiteral("Start page: display name of %1: %2")
                             .arg(root, name.isEmpty() ? QStringLiteral("(default)") : name);
    refreshProjectsPanel();
    if (m_windowManager != nullptr) {
      for (MainWindow* window : m_windowManager->windows()) {
        if (window != nullptr && window != this) {
          window->refreshProjectsPanel();
        }
      }
    }
    return true;
  };
  // A git project's Sync Now (its marks clicked, or its menu): as the
  // Projects panel's, the project opened first.
  host.syncProject = [this](const QString& root) { panelProjectAction(root, QStringLiteral("file.sync")); };
  host.cloudRights = [this](const QString& root) { showCloudRights(this, root, QString()); };
  host.openInCloud = [this](const QString& next) {
    if (m_cloud == nullptr) {
      return;
    }
    // Signed in through the one-time link; where none is made, the page
    // itself (the browser may be signed in already).
    const QString page = m_cloud->service() + (next.isEmpty() ? QStringLiteral("/") : next);
    m_cloud->openInCloud(next, [page](bool opened, const QString& error) {
      if (!opened) {
        qInfo().noquote() << QStringLiteral("Cloud web link: not made (%1); the page opened as it is")
                                 .arg(error.isEmpty() ? QStringLiteral("no answer") : logname::text(error));
        openExternalUrl(QUrl(page));
      }
    });
  };
  // Suggest with AI in the publish forms (mitcad#2609): the chat's agent
  // (agent/MainWindowChat.cpp), read when a form asks; its changes reach the
  // page through StartPage::aiStateChanged.
  host.aiReady = [this] { return chatReady(); };
  host.aiCheck = [this] { lookForChatAgent(); };
  host.aiSuggest = [this](const QString& text, const QString& context) { askChat(text, context); };
  host.aiDone = [this] { endChatAsk(); };
  // The tutorials to start (mitcad#2346): each installed when needed and
  // started in an empty design of its own (openListedTutorial).
  host.tutorials = [this, menuShown](std::function<void()> back) -> QWidget* {
    TutorialChoice::Host choice;
    choice.back = std::move(back);
    choice.start = [this](const QString& url, const QJsonObject& tutorial) { openListedTutorial(url, tutorial); };
    // The courses from MitCad Cloud (mitcad#2401): a lesson started from
    // its installed folder; Update brings the courses up to date too.
    choice.startLesson = [this](const QString& folder, const QString& page, const QJsonObject& tutorial,
                                const QString& course) { openCloudLesson(folder, page, tutorial, course); };
    choice.menuShown = menuShown;
    choice.cloudUpdate = [this](const std::function<void(const QString& note)>& done) { updateCloudTutorials(done); };
    return new TutorialChoice(std::move(choice));
  };
  // A project design card's Rename… and Delete (mitcad#5673): the Projects
  // panel's rename (a move in the same folder; open windows follow it) and
  // delete (its question, a new version, the open design closed).
  host.renameDesign = [this](const QString& root, const QString& from, const QString& to, QString* nameRefused) {
    return moveInProject(root, from, to, false, nameRefused);
  };
  host.deleteDesign = [this](const QString& root, const QString& path) { return deleteInProject(root, path, false); };
  // Its Move to Project… (mitcad#6695), and a folder's Rename… and Delete:
  // the panel's too. The page's project is seldom an open one, which the
  // panel lists, so Delete's question counts what the page read.
  host.moveDesign = [this](const QString& root, const QString& path, std::function<void(const QString&)> moved) {
    moveDesignToProject(root, path, QString(), QString(), moved);
  };
  // Its Version History… (mitcad#8207): the design is not opened.
  host.versionHistory = [this](const QString& path) {
    if (!QFileInfo::exists(path)) {
      m_startPage->reloadProjects(); // gone since the page read it: said below
    }
    onceReadable(*this, this, [this, path] { showVersionHistory(path); })();
  };
  host.hasVersions = [this](const QString& path) { return versionedProject(path).has_value(); };
  host.renameFolder = [this](const QString& root, const QString& from, const QString& to, QString* nameRefused) {
    return moveInProject(root, from, to, true, nameRefused);
  };
  host.deleteFolder = [this](const ProjectRow& project, const QString& path) {
    return deleteInProject(project.root, path, true, &project);
  };
  // A project's other files (mitcad#7844): the panel's Open, Delete and Add
  // Files….
  host.openFile = [this](const QString& path) {
    if (!QFileInfo::exists(path)) {
      m_startPage->reloadProjects(); // gone since the page read it: said below
    }
    openProjectFile(path);
  };
  host.deleteFile = [this](const ProjectRow& project, const QString& path) {
    return deleteInProject(project.root, path, false, &project);
  };
  host.addFiles = [this](const QString& root, const QString& folder) { return addFilesToProject(root, folder, {}); };
  // The project view's New Folder… (mitcad#5961): the Projects panel's
  // create_folder (a version of its own, sent as the panel's).
  host.newFolder = [this](const QString& root, const QString& path, QString* nameRefused) {
    return createFolderInProject(root, path, nameRefused);
  };
  host.version = QCoreApplication::applicationVersion();
  host.issuesUrl = issueList();
  // The version's release page; nothing is fetched (GitHub's releases of
  // the repository README.md names, the tag v<version>).
  host.releaseUrl = QStringLiteral("https://github.com/mitcad/Mitcad/releases/tag/v%1").arg(host.version);
  m_startPage = new StartPage(m_viewer, std::move(host));
  if (m_cloud != nullptr) {
    connect(m_cloud, &CloudController::accountChanged, m_startPage, &StartPage::cloudAccountChanged);
    connect(m_cloud, &CloudController::notificationArrived, m_startPage, &StartPage::cloudActivityArrived);
  }
  // The cloud card's My Reports line follows the new replies.
  if (m_reports != nullptr) {
    connect(m_reports, &ReportCenter::noticesChanged, m_startPage, &StartPage::cloudNoticesChanged);
  }
  if (m_paintWatch != nullptr) {
    m_paintWatch->watch(m_startPage, QStringLiteral("Start page"));
  }
}

void MainWindow::watchOverlayPaints() {
// Linux (mitcad#2031) and Windows (mitcad#3565: a Start page that seemed
// to stay after New Design on Intel graphics, whose report could not say
// whether the window left it or only did not present the frame after it).
#if defined(Q_OS_LINUX) || defined(Q_OS_WIN)
  if (m_nativeUi || m_paintWatch != nullptr) {
    return;
  }
  // A headless test's view never draws: a paint counts as presented.
  m_paintWatch = new PaintWatch(headlessUiTest() ? nullptr : m_viewer, this);
  m_paintWatch->watch(m_floating != nullptr ? static_cast<QWidget*>(m_ribbon) : m_dockedPanel,
                      QStringLiteral("toolbar panel"));
  m_paintWatch->watch(m_titleRow, QStringLiteral("title row"));
  if (m_startPage != nullptr) {
    m_paintWatch->watch(m_startPage, QStringLiteral("Start page"));
  }
  if (m_floating != nullptr) {
    // The Floating layout's other rows and cards (the notices, the
    // Browser's card, the navigation bar, ...), by their object names.
    for (QWidget* child : m_floating->findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
      if (child == m_viewer) {
        continue;
      }
      m_paintWatch->watch(child, child->objectName().isEmpty() ? QString::fromLatin1(child->metaObject()->className())
                                                               : child->objectName());
    }
  }
#endif
}

bool MainWindow::startPageShown() const { return m_startPage != nullptr && !m_startPage->isHidden(); }

void MainWindow::updateStartPage(const QString& tab) {
  const bool start = tab == kStartTab;
  if (start == startPageShown()) {
    return;
  }
  if (start) {
    createStartPage();
    // The design's selection goes with the view out of sight (mitcad#1313):
    // nothing selected behind the page, nothing for Delete to remove there
    // or after it; a running command keeps its own selection.
    if (m_mode == Mode::Idle && m_controller != nullptr) {
      clearSelection();
    }
    m_startPage->showPage();
    // Its own guidance under its title, not the design view's sketching
    // hint at the bottom (mitcad#3542).
    withdrawSketchHintForStartPage();
    // In a report's recent actions (mitcad#3565): whether the page was
    // left after a choice on it.
    if (m_reports != nullptr) {
      m_reports->noteAction(QStringLiteral("start page shown"));
    }
    // The page takes the whole view: no card over it (Floating), no dock
    // beside it (Docked); they come back as they were.
    if (m_floating != nullptr) {
      m_floating->showOnlyCards({QStringLiteral("startPage")});
    } else if (!m_nativeUi) {
      m_startHiddenDocks.clear();
      m_startDockSizes.clear();
      m_startWindowSize = size();
      for (QDockWidget* dock : findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
        if (!dock->isHidden()) {
          m_startHiddenDocks << dock->objectName();
          if (!dock->isFloating()) {
            m_startDockSizes.insert(dock->objectName(), dock->size());
          }
          dock->hide();
        }
      }
    }
  } else {
    // What left it (mitcad#2031): a session log tells a page that was left
    // from one that only stopped showing.
    qInfo().noquote() << QStringLiteral("Start page left for %1").arg(tab);
    // The window's untitled design shown from the page while it showed a
    // project (the one at launch, or after the last design closed): new
    // work begun there, whose first save offers that project
    // (mitcad#5750). Read while the page still shows.
    noteNewWorkPlace(QStringLiteral("the page left"));
    m_startPage->hidePage();
    // The sketching hint it took away, back for the same empty design
    // (mitcad#3542).
    restoreSketchHintAfterStartPage();
    if (m_reports != nullptr) {
      m_reports->noteAction(QStringLiteral("start page left for %1").arg(tab));
    }
    // Off the page the window shows a design again (mitcad#2142): the one
    // New or Open installed, or the untitled one that waited under the page.
    if (m_noDesign) {
      m_noDesign = false;
      if (m_newDesignFileDue && emptyUntitledDesign()) {
        nameNewDesign(); // made now, for the user (mitcad#8218)
      }
      beginWorkTime(); // the design that waited under the page (mitcad#6378)
      updateWindowTitle();
      qInfo().noquote() << QStringLiteral("Design shown from the Start page");
      // Its Parameters window, if it was open last (mitcad#6701).
      m_parameterTableDue = true;
      queueParameterTableReopen();
      // Its project open again in the Projects panel (mitcad#2469).
      updateOpenProjects(this);
      if (DocumentFrame* frame = DocumentFrame::containing(this)) {
        frame->documentShownChanged(this);
      }
    }
    if (m_floating != nullptr) {
      // A drawing that opened from the page keeps its Drawings card
      // (mitcad#1008, mitcad#1990).
      m_floating->showOnlyCards(drawingOpen() ? drawingCards() : QStringList());
    } else if (!m_nativeUi) {
      // A drawing opened meanwhile keeps the model's docks hidden
      // (showDocksAgain, mitcad#2082).
      QStringList hidden;
      hidden.swap(m_startHiddenDocks);
      showDocksAgain(hidden);
      m_viewer->setFocus(Qt::OtherFocusReason);
    }
  }
  updateStartToolbar();
  // The toolbar panel hidden by the user (mitcad#2426): no reveal over the
  // page, the top edge's band back after it.
  applyToolbarPanelHidden();
  if (!start) {
    logToolbarPanelAfterStart();
    // Painted and presented, not only placed (PaintWatch, mitcad#2031).
    if (m_paintWatch != nullptr) {
      m_paintWatch->arm(QStringLiteral("after the Start page was left"));
    }
    // And what the screen shows then (Windows, mitcad#2874).
    mitcad::present::checkScreen(this, QStringLiteral("after the Start page was left"));
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    m_nativeWindow->setStartPageShown(start);
    refreshNativeActions(); // its workspace selector shows the tab
  }
#endif
  updateNavigationBar();
}

void MainWindow::updateStartToolbar() {
  if (m_floating != nullptr || m_nativeUi || m_ribbon == nullptr) {
    return;
  }
  auto* bar = findChild<QToolBar*>(QStringLiteral("ribbonToolbar"), Qt::FindDirectChildrenOnly);
  if (bar == nullptr) {
    return;
  }
  if (m_dockedPanel != nullptr) {
    // The top bar of Windows and Linux (mitcad#2082): the title row stays
    // (Home, and the design's tab that leads back, also with one design);
    // the toolbar panel under it is hidden over the Start page, as the
    // Floating layout hides it (the Start page has no workspace). Also when
    // a kept dock state hid the tool bar (restoreState).
    if (bar->isHidden()) {
      bar->show();
    }
    // Also while View › Toolbar Panel hides it (mitcad#2426); while it is
    // revealed at the top edge the reveal places it.
    const bool start = startPageShown();
    const bool shown = !start && !m_toolbarPanelHidden;
    if (!toolbarPanelRevealed() && m_dockedPanel->isHidden() == shown) {
      m_dockedPanel->setVisible(shown);
    }
    const StartToolbar wanted = start ? StartToolbar::Hidden : StartToolbar::Whole;
    if (wanted != m_startToolbar) {
      m_startToolbar = wanted;
      qDebug().noquote() << (start   ? QStringLiteral("Docked toolbar panel hidden (Start)")
                             : shown ? QStringLiteral("Docked toolbar panel shown")
                                     : QStringLiteral("Docked toolbar panel hidden (View › Toolbar Panel)"));
    }
    return;
  }
  // The Docked toolbar of macOS, without Home: the designs' tabs under the
  // menu bar show for two designs or more
  // (DocumentFrame::showsTabs); with one there is no tab to go back by.
  const DocumentFrame* frame = DocumentFrame::containing(this);
  const bool designTabs = frame != nullptr && frame->showsTabs();
  StartToolbar wanted = StartToolbar::Whole;
  if (startPageShown()) {
    // With no design open (mitcad#2142) there is no workspace to go back
    // to: New and Open lead on.
    wanted = designTabs || m_noDesign ? StartToolbar::Hidden : StartToolbar::TabRow;
  }
  // Also when a kept dock state hid or showed the bar (restoreState). View ›
  // Toolbar Panel hides the whole bar here (mitcad#2426; no reveal at the
  // top edge in this comparison layout).
  const bool hidden = wanted == StartToolbar::Hidden || (wanted == StartToolbar::Whole && m_toolbarPanelHidden);
  if (bar->isHidden() != hidden) {
    bar->setVisible(!hidden);
  }
  m_ribbon->setTabRowOnly(wanted == StartToolbar::TabRow);
  if (wanted == m_startToolbar) {
    return;
  }
  m_startToolbar = wanted;
  switch (wanted) {
  case StartToolbar::Hidden:
    qDebug().noquote() << QStringLiteral("Docked toolbar on the Start page: hidden (the designs' tabs lead back)");
    break;
  case StartToolbar::TabRow:
    qDebug().noquote() << QStringLiteral("Docked toolbar on the Start page: tab row only");
    break;
  case StartToolbar::Whole:
    qDebug().noquote() << QStringLiteral("Docked toolbar back: workspace block, tab row and groups");
    break;
  }
}

void MainWindow::logToolbarPanelAfterStart() {
  if (m_nativeUi || m_ribbon == nullptr) {
    return;
  }
  // Once the layouts that leaving the page queued have placed the panel
  // (FloatingLayout::requestLayout, the tool bar's); watched, so a UI
  // test's sync waits for the line.
  TestSync::singleShot(0, this, [this] {
    if (startPageShown()) {
      return; // back on the page meanwhile
    }
    restoreStartDockSizes();
    // The user's state given back (mitcad#2426): hidden, the way back at
    // the top edge.
    if (m_toolbarPanelHidden) {
      qInfo().noquote() << QStringLiteral("Toolbar panel after the Start page: hidden (View › Toolbar Panel)");
      return;
    }
    const QWidget* panel = nullptr;
    QString layout = QStringLiteral("Docked");
    bool partsHidden = false;
    if (m_floating != nullptr) {
      m_floating->layoutNow();
      panel = m_ribbon;
      layout = QStringLiteral("Floating");
      // The row shows while one of its parts does (the workspace selector,
      // the tabs and groups).
      const QList<QWidget*> parts = m_ribbon->panelRowParts();
      partsHidden = std::none_of(parts.cbegin(), parts.cend(),
                                 [](const QWidget* part) { return part != nullptr && !part->isHidden(); });
    } else if (m_dockedPanel != nullptr) {
      panel = m_dockedPanel;
    } else {
      panel = findChild<QToolBar*>(QStringLiteral("ribbonToolbar"), Qt::FindDirectChildrenOnly);
    }
    qInfo().noquote() << QStringLiteral("Toolbar panel after the Start page: %1")
                             .arg(toolbarPanelState(panel, layout, partsHidden));
  });
}

void MainWindow::restoreStartDockSizes() {
  // The Docked layout's docks the page hid, now shown again with the
  // toolbar panel placed: the sizes they had before the page. Not when the
  // window changed size meanwhile (the docks then share the new room as
  // the layout gives it).
  QHash<QString, QSize> sizes;
  sizes.swap(m_startDockSizes);
  if (m_floating != nullptr || m_nativeUi || sizes.isEmpty() || size() != m_startWindowSize) {
    return;
  }
  QList<QDockWidget*> docks;
  QList<int> widths;
  QList<int> heights;
  for (auto it = sizes.cbegin(); it != sizes.cend(); ++it) {
    auto* dock = findChild<QDockWidget*>(it.key(), Qt::FindDirectChildrenOnly);
    if (dock == nullptr || dock->isHidden() || dock->isFloating()) {
      continue; // still hidden (a drawing's docks), closed or floated
    }
    docks << dock;
    widths << it.value().width();
    heights << it.value().height();
  }
  if (docks.isEmpty()) {
    return;
  }
  resizeDocks(docks, heights, Qt::Vertical);
  resizeDocks(docks, widths, Qt::Horizontal);
  qDebug().noquote() << QStringLiteral("Start page: docks given back their sizes (%1)").arg(docks.size());
  // Where they are now, for the UI tests (ui-projects: the Projects panel
  // keeps its height over the add card).
  if (m_loggedWindowSize.isValid()) {
    TestSync::singleShot(0, this, [this] { logLayout(); });
  }
}

void MainWindow::ribbonTabShown(const QString& tab) {
  qDebug().noquote() << QStringLiteral("Ribbon tab shown: %1").arg(tab);
  // The Render workspace (mitcad#2013) with the Render tab, and the Start
  // page over the view with the Start tab (mitcad#1258): the one that
  // closes gives the view and the panels back before the other opens.
  if (tab == QLatin1String("RENDER")) {
    updateStartPage(tab);
    updateRenderWorkspace(tab);
  } else {
    updateRenderWorkspace(tab);
    updateStartPage(tab);
  }
  updateSelectionCreate(); // none on the Make tab (mitcad#1178)
  updateMakeCard();
  updateMakeMarkers();
  followSimulationGlyphs(); // only in the Simulate workspace (mitcad#3881, mitcad#5712)
  followSimulationResultsTab(); // the tab's study's results while they are on (mitcad#5924)
  // The Simulate buttons follow the tab's study (mitcad#5947): each type's
  // tab has a study of its own, or none. So they do when Simulate is left,
  // for the current study then, whose tab may be another (mitcad#7828: the
  // key of Fixed).
  const bool simulate = Ribbon::workspaceOfTab(tab) == QLatin1String("SIMULATE");
  if (simulate || m_simulateTabShown) {
    updateActions();
  }
  m_simulateTabShown = simulate;
  updateWorkspaceActions(); // none over the Start page
}

void MainWindow::keepStartPageInStep() {
  if (m_ribbon == nullptr) {
    return;
  }
  const QString tab = m_ribbon->currentTab();
  if (tab.isEmpty() || (tab == kStartTab) == startPageShown()) {
    return;
  }
  // The tab bar showed the tab asked for already, so no change of it
  // reached updateStartPage (mitcad#5067: New Design and Ctrl+N on the page
  // did nothing that could be seen): what the window shows for that tab,
  // as its change would have brought it.
  qInfo().noquote() << QStringLiteral("Start page out of step with the tab bar (%1 shown): brought in step").arg(tab);
  ribbonTabShown(tab);
}

bool MainWindow::leaveDrawingForStart() {
  // A drawing's or a cut sheet's tab is alone in the bar, START out of it
  // with the model's tabs (Ribbon::setDrawingMode): the drawing closes
  // first, as for another workspace (requestWorkspace), so that the page is
  // over the 3D view and the design's tab leads back to it (mitcad#6381).
  if (!drawingOpen()) {
    return true;
  }
  if (!leaveDrawing()) {
    qDebug().noquote() << QStringLiteral("Start page: not shown, the drawing stays open");
    return false;
  }
  qDebug().noquote() << QStringLiteral("Start page: the drawing closed");
  // The Docked layout's docks shown again get their places now, not at
  // the next turn of the event loop: the page keeps their sizes for the
  // way back (m_startDockSizes).
  if (m_floating == nullptr && !m_nativeUi && layout() != nullptr) {
    layout()->activate();
  }
  return true;
}

bool MainWindow::showStartTab() {
  if (m_ribbon == nullptr || !leaveDrawingForStart()) {
    return false;
  }
  m_ribbon->showTab(kStartTab);
  keepStartPageInStep();
  return true;
}

void MainWindow::leaveStartPage() {
  if (startPageShown() && m_ribbon != nullptr) {
    m_ribbon->showTab(QStringLiteral("SOLID"));
    if (startPageShown() && m_ribbon->currentTab() == kStartTab) {
      // No SOLID in the bar (hidden in the tabs' menu): the first model tab.
      m_ribbon->showWorkspaceTab();
    }
    keepStartPageInStep();
  }
}

void MainWindow::leaveStartPageForDesign(const QString& by) {
  if (!startPageShown() || m_ribbon == nullptr) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Start page left by %1").arg(by);
  if (m_ribbon->hasWorkspaceSelector()) {
    m_ribbon->showWorkspaceTab();
    keepStartPageInStep();
  } else {
    leaveStartPage();
  }
}

bool MainWindow::closeToStartPage() {
  if (m_noDesign) {
    qInfo().noquote() << QStringLiteral("Last design closed already: Start page");
    return true;
  }
  if (deferForNativeCommand([this] { closeToStartPage(); })) {
    return false;
  }
  if (!maybeSave()) {
    if (m_windowManager != nullptr) {
      m_windowManager->cancelQuit(this);
    }
    return false;
  }
  // Its open menu closes with it (mitcad#3341); the window stays.
  releaseMenusOf(this, QStringLiteral("its design closed"), false);
  // The design goes (its edit lock with it, installDocument); an empty
  // untitled one waits under the page for New, as the window's design
  // before any is made.
  m_keepStartPage = true;
  const bool emptied = installEmptyDocument(QString());
  m_keepStartPage = false;
  if (!emptied) {
    return false;
  }
  if (m_ribbon != nullptr && !startPageShown()) {
    showStartTab();
  }
  m_noDesign = true;
  endWorkTime(); // no design is open (mitcad#6378)
  updateWindowTitle();
  updateStartToolbar();
  // No design here: its project leaves the Projects panel unless another
  // window has one of its designs (mitcad#2469).
  updateOpenProjects(this);
  if (DocumentFrame* frame = DocumentFrame::containing(this)) {
    frame->documentShownChanged(this);
  }
  qInfo() << "Document closed";
  qInfo().noquote() << QStringLiteral("Last design closed: Start page");
  return true;
}

void MainWindow::removeCloudWorkingCopy(const QString& root, const QString& name) {
  // The project open in this window keeps its folder.
  if (m_project.isProject() && sameRoot(m_project.root, root)) {
    showHint(tr("%1 is open in this window: open another project first, then remove its working copy.").arg(name));
    return;
  }
  // Saves that wait for an upload are named: they would be lost.
  const QJsonObject status =
      cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("status")}, {QStringLiteral("root"), root}});
  const int waiting = static_cast<int>(status.value(QStringLiteral("waiting")).toArray().size());
  QString text = tr("Remove the working copy of %1 from this computer? It stays in MitCad Cloud; opening it there "
                    "downloads it again.")
                     .arg(name);
  if (waiting > 0) {
    text += QLatin1Char(' ') + tr("%n saves were not uploaded yet: they are lost.", nullptr, waiting);
  }
  qInfo().noquote() << QStringLiteral("Start page remove from this computer: asked for %1 (%2 waiting)")
                           .arg(logname::project(name))
                           .arg(waiting);
  if (sheetQuestion(this, tr("Remove from This Computer"), text, QMessageBox::Yes | QMessageBox::Cancel,
                    QMessageBox::Cancel) != QMessageBox::Yes) {
    return;
  }
  // Only a MitCad Cloud working copy: its state file says so.
  if (!QFileInfo(QDir(root).filePath(QStringLiteral(".mitcad/local/cloud.json"))).isFile()) {
    showError(tr("Could not remove %1: the folder is not a MitCad Cloud working copy.").arg(name));
    return;
  }
  if (!QDir(root).removeRecursively()) {
    showError(tr("Could not remove all of %1 from this computer: a file in it may be open elsewhere.")
                  .arg(QDir::toNativeSeparators(root)));
  }
  ProjectsSettings::forget(root);
  qInfo().noquote() << QStringLiteral("Start page removed the working copy of %1").arg(logname::project(name));
  refreshProjectsPanel();
}

MainWindow::StartRequest MainWindow::showStartAddCard(const QString& groupKey) {
  // The AppKit frontend's ribbon has the tab too; a window without a ribbon
  // keeps the dialogs.
  if (m_ribbon == nullptr) {
    return StartRequest::Unavailable;
  }
  createStartPage();
  if (!m_startPage->addCardAvailable(groupKey)) {
    return StartRequest::Unavailable;
  }
  if (!leaveDrawingForStart()) {
    return StartRequest::DrawingKept;
  }
  if (!m_startPage->showAddCard(groupKey)) {
    return StartRequest::Unavailable;
  }
  if (!startPageShown()) {
    showStartTab();
  }
  return StartRequest::Shown;
}

MainWindow::StartRequest MainWindow::showStartCommunity(const QString& from) {
  // Open Project…'s Browse Community… (mitcad#2978).
  if (m_ribbon == nullptr) {
    return StartRequest::Unavailable;
  }
  createStartPage();
  if (!m_startPage->communityAvailable()) {
    return StartRequest::Unavailable;
  }
  if (!leaveDrawingForStart()) {
    return StartRequest::DrawingKept;
  }
  if (!m_startPage->browseCommunity(from)) {
    return StartRequest::Unavailable;
  }
  if (!startPageShown()) {
    showStartTab();
  }
  return StartRequest::Shown;
}

MainWindow::StartRequest MainWindow::showStartProject(const QString& root, const QString& folder) {
  // Open Project… (mitcad#5750): the project's designs on the page, read
  // first when the page has not read it yet; nothing opened.
  if (m_ribbon == nullptr) {
    return StartRequest::Unavailable;
  }
  createStartPage();
  if (!leaveDrawingForStart()) {
    return StartRequest::DrawingKept;
  }
  // The row first: a page that shows now reads the projects with it.
  m_startPage->showProject(root, folder);
  if (!startPageShown()) {
    // The Start tab is with Design's, as Home has it (Render's tab is
    // alone).
    setRenderWorkspace(false);
    showStartTab();
  }
  return startPageShown() ? StartRequest::Shown : StartRequest::Unavailable;
}

std::pair<QString, QString> MainWindow::startPageProjectPlace() const {
  if (m_startPage == nullptr || !startPageShown()) {
    return {};
  }
  return m_startPage->shownProjectPlace();
}

MainWindow::StartRequest MainWindow::showStartPublishCard(const QString& design, bool untitled, const QString& from) {
  if (m_ribbon == nullptr) {
    return StartRequest::Unavailable;
  }
  createStartPage();
  if (!m_startPage->cardFormAvailable()) {
    return StartRequest::Unavailable;
  }
  if (!leaveDrawingForStart()) {
    return StartRequest::DrawingKept;
  }
  StartAddCard::Publish publish;
  publish.design = design;
  publish.untitled = untitled;
  const QPointer<MainWindow> window(this);
  // Back to the design (when the window has one), whose band then says
  // where the copy went.
  const auto backToDesign = [window] {
    if (window && !window->m_noDesign) {
      window->leaveStartPageForDesign();
    }
  };
  // An untitled design's staged folder goes once the card is done with it.
  const QString staged = untitled ? QFileInfo(design).absolutePath() : QString();
  const auto removeStaged = [staged] {
    if (!staged.isEmpty()) {
      QDir(staged).removeRecursively();
    }
  };
  publish.published = [window, design, untitled, from, backToDesign, removeStaged](
                          const QString& name, const QString& where, bool publicCopy, const QJsonObject& project,
                          const QString& tagsError, const QJsonObject& publication, const QString& publishError) {
    removeStaged();
    if (!window) {
      return;
    }
    backToDesign();
    // The copy's working copy is a project on this computer: listed, so
    // that the Start page's Publish… finds its design for the pictures and
    // the 3D view.
    const QString root = project.value(QStringLiteral("root")).toString();
    if (!root.isEmpty()) {
      ProjectsSettings::remember(root);
      qInfo().noquote() << QStringLiteral("Cloud publish design: the copy's working copy listed");
      // (The design's preview went with its copy before its publication:
      // the add card's, files/PublicationFiles.hpp.)
      window->refreshProjectsPanel();
    }
    // An untitled design is saved there (owner 26.11.2026): the window's
    // design is the project's from now on.
    QString saved;
    if (untitled && !root.isEmpty()) {
      saved = window->savePublishedCopy(root, from);
    }
    if (window->m_cloud != nullptr) {
      window->m_cloud->designPublished(saved.isEmpty() ? design : saved, name, where, publicCopy, project, tagsError,
                                       publication, publishError, !saved.isEmpty());
    }
  };
  publish.canceled = [backToDesign, removeStaged] {
    removeStaged();
    backToDesign();
  };
  if (!m_startPage->showPublishCard(QStringLiteral("public"), publish)) {
    return StartRequest::Unavailable;
  }
  if (!startPageShown()) {
    showStartTab();
  }
  return StartRequest::Shown;
}

MainWindow::StartRequest MainWindow::showStartMoveCard(const QString& root) {
  if (m_ribbon == nullptr || m_cloud == nullptr) {
    return StartRequest::Unavailable;
  }
  createStartPage();
  if (!m_startPage->cardFormAvailable()) {
    return StartRequest::Unavailable;
  }
  if (!leaveDrawingForStart()) {
    return StartRequest::DrawingKept;
  }
  // The project moved (mitcad#2467): its shown name, its git remote for
  // the card's note, and whether it keeps versions (All saved history).
  const ProjectState state = projectOfInspection(inspectFolder(root));
  StartAddCard::Move move;
  move.root = QDir::cleanPath(root);
  move.name = CloudController::shownProjectName(root, state.remoteUrl);
  move.remoteUrl = state.remoteUrl;
  move.hasHistory = state.hasHistory();
  const QPointer<MainWindow> window(this);
  // Back to the design (when the window has one).
  const auto backToDesign = [window] {
    if (window && !window->m_noDesign) {
      window->leaveStartPageForDesign();
    }
  };
  move.moved = [window, backToDesign](const QString& name, const QString& where, bool publicCopy, int made,
                                      const QJsonObject& answer, const QString& tagsError) {
    if (!window) {
      return;
    }
    backToDesign();
    // One project: its working copy opens (windowForProject), its band says
    // where it went; a project per folder: the status bar says where.
    if (window->m_cloud != nullptr) {
      window->m_cloud->projectMoved(name, where, publicCopy, made, answer, tagsError);
    }
  };
  move.canceled = backToDesign;
  if (!m_startPage->showMoveCard(QStringLiteral("public"), move)) {
    return StartRequest::Unavailable;
  }
  if (!startPageShown()) {
    showStartTab();
  }
  return StartRequest::Shown;
}

void MainWindow::showStartPageAtLaunch(const QString& skip) {
  if (m_ribbon == nullptr) {
    return;
  }
  if (!skip.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Start page at launch: off (%1)").arg(skip);
    return;
  }
  // Shown at every launch (owner 23.11.2026): the page's Show start page at
  // launch is gone; a kept "off" (start/showAtLaunch) is not read.
  qInfo().noquote() << QStringLiteral("Start page at launch: shown");
  // The initial empty document waits under the page, as after closing the
  // last design. The frame and Window menu have no design to show yet.
  m_noDesign = true;
  endWorkTime(); // no design is open (mitcad#6378)
  showStartTab();
  updateWindowTitle();
  if (DocumentFrame* frame = DocumentFrame::containing(this)) {
    frame->documentShownChanged(this);
  }
  // Preferences' Start action runs over it once the window shows
  // (runStartActionAtLaunch, mitcad#3546); whatever it cannot do leaves the
  // page.
  m_startActionPending = true;
}

void MainWindow::runStartActionAtLaunch(const QString& before) {
  if (!m_startActionPending) {
    // The launch opened a file, the demo, a screenshot, a test's run: the
    // page did not show, and the choice does not run either.
    return;
  }
  m_startActionPending = false;
  const StartAction chosen = savedStartAction();
  // What comes first: the launch's own request, the recovery question, an
  // import or anything else that left the page already.
  QString first = before;
  if (first.isEmpty() && m_recoveryOfferedAtStart) {
    first = QStringLiteral("recovery came first");
  } else if (first.isEmpty() && m_import) {
    first = QStringLiteral("an import runs");
  } else if (first.isEmpty() && !startPageShown()) {
    first = QStringLiteral("the Start page was left");
  }
  const StartActionStep step =
      planStartAction(chosen, first, QSettings().value(recent::recentFilesKey()).toStringList());
  if (step.run == StartAction::StartPage) {
    if (chosen != StartAction::StartPage) {
      qInfo().noquote() << QStringLiteral("Start action: %1 not run (%2)").arg(startActionId(chosen), step.why);
    }
    if (step.lastMissing) {
      // The page lists it as missing, with Remove.
      showWarning(tr("The last design was not found: it may have been moved or deleted."));
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Start action: %1").arg(startActionId(step.run));
  if (m_reports != nullptr) {
    m_reports->noteAction(QStringLiteral("start action %1").arg(startActionId(step.run)));
  }
  // The window's own document actions, as the Start page, File › Open
  // Recent and Open…'s This computer run them (also in the AppKit
  // frontend: each defers itself while a native command runs). An open
  // that fails says so as it always does; the page stays under it.
  switch (step.run) {
  case StartAction::NewDesign:
    m_startActionNewDesign = true;
    trigger(QStringLiteral("file.new_design"));
    m_startActionNewDesign = false;
    // MitCad's own design at launch, not one the user asked for just now:
    // the first design opened takes its window (mitcad#6295).
    m_madeWithNewDesign = false;
    break;
  case StartAction::OpenLastDesign:
    openPath(step.path);
    break;
  case StartAction::BrowseForFile:
    openFromComputer();
    break;
  case StartAction::StartPage:
    break;
  }
}

void MainWindow::newDesignUnitsChanged() {
  // An untitled design nothing is made in yet (the one at start, or one
  // New made: emptyUntitledDesign) is a new design still: it starts
  // again in the new default units, as New would make it (mitcad#1452: the
  // units set to in after the start, the untitled design drawn in stayed
  // in mm and took the typed inches as millimetres). A design with
  // anything in it, or read from a file, keeps its units (mitcad#1036).
  // So it does when Ground first component changes (mitcad#6033): its
  // Component1:1 then starts grounded, or free, as New would make it.
  // And when Default material does (mitcad#6570).
  const QString material = newDesignMaterialKey();
  const GeneralSettings general = GeneralSettings::load();
  const QString units = general.newDesignUnits;
  WindowManager* manager = windowManager();
  const QList<MainWindow*> windows = manager != nullptr ? manager->windows() : QList<MainWindow*>{this};
  for (MainWindow* window : windows) {
    if (window == nullptr || manager == nullptr || !window->emptyUntitledDesign()) {
      continue;
    }
    const QVector<DocumentSnapshot::Occurrence>& placed = window->m_snapshot.occurrences;
    const bool groundingDiffers = !placed.isEmpty() && placed.first().grounded != general.groundFirstComponent;
    const bool materialDiffers = rootMaterialKey(window->queryArray(QStringLiteral("materials"))) != material;
    if (window->lengthUnit() == units && !groundingDiffers && !materialDiffers) {
      continue;
    }
    // Where it was: under the Start page while that shows. One made with
    // New Design stays the user's (mitcad#6295).
    const bool madeWithNewDesign = window->m_madeWithNewDesign;
    const DocumentSession::State::ProposedName proposed = window->m_proposed;
    window->m_keepStartPage = true;
    const bool restarted = window->installEmptyDocument(window->m_documentName);
    window->m_keepStartPage = false;
    if (restarted) {
      window->m_madeWithNewDesign = madeWithNewDesign;
      window->m_proposed = proposed; // the same design to the user
      window->updateWindowTitle();
      qInfo().noquote() << QStringLiteral("The untitled design starts again in %1").arg(units);
    }
  }
  if (startPageShown()) {
    m_startPage->refresh(); // its New Design card names the units
  }
  showNewDesignMaterialNotice();
}

void MainWindow::showNewDesignMaterialNotice() {
  if (!isVisible()) {
    return; // the window that shows next says it
  }
  if (const QString notice = takeNewDesignMaterialNotice(); !notice.isEmpty()) {
    showWarning(notice);
  }
}

QImage MainWindow::designPreviewImage() const {
  if (m_viewer == nullptr || !m_viewer->isVisible()) {
    return {};
  }
  // The view as it is now, as a version's preview (saveVersionThumbnail);
  // the Start page over it is not in the view's frame.
  const QImage frame = m_viewer->grabPicture();
  if (frame.isNull()) {
    return {};
  }
  return frame.scaled(recent::kPreviewSize, recent::kPreviewSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
}

QByteArray MainWindow::designPreviewPng(const QImage& image) {
  QByteArray png;
  if (image.isNull()) {
    return png;
  }
  QBuffer buffer(&png);
  if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG")) {
    return {};
  }
  return png;
}

void MainWindow::saveDesignPreview(const QString& path, const QImage& image, const QByteArray& png) {
  const QString preview = recent::designPreviewPath(path);
  if (preview.isEmpty() || image.isNull()) {
    return;
  }
  QDir().mkpath(QFileInfo(preview).absolutePath());
  const QByteArray data = png.isEmpty() ? designPreviewPng(image) : png;
  QSaveFile out(preview);
  if (data.isEmpty() || !out.open(QIODevice::WriteOnly) || out.write(data) != data.size() || !out.commit()) {
    qWarning().noquote() << QStringLiteral("Design preview not saved: %1").arg(out.errorString());
    return;
  }
  qInfo().noquote() << QStringLiteral("Design preview saved: %1 (%2 x %3)")
                           .arg(logname::file(QFileInfo(path).fileName()))
                           .arg(image.width())
                           .arg(image.height());
  if (startPageShown()) {
    m_startPage->refresh();
  }
  // The design's row in every window's Projects panel (mitcad#7411).
  WindowManager* manager = windowManager();
  const QList<MainWindow*> windows = manager != nullptr ? manager->windows() : QList<MainWindow*>{this};
  for (MainWindow* window : windows) {
    if (window != nullptr && window->m_projectsPanel != nullptr) {
      window->m_projectsPanel->previewSaved(path);
    }
  }
}

QJsonObject MainWindow::mcpPublishSuggest(const QJsonObject& arguments) {
  // The open publish form of this window's Start page, else of another
  // window's (the chat's design may be in another tab than the page).
  WindowManager* manager = windowManager();
  QList<MainWindow*> windows{this};
  if (manager != nullptr) {
    for (MainWindow* window : manager->windows()) {
      if (window != nullptr && window != this) {
        windows << window;
      }
    }
  }
  for (MainWindow* window : std::as_const(windows)) {
    if (window->m_startPage == nullptr || !window->m_startPage->publishFormOpen()) {
      continue;
    }
    QString error;
    QJsonObject filled = window->m_startPage->fillPublishSuggestion(arguments, &error);
    if (!error.isEmpty()) {
      throw std::runtime_error(error.toStdString());
    }
    filled.insert(QStringLiteral("document"), m_mcpDocumentId);
    return filled;
  }
  qInfo().noquote() << QStringLiteral("Start page: AI suggestion refused, no publish form open");
  throw std::runtime_error(publish_suggest::noFormText().toStdString());
}

void MainWindow::showSketchHint(const QString& hint) {
  // New's own hint replaces one the Start page took away (mitcad#3542).
  m_sketchHintAtStart.clear();
  if (startPageShown()) {
    // Not over the page: it shows when the page is left for the design.
    m_sketchHintAtStart = hint;
    return;
  }
  m_sketchHint = hint;
  showHint(hint);
}

void MainWindow::withdrawSketchHintForStartPage() {
  // The Start page has its own guidance under its title (mitcad#3542): the
  // design view's sketching hint goes from the Docked status line and the
  // message band while the page shows; the history keeps it, and the
  // notice about conflicting shortcuts, a warning or an error stay.
  // The text as the status line and the band show it (showFeatureStatus).
  const QString shown = modelMessage(m_sketchHint);
  if (shown.isEmpty() || m_statusLabel == nullptr || !m_statusIsHint || m_statusLabel->text() != shown) {
    return;
  }
  m_sketchHintAtStart = m_sketchHint;
  if (m_messages != nullptr) {
    m_messages->withdraw(shown);
  }
  clearStatusLine();
  qInfo().noquote() << QStringLiteral("Sketching hint withdrawn for the Start page");
}

void MainWindow::restoreSketchHintAfterStartPage() {
  if (m_sketchHintAtStart.isEmpty()) {
    return;
  }
  // After what left the page has run: New posts its own hint (which
  // clears this one), Open shows another design, a command its prompt.
  TestSync::singleShot(0, this, [this] {
    const QString hint = std::exchange(m_sketchHintAtStart, QString());
    if (hint.isEmpty() || startPageShown() || m_mode != Mode::Idle || drawingOpen() || !emptyUntitledDesign() ||
        (m_statusLabel != nullptr && !m_statusLabel->text().isEmpty())) {
      return;
    }
    qInfo().noquote() << QStringLiteral("Sketching hint shown again after the Start page");
    showSketchHint(hint);
  });
}

} // namespace mitcad
