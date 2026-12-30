// SPDX-License-Identifier: MIT
// MitCad Cloud projects in the window (mitcad#1957): the controller
// (cloud/CloudController.hpp) and the MitCad Cloud commands (Publish Design
// in File › Share, the account's in the account indicator: mitcad#2628).
// MitCad Cloud is off until turned on (mitcad#2322, CloudConsent.hpp): its
// commands are shown and enabled only while it is on, Turn On MitCad
// Cloud… only while it is off, Sign In… only while no account is signed in
// (mitcad#2334; cloudCommandOffered()).
#include "../MainWindow.hpp"

#include <exception>
#include <functional>
#include <utility>

#include <QAction>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QMenu>
#include <QMenuBar>
#include <QStandardPaths>
#include <QStringList>
#include <QUuid>
#include <QtLogging>

#include "../files/ProjectIndicator.hpp"
#include "../files/Projects.hpp"
#include "../files/PublicationFiles.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../report/ReportCenter.hpp"
#include "../view/ViewController.hpp"
#include "AccountIndicator.hpp"
#include "CloudConsent.hpp"
#include "CloudController.hpp"
#include "MoveProject.hpp"
#include "PipingLibraries.hpp"
#include "SettingLocks.hpp"
#include "SettingsSync.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::createCloud() {
  CloudController::Host host;
  // A title block being edited too (mitcad#6418): a newer version does not
  // take the design's place while its changes are open. What its opening
  // alone changed is made again (mitcad#7823).
  host.modified = [this] { return modelBusy() || hasOwnChanges() || titleBlockChanged(); };
  host.status = [this](const QString& message, bool error) {
    if (error) {
      showError(message);
    } else {
      showHint(message);
    }
  };
  std::function<void(const QString&, const QString&)> openCopy = [this](const QString& root, const QString& design) {
    if (projectReplacesDesign() && !maybeSave()) {
      return;
    }
    // Instructions for AI assistants of another computer or of unknown
    // origin: seen first, or kept from AI assistants (mitcad#5776).
    if (!confirmCloudInstructions(root, design)) {
      return;
    }
    // The design open here stays (mitcad#2461).
    MainWindow* target = windowForProject();
    target->setCurrentProject(projectOfInspection(inspectFolder(root)), false);
    target->openProjectDesign(root, design);
  };
  // The answer of a task comes in a job's wait too (mitcad#6319).
  host.openWorkingCopy = [this, openCopy = std::move(openCopy)](const QString& root, const QString& design) {
    onceReadable(*this, this, [openCopy, root, design] { openCopy(root, design); })();
  };
  host.reload = [this](const QString& path) {
    onceReadable(*this, this, [this, path] {
      if (hasOwnChanges() || titleBlockChanged()) {
        return;
      }
      QString error;
      if (!loadDesign(path, error) && !error.isEmpty()) {
        showError(tr("Could not read %1 again: %2").arg(QDir::toNativeSeparators(path), error));
      }
    })();
  };
  host.readOnlyChanged = [this] { readOnlyChanged(); };
  host.saveAsCopy = [this] { saveAs(); };
  host.project = [this] { return m_project; };
  host.designOpen = [this](const QString& path) { return windowOfDesign(path) != nullptr; };
  host.finishInPlace = [this] { finishEditInPlace(); };
  m_cloud = new CloudController(*this, *m_indicator, std::move(host), this);
  // Feedback and error reports through MitCad Cloud (mitcad#1961).
  if (m_reports != nullptr) {
    ReportCenter::CloudHooks hooks;
    // A sign-in's account, or the app's own identity (mitcad-cloud#36).
    hooks.account = [this] { return m_cloud->reportAccount(); };
    hooks.service = [this] { return m_cloud->service(); };
    hooks.run = [this](const QJsonObject& command, std::function<void(const QJsonObject&)> done) {
      return m_cloud->runTask(command, std::move(done));
    };
    hooks.signIn = [this] { m_cloud->signIn(); };
    hooks.installation = [this] { return m_cloud->installation(); };
    hooks.kind = [this] { return m_cloud->accountKind(); };
    hooks.registerInstallation = [this](std::function<void(const QJsonObject&)> done) {
      return m_cloud->registerInstallation(std::move(done));
    };
    hooks.openInCloud = [this](const QString& next, std::function<void(bool, const QString&)> done) {
      m_cloud->openInCloud(next, std::move(done));
    };
    m_reports->setCloud(std::move(hooks));
    // The account's notices when it starts (the replies without e-mail).
    connect(m_cloud, &CloudController::accountChanged, m_reports, &ReportCenter::cloudAccountChanged);
  }
  // Preferences › MitCad Cloud (mitcad#2322): the account, connecting
  // (the sign-in) and turning it off (signing out).
  m_viewController->cloudAccount = [this] { return m_cloud->signedIn() ? m_cloud->accountName() : QString(); };
  m_viewController->cloudTurnOn = [this] { m_cloud->signIn(); };
  m_viewController->cloudTurnOff = [this] { m_cloud->signOut(); };
  connect(m_cloud, &CloudController::accountChanged, m_viewController, &ViewController::cloudAccountChanged);
  // Settings sync (mitcad#1959): this window for the application's one
  // SettingsSync; nothing is sent until the user turns it on.
  m_viewController->cloudManageSync = [this] {
    m_cloud->openInCloud(QStringLiteral("/account/sync"), [this](bool opened, const QString& error) {
      if (!opened) {
        showError(error.isEmpty() ? tr("The browser did not open.") : error);
      }
    });
  };
  // Keyboard Shortcuts leaves the keys an organization locks as they are, in
  // each shortcut set (mitcad#7316).
  m_registry->setShortcutLocks([](const QString& key) {
    const QStringList locks = SettingsSync::instance().locks();
    return !locks.isEmpty() && settingLocked(key, locks);
  });
  SettingsSync::Host sync;
  sync.cloud = m_cloud;
  sync.settingsShown = [this] { return m_viewController->settingsWindowShown(); };
  sync.apply = [this](const QMap<QString, QVariant>& values) { return m_viewController->applySyncedSettings(values); };
  sync.follow = [this](const QStringList& groups) { m_viewController->followSyncedSettings(groups); };
  sync.keepLayout = [this] { keepDockLayoutForExport(); };
  sync.status = [this](const QString& message, NoticeLevel level) { showStatus(message, level); };
  sync.commandName = [this](const QString& id) {
    const CommandDef* command = m_registry->find(id);
    // The drawing's Dimension told from the 3D view's (mitcad#6800).
    return command != nullptr ? m_registry->shortcutName(*command) : QString();
  };
  SettingsSync::instance().attach(std::move(sync));
  // On or off from anywhere (this window, another one, the start page,
  // Preferences), as this window's controller follows it: the commands
  // follow.
  connect(m_cloud, &CloudController::enabledChanged, this, [this] {
    updateCloudCommands();
    updateActions();
  });
  // Sign In… goes once an account is signed in and comes back when it is
  // only the app's own identity again (mitcad#2334).
  connect(m_cloud, &CloudController::accountChanged, this, [this] {
    updateCloudCommands();
    updateActions();
  });
  // Build's Piping while a piping library for subscribers is on this
  // computer or MitCad Cloud lets the account download one (mitcad#7161).
  PipingLibraries& piping = PipingLibraries::instance();
  connect(&piping, &PipingLibraries::shownChanged, this, [this](bool shown) {
    for (const QString& id : PipingLibraries::commandIds()) {
      m_registry->setOffered(id, shown);
    }
    updateActions();
  });
  connect(m_cloud, &CloudController::accountChanged, this,
          [this] { PipingLibraries::instance().cloudChanged(m_cloud->community()); });
  connect(m_cloud, &CloudController::enabledChanged, this,
          [this] { PipingLibraries::instance().cloudChanged(m_cloud->community()); });
  piping.follow(m_cloud->community());
  // The account indicator as the controller starts (mitcad#2628).
  updateCloudCommands();
}

