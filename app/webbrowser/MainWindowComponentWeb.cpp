// SPDX-License-Identifier: MIT
// Insert › Component from Web (mitcad#1579, app/COMMANDS.md "Component from
// Web"): the INSERT group's command; the web browser component (the module
// mitcad-webbrowser with the Chromium Embedded Framework's runtime, a
// package of its own: BrowserComponent.hpp) downloaded on first use, asked
// once with its size, verified with the release key and loaded at run time
// (MitCad links nothing of CEF), and a newer one of this MitCad's interface
// fetched in the background; the host the window asks for MitCad's parts;
// and a downloaded file brought into this design: a component named after
// the file, its part number from the name's first part, placed with Move.
// A design of another format (.f3d, .FCStd, ...) opens as File › Open opens
// it.
#include "../MainWindow.hpp"

#include <algorithm>
#include <atomic>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <optional>
#include <utility>

#include <QAction>
#include <QCoreApplication>
#include <QDialog>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLibrary>
#include <QMenu>
#include <QObject>
#include <QPalette>
#include <QPointer>
#include <QProgressDialog>
#include <QScopeGuard>
#include <QStandardPaths>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtLogging>

#include <gp_Trsf.hxx>
#include <gp_XYZ.hxx>
#include <gp_Vec.hxx>

#include "../browser/BrowserController.hpp"
#include "../files/FileFormats.hpp"
#include "../files/LibraryDialogs.hpp"
#include "../framework/BackgroundCheck.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/Theme.hpp"
#include "../library/KeptThreads.hpp"
#include "../update/UpdateSettings.hpp"
#include "BrowserComponent.hpp"
#include "BrowserComponentDownload.hpp"
#include "BrowserComponentInstall.hpp"
#include "BrowserModuleLoad.hpp"
#include "BrowserWindowsVersion.hpp"
#include "ComponentBrowserHost.hpp"
#include "ComponentWebFiles.hpp"
#include "TutorialPageRules.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The module loaded in this run (one per process, never unloaded) and the
// component it came from.
struct LoadedModule {
  CreateComponentBrowserFunction create = nullptr;
  // The tutorial pane's page (mitcad#2012).
  CreateTutorialPageFunction createTutorial = nullptr;
  // The rules the module keeps for tutorial pages (mitcad#2615,
  // TutorialPageRules.hpp); 0 for a module from before them.
  int tutorialGuards = 0;
  // How its browser keeps a page from the computer (mitcad#2679); null for
  // a module from before it.
  tutorialrules::TutorialPageIsolationFunction tutorialIsolation = nullptr;
  QString folder;
  QString version;
};
LoadedModule& loadedModule() {
  static LoadedModule loaded;
  return loaded;
}

// This run's download of a component, one at a time in the process: the
// first one (downloadBrowserComponent), or the replacement of the component
// in use (mitcad#2842), the background check's (updateBrowserComponent) or
// the one Tutorials starts for a component too old to show tutorials
// (replaceTutorialBrowserComponent). The module loaded stays in use until
// MitCad starts again; `installed` is the version installed beside it, used
// from then.
struct ComponentReplacement {
  QPointer<QObject> download; // the check or download under way
  // Its package is verified and unpacked on the thread pool (mitcad#6292),
  // which goes on when the window that asked for it is closed.
  bool installing = false;
  QString installed;
  bool busy() const { return installing || !download.isNull(); }
};
ComponentReplacement& componentReplacement() {
  static ComponentReplacement replacement;
  return replacement;
}

// For the UI tests (mitcad#6292), in a test build only
// (MITCAD_UPDATE_TEST_HOOKS): an installation waits on its thread while
// MITCAD_TEST_BROWSER_INSTALL_HOLD is set, two minutes at the most, so that
// a test works in MitCad while it lasts and then lets it go on.
void holdInstallationForTest(const std::function<bool()>& stopped) {
  const char* const hold = "MITCAD_TEST_BROWSER_INSTALL_HOLD";
  if (!updateTestHooksBuiltIn() || qEnvironmentVariableIsEmpty(hold)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Component from Web: the installation is held for the test");
  for (int waited = 0; waited < 120000 && !stopped() && !qEnvironmentVariableIsEmpty(hold); waited += 50) {
    QThread::msleep(50);
  }
}

// What an installation came to: the component now in use from the
// components' folder, or nothing with the reason.
struct BrowserInstall {
  std::optional<BrowserComponentInfo> component;
  QString error;
};

// The downloaded package `zip` of `offer` verified, unpacked and made the
// one in use in the components' folder, on the thread pool (mitcad#6292:
// hundreds of megabytes, which held the UI thread for 19 s); the package's
// file is removed after. `loaded` is the version this run uses, when the
// new one replaces it: it stays, and the older ones are removed. `done` runs
// on the UI thread, also when the window that asked is gone. A quit stops
// the installation at its next file (nothing of it stays; the next run
// downloads it again), rather than keeping the process until it is over.
void installDownloadedPackage(const QByteArray& manifest, const UpdateSource& source, const BrowserOffer& offer,
                              const QString& zip, const QString& loaded,
                              const std::function<void(const BrowserInstall&)>& done) {
  QCoreApplication* app = QCoreApplication::instance();
  const auto quits = std::make_shared<std::atomic<bool>>(false);
  const QMetaObject::Connection quitting =
      QObject::connect(app, &QCoreApplication::aboutToQuit, app, [quits] { quits->store(true); });
  componentReplacement().installing = true;
  runBackgroundCheck(
      app, QStringLiteral("web browser component installation"),
      [manifest, keys = source.keys, platform = source.platform, offer, zip, loaded, quits,
       root = browserComponentsRoot()] {
        const std::function<bool()> stopped = [quits] { return quits->load(); };
        holdInstallationForTest(stopped);
        BrowserInstall install;
        const bool installed = installBrowserPackage(manifest, keys, platform, kComponentBrowserAbi, offer, zip, root,
                                                     &install.error, stopped);
        QFile::remove(zip);
        if (installed) {
          install.component = installedBrowserComponent(root, &install.error);
          if (!loaded.isEmpty()) {
            removeOldBrowserComponents(root, loaded);
          }
        }
        return install;
      },
      [quitting, version = offer.version, loaded, done](const BrowserInstall& install) {
        QObject::disconnect(quitting);
        componentReplacement().installing = false;
        if (install.component && !loaded.isEmpty()) {
          componentReplacement().installed = version;
        }
        done(install);
      });
}

// The package of `offer` downloaded with a progress dialog over `window`
// (its Cancel stops it), then installed (installDownloadedPackage, `loaded`
// its): the dialog stays until that is over, busy and without Cancel.
// `done` gets the installed component, or nothing with the reason (empty
// when the user cancelled), unless `window` is gone. A failed download is
// told by `download`'s failed(), which the caller handles. `download` is
// deleted once it is over.
void downloadBrowserPackage(QWidget* window, BrowserComponentDownload* download, const QByteArray& manifest,
                            const UpdateSource& source, const BrowserOffer& offer, const QString& loaded,
                            const QString& title,
                            const std::function<void(const std::optional<BrowserComponentInfo>&, const QString&)>& done) {
  const QString root = browserComponentsRoot();
  QDir().mkpath(root);
  const QString zip = QDir(root).filePath(offer.version + QStringLiteral(".download.zip"));
  auto* progress =
      new QProgressDialog(QCoreApplication::translate("MainWindow", "Downloading the web browser component…"),
                          QCoreApplication::translate("MainWindow", "Cancel"), 0, 1000, window);
  progress->setObjectName(QStringLiteral("browserComponentProgress"));
  progress->setWindowTitle(title);
  progress->setMinimumDuration(0);
  // The whole package received is not the end (mitcad#6292).
  progress->setAutoClose(false);
  progress->setAutoReset(false);
  prepareProgressDialog(progress);
  progress->setValue(0);
  QObject::connect(progress, &QProgressDialog::canceled, download, [download, progress, done] {
    qInfo().noquote() << QStringLiteral("Component from Web: the download of the web browser component was canceled");
    download->cancel();
    download->deleteLater();
    progress->deleteLater();
    done(std::nullopt, QString());
  });
  QObject::connect(download, &BrowserComponentDownload::failed, progress, &QObject::deleteLater);
  QObject::connect(download, &BrowserComponentDownload::progress, progress, [progress](qint64 received, qint64 total) {
    if (total > 0) {
      progress->setValue(static_cast<int>(received * 1000 / total));
    }
  });
  QObject::connect(download, &BrowserComponentDownload::downloaded, window,
                   [window, download, progress, manifest, source, offer, loaded, done](const QString& path) {
    // Closing the dialog now only hides it: the package is here.
    QObject::disconnect(progress, &QProgressDialog::canceled, download, nullptr);
    progress->setCancelButton(nullptr);
    progress->setLabelText(QCoreApplication::translate("MainWindow", "Installing the web browser component…"));
    progress->setRange(0, 0);
    // The download object stays until the end: while it is there, no other
    // download starts.
    installDownloadedPackage(manifest, source, offer, path, loaded,
                             [window = QPointer<QWidget>(window), download = QPointer<QObject>(download),
                              progress = QPointer<QProgressDialog>(progress), done](const BrowserInstall& install) {
      if (progress) {
        progress->hide();
        progress->deleteLater();
      }
      if (download) {
        download->deleteLater();
      }
      if (!install.component) {
        qWarning().noquote() << QStringLiteral("Component from Web: %1").arg(logname::text(install.error));
      }
      if (window) {
        done(install.component, install.component ? QString() : install.error);
      }
    });
  });
  download->download(offer.url, zip, offer.size);
}

// The component's module, loaded once; null with the reason in `error`
// when it does not load or is of another interface.
CreateComponentBrowserFunction loadBrowserModule(const BrowserComponentInfo& component, QString* error) {
  LoadedModule& loaded = loadedModule();
  if (loaded.create != nullptr) {
    return loaded.create;
  }
  const QString path = QDir(component.folder).filePath(component.module);
  QLibrary* library = loadBrowserModuleFile(path, error);
  if (library == nullptr) {
    qWarning().noquote() << QStringLiteral("Component from Web: the browser module did not load: %1")
                                .arg(logname::text(*error));
    return nullptr;
  }
  // The interface first (mitcad#2289): a module of another one may lack
  // this interface's entry points (interface 2 had no tutorial page), and
  // is then named by its interface, in words, rather than by a missing
  // symbol.
  const auto abi = reinterpret_cast<ComponentBrowserAbiFunction>(library->resolve(kComponentBrowserAbiSymbol));
  if (abi == nullptr) {
    *error = library->errorString();
    qWarning().noquote() << QStringLiteral("Component from Web: the browser module did not load: %1")
                                .arg(logname::text(*error));
    return nullptr;
  }
  const int moduleAbi = abi();
  if (moduleAbi != kComponentBrowserAbi) {
    *error = browserModuleInterfaceMessage(kComponentBrowserAbi, moduleAbi);
    qWarning().noquote() << QStringLiteral("Component from Web: %1 has interface %2, not %3")
                                .arg(QDir::toNativeSeparators(path))
                                .arg(moduleAbi)
                                .arg(kComponentBrowserAbi);
    return nullptr;
  }
  const auto create =
      reinterpret_cast<CreateComponentBrowserFunction>(library->resolve(kCreateComponentBrowserSymbol));
  const auto createTutorial =
      reinterpret_cast<CreateTutorialPageFunction>(library->resolve(kCreateTutorialPageSymbol));
  if (create == nullptr || createTutorial == nullptr) {
    *error = library->errorString();
    qWarning().noquote() << QStringLiteral("Component from Web: the browser module did not load: %1")
                                .arg(logname::text(*error));
    return nullptr;
  }
  loaded.create = create;
  loaded.createTutorial = createTutorial;
  // Not part of the interface: a component built before mitcad#7048 has no
  // such entry; where it does not share the application's variables
  // (Windows), the names in its log lines stay without a mark.
  if (const auto marks = reinterpret_cast<LogMarksFunction>(library->resolve(kLogMarksSymbol))) {
    marks(&logname::detail::g_marking);
  }
  // Not part of the interface: a component of the same interface built
  // before mitcad#2615 has no such entry and shows no tutorials.
  const auto guards = reinterpret_cast<tutorialrules::TutorialPageGuardsFunction>(
      library->resolve(tutorialrules::kTutorialPageGuardsSymbol));
  loaded.tutorialGuards = guards != nullptr ? guards() : 0;
  // For the UI tests (mitcad#6292), in a test build only: the module taken
  // as one that keeps these rules, such as one too old for tutorials.
  if (updateTestHooksBuiltIn() && qEnvironmentVariableIsSet("MITCAD_TEST_TUTORIAL_RULES")) {
    loaded.tutorialGuards = qEnvironmentVariableIntValue("MITCAD_TEST_TUTORIAL_RULES");
  }
  // Not part of the interface either (mitcad#2679): a module without it
  // shows only the tutorials of MitCad's own source.
  loaded.tutorialIsolation = reinterpret_cast<tutorialrules::TutorialPageIsolationFunction>(
      library->resolve(tutorialrules::kTutorialPageIsolationSymbol));
  loaded.folder = component.folder;
  loaded.version = component.version;
  qInfo().noquote() << QStringLiteral("Component from Web: loaded %1 (component %2, CEF %3)")
                           .arg(QDir::toNativeSeparators(path), component.version, component.cef);
  return create;
}

// What the module's window asks of MitCad: the import, the bridge's zip
// reader, MitCad's dialogs, menus, window sizes and colors, the folders.
// Owned by the window (its child), so it lives as long as the window.
class BrowserHost final : public QObject, public ComponentBrowserHost {
public:
  using Import = std::function<WebImportResult(const QString& path, WebFileKind kind, QString* note)>;
  BrowserHost(Import import, QString folder) : m_import(std::move(import)), m_folder(std::move(folder)) {}

  WebImportResult importDownload(const QString& path, WebFileKind kind, QString* note) override {
    return m_import(path, kind, note);
  }
  QString zipList(const QString& zip, QString* error) override {
    try {
      const QByteArray path = zip.toUtf8();
      const rust::String json = zip_list(rustStr(path));
      return QString::fromUtf8(json.data(), static_cast<qsizetype>(json.size()));
    } catch (const std::exception& e) {
      *error = errorText(e);
      return QString();
    }
  }
  bool zipExtract(const QString& zip, const QStringList& names, const QString& folder, QString* error) override {
    try {
      const QByteArray zipPath = zip.toUtf8();
      const QByteArray entries = QJsonDocument(QJsonArray::fromStringList(names)).toJson(QJsonDocument::Compact);
      const QByteArray targetPath = folder.toUtf8();
      zip_web_extract(rustStr(zipPath), rustStr(entries), rustStr(targetPath));
      return true;
    } catch (const std::exception& e) {
      *error = errorText(e);
      return false;
    }
  }
  int execDialog(QDialog* dialog) override {
    prepareModal(dialog);
    return mitcad::execDialog(dialog);
  }
  QAction* execMenu(QMenu* menu, const QPoint& at) override { return mitcad::execMenu(menu, at); }
  bool ask(QWidget* parent, const QString& title, const QString& text) override {
    return sheetQuestion(parent, title, text) == QMessageBox::Yes;
  }
  void fitWindow(QWidget* window, const QSize& preferred) override {
    fitWindowToContents(window, FitMode::Fit, preferred);
  }
  ComponentBrowserColors colors(const QPalette& palette) override {
    return {themeColor(ColorRole::Window, palette), themeColor(ColorRole::Text, palette),
            themeColor(ColorRole::TextSecondary, palette), themeColor(ColorRole::Action, palette),
            themeColor(ColorRole::WarningText, palette)};
  }
  QString componentFolder() override { return m_folder; }
  QString profileFolder() override { return browserProfileFolder(); }

private:
  Import m_import;
  QString m_folder;
};

QJsonObject cmd(const char* name, QJsonObject fields = {}) {
  fields.insert(QStringLiteral("cmd"), QLatin1String(name));
  return fields;
}

// The occurrence's path of uids from the root ("O1/O4"), from the
// components query's tree; empty when it is not there.
QString occurrencePath(const QJsonArray& level, const QString& uid, const QString& parent = QString()) {
  for (const QJsonValue& value : level) {
    const QJsonObject placed = value.toObject();
    const QString own = placed.value(QStringLiteral("uid")).toString();
    const QString path = parent.isEmpty() ? own : parent + QLatin1Char('/') + own;
    if (own == uid) {
      return path;
    }
    const QString inside = occurrencePath(placed.value(QStringLiteral("children")).toArray(), uid, path);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return QString();
}

// The occurrence's node of the components query's tree (its `transform`
// and `world`); empty when it is not there.
QJsonObject occurrenceNode(const QJsonArray& level, const QString& uid) {
  for (const QJsonValue& value : level) {
    const QJsonObject placed = value.toObject();
    if (placed.value(QStringLiteral("uid")).toString() == uid) {
      return placed;
    }
    const QJsonObject inside = occurrenceNode(placed.value(QStringLiteral("children")).toArray(), uid);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return QJsonObject();
}

} // namespace

QString browserProfileFolder() {
  const QString given = qEnvironmentVariable("MITCAD_WEB_PROFILE_DIR");
  return given.isEmpty()
             ? QDir(QStandardPaths::writableLocation(QStandardPaths::AppDataLocation)).filePath(QStringLiteral("web"))
             : QDir::cleanPath(given);
}

CreateTutorialPageFunction loadTutorialPageModule(const BrowserComponentInfo& component, QString* folder,
                                                  QString* error, bool* tooOld) {
  if (tooOld != nullptr) {
    *tooOld = false;
  }
  if (loadBrowserModule(component, error) == nullptr) {
    return nullptr;
  }
  // Tutorial pages only on a module that keeps their rules (mitcad#2615):
  // an older one let a page leave its folder and click for the user. It
  // stays refused; Tutorials replaces it (mitcad#2842).
  if (loadedModule().tutorialGuards < tutorialrules::kTutorialPageGuards) {
    qWarning().noquote() << QStringLiteral("Tutorials: the web browser component %1 keeps tutorial rules %2, not %3")
                                .arg(loadedModule().version)
                                .arg(loadedModule().tutorialGuards)
                                .arg(tutorialrules::kTutorialPageGuards);
    *error = tutorialComponentTooOldMessage();
    if (tooOld != nullptr) {
      *tooOld = true;
    }
    return nullptr;
  }
  *folder = loadedModule().folder;
  return loadedModule().createTutorial;
}

tutorialrules::BrowserIsolation loadedTutorialIsolation() {
  const tutorialrules::TutorialPageIsolationFunction isolation = loadedModule().tutorialIsolation;
  return isolation != nullptr ? tutorialrules::isolationFromInt(isolation()) : tutorialrules::BrowserIsolation{};
}

void MainWindow::registerComponentWebCommand() {
  // Always offered: the first use downloads the web browser component.
  CommandDef web;
  web.id = QStringLiteral("insert.component_web");
  web.name = tr("Component from Web…");
  web.icon = QStringLiteral("insert-component-web");
  web.tooltip = tr("Opens a browser whose downloads come into the design as components");
  web.kind = CommandDef::Kind::Action;
  web.mode = CommandDef::Mode::Model;
  web.keywords = {QStringLiteral("web"),      QStringLiteral("browser"), QStringLiteral("download"),
                  QStringLiteral("supplier"), QStringLiteral("step"),    QStringLiteral("internet"),
                  QStringLiteral("model"),    QStringLiteral("part")};
  web.run = [this] { openComponentBrowser(); };
  m_registry->add(web);

  // For tests (mitcad#1663): with MITCAD_TEST_WEB_FILE naming a local file,
  // Insert Web File (Test) brings it in as a download the browser handed
  // over, through the same import, without the web browser component.
  const QString testFile = qEnvironmentVariable("MITCAD_TEST_WEB_FILE");
  if (testFile.isEmpty()) {
    return;
  }
  CommandDef test;
  test.id = QStringLiteral("test.component_web_file");
  test.name = QStringLiteral("Insert Web File (Test)");
  test.icon = QStringLiteral("insert-component-web");
  test.tooltip = QStringLiteral("For tests: brings in MITCAD_TEST_WEB_FILE as Component from Web does");
  test.kind = CommandDef::Kind::Action;
  // Also while a command or a sketch is open, as a download arrives then
  // (mitcad#2281: it comes in beside an inspection, else waits).
  test.mode = CommandDef::Mode::Any;
  test.duringCommands = true;
  test.run = [this, testFile] {
    const QString file = QFileInfo(testFile).fileName();
    const WebFileCheck check = checkWebFileName(file);
    if (check.kind != WebFileKind::Component && check.kind != WebFileKind::Document) {
      qWarning().noquote() << QStringLiteral("Component from Web: the test file %1 is refused: %2")
                                  .arg(logname::file(file), logname::text(check.note));
      return;
    }
    QString note;
    const WebImportResult result = importWebDownload(testFile, check.kind, &note);
    if (result == WebImportResult::Failed) {
      qWarning().noquote() << QStringLiteral("Component from Web: the test file %1 was not imported: %2")
                                  .arg(logname::file(file), logname::text(note));
    } else if (result == WebImportResult::Waiting) {
      // The note the browser shows under its page.
      qInfo().noquote() << QStringLiteral("Component from Web: the test file's note: %1").arg(note);
    }
  };
  m_registry->add(test);
}

void MainWindow::openComponentBrowser() {
  if (!m_componentBrowser.isNull()) {
    m_componentBrowser->show();
    m_componentBrowser->raise();
    m_componentBrowser->activateWindow();
    return;
  }
  withBrowserComponent(tr("Component from Web"),
                       tr("Component from Web needs MitCad's web browser component (the Chromium Embedded "
                          "Framework %1), a download of %2. Download it now?"),
                       [this](const BrowserComponentInfo& component) { return showComponentBrowser(component); });
}

void MainWindow::withBrowserComponent(const QString& title, const QString& question,
                                      const std::function<bool(const BrowserComponentInfo&)>& then) {
  if (!m_browserDownload.isNull()) {
    return; // the first download is under way
  }
  const QString root = browserComponentsRoot();
  QString problem;
  const std::optional<BrowserComponentInfo> installed = installedBrowserComponent(root, &problem);
  if (installed && installed->abi == kComponentBrowserAbi) {
    if (then(*installed) && !installed->fromBuild) {
      updateBrowserComponent(*installed);
    }
    return;
  }
  if (installed && installed->fromBuild) {
    // A build's component (the tests'): never replaced by a download, so
    // the message promises none (mitcad#2289).
    qInfo().noquote() << QStringLiteral("Component from Web: the build's component %1 has interface %2, not %3")
                             .arg(QDir::toNativeSeparators(installed->folder))
                             .arg(installed->abi)
                             .arg(kComponentBrowserAbi);
    sheetWarning(this, title, browserModuleInterfaceMessage(kComponentBrowserAbi, installed->abi));
    return;
  }
  if (installed) {
    qInfo().noquote() << QStringLiteral("Component from Web: the installed component %1 has interface %2, not %3")
                             .arg(installed->version)
                             .arg(installed->abi)
                             .arg(kComponentBrowserAbi);
    downloadBrowserComponent(browserInterfaceMessage(kComponentBrowserAbi, installed->abi), title, question, then);
    return;
  }
  qInfo().noquote() << QStringLiteral("Component from Web: %1").arg(logname::text(problem));
  downloadBrowserComponent(QString(), title, question, then);
}

bool MainWindow::browserMayStartHere(const QString& title) {
  // What Chromium read, from which file, and where the run is are in the
  // log (browserStartCheck, at each read), not in the words. A version that
  // could not be read is not an old Windows (mitcad#3346): its own words,
  // and it is read again at the next try.
  switch (browserwindows::browserStartCheck()) {
  case browserwindows::StartCheck::Starts:
    return true;
  case browserwindows::StartCheck::Unread:
    qInfo().noquote() << QStringLiteral("%1: the web browser is not started (Windows' version could not be read)")
                             .arg(title);
    sheetWarning(this, title,
                 tr("The web browser could not be started: MitCad could not read the version of Windows, which "
                    "the browser checks as it starts and without which it would close MitCad. Tutorials and "
                    "Component from Web are not available until the version can be read; your designs and the "
                    "rest of MitCad are not affected."));
    return false;
  case browserwindows::StartCheck::OlderThan10:
    break;
  }
  qInfo().noquote() << QStringLiteral("%1: the web browser is not started (Windows reads older than Windows 10)")
                           .arg(title);
  sheetWarning(this, title,
               tr("The web browser could not be started: Windows gives its version as older than Windows 10, "
                  "and the browser needs Windows 10 or newer. Tutorials and Component from Web are not available; "
                  "your designs and the rest of MitCad are not affected."));
  return false;
}

bool MainWindow::showComponentBrowser(const BrowserComponentInfo& component) {
  QString error;
  const CreateComponentBrowserFunction create = loadBrowserModule(component, &error);
  if (create == nullptr) {
    sheetWarning(this, tr("Component from Web"), tr("The web browser could not be loaded:\n%1").arg(error));
    return false;
  }
  // Before CEF starts, where its start would end MitCad (mitcad#2802).
  if (!browserMayStartHere(tr("Component from Web"))) {
    return false;
  }
  auto* host = new BrowserHost(
      [this](const QString& path, WebFileKind kind, QString* note) { return importWebDownload(path, kind, note); },
      loadedModule().folder);
  // A window of its own beside the design's, not kept above it, so that
  // the design's window comes to the front for Move; it ends with this
  // window (~MainWindow), its host with it.
  QDialog* window = create(host, nullptr);
  if (window == nullptr) {
    delete host;
    sheetWarning(this, tr("Component from Web"), tr("The web browser could not be started."));
    return false;
  }
  host->setParent(window);
  m_componentBrowser = window;
  m_componentBrowser->show();
  m_componentBrowser->raise();
  m_componentBrowser->activateWindow();
  return true;
}

void MainWindow::downloadBrowserComponent(const QString& why, const QString& title, const QString& question,
                                          const std::function<bool(const BrowserComponentInfo&)>& then) {
  const UpdateSource source = UpdateSource::fromEnvironment();
  if (source.platform.isEmpty()) {
    sheetInformation(this, title, tr("No web browser component is published for this kind of computer."));
    return;
  }
  if (componentReplacement().busy()) {
    // Another window's: both would write the same files (mitcad#6292).
    sheetInformation(this, title,
                     tr("MitCad is downloading the web browser component already. Try again in a moment."));
    return;
  }
  auto* download = new BrowserComponentDownload(source.testCertificates, this);
  componentReplacement().download = download;
  m_browserDownload = download;
  connect(download, &BrowserComponentDownload::failed, this, [this, download, title](const QString& message) {
    download->deleteLater();
    sheetWarning(this, title, message);
  });
  connect(download, &BrowserComponentDownload::manifestFetched, this,
          [this, download, source, why, title, question, then](const QByteArray& manifest) {
    QString error;
    const BrowserOffer offer =
        checkBrowserManifest(manifest, source.keys, source.platform, kComponentBrowserAbi, QString(), &error);
    switch (offer.status) {
    case BrowserOffer::Status::Invalid:
      download->deleteLater();
      sheetWarning(this, title,
                   tr("The web browser component could not be checked: %1")
                       .arg(error.isEmpty() ? tr("the update manifest is not valid") : error));
      return;
    case BrowserOffer::Status::None:
      download->deleteLater();
      sheetInformation(this, title,
                       tr("No web browser component is published for this kind of computer."));
      return;
    case BrowserOffer::Status::OtherInterface:
      download->deleteLater();
      sheetWarning(this, title,
                   browserPublishedInterfaceMessage(kComponentBrowserAbi, offer.abis));
      return;
    case BrowserOffer::Status::Available:
    case BrowserOffer::Status::Current:
      break;
    }
    // Asked once, with what it is and its size.
    QString asked = question.arg(offer.cef, browserDownloadSize(offer.size));
    if (!why.isEmpty()) {
      asked = why + QStringLiteral("\n\n") + asked;
    }
    if (sheetQuestion(this, title, asked) != QMessageBox::Yes) {
      qInfo().noquote() << QStringLiteral("Component from Web: the download of the web browser component was declined");
      download->deleteLater();
      return;
    }
    downloadBrowserPackage(this, download, manifest, source, offer, QString(), title,
                           [this, title, then](const std::optional<BrowserComponentInfo>& component,
                                               const QString& problem) {
      if (component) {
        then(*component);
      } else if (!problem.isEmpty()) {
        sheetWarning(this, title, problem);
      }
    });
  });
  download->fetchManifest(source.manifestUrl);
}

void MainWindow::replaceTutorialBrowserComponent(const BrowserComponentInfo& component, const QString& lead) {
  const QString title = tr("Tutorials");
  ComponentReplacement& replacement = componentReplacement();
  if (!replacement.installed.isEmpty()) {
    // Installed in this run already (here or in the background): the
    // module loaded is the old one until MitCad starts again.
    qInfo().noquote() << QStringLiteral("Tutorials: the web browser component %1 is installed for the next start")
                             .arg(replacement.installed);
    offerRestartForBrowserComponent(title);
    return;
  }
  if (component.fromBuild) {
    // A build's component (the tests'): never replaced by a download.
    qInfo().noquote() << QStringLiteral("Tutorials: the build's web browser component %1 is too old for tutorials")
                             .arg(QDir::toNativeSeparators(component.folder));
    sheetWarning(this, title,
                 lead + QLatin1Char(' ') +
                     tr("It is the component of this build of MitCad, which MitCad does not replace: build the "
                        "web browser component again."));
    return;
  }
  if (replacement.busy() || !m_browserDownload.isNull()) {
    sheetInformation(this, title,
                     lead + QLatin1Char(' ') +
                         tr("MitCad is checking for a newer one already. Open the tutorial again in a moment."));
    return;
  }
  const UpdateSource source = UpdateSource::fromEnvironment();
  if (source.platform.isEmpty() || source.keys.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Tutorials: no platform or release key to update the web browser component");
    sheetWarning(this, title,
                 tutorialComponentFailedMessage(
                     lead, source.platform.isEmpty()
                               ? tr("No web browser component is published for this kind of computer.")
                               : tr("This build of MitCad has no release key to verify a download with.")));
    return;
  }
  qInfo().noquote() << QStringLiteral("Tutorials: the web browser component %1 is too old; checking for a newer one")
                           .arg(component.version);
  auto* download = new BrowserComponentDownload(source.testCertificates, this);
  replacement.download = download;
  m_browserDownload = download;
  const QString installedVersion = component.version;
  connect(download, &BrowserComponentDownload::failed, this, [this, download, title, lead](const QString& message) {
    download->deleteLater();
    qWarning().noquote() << QStringLiteral("Tutorials: the newer web browser component was not had: %1")
                                .arg(logname::text(message));
    sheetWarning(this, title, tutorialComponentFailedMessage(lead, message));
  });
  connect(download, &BrowserComponentDownload::manifestFetched, this,
          [this, download, source, installedVersion, title, lead](const QByteArray& manifest) {
    QString error;
    const BrowserOffer offer = checkBrowserManifest(manifest, source.keys, source.platform, kComponentBrowserAbi,
                                                    installedVersion, &error);
    switch (tutorialComponentRecovery(offer)) {
    case TutorialComponentRecovery::Unchecked:
      download->deleteLater();
      qWarning().noquote() << QStringLiteral("Tutorials: the update manifest was refused: %1")
                                  .arg(logname::text(error));
      sheetWarning(this, title,
                   tutorialComponentFailedMessage(
                       lead, tr("The web browser component could not be checked: %1")
                                 .arg(error.isEmpty() ? tr("the update manifest is not valid") : error)));
      return;
    case TutorialComponentRecovery::NoneNewer:
      download->deleteLater();
      qInfo().noquote() << QStringLiteral("Tutorials: no newer web browser component than %1 is published")
                               .arg(installedVersion);
      sheetInformation(this, title, tutorialComponentNoneNewerMessage(lead, offer, kComponentBrowserAbi));
      return;
    case TutorialComponentRecovery::Replace:
      break;
    }
    // Asked once, with what it is and its size, as the first download is.
    if (sheetQuestion(this, title,
                      tutorialComponentReplaceQuestion(lead).arg(offer.cef, browserDownloadSize(offer.size))) !=
        QMessageBox::Yes) {
      qInfo().noquote() << QStringLiteral("Tutorials: the newer web browser component was declined");
      download->deleteLater();
      return;
    }
    downloadBrowserPackage(this, download, manifest, source, offer, installedVersion, title,
                           [this, title, lead, installedVersion](const std::optional<BrowserComponentInfo>& installed,
                                                                 const QString& problem) {
      if (!installed) {
        if (!problem.isEmpty()) {
          sheetWarning(this, title, tutorialComponentFailedMessage(lead, problem));
        }
        return;
      }
      // The one loaded stays until MitCad starts again.
      qInfo().noquote() << QStringLiteral("Tutorials: the web browser component %1 replaces %2 from the next start")
                               .arg(installed->version, installedVersion);
      offerRestartForBrowserComponent(title);
    });
  });
  download->fetchManifest(source.manifestUrl);
}

void MainWindow::offerRestartForBrowserComponent(const QString& title) {
  if (sheetQuestion(this, title, tutorialComponentInstalledQuestion()) == QMessageBox::Yes) {
    qInfo().noquote() << QStringLiteral("Tutorials: MitCad restarts for the newer web browser component");
    restartApplication();
  }
}

void MainWindow::updateBrowserComponent(const BrowserComponentInfo& component) {
  // Once a run: a newer package of this MitCad's interface is downloaded,
  // verified and installed beside the one in use, which this run keeps;
  // MitCad uses it from its next start. Not beside the replacement
  // Tutorials started (mitcad#2842), nor after one was installed.
  static bool checked = false;
  ComponentReplacement& replacement = componentReplacement();
  if (checked || replacement.busy() || !replacement.installed.isEmpty()) {
    return;
  }
  checked = true;
  const UpdateSource source = UpdateSource::fromEnvironment();
  if (source.platform.isEmpty() || source.keys.isEmpty()) {
    return;
  }
  auto* download = new BrowserComponentDownload(source.testCertificates, this);
  replacement.download = download;
  connect(download, &BrowserComponentDownload::failed, download, &QObject::deleteLater);
  const QString installedVersion = component.version;
  connect(download, &BrowserComponentDownload::manifestFetched, this,
          [this, download, source, installedVersion](const QByteArray& manifest) {
    QString error;
    const BrowserOffer offer = checkBrowserManifest(manifest, source.keys, source.platform, kComponentBrowserAbi,
                                                    installedVersion, &error);
    if (offer.status != BrowserOffer::Status::Available || offer.expired) {
      qInfo().noquote() << QStringLiteral("Component from Web: the web browser component %1 is current%2")
                               .arg(installedVersion,
                                    error.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(logname::text(error)));
      download->deleteLater();
      return;
    }
    const QString root = browserComponentsRoot();
    const QString zip = QDir(root).filePath(offer.version + QStringLiteral(".download.zip"));
    connect(download, &BrowserComponentDownload::downloaded, this,
            [this, download, manifest, source, offer, installedVersion](const QString& path) {
      // On the thread pool: the user works on meanwhile, in the Move/Copy
      // of the part just inserted (mitcad#6292).
      installDownloadedPackage(manifest, source, offer, path, installedVersion,
                               [window = QPointer<MainWindow>(this),
                                download = QPointer<QObject>(download)](const BrowserInstall& install) {
        if (download) {
          download->deleteLater();
        }
        if (!install.component) {
          qWarning().noquote()
              << QStringLiteral("Component from Web: the update of the web browser component failed: %1")
                     .arg(logname::text(install.error));
          return;
        }
        if (window) {
          window->showStatus(tr("The web browser component was updated; MitCad uses it from its next start."),
                             NoticeLevel::Information);
        }
      });
    });
    download->download(offer.url, zip, offer.size);
  });
  download->fetchManifest(source.manifestUrl);
}

namespace {

// Whether an occurrence is grounded, by its uid at any level of the
// `components` query's answer.
bool webOccurrenceGrounded(const QJsonArray& level, const QString& uid) {
  for (const QJsonValue& value : level) {
    const QJsonObject placed = value.toObject();
    if (placed.value(QStringLiteral("uid")).toString() == uid) {
      return placed.value(QStringLiteral("grounded")).toBool();
    }
    if (webOccurrenceGrounded(placed.value(QStringLiteral("children")).toArray(), uid)) {
      return true;
    }
  }
  return false;
}

} // namespace

bool MainWindow::insertWebDownload(const QString& path, QString* error) {
  const QString file = QFileInfo(path).fileName();
  // From Idle, or beside a command that changes nothing in the design
  // (importWebDownload's gate, mitcad#2281).
  if (!canChangeModel()) {
    *error = changeBlockedReason();
    return false;
  }
  // Move waits while a file comes in (startWebDownloadMove), and starts
  // from the event loop after it, on this file or the last one brought in.
  m_webImporting = true;
  const auto moveAfter = qScopeGuard([this] {
    m_webImporting = false;
    if (m_webMovePending) {
      afterEventWhenReadable(*this, this, [this] { startWebDownloadMove(); });
    }
  });
  leaveStartPage();
  // An earlier download that was the base and gets no Move (Move starts on
  // the last one brought in): grounded where it came in, before this one
  // (mitcad#5831).
  groundWebBase();
  const QString fileName = webComponentName(file);
  const QString partNumber = webPartNumber(fileName);
  const QJsonObject before = queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  // A name the design has already gets the next free number (mitcad#6698:
  // a second download of a bearing was refused its name, with an error in
  // the message band, and came in as Component2).
  QStringList taken;
  for (const QJsonValue& value : before.value(QStringLiteral("components")).toArray()) {
    taken << value.toObject().value(QStringLiteral("name")).toString();
  }
  const QString name = webFreeComponentName(fileName, taken);
  const QString absolute = QFileInfo(path).absoluteFilePath();
  beforeCountedSteps();
  const int depth = undoDepth();
  // Hidden parents the insert shows (mitcad#1995) and the isolation it
  // joins (mitcad#4050), said again with Move.
  m_shownParentsNote.clear();
  QJsonObject made;
  qsizetype bodies = 0;
  if (fileKind(path) == FileKind::Design) {
    // A copy, as Insert Component makes one: the design keeps it when the
    // downloaded file is gone.
    QJsonObject command = cmd("insert_component", {{QStringLiteral("path"), absolute},
                                                   {QStringLiteral("link"), false},
                                                   {QStringLiteral("name"), name}});
    if (m_webMountNext) {
      // For Mount Component (mitcad#4533): no planes and points shown.
      command.insert(QStringLiteral("show_origins"), false);
    }
    if (!runModelCommand(command, &made)) {
      *error = m_lastError;
      return false;
    }
    bodies = made.value(QStringLiteral("bodies")).toArray().size();
  } else {
    // A new component of the active one holding the file's bodies (a STEP
    // assembly's parts as components inside it), as Import reads the file.
    const QString active = before.value(QStringLiteral("active")).toString();
    if (!runModelCommand(name.isEmpty() ? cmd("create_component")
                                        : cmd("create_component", {{QStringLiteral("name"), name}}),
                         &made)) {
      *error = m_lastError;
      return false;
    }
    // Straight into the component just made, not into one more of its own
    // (import_file's `wrap`, mitcad#1629).
    QJsonObject command =
        cmd("import_file", {{QStringLiteral("path"), absolute}, {QStringLiteral("wrap"), false}});
    if (fileKind(path) == FileKind::Mesh) {
      command.insert(QStringLiteral("unit_mm"), 1.0);
    }
    QJsonObject imported;
    const bool ok = runModelCommand(command, &imported);
    const QString importError = m_lastError;
    if (!active.isEmpty()) {
      runModelCommand(cmd("activate_component", {{QStringLiteral("component"), active}}));
    }
    if (!ok) {
      takeBack(undoSteps(depth));
      refreshScene();
      *error = importError;
      return false;
    }
    bodies = imported.value(QStringLiteral("bodies")).toArray().size();
  }
  const QString component = made.value(QStringLiteral("component")).toString();
  const QString occurrence = made.value(QStringLiteral("occurrence")).toString();
  const QString shownName = made.value(QStringLiteral("name")).toString();
  QString storedNumber;
  if (!partNumber.isEmpty()) {
    QJsonObject set;
    if (runModelCommand(cmd("set_property", {{QStringLiteral("owner"), component},
                                             {QStringLiteral("set"), QStringLiteral("Identity")},
                                             {QStringLiteral("key"), QStringLiteral("Part number")},
                                             {QStringLiteral("type"), QStringLiteral("text")},
                                             {QStringLiteral("value"), partNumber}}),
                        &set)) {
      storedNumber = set.value(QStringLiteral("value")).toString();
    }
  }
  if (undoDepth() > depth + 1) {
    runModelCommand(cmd("merge_undo", {{QStringLiteral("depth"), depth},
                                       {QStringLiteral("label"), tr("Insert %1").arg(file)}}));
  }
  qInfo().noquote() << QStringLiteral("Component from Web: inserted %1 as component %2 (%3, occurrence %4, %5 body(ies)), "
                                      "part number %6")
                           .arg(logname::file(file), shownName, component, occurrence)
                           .arg(bodies)
                           .arg(storedNumber.isEmpty() ? QStringLiteral("none") : storedNumber);
  // For Mount Component the view stays: the component comes to its middle
  // (arriveForMount, mitcad#4533).
  if (!m_webMountNext) {
    m_viewer->fitAll();
  }
  // Placed with Move, started from the event loop (mitcad#1839): a zip's
  // Import brings in its checked files one after another (as do the files
  // that waited for a command, mitcad#2281), and Move, a command itself,
  // would make the next one wait; so Move waits until the last is in and
  // then starts once, on it.
  m_webMoveComponent = component;
  m_webMoveOccurrence = occurrence;
  m_webMoveName = shownName;
  m_webMoveNote = m_shownParentsNote;
  // The insert's undo step, which its placement joins (mitcad#5477).
  m_webMoveDepth = depth;
  m_webMoveLabel = tr("Insert %1").arg(file);
  m_webMovePending = true;
  // Its component's first occurrence (mitcad#5831): grounded as the base
  // once Move has placed it (groundWebBase), so that the placement still
  // joins the insert's step. Not one placed by Mount Component's joint.
  if (made.value(QStringLiteral("first")).toBool() && !m_webMountNext && !occurrence.isEmpty()) {
    // The preference Ground first component has grounded it already when it
    // is on (mitcad#6175): freed for Move then (freeWebBase).
    const bool grounded = webOccurrenceGrounded(queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                                    .value(QStringLiteral("occurrences"))
                                                    .toArray(),
                                                occurrence);
    m_webBase = WebBase{occurrence, m_webMoveLabel, depth, designId(), grounded};
    qInfo().noquote() << QStringLiteral("Component from Web: %1 is the first occurrence; %2")
                             .arg(shownName, grounded ? QStringLiteral("grounded by the preference")
                                                      : QStringLiteral("grounded once placed"));
  }
  return true;
}

namespace {

// An occurrence's transform in the `components` query's answer, found by its
// uid at any level; empty when it is not there.
QJsonArray webOccurrenceTransform(const QJsonArray& level, const QString& uid) {
  for (const QJsonValue& value : level) {
    const QJsonObject placed = value.toObject();
    if (placed.value(QStringLiteral("uid")).toString() == uid) {
      return placed.value(QStringLiteral("transform")).toArray();
    }
    const QJsonArray inside = webOccurrenceTransform(placed.value(QStringLiteral("children")).toArray(), uid);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return {};
}

// An occurrence's Browser name (Base:1), by its uid at any level; empty when
// it is not there.
QString webOccurrenceName(const QJsonArray& level, const QString& uid) {
  for (const QJsonValue& value : level) {
    const QJsonObject placed = value.toObject();
    if (placed.value(QStringLiteral("uid")).toString() == uid) {
      return placed.value(QStringLiteral("name")).toString();
    }
    const QString inside = webOccurrenceName(placed.value(QStringLiteral("children")).toArray(), uid);
    if (!inside.isEmpty()) {
      return inside;
    }
  }
  return {};
}

} // namespace

void MainWindow::groundWebBase() {
  if (!m_webBase) {
    return;
  }
  const WebBase base = *std::exchange(m_webBase, std::nullopt);
  if (base.design != designId()) {
    qInfo().noquote() << QStringLiteral("Component from Web: %1 not grounded as the base: the design changed")
                             .arg(base.occurrence);
    return;
  }
  QJsonArray occurrences;
  try {
    occurrences =
        queryObject({{QStringLiteral("query"), QStringLiteral("components")}}).value(QStringLiteral("occurrences")).toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Component from Web: the base not grounded: %1")
                                .arg(logname::text(errorText(e)));
    return;
  }
  // Taken back meanwhile (an undo), or grounded or freed by hand since:
  // nothing to do.
  const QString name = webOccurrenceName(occurrences, base.occurrence);
  const bool grounded = webOccurrenceGrounded(occurrences, base.occurrence);
  if (name.isEmpty() || grounded != base.grounded) {
    qInfo().noquote() << QStringLiteral("Component from Web: %1 not grounded as the base: no longer in the design, or "
                                        "grounded or freed by hand")
                             .arg(base.occurrence);
    return;
  }
  // Grounded by the preference with its insert, and not freed for a Move
  // (mitcad#6175): only said.
  if (grounded) {
    showGroundedBase({{QStringLiteral("occurrence"), base.occurrence}, {QStringLiteral("name"), name}});
    return;
  }
  const int depth = undoDepth();
  if (!runModelCommand(cmd("ground_occurrence", {{QStringLiteral("occurrence"), base.occurrence},
                                                 {QStringLiteral("grounded"), true}}))) {
    qInfo().noquote() << QStringLiteral("Component from Web: %1 not grounded as the base: %2")
                             .arg(base.occurrence, logname::text(m_lastError));
    return;
  }
  // One undo step with the insert (and the placement folded into it) while
  // that is the step right before; a Move kept in the timeline stays a step
  // of its own, and so does the grounding then.
  if (base.insertDepth >= 0 && depth == base.insertDepth + 1 && undoDepth() > depth) {
    runModelCommand(cmd("merge_undo", {{QStringLiteral("depth"), base.insertDepth},
                                       {QStringLiteral("label"), base.label}}));
  }
  showGroundedBase({{QStringLiteral("occurrence"), base.occurrence}, {QStringLiteral("name"), name}});
}

void MainWindow::freeWebBase() {
  if (!m_webBase || !m_webBase->grounded || m_webBase->occurrence != m_webMoveOccurrence ||
      m_webBase->design != designId()) {
    return;
  }
  // Only while the insert is the step right before, which takes this in;
  // otherwise it stays grounded and its Move stays in the timeline.
  const int depth = undoDepth();
  if (m_webBase->insertDepth < 0 || depth != m_webBase->insertDepth + 1) {
    return;
  }
  if (!runModelCommand(cmd("ground_occurrence", {{QStringLiteral("occurrence"), m_webBase->occurrence},
                                                 {QStringLiteral("grounded"), false}}))) {
    qInfo().noquote() << QStringLiteral("Component from Web: %1 not freed for Move: %2")
                             .arg(m_webBase->occurrence, logname::text(m_lastError));
    return;
  }
  if (undoDepth() > depth) {
    runModelCommand(cmd("merge_undo", {{QStringLiteral("depth"), m_webBase->insertDepth},
                                       {QStringLiteral("label"), m_webBase->label}}));
  }
  m_webBase->grounded = false;
}

QStringList MainWindow::webTimelineFeatures() const {
  QStringList uids;
  const QJsonArray features =
      queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}}).value(QStringLiteral("features")).toArray();
  for (const QJsonValue& value : features) {
    uids << value.toObject().value(QStringLiteral("uid")).toString();
  }
  return uids;
}