bool MainWindow::linkWithoutAccess(const QString& link) const {
  return m_cloud != nullptr && m_cloud->linkWithoutAccess(link);
}

void MainWindow::registerCloudCommands() {
  const auto def = [this](const char* id, const QString& name, const char* icon, const QString& tooltip,
                          std::function<void()> run) {
    CommandDef d;
    d.id = QString::fromLatin1(id);
    d.name = name;
    d.icon = QString::fromLatin1(icon);
    d.tooltip = tooltip;
    d.kind = CommandDef::Kind::Action;
    d.mode = CommandDef::Mode::Any;
    d.run = std::move(run);
    d.keywords = {QStringLiteral("mitcad cloud"), QStringLiteral("cloud"), QStringLiteral("online"),
                  QStringLiteral("account"), QStringLiteral("service")};
    // Only while MitCad Cloud is on (mitcad#2322).
    d.enabled = [this] { return m_cloud != nullptr && m_cloud->enabled(); };
    d.disabledReason = [] { return tr("MitCad Cloud is off: the account indicator's Turn on MitCad Cloud… connects it"); };
    return d;
  };
  // Only while no account is signed in (mitcad#2334): the app's own
  // identity from Send Without an Account is none.
  CommandDef signIn = def("cloud.sign_in", tr("Sign In to MitCad Cloud…"), "cloud",
                          tr("Signs in to MitCad Cloud in your browser; kept in the system keychain"),
                          [this] { m_cloud->signIn(); });
  signIn.enabled = [this] {
    return m_cloud != nullptr && cloudCommandOffered(QStringLiteral("cloud.sign_in"), m_cloud->enabled(),
                                                     m_cloud->signedIn());
  };
  signIn.disabledReason = [this] {
    if (m_cloud != nullptr && m_cloud->enabled() && m_cloud->signedIn()) {
      return tr("Signed in to MitCad Cloud as %1.").arg(m_cloud->accountName());
    }
    return tr("MitCad Cloud is off: the account indicator's Turn on MitCad Cloud… connects it");
  };
  m_registry->add(signIn);
  m_registry->add(def("cloud.sign_out", tr("Sign Out of MitCad Cloud"), "cloud-offline",
                      tr("Signs out of MitCad Cloud and turns it off; saves stay on this computer"),
                      [this] { m_cloud->signOut(); }));
  m_registry->add(def("cloud.open", tr("Open from MitCad Cloud…"), "remote-open",
                      tr("Opens a project or a file shared with you from MitCad Cloud"),
                      [this] { m_cloud->openFromCloud(); }));
  // New Project's Storage MitCad Cloud does the same (mitcad#2628); the
  // command stays for the command search, MCP and shortcuts.
  m_registry->add(def("cloud.new_project", tr("New Project in MitCad Cloud…"), "new-project",
                      tr("Makes a project in MitCad Cloud: in your own space or an organization's"),
                      [this] { newMitCadCloudProject(); }));
  // The whole project goes; only its designs are uploaded (mitcad#2467).
  // Its details are asked by the Start page's add card in its move form
  // (mitcad#2486), as a new project's, its tags with them. Project
  // Settings' storage change does the same (mitcad#2628).
  m_registry->add(def("cloud.move_project", tr("Move Project to MitCad Cloud…"), "cloud",
                      tr("Uploads the project's designs as a new MitCad Cloud project"),
                      [this] {
                        if (m_project.kind != ProjectState::Kind::Local && m_project.kind != ProjectState::Kind::NoHistory &&
                            m_project.kind != ProjectState::Kind::Cloud) {
                          showHint(
                              tr("Move Project to MitCad Cloud is for a project on this computer: open one first."));
                          return;
                        }
                        moveProjectToMitCadCloud(m_project.root);
                      }));
  // One design as a project of its own (mitcad#2470): a copy goes; the
  // design and its project stay as they are.
  m_registry->add(def("cloud.publish_design", tr("Publish Design to MitCad Cloud…"), "cloud",
                      tr("Publishes the open design as a MitCad Cloud project of its own"),
                      [this] { publishDesignToCloud(QString()); }));
  m_registry->add(def("cloud.rights", tr("Rights…"), "lock",
                      tr("Who has access to the design or the MitCad Cloud project, and why"),
                      [this] { m_cloud->showRights(); }));
  m_registry->add(def("cloud.retry", tr("Retry Uploads Now"), "cloud-synced",
                      tr("Uploads the saves that wait for MitCad Cloud now"), [this] { m_cloud->retryNow(); }));
  m_registry->add(def("cloud.pull", tr("Get Newer Versions"), "cloud-synced",
                      tr("Takes the newer versions others saved in MitCad Cloud"), [this] { m_cloud->pullNow(); }));
  // Turning it on is the one step that connects (mitcad#2322): the sign-in
  // in the browser, which accepts the service's terms; no tick box and no
  // second question. Only while it is off.
  CommandDef turnOn = def("cloud.turn_on", tr("Turn on MitCad Cloud…"), "cloud",
                          tr("Signs in to MitCad Cloud in your browser and accepts its Terms of Service"),
                          [this] { m_cloud->signIn(); });
  turnOn.enabled = [this] { return m_cloud != nullptr && !m_cloud->enabled(); };
  turnOn.disabledReason = [] { return tr("MitCad Cloud is on"); };
  turnOn.keywords << QStringLiteral("connect") << QStringLiteral("turn on") << QStringLiteral("terms");
  m_registry->add(turnOn);
  // Insert from Community (mitcad#2360): the Community's published designs
  // in a window of their own (mitcad#4070; a tab of Browse Components
  // before); with a design, only while MitCad Cloud is on.
  CommandDef insertCommunity =
      def("cloud.insert_community", tr("Insert from Community…"), "insert-library",
          tr("Places a component from the MitCad Cloud Community in the design, linked"),
          [this] { insertFromCommunity(); });
  insertCommunity.mode = CommandDef::Mode::Model;
  insertCommunity.keywords << QStringLiteral("community") << QStringLiteral("insert") << QStringLiteral("component")
                           << QStringLiteral("part") << QStringLiteral("published") << QStringLiteral("library");
  m_registry->add(insertCommunity);
}