void MainWindow::placeWebDownload(const WebPlacement& placement) {
  const QString& name = placement.name;
  // The step Move/Copy's OK added: one feature, a move_occurrence of the
  // new occurrence alone (not of bodies, nor of further components picked
  // in the panel); anything else stays as Move/Copy made it.
  QStringList added;
  for (const QString& uid : webTimelineFeatures()) {
    if (!placement.featuresBefore.contains(uid)) {
      added << uid;
    }
  }
  QJsonObject def;
  if (added.size() == 1) {
    def = queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), added.first()}})
              .value(QStringLiteral("def"))
              .toObject();
  }
  const QJsonArray moved = def.value(QStringLiteral("occurrences")).toArray();
  if (undoDepth() != placement.startDepth + 1 || added.size() != 1 ||
      def.value(QStringLiteral("type")).toString() != QStringLiteral("move_occurrence") || moved.size() != 1 ||
      moved.first().toString() != placement.occurrence) {
    qInfo().noquote() << QStringLiteral("Component from Web: the Move of %1 stays in the timeline: it is not a move "
                                        "of the new component alone")
                             .arg(name);
    return;
  }
  // Where Move/Copy put it.
  const QJsonArray occurrences = queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                                     .value(QStringLiteral("occurrences"))
                                     .toArray();
  const QJsonArray transform = webOccurrenceTransform(occurrences, placement.occurrence);
  if (transform.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Component from Web: the Move of %1 stays in the timeline: its placement "
                                        "was not found")
                             .arg(name);
    return;
  }
  // A grounded occurrence keeps its Move (set_occurrence_transform refuses
  // it): the user's placement is not lost.
  if (webOccurrenceGrounded(occurrences, placement.occurrence)) {
    qInfo().noquote()
        << QStringLiteral("Component from Web: the Move of %1 stays in the timeline: it is grounded").arg(name);
    return;
  }
  // The Move taken back and the placement set instead, as Paste does
  // (BrowserController::paste); kept for Redo, which brings it back below
  // when the placement is refused.
  if (!runModelCommand(cmd("undo"))) {
    qInfo().noquote() << QStringLiteral("Component from Web: the Move of %1 stays in the timeline: %2")
                             .arg(name, logname::text(m_lastError));
    return;
  }
  if (!runModelCommand(cmd("set_occurrence_transform", {{QStringLiteral("occurrence"), placement.occurrence},
                                                        {QStringLiteral("transform"), transform}}))) {
    // Refused (one placed by a feature before the marker, one in a rigid
    // group with a grounded one): the Move comes back.
    const QString why = m_lastError;
    runModelCommand(cmd("redo"));
    qInfo().noquote() << QStringLiteral("Component from Web: the Move of %1 stays in the timeline: %2")
                             .arg(name, logname::text(why));
    return;
  }
  // The insert and its placement one undo step, while the insert is the
  // step right before (nothing came between, e.g. an undo beside an
  // inspection Move waited for).
  if (placement.insertDepth >= 0 && placement.startDepth == placement.insertDepth + 1 &&
      undoDepth() > placement.insertDepth + 1) {
    runModelCommand(cmd("merge_undo", {{QStringLiteral("depth"), placement.insertDepth},
                                       {QStringLiteral("label"), placement.label}}));
  }
  QStringList at;
  for (const QJsonValue& row : transform) {
    at << QString::number(row.toArray().at(3).toDouble(), 'g', 6);
  }
  qInfo().noquote() << QStringLiteral("Component from Web: placed %1 at (%2)").arg(name, at.join(QStringLiteral(", ")));
}