void MainWindow::hideUnavailableCloudCommands() {
  if (cloudAvailable()) {
    return;
  }
  QStringList hidden;
  for (const auto& def : m_registry->commands()) {
    const bool cloud = def->id.startsWith(QLatin1String("cloud.")) ||
                       def->id == QLatin1String("help.my_reports") ||
                       def->id == QLatin1String("tools.library_manager") ||
                       def->id == QLatin1String("tools.submit_community_library");
    if (QAction* action = m_registry->action(def->id); cloud && action != nullptr) {
      setCommandUnavailable(action, true);
      hidden << def->id;
    }
  }
  qInfo().noquote() << QStringLiteral("Cloud: not available, %1 commands hidden").arg(hidden.size());
}

bool MainWindow::mitcadCloudOn() const { return m_cloud != nullptr && m_cloud->enabled(); }

void MainWindow::newMitCadCloudProject() {
  if (m_cloud == nullptr) {
    return;
  }
  // The Start page's card of My public projects (mitcad#2336), once the
  // groups are read; else the dialog (it signs in first).
  if (showStartAddCard(QStringLiteral("public")) == StartRequest::Unavailable) {
    m_cloud->newProject();
  }
}

void MainWindow::moveProjectToMitCadCloud(const QString& root) {
  if (m_cloud == nullptr || root.isEmpty()) {
    return;
  }
  // The window's own project: its unsaved changes first.
  if (m_project.isProject() && sameFolderPath(m_project.root, root) && !maybeSave()) {
    return;
  }
  // The add card's move form (mitcad#2486), signed in first.
  if (!m_cloud->signedIn()) {
    m_cloud->signIn();
    if (!m_cloud->signedIn()) {
      return;
    }
  }
  qInfo().noquote() << QStringLiteral("Cloud: move project %1").arg(logname::project(QFileInfo(root).fileName()));
  if (showStartMoveCard(root) == StartRequest::Unavailable) {
    showHint(tr("Move Project to MitCad Cloud needs the Start page, which this window does not have."));
  }
}

void MainWindow::publishDesignToCloud(const QString& design) {
  if (m_cloud == nullptr) {
    return;
  }
  // MitCad Cloud off (owner 27.11.2026: File › Share must always offer
  // publishing): Publish turns it on, as Turn on MitCad Cloud… does (the
  // sign-in in the browser, the terms with it); a sign-in that does not
  // finish leaves it off and publishes nothing.
  if (!m_cloud->enabled()) {
    qInfo().noquote() << QStringLiteral("Cloud: publish design turns MitCad Cloud on");
    m_cloud->signIn();
    if (!m_cloud->enabled() || !m_cloud->signedIn()) {
      return;
    }
  }
  // The window's own design (the menu's, or the panel's row of it): its
  // unsaved changes are asked about first, and its saved file goes.
  bool own = design.isEmpty();
  if (!own && !m_filePath.isEmpty()) {
    own = QFileInfo(design).canonicalFilePath() == QFileInfo(m_filePath).canonicalFilePath();
  }
  // An untitled design (owner 26.11.2026: the Save question there, this
  // computer or a project, does not fit publishing): not asked about; it is
  // saved in its new MitCad Cloud project once that is made.
  const bool untitled = own && m_filePath.isEmpty() && !m_noDesign && !windowReadOnly();
  if (own && !untitled && !maybeSave()) {
    return;
  }
  QString path = own ? m_filePath : design;
  if (!untitled && (path.isEmpty() || !QFileInfo(path).isFile())) {
    showHint(tr("Publish Design to MitCad Cloud is for a saved design: save it first."));
    return;
  }
  if (!m_cloud->signedIn()) {
    m_cloud->signIn();
    if (!m_cloud->signedIn()) {
      return;
    }
  }
  if (untitled) {
    path = stageUntitledDesign();
    if (path.isEmpty()) {
      return;
    }
  }
  // Published in one go (mitcad#2487): the window's own design, saved as
  // the view shows it, gives the publication its picture now, also when it
  // was never saved here (its preview is made on save).
  if (own) {
    saveDesignPreview(path, designPreviewImage());
  }
  qInfo().noquote() << QStringLiteral("Cloud: publish design %1%2")
                           .arg(logname::file(QFileInfo(path).fileName()),
                                untitled ? QStringLiteral(" (untitled)") : QString());
  // The Start page's add card of My public projects in its publish form
  // (mitcad#2480): name, folder, license and tags as for a new project.
  const StartRequest request = showStartPublishCard(QDir::cleanPath(QFileInfo(path).absoluteFilePath()), untitled);
  if (request == StartRequest::Shown) {
    return;
  }
  if (untitled) {
    QDir(QFileInfo(path).absolutePath()).removeRecursively();
  }
  if (request == StartRequest::Unavailable) {
    showHint(tr("Publish Design to MitCad Cloud needs the Start page, which this window does not have."));
  }
}