void MainWindow::startWebDownloadMove() {
  // During a later file's import (should it turn the event loop), that
  // import's own timer starts Move after it.
  if (!m_webMovePending || m_webImporting) {
    return;
  }
  // Brought in beside an inspection (mitcad#2281): Move starts when it
  // closes (followArrivals), on the last file brought in.
  if (m_mode != Mode::Idle && arrivalGate() == ArrivalGate::Beside) {
    if (!m_webMoveWaits) {
      m_webMoveWaits = true;
      qInfo().noquote() << QStringLiteral("Component from Web: Move on %1 waits until %2 closes")
                               .arg(m_webMoveName, arrivalWaitsFor());
    }
    return;
  }
  m_webMovePending = false;
  m_webMoveWaits = false;
  // The design's window in front, the new occurrence selected.
  SelectionItem item;
  item.kind = SelectKind::Component;
  item.owner = m_webMoveComponent;
  item.occurrence = occurrencePath(
      queryObject({{QStringLiteral("query"), QStringLiteral("components")}}).value(QStringLiteral("occurrences")).toArray(),
      m_webMoveOccurrence);
  if (item.occurrence.isEmpty()) {
    // Taken back meanwhile (an undo before the inspection closed).
    qInfo().noquote() << QStringLiteral("Component from Web: Move did not start for %1: it is no longer in the design")
                             .arg(m_webMoveName);
    m_webBase.reset();
    return;
  }
  if (m_mode != Mode::Idle) {
    qInfo().noquote() << QStringLiteral("Component from Web: Move did not start for %1").arg(m_webMoveName);
    groundWebBase(); // where it came in (mitcad#5831)
    return;
  }
  QWidget* top = window();
  if (top->isMinimized()) {
    top->showNormal();
  }
  top->raise();
  top->activateWindow();
  // Opened from Mount Component (mitcad#4374): Mount Component again, on
  // the download, which then gets its mount setup in that panel.
  if (m_webMountNext) {
    m_webMountNext = false;
    m_webMoveNote.clear();
    m_webBase.reset(); // placed by the mount's joint (mitcad#5831)
    qInfo().noquote() << QStringLiteral("Component from Web: Mount Component on %1").arg(m_webMoveName);
    arriveForMount(m_webMoveComponent, m_webMoveOccurrence, item.occurrence);
    startCommand(QStringLiteral("build.mount"), {item}, nullptr);
    if (m_mode != Mode::Command) {
      endMountIsolation();
    }
    showMountIsolationHint(item.occurrence);
    return;
  }
  // A base the preference grounded is free while Move places it, as it is
  // without the preference (mitcad#6175).
  freeWebBase();
  // OK keeps where it was moved as the occurrence's own placement, joined
  // to the insert's undo step, as Paste does (mitcad#5477); Cancel leaves
  // it where the insert put it.
  WebPlacement placement;
  placement.occurrence = m_webMoveOccurrence;
  placement.name = m_webMoveName;
  placement.label = m_webMoveLabel;
  placement.insertDepth = m_webMoveDepth;
  placement.startDepth = undoDepth();
  placement.featuresBefore = webTimelineFeatures();
  startCommand(QStringLiteral("solid.move"), {item}, [this, placement](bool committed) {
    if (committed) {
      placeWebDownload(placement);
    }
    // The first occurrence grounded as the base where Move left it, or
    // where it came in after Cancel (mitcad#5831).
    groundWebBase();
  });
  if (m_mode != Mode::Command) {
    qInfo().noquote() << QStringLiteral("Component from Web: Move did not start for %1").arg(m_webMoveName);
    groundWebBase();
  } else if (!m_webMoveNote.isEmpty()) {
    // The parents the insert showed (mitcad#1995) and the isolation it
    // joined (mitcad#4050): said with Move's start,
    // and again when it closes.
    m_placementNote = m_webMoveNote;
    showHint(m_placementNote);
  }
  m_webMoveNote.clear();
}