QString MainWindow::stageUntitledDesign() {
  const QString base = QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
                           .filePath(QStringLiteral("publish-staging"));
  // Leftovers of earlier ones (a card left open when MitCad closed).
  const QDateTime dayAgo = QDateTime::currentDateTime().addDays(-1);
  for (const QFileInfo& old : QDir(base).entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot)) {
    if (old.lastModified() < dayAgo) {
      QDir(old.absoluteFilePath()).removeRecursively();
    }
  }
  const QString dir = QDir(base).filePath(QUuid::createUuid().toString(QUuid::WithoutBraces));
  const QString path = QDir(dir).filePath(moving::stagedDesignFileName(documentName()));
  QString error;
  if (!QDir().mkpath(dir)) {
    error = tr("the folder %1 could not be made").arg(QDir::toNativeSeparators(dir));
  } else {
    // One file, as a design outside a project is; the window's design
    // stays untitled and unsaved.
    try {
      idleDocument().save_design(rustStr(path.toUtf8()), "auto");
    } catch (const std::exception& e) {
      error = mitcad::modelMessage(e.what());
    }
  }
  if (!error.isEmpty()) {
    QDir(dir).removeRecursively();
    showError(tr("Could not prepare %1 for MitCad Cloud: %2").arg(documentName(), error));
    return {};
  }
  qInfo().noquote() << QStringLiteral("Cloud publish design: the untitled design staged as %1")
                           .arg(logname::file(QFileInfo(path).fileName()));
  return path;
}

QString MainWindow::savePublishedCopy(const QString& root, const QString& from) {
  // Still the untitled design in this window (Save As › MitCad Cloud: still
  // the design it took, mitcad#2628): it becomes the project's.
  const bool same = from.isEmpty() ? m_filePath.isEmpty()
                                   : (!m_filePath.isEmpty() && QFileInfo(m_filePath).absoluteFilePath() ==
                                                                   QFileInfo(from).absoluteFilePath());
  if (!same || m_noDesign) {
    qInfo().noquote() << QStringLiteral("Cloud publish design: not saved in the project, the window has another "
                                        "design");
    return {};
  }
  const QStringList designs = publication::projectDesigns(root);
  if (designs.size() != 1) {
    qInfo().noquote() << QStringLiteral("Cloud publish design: not saved in the project, %1 designs there")
                             .arg(designs.size());
    return {};
  }
  if (!writeFile(designs.first())) {
    return {};
  }
  qInfo().noquote() << QStringLiteral("Cloud publish design: the untitled design saved in its project as %1")
                           .arg(logname::file(QFileInfo(designs.first()).fileName()));
  return designs.first();
}

void MainWindow::updateCloudCommands() {
  const bool on = m_cloud != nullptr ? m_cloud->enabled() : cloudEnabled();
  const bool signedIn = m_cloud != nullptr && m_cloud->signedIn();
  for (const auto& def : m_registry->commands()) {
    if (!def->id.startsWith(QLatin1String("cloud."))) {
      continue;
    }
    if (QAction* action = m_registry->action(def->id)) {
      action->setVisible(cloudCommandOffered(def->id, on, signedIn));
    }
  }
  qInfo().noquote() << QStringLiteral("Cloud commands: %1")
                           .arg(!on        ? QStringLiteral("off")
                                : signedIn ? QStringLiteral("on, an account signed in")
                                           : QStringLiteral("on, no account signed in"));
  // The account indicator (mitcad#2628): its words and its menu (logged
  // "Account menu: Sign Out of MitCad Cloud | MitCad Cloud Preferences…"
  // for the UI tests, as File › MitCad Cloud's were, mitcad#2334).
  if (m_accountIndicator != nullptr) {
    AccountIndicator::State state;
    state.on = on;
    state.signedIn = signedIn;
    state.account = signedIn ? m_cloud->accountName() : QString();
    m_accountIndicator->setState(state);
  }
}

} // namespace mitcad