void MainWindow::openComponentWebForMount() {
  // From the event loop: the panel that asked ends first, so that the
  // download comes in at once (a running command makes it wait).
  QTimer::singleShot(0, this, [this] {
    cancelCommands();
    m_webMountNext = true;
    qInfo().noquote() << QStringLiteral("Mount Component: Component from Web opened for a mount");
    // For tests (mitcad#6698): MITCAD_TEST_WEB_FILE stands for what the
    // browser would download.
    if (const CommandDef* test = m_registry->find(QStringLiteral("test.component_web_file")); test != nullptr) {
      test->run();
      return;
    }
    openComponentBrowser();
  });
}

QString MainWindow::insertLibraryCopyForMount() {
  // Its size and options chosen in the window: Mount Component takes the
  // part at once, no card follows (mitcad#6923).
  LibraryBrowser browser(LibrarySizes::InWindow, this);
  browser.setThreadsPreview(modeledThreadsPreview()); // mitcad#7715
  prepareModal(&browser);
  if (execDialog(&browser) != QDialog::Accepted || !browser.choice()) {
    return QString();
  }
  const LibraryChoice choice = *browser.choice();
  QJsonObject library{{QStringLiteral("id"), choice.library},
                      {QStringLiteral("url"), choice.url},
                      {QStringLiteral("rev"), choice.rev},
                      {QStringLiteral("component"), choice.component}};
  if (!choice.config.isEmpty()) {
    library.insert(QStringLiteral("config"), choice.config);
  }
  if (!choice.standard.isEmpty()) {
    library.insert(QStringLiteral("standard"), choice.standard);
  }
  // A copy: its mount setup is stored in it. No planes and points shown
  // (mitcad#4533).
  QJsonObject command = cmd("insert_component", {{QStringLiteral("library"), library},
                                                 {QStringLiteral("link"), false},
                                                 {QStringLiteral("show_origins"), false}});
  if (!choice.parameters.isEmpty()) {
    command.insert(QStringLiteral("parameters"), choice.parameters);
  }
  if (choice.modeledThreads) {
    command.insert(QStringLiteral("modeled_threads"), true); // mitcad#6716
  }
  QJsonObject made;
  if (!runModelCommand(command, &made)) {
    qInfo().noquote() << QStringLiteral("Mount Component: the library part %1 was not inserted: %2")
                             .arg(choice.component, logname::text(m_lastError));
    return QString();
  }
  const QString path = occurrencePath(
      queryObject({{QStringLiteral("query"), QStringLiteral("components")}}).value(QStringLiteral("occurrences")).toArray(),
      made.value(QStringLiteral("occurrence")).toString());
  qInfo().noquote() << QStringLiteral("Mount Component: library part %1 inserted as %2 (%3)")
                           .arg(choice.component, made.value(QStringLiteral("component")).toString(), path);
  // Its threads that stay cosmetic (mitcad#7715).
  const QString kept = keptThreadsText(made);
  if (!kept.isEmpty()) {
    showStatus(withKeptThreads(tr("Inserted %1.").arg(made.value(QStringLiteral("name")).toString()), kept),
               NoticeLevel::Warning);
  }
  if (!path.isEmpty()) {
    arriveForMount(made.value(QStringLiteral("component")).toString(), made.value(QStringLiteral("occurrence")).toString(),
                   path);
    // After the panel has taken the part as its Component and asked for its
    // Mount Face, which would replace the hint in the message band.
    QTimer::singleShot(0, this, [this, path, kept] { showMountIsolationHint(path, kept); });
  }
  return path;
}

void MainWindow::showMountIsolationHint(const QString& path, const QString& kept) {
  // Nothing isolated: a component with its mount setup, one whose isolation
  // was refused, or a panel that has ended or has its picks already.
  if (!m_mountIsolated || m_mode != Mode::Command || m_isolation.isEmpty()) {
    return;
  }
  const QJsonObject node = occurrenceNode(
      queryObject({{QStringLiteral("query"), QStringLiteral("components")}}).value(QStringLiteral("occurrences")).toArray(),
      path.section(QLatin1Char('/'), -1));
  const QString name = node.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    return;
  }
  const QString hint =
      tr("Only %1 is shown while you pick its mount face and holes. The rest of the design comes back after that.")
          .arg(name);
  if (kept.isEmpty()) {
    showHint(hint);
  } else {
    showStatus(withKeptThreads(hint, kept), NoticeLevel::Warning);
  }
}

void MainWindow::arriveForMount(const QString& component, const QString& occurrence, const QString& path) {
  // Its placed bodies' box in the design.
  const double inf = std::numeric_limits<double>::infinity();
  gp_XYZ low(inf, inf, inf);
  gp_XYZ high(-inf, -inf, -inf);
  try {
    const QJsonArray instances =
        query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("properties"), true}}).toArray();
    for (const QJsonValue& value : instances) {
      const QJsonObject instance = value.toObject();
      if (!instance.value(QStringLiteral("path")).toArray().contains(QJsonValue(occurrence))) {
        continue;
      }
      const QJsonObject box = instance.value(QStringLiteral("bbox")).toObject();
      const QJsonArray min = box.value(QStringLiteral("min")).toArray();
      const QJsonArray max = box.value(QStringLiteral("max")).toArray();
      if (min.size() != 3 || max.size() != 3) {
        continue;
      }
      for (int k = 0; k < 3; ++k) {
        low.SetCoord(k + 1, std::min(low.Coord(k + 1), min.at(k).toDouble()));
        high.SetCoord(k + 1, std::max(high.Coord(k + 1), max.at(k).toDouble()));
      }
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Mount Component: the box of %1 not known: %2")
                                .arg(component, logname::text(errorText(e)));
  }
  // Its centre to the view's middle: the move given in the coordinates of
  // the component that holds the occurrence.
  if (low.X() <= high.X()) {
    const gp_XYZ centre = (low + high) / 2.0;
    // The view's middle as it is without the view for a mount face
    // (mitcad#7326): a component brought in while another one is shown.
    const CameraState camera = m_mountViewBefore ? *m_mountViewBefore : m_viewer->pendingCamera();
    const gp_Vec move(camera.target.XYZ() - centre);
    const QJsonObject node = occurrenceNode(
        queryObject({{QStringLiteral("query"), QStringLiteral("components")}}).value(QStringLiteral("occurrences")).toArray(),
        occurrence);
    const gp_Trsf own = trsfOf(node.value(QStringLiteral("transform")).toArray());
    const gp_Trsf parent = trsfOf(node.value(QStringLiteral("world")).toArray()) * own.Inverted();
    const gp_Vec local = move.Transformed(parent.Inverted());
    // Moved, its turn kept: the whole placement as rows.
    gp_Trsf shift;
    shift.SetTranslation(local);
    const gp_Trsf placed = shift * own;
    QJsonArray rows;
    for (int r = 1; r <= 3; ++r) {
      rows.append(QJsonArray{placed.Value(r, 1), placed.Value(r, 2), placed.Value(r, 3), placed.Value(r, 4)});
    }
    const int depth = undoDepth();
    if (move.Magnitude() > 1e-9 &&
        runModelCommand(cmd("set_occurrence_transform",
                            {{QStringLiteral("occurrence"), occurrence}, {QStringLiteral("transform"), rows}}))) {
      // One undo step with its insert.
      if (depth > 0) {
        runModelCommand(cmd("merge_undo", {{QStringLiteral("depth"), depth - 1},
                                           {QStringLiteral("label"),
                                            tr("Insert %1").arg(node.value(QStringLiteral("name")).toString())}}));
      }
    }
  }
  // Isolated while it has no mount setup: its face and holes are picked
  // with nothing in the way.
  bool setup = false;
  try {
    setup = queryObject({{QStringLiteral("query"), QStringLiteral("build_mount_holes")}, {QStringLiteral("component"), component}})
                .value(QStringLiteral("setup"))
                .toBool();
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("build_mount_holes: %1").arg(logname::text(errorText(e)));
  }
  if (!setup) {
    isolateForMount(component, path);
  }
  qInfo().noquote() << QStringLiteral("Mount Component: %1 placed at the view's middle%2")
                           .arg(component, m_mountIsolated ? QStringLiteral(", isolated for its mount setup") : QString());
}

void MainWindow::endMountIsolation() {
  if (!m_mountIsolated) {
    return;
  }
  m_mountIsolated = false;
  const QString path = std::exchange(m_mountIsolatedPath, QString());
  const Selection before = std::exchange(m_mountIsolationBefore, Selection());
  const auto showAgain = [this, path, before] {
    // An isolation the component is no longer in is not the mount's: the
    // user's own meanwhile, or the design as it was before a Replace
    // Component taken back.
    const bool own = std::any_of(m_isolation.cbegin(), m_isolation.cend(),
                                 [&path](const SelectionItem& item) { return item.occurrence == path; });
    if (m_controller != nullptr && own) {
      if (before.isEmpty()) {
        m_controller->unisolate();
      } else if (before != m_isolation) {
        m_controller->isolateItems(before); // the user's own comes back
      }
    }
    qInfo().noquote() << QStringLiteral("Mount Component: the isolation for the mount setup ended");
  };
  // The panel's end (CommandDef::ended) comes while its session still
  // holds the view, and the session refuses a visibility change once it
  // has ended ("Unisolate refused", mitcad#4533: Cancel left the component
  // isolated): the isolation is ended right after, outside the session.
  if (m_mode == Mode::Command && m_session && m_session->done()) {
    QTimer::singleShot(0, this, showAgain);
    return;
  }
  showAgain();
}

} // namespace mitcad
