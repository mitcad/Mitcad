// SPDX-License-Identifier: MIT
#include <cstdio>
#include <cstring>

#include <QApplication>
#include <QStyleFactory>
#include <QCommandLineParser>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QLocale>
#include <QIcon>
#include <QImage>
#include <QMessageBox>
#include <QPalette>
#include <QScopeGuard>
#include <QScreen>
#include <QSet>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleHints>
#include <QSurfaceFormat>
#include <QThreadPool>
#include <QTimer>
#include <QUrl>
#include <QtGlobal>
#include <QtLogging>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "MainWindow.hpp"
#include "WindowManager.hpp"
#include "DocumentFrame.hpp"
#include "cloud/CloudClient.hpp"
#include "cloud/CloudLinkData.hpp"
#include "cloud/CloudLinks.hpp"
#include "cloud/LinkScheme.hpp"
#include "cloud/StartupHandover.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/CommandRegistry.hpp"
#include "OcctViewer.hpp"
#include "agent/ChatReferences.hpp"
#include "files/BoardModelFolders.hpp"
#include "files/Libraries.hpp"
#include "files/NewDesignMaterial.hpp"
#include "files/OwnDesignPresets.hpp"
#include "files/RecoveryFiles.hpp"
#include "files/RemoteTask.hpp"
#include "files/F3dImport.hpp"
#include "files/FileWorker.hpp"
#include "files/FileOpenFilter.hpp"
#include "framework/AppSettings.hpp"
#include "framework/Application.hpp"
#include "framework/AppTheme.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/DebugLog.hpp"
#include "framework/DesignSwitch.hpp"
#include "framework/AccessibilityClients.hpp"
#include "framework/HangWatchdog.hpp"
#include "framework/RibbonLabels.hpp"
#include "framework/SessionLog.hpp"
#include "framework/SessionEnd.hpp"
#include "framework/EndRecord.hpp"
#include "framework/TextFieldKeys.hpp"
#include "framework/TrialIdentity.hpp"
#include "framework/TrialIdentityFile.hpp"
#include "framework/TrialSettings.hpp"
#include "framework/ScreenChanges.hpp"
#include "framework/ShutdownSteps.hpp"
#include "framework/DesktopEntry.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/DisplayMeshes.hpp"
#include "framework/OpeningDesign.hpp"
#include "framework/DisplayPlatform.hpp"
#include "framework/GraphicsEnvironment.hpp"
#if defined(__linux__) && defined(MITCAD_OCCT_EGL)
#include "framework/GraphicsStart.hpp"
#endif
#include "framework/InterfaceSize.hpp"
#include "framework/OutsideProgram.hpp"
#include "framework/UiSizes.hpp"
#include "framework/Unfinished.hpp"
#include "framework/UnfinishedStart.hpp"
#include "framework/StartupPreferences.hpp"
#include "framework/StartupSplash.hpp"
#include "framework/StartupTimes.hpp"
#include "framework/IconSizeStyle.hpp"
#include "framework/Language.hpp"
#include "framework/Numbers.hpp"
#include "framework/ProcessEnd.hpp"
#include "framework/Restart.hpp"
#include "framework/TestDriver.hpp"
#include "framework/TestSync.hpp"
#include "framework/Theme.hpp"
#include "framework/TypedTextLog.hpp"
#include "platform/Gamepad.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/io/step.hpp"
#include "mitcad_bridge/lib.h"
#include "mcp/AgentFolders.hpp"
#include "mcp/LiveServer.hpp"
#include "mcp/LogNames.hpp"
#include "mcp/LogRing.hpp"
#include "platform/GpuPreference.hpp"
#include "platform/MacAccessibility.hpp"
#include "platform/MacChrome.hpp"
#include "platform/MacTestApplication.hpp"
#include "platform/PresentDiagnostics.hpp"
#include "platform/StoredSettingsMove.hpp"
#include "platform/WindowsFullScreen.hpp"
#include "platform/WindowsTheme.hpp"
#include "print/MaterialProperties.hpp"
#include "sketch/SketchPreferences.hpp"
#include "report/CrashHandler.hpp"
#include "report/ReportCenter.hpp"
#include "tutorials/TutorialSources.hpp"
#include "update/InstallationCheck.hpp"
#include "update/OpenSslConfiguration.hpp"
#ifdef Q_OS_MACOS
#include "update/UpdateInstaller.hpp"
#include "update/UpdateSettings.hpp"
#endif
#include "view/SmallCirclesPreference.hpp"
#include "view/ComponentColorsPreference.hpp"
#include "webbrowser/BrowserComponent.hpp"
#include "webbrowser/ComponentWebFiles.hpp"

namespace {

void setHeadlessTestPalette(bool dark) {
  // Offscreen has no OS appearance provider. Exercise the same widgets
  // with the application's actual light/dark colour roles instead.
  using Role = mitcad::ColorRole;
  QPalette palette(mitcad::themeColor(Role::Raised, dark));
  const std::pair<QPalette::ColorRole, Role> roles[] = {
      {QPalette::Window, Role::Surface}, {QPalette::Base, Role::Window},
      {QPalette::AlternateBase, Role::Surface}, {QPalette::Button, Role::Raised},
      {QPalette::WindowText, Role::Text}, {QPalette::Text, Role::Text},
      {QPalette::ButtonText, Role::Text}, {QPalette::ToolTipBase, Role::Raised},
      {QPalette::ToolTipText, Role::Text}, {QPalette::PlaceholderText, Role::TextSecondary},
      {QPalette::Highlight, Role::Action}, {QPalette::HighlightedText, Role::AccentText},
      {QPalette::Link, Role::Action}, {QPalette::LinkVisited, Role::Action},
      {QPalette::Accent, Role::Action}};
  for (const auto& [target, role] : roles) palette.setColor(target, mitcad::themeColor(role, dark));
  for (const QPalette::ColorRole role : {QPalette::WindowText, QPalette::Text, QPalette::ButtonText}) {
    palette.setColor(QPalette::Disabled, role, mitcad::themeColor(Role::TextHidden, dark));
  }
  QApplication::setPalette(palette);
}

// The names Qt keys the settings on, and the UI tests' own settings. Before
// the application object exists: main() reads the frontend preference
// before it makes one (mitcad#1056).
void useStoredSettings() {
  // The stored names (Mitcad/Mitcad), not the program's name MitCad: the
  // settings and the data folders are keyed on them (mitcad#822).
  QCoreApplication::setOrganizationName(mitcad::storedApplicationName());
#ifdef Q_OS_MACOS
  // macOS names the settings' domain and file after the reversed domain
  // (org.mitcad.Mitcad.plist, not com.Mitcad.Mitcad.plist). It must never
  // differ from the bundle identifier (MITCAD_BUNDLE_ID in
  // app/packaging/macos) only in case: the two would share one file and
  // lose settings (mitcad#3940). Another name or exactly the same one is
  // fine. Windows and Linux key their settings on the organization name, so
  // the domain stays unset there.
#ifdef MITCAD_3DXWARE_PREVIEW
  const QString kOrganizationDomain = QStringLiteral("3dxware-test.mitcad.org");
#else
  const QString kOrganizationDomain = QStringLiteral("mitcad.org");
#endif
  QCoreApplication::setOrganizationDomain(kOrganizationDomain);
#endif
  QCoreApplication::setApplicationName(mitcad::storedApplicationName());
  // UI tests keep their settings (shortcuts, recent files, preferences)
  // apart from the user's: an INI file in a directory of their own. Linux
  // tests can use XDG_CONFIG_HOME; on Windows the settings are otherwise in
  // the registry.
  const QString settingsDir = qEnvironmentVariable("MITCAD_SETTINGS_DIR");
  if (!settingsDir.isEmpty()) {
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, settingsDir);
    return;
  }
#if defined(Q_OS_MACOS) && !defined(MITCAD_3DXWARE_PREVIEW)
  // The settings of 0.95 and earlier, before anything reads or writes one:
  // Qt's domain of then, and the bundle's (one file with it but for case).
  const mitcad::mac::StoredSettingsMove move = mitcad::mac::moveStoredSettings(
      QStringLiteral("org.mitcad.Mitcad"),
      {QStringLiteral("fi.nocodo.Mitcad"), QStringLiteral("fi.nocodo.mitcad")});
  qInfo().noquote() << mitcad::mac::storedSettingsMoveText(move);
#endif
}

// The application, or its import worker; main ends the process with what
// this returns (framework/ProcessEnd.hpp). A start that a MitCad already
// running or still starting takes over (a link, a second start from the
// icon) returns 0 before it builds a window.
int runApplication(int argc, char* argv[]) {
#ifdef MITCAD_3DXWARE_PREVIEW
  const QDir previewData(QDir::home().filePath(QStringLiteral("Library/Application Support/") +
                                             mitcad::storedApplicationName()));
  if (!qEnvironmentVariableIsSet("MITCAD_LIBRARIES_DIR")) {
    mitcad::setOwnVariable("MITCAD_LIBRARIES_DIR",
                           QFile::encodeName(previewData.filePath(QStringLiteral("libraries"))));
  }
  if (!qEnvironmentVariableIsSet("MITCAD_PRINT_LIBRARY_DIR")) {
    mitcad::setOwnVariable("MITCAD_PRINT_LIBRARY_DIR",
                           QFile::encodeName(previewData.filePath(QStringLiteral("print-library"))));
  }
  mitcad::setOwnVariable("MITCAD_NO_UPDATE_CHECK", "1");
#endif
  // Crash reports (mitcad#62), in the application and its import worker.
  const bool importWorker = mitcad::isImportWorker(argc, argv);
  const QString version = mitcad::runningVersion(MITCAD_VERSION);
  mitcad::crash::install(importWorker ? "import-worker" : "app", version.toUtf8().constData());
  // An .f3d, .FCStd, .ipt or .iam import in a process of its own, without
  // windows (U6).
  if (importWorker) {
    if (mitcad::crash::testCrashRequested("import-worker")) {
      // For tests: a crash where OCCT's handlers are installed, outside an
      // operation of theirs, as an import's could be.
      mitcad::geometry::catch_occt_crashes();
      mitcad::crash::crashNow();
    }
    if (const char* end = mitcad::crash::testEndRequested("import-worker")) {
      mitcad::crash::endNow(end);
    }
    mitcad::ReportCenter::notePanics();
    // No import with OCCT DLLs of another build (mitcad#1454); the
    // application that started the worker has said so already.
    if (const std::string problem = mitcad::installation::mixedInstallationProblem(MITCAD_VERSION);
        !problem.empty()) {
      std::fprintf(stderr, "%s\n", problem.c_str());
      return 3;
    }
    return mitcad::runImportWorker(argc, argv);
  }
  // Where the start's time goes, up to the first window (mitcad#8097).
  mitcad::StartupTimes startupTimes;
  // OCCT's crash handlers on the UI thread too (on Windows they are per
  // thread; the model worker installs its own): Section Analysis clips the
  // bodies shown and measures sections here, and a crash inside OCCT in
  // such an operation is its error (mitcad#392). Any other crash goes to
  // the crash report installed above.
  mitcad::geometry::catch_occt_crashes();
  // A model command that would run the application out of memory (one
  // boolean of many large spheres took gigabytes) stops with an error that
  // says so, the document as it was, instead of the system ending the
  // application with the unsaved work: the user's commands and the live
  // MCP server's (mitcad#1480). import_file (STEP, IGES, BRep, STL, OBJ)
  // is a model command and runs under it too: a STEP or IGES transfer
  // stops inside, with an error that says the file needs more memory than
  // the system has left (mitcad#2032). The bridge's own imports (.f3d,
  // .ipt, IFC, ...) and Locate Missing File have a guard of their own in
  // every process, the import process above too (mitcad#6464).
  mitcad::guard_command_memory(0.0);
  // The figures of each refusal go to the log (mitcad#7468).
  mitcad::set_memory_refusal_log(
      [](const std::string& line) { qWarning().noquote() << QString::fromStdString(line); });

#ifdef __linux__
  // Qt's platform plugin (mitcad#2031, framework/DisplayPlatform.hpp):
  // Wayland in a Wayland session, with X11 as Qt's fallback, X11 elsewhere;
  // on X11 Qt's EGL integration, as OCCT draws through EGL. An OCCT built
  // for GLX keeps X11 everywhere. The user's QT_QPA_PLATFORM wins.
#ifdef MITCAD_OCCT_EGL
  constexpr bool occtUsesEgl = true;
#else
  constexpr bool occtUsesEgl = false;
#endif
  const mitcad::DisplayPlatformChoice displayPlatform =
      mitcad::chooseDisplayPlatform(mitcad::displayEnvironment(), occtUsesEgl);
  mitcad::applyDisplayPlatform(displayPlatform);
  // The AppImage bundles no GTK, so Qt's gtk3 theme, which a GNOME desktop
  // would get its dark or light scheme from, is not there and Qt's own
  // falls back to light: the desktop portal's theme follows the scheme.
  if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORMTHEME") && !qEnvironmentVariableIsEmpty("APPIMAGE")) {
    mitcad::setOwnVariable("QT_QPA_PLATFORMTHEME", "xdgdesktopportal");
  }
#endif
#ifdef _WIN32
  // OCCT calls opengl32.dll directly, so Qt must use it too. Without a GPU
  // it can recognise (e.g. in a VM) Qt would switch to its own software
  // renderer, opengl32sw.dll, whose contexts OCCT cannot use. Which GPU
  // opengl32.dll draws on with two of them: the executable's exports in
  // platform/windows/HighPerformanceGpu.cpp (mitcad#2743), set below before
  // the application object makes the first context (mitcad#2874).
  QCoreApplication::setAttribute(Qt::AA_UseDesktopOpenGL);
#endif
  // A document viewport can move between top-level frames. Qt otherwise
  // destroys its QOpenGLWidget context during that move, invalidating the
  // OCCT shader/mesh resources retained by the same document viewer.
  // Global sharing keeps that exact context alive across reparenting.
  QCoreApplication::setAttribute(Qt::AA_ShareOpenGLContexts);
  // The global share context and every viewport/compositor must use the
  // same existing platform format, selected before QApplication creates it.
  QSurfaceFormat::setDefaultFormat(mitcad::viewportSurfaceFormat());

  useStoredSettings();
  if (mitcad::trialIdentity()) {
    // A trial's first start takes the release's preferences, once
    // (mitcad#5973); from then on each keeps its own.
    mitcad::takeReleasePreferences();
  }
  {
    // Ctrl+Tab's order for a profile without the setting (mitcad#4515),
    // before anything else writes one: recently used for a new profile, tab
    // order for one of an earlier version; a stored choice is kept.
    QSettings settings;
    qInfo().noquote() << QStringLiteral("Ctrl+Tab switches: %1").arg(mitcad::settleDesignSwitchOrder(settings));
  }
  // The tutorials' progress of 0.95 and earlier, before a window reads any.
  if (const int kept = mitcad::keepEarlierTutorialProgress(mitcad::tutorialsDirectory()); kept > 0) {
    qInfo().noquote() << QStringLiteral("Tutorials: earlier progress kept for %1 tutorial(s)").arg(kept);
  }
#ifdef _WIN32
  // The dedicated GPU only where it can help (mitcad#2874,
  // platform/GpuPreference.hpp): before the application object, whose
  // shared OpenGL context is the first, and after the settings' names (an
  // earlier request that did not move the 3D view is remembered there).
  // The lines go to the log after "Interface size:".
  const QStringList gpuLog = mitcad::requestWindowsGpu();
#endif
  // Preferences › Display › Interface size (mitcad#1495): Qt's scale factor
  // for the whole UI, before the application object reads it.
  const mitcad::InterfaceScale interfaceScale = mitcad::applyInterfaceSize();
  // The frontend (mitcad#1056): Qt by default, also in a build with the
  // AppKit frontend; Settings › Appearance's native macOS interface chooses
  // AppKit for the next starts, and --ui=native|qt for one run. --chrome
  // chooses a Qt layout, so Qt too. The start-up's Frontend: line says
  // which decided.
  QString frontendSource = QStringLiteral("default");
#ifdef MITCAD_MACOS_NATIVE_UI
  bool nativeUiRequested = mitcad::nativeUiPreference();
  if (nativeUiRequested) {
    frontendSource = QStringLiteral("preference");
  }
  // Keep Qt's application delegate and activation handling while the shell
  // owns the menu bar. Plugin mode would suppress that delegate entirely.
  // The full parser below validates these options.
  bool uiGiven = false;
  bool chromeGiven = false;
  for (int index = 1; index < argc; ++index) {
    const QString argument = QString::fromLocal8Bit(argv[index]);
    if (argument.startsWith(QStringLiteral("--ui="))) {
      uiGiven = true;
      nativeUiRequested = argument.mid(5) == QStringLiteral("native");
    } else if (argument == QStringLiteral("--ui") && index + 1 < argc) {
      uiGiven = true;
      nativeUiRequested = QString::fromLocal8Bit(argv[++index]) == QStringLiteral("native");
    } else if (argument.startsWith(QStringLiteral("--chrome"))) {
      chromeGiven = true;
    }
  }
  if (!uiGiven && chromeGiven && nativeUiRequested) {
    nativeUiRequested = false;
    frontendSource = QStringLiteral("--chrome");
  }
  QCoreApplication::setAttribute(Qt::AA_DontUseNativeMenuBar, nativeUiRequested);
#else
  bool nativeUiRequested = false;
#endif
  if (qEnvironmentVariableIntValue("MITCAD_TEST_HEADLESS") != 0 &&
      !mitcad::headlessUiTest()) {
    qCritical("MITCAD_TEST_HEADLESS requires a Qt offscreen UI script");
    return 2;
  }
  if (mitcad::headlessUiTest()) {
    QCoreApplication::setAttribute(Qt::AA_DontUseNativeMenuBar);
    QString error;
    if (!mitcad::mac::prepareHeadlessTestApplication(error)) {
      qCritical().noquote() << mitcad::logname::text(error);
      return 2;
    }
  }
#if defined(__linux__) && defined(MITCAD_OCCT_EGL)
  // The command line as given, for a start again on another platform
  // (mitcad#2292): the application object takes Qt's own arguments out.
  const std::vector<std::string> originalArguments(argv, argv + argc);
#endif
  startupTimes.mark(QStringLiteral("before QApplication"));
  // Its notify() drops an event whose handler read the model while a job
  // computes it, instead of ending the application (mitcad#1360).
  mitcad::Application app(argc, argv);
  startupTimes.mark(QStringLiteral("QApplication"));
  // A run that kept its document windows (native Wayland with NVIDIA's EGL,
  // mitcad#4344) ends here, after every later local (the window manager,
  // the session log's clean end) and before the application object
  // destroys the kept windows' native windows (framework/DisplayPlatform.hpp).
  struct KeptWindowsEnd {
    std::optional<int> status; // set once the event loop returned
    KeptWindowsEnd() = default;
    KeptWindowsEnd(const KeptWindowsEnd&) = delete;
    KeptWindowsEnd& operator=(const KeptWindowsEnd&) = delete;
    ~KeptWindowsEnd() {
      if (status) {
        // The owner files of the designs just closed are removed on a
        // worker (mitcad#5170), which the application object's end waits
        // for; a kept run never gets there.
        mitcad::FileWorker::finishLocks(5000);
        mitcad::endWithKeptDocumentWindows(*status);
      }
    }
  } keptWindowsEnd;
  // An error no handler caught (mitcad#4281) is shown in the design window
  // it came from, else in the active one, instead of ending MitCad.
  mitcad::Application::setErrorShown([](QObject* receiver, const QString& message) {
    const auto designWindow = [](QObject* object) -> mitcad::MainWindow* {
      for (; object != nullptr; object = object->parent()) {
        if (auto* window = qobject_cast<mitcad::MainWindow*>(object)) {
          return window;
        }
      }
      return nullptr;
    };
    mitcad::MainWindow* window = designWindow(receiver);
    if (QWidget* active = QApplication::activeWindow(); window == nullptr && active != nullptr) {
      window = designWindow(active);
      if (window == nullptr) {
        window = active->findChild<mitcad::MainWindow*>();
      }
    }
    if (window == nullptr) {
      for (QWidget* widget : QApplication::topLevelWidgets()) {
        window = qobject_cast<mitcad::MainWindow*>(widget);
        if (window != nullptr) {
          break;
        }
      }
    }
    if (window != nullptr) {
      window->showError(message);
    }
  });
#ifdef MITCAD_MACOS_SHARED_QT_UI
  // The shared Qt presentation (experiment/macos-shared-qt-ui): Qt's portable
  // style, the one Linux uses, instead of Qt's macOS style. It is the only
  // built-in key that is neither "macOS" nor "Windows".
  for (const QString& key : QStyleFactory::keys()) {
    if (key.compare(QStringLiteral("macOS"), Qt::CaseInsensitive) != 0 &&
        key.compare(QStringLiteral("Windows"), Qt::CaseInsensitive) != 0) {
      QApplication::setStyle(key);
      break;
    }
  }
#endif
  if (mitcad::headlessUiTest()) {
    QString error;
    if (!mitcad::mac::headlessTestApplicationIsolated(error)) {
      qCritical().noquote() << mitcad::logname::text(error);
      return 2;
    }
    qInfo("Headless UI test: Qt offscreen; no viewport");
  }
  // The window draws with OpenGL (mitcad#2292, framework/GraphicsStart.hpp):
  // checked before any window, as a window holding the 3D view whose
  // context or surface fails stays black, panels and all. The format that
  // works becomes the viewport's; where none does, MitCad starts again in
  // this process on the next platform (X11 with GLX after X11 with EGL, the
  // 3D view in its own EGL context; native Wayland last, in a Wayland
  // session). The lines go to the log after "Display platform:".
  QStringList graphicsLog;
#if defined(__linux__) && defined(MITCAD_OCCT_EGL)
  if (!mitcad::headlessUiTest() && (QGuiApplication::platformName() == QLatin1String("xcb") ||
                                    QGuiApplication::platformName() == QLatin1String("wayland"))) {
    const QString earlier = mitcad::graphicsStartFailure();
    const int restarts = qEnvironmentVariableIntValue(mitcad::kGraphicsRestartsVariable);
    if (!earlier.isEmpty()) {
      graphicsLog << QStringLiteral("Graphics check: started again after: %1").arg(earlier);
    }
    // Tests only: the first start's EGL contexts fail the check; with
    // start-view the 3D view's own EGL context fails in every start too.
    const bool forceViewFailure = mitcad::viewEglTestFailure();
    const bool forceFailure =
        restarts == 0 && (qEnvironmentVariable("MITCAD_TEST_GL_FAILURE") == QLatin1String("start") || forceViewFailure);
    const mitcad::GraphicsStart graphics = mitcad::startGraphics(
        {mitcad::viewportSurfaceFormat(), mitcad::viewportFallbackSurfaceFormat()}, forceFailure, forceViewFailure);
    graphicsLog << graphics.log;
    if (graphics.format) {
      mitcad::useViewportSurfaceFormat(*graphics.format);
      // The window on Mesa's software renderer while a graphics card has an
      // EGL device (mitcad#8086, GitHub mitcad/Mitcad#2133): once more on X11
      // with GLX, the 3D view in its own EGL context on the card. Only with a
      // start left after it, for the way back where GLX fails.
      QStringList tried = qEnvironmentVariable(mitcad::kGraphicsTriedVariable)
                              .split(QLatin1Char(','), Qt::SkipEmptyParts);
      const QString cardKey = QString::fromLatin1(mitcad::kGraphicsCardTried);
      mitcad::GraphicsCardStart card;
      card.windowRenderer = graphics.windowRenderer;
      card.alwaysSoftware = qEnvironmentVariable("LIBGL_ALWAYS_SOFTWARE");
      card.eglVendorFiles = qEnvironmentVariable("__EGL_VENDOR_LIBRARY_FILENAMES");
      card.xcbGlIntegration = displayPlatform.environmentXcbGlIntegration;
      card.tried = tried.contains(cardKey) || restarts + 1 >= mitcad::kGraphicsRestartLimit;
      const QString found = mitcad::graphicsCardFound(card, *graphics.format, graphicsLog);
      if (!found.isEmpty()) {
        const mitcad::GraphicsFallback glx = mitcad::graphicsCardFallback();
        tried << cardKey;
        // As below: this start's lines on stderr, the next one logs the note.
        for (const QString& line : std::as_const(graphicsLog)) {
          qWarning().noquote() << line;
        }
        qWarning().noquote() << QStringLiteral("Graphics check: starting again on %1").arg(glx.description);
        const QString error = mitcad::startAgainWithGraphicsFallback(
            originalArguments, glx, mitcad::graphicsFallbackNote(earlier, found, glx), restarts, tried);
        graphicsLog << QStringLiteral("Graphics check: could not start again: %1").arg(error);
      }
    } else {
      // X11 with GLX after X11 with EGL, as 0.69 drew the window, the 3D
      // view through its own EGL context: the reported black windows
      // (NVIDIA's driver under XWayland) had no EGL surface for their X11
      // window. Native Wayland (opt-in, mitcad#2031) only after both.
      const QString integration = qEnvironmentVariable("QT_XCB_GL_INTEGRATION");
      QStringList tried = qEnvironmentVariable(mitcad::kGraphicsTriedVariable)
                              .split(QLatin1Char(','), Qt::SkipEmptyParts);
      const std::optional<mitcad::GraphicsFallback> fallback =
          mitcad::graphicsFallback(QGuiApplication::platformName(), integration,
                                   !qEnvironmentVariableIsEmpty("WAYLAND_DISPLAY"), tried);
      if (fallback && restarts < mitcad::kGraphicsRestartLimit) {
        tried << mitcad::graphicsOption(QGuiApplication::platformName(), integration);
        // This start's lines on stderr; the next start logs the note.
        for (const QString& line : std::as_const(graphicsLog)) {
          qWarning().noquote() << line;
        }
        qWarning().noquote() << QStringLiteral("Graphics check: starting again on %1").arg(fallback->description);
        const QString error = mitcad::startAgainWithGraphicsFallback(
            originalArguments, *fallback, mitcad::graphicsFallbackNote(earlier, graphics.failure, *fallback),
            restarts, tried);
        graphicsLog << QStringLiteral("Graphics check: could not start again: %1").arg(error);
      } else {
        graphicsLog << QStringLiteral("Graphics check: no other platform to start on (%1)").arg(graphics.failure);
      }
    }
  }
#endif
  startupTimes.mark(QStringLiteral("graphics check"));
  // UI tests' sync key (MITCAD_TEST_SYNC), before the window's timers exist.
  mitcad::TestSync::installIfRequested();
  // The double-click interval of a UI test that waits longer than it, or
  // whose next click must come within it (MITCAD_TEST_DOUBLE_CLICK_MS,
  // mitcad#6063), before a widget reads it.
  if (const int interval = qEnvironmentVariableIntValue("MITCAD_TEST_DOUBLE_CLICK_MS"); interval > 0) {
    QApplication::setDoubleClickInterval(interval);
    qInfo().noquote() << QStringLiteral("Double-click interval: %1 ms").arg(QApplication::doubleClickInterval());
  }
  // AltGr's characters are typed into the focused text field and run no
  // shortcut (mitcad#5457). Before the key logs below: a filter installed
  // later sees each key first.
  mitcad::installTextFieldKeys();
  // What the UI tests type into text fields (MITCAD_LOG_TYPED_TEXT).
  mitcad::installTypedTextLogIfRequested();
  // The key presses the Windows UI tests post, with their modifiers
  // (MITCAD_LOG_KEYS, mitcad#271).
  mitcad::installKeyLogIfRequested();
  // What decides whether a shortcut takes a key (MITCAD_LOG_SHORTCUTS,
  // mitcad#1016).
  mitcad::installShortcutLogIfRequested();
  QApplication::setApplicationVersion(version);
  // The version MitCad Cloud's requests name (X-MitCad-App, mitcad#2354).
  mitcad::setCloudAppVersion(version);
  if (const QString trial = mitcad::trialReportLine(); !trial.isEmpty()) {
    qInfo().noquote() << trial;
  } else if (!mitcad::trialIdentityProblem().isEmpty()) {
    qWarning().noquote() << QStringLiteral("Trial identity ignored: %1")
                                .arg(mitcad::logname::text(mitcad::trialIdentityProblem()));
  }
  // A mixed installation (mitcad#1454): an update that could not replace
  // files in use left OCCT DLLs of another build beside this mitcad.exe.
  // Said once and nothing else is started: with them the first fillet can
  // corrupt the heap.
  if (const std::string problem = mitcad::installation::mixedInstallationProblem(MITCAD_VERSION);
      !problem.empty()) {
    const QString text = QString::fromStdString(problem);
    qCritical().noquote() << "Mixed installation:" << text;
    if (!mitcad::headlessUiTest()) {
      QMessageBox::critical(nullptr, QStringLiteral("MitCad"), text);
    }
    return 3;
  }
  // Every rendered size, so that the title bar and the taskbar each get the
  // one drawn for them (the small ones are simplified).
  QIcon appIcon;
  for (const int size : {16, 20, 24, 32, 40, 48, 64, 96, 128, 256}) {
    appIcon.addFile(QStringLiteral(":/branding/png/mitcad-%1.png").arg(size), QSize(size, size));
  }
  QApplication::setWindowIcon(appIcon);
  // The desktop file whose icon the desktop shows (packaging/linux).
  // A trial has an entry of its own (mitcad#5973).
  QGuiApplication::setDesktopFileName(mitcad::desktopFileName());
  mitcad::integrateDesktop();
  // Where crash reports go, also the workers' (mitcad#62).
  mitcad::ReportCenter::prepareCrashReports();
  // The preferred temperature unit, which every temperature of materials
  // follows (mitcad#1213).
  mitcad::applyTemperaturePreference();
  // Which features hide a sketch they use (mitcad#2393, mitcad#3414).
  mitcad::sketch::applyUsedSketchHiding();
  // Ground first component (mitcad#6033).
  mitcad::applyGroundFirstComponent();
  // The folders for the variables of circuit boards' 3D model paths
  // (mitcad#3110).
  mitcad::applyBoardModelFolders();
  // The user's own design presets (mitcad#4973); one renamed as it was
  // read (mitcad#5953) is said once the window shows.
  const QStringList ownPresetNotices = mitcad::applyOwnDesignPresets();
  // The first window's untitled design starts with Default material
  // (mitcad#6570): one of a library is found once the libraries are set
  // up, which the window does only after that design is made.
  if (mitcad::savedNewDesignMaterial() != mitcad::GeneralSettings::steelMaterial()) {
    mitcad::configureLibraries();
  }

  // UI tests: MITCAD_TEST_INPUT=<script> runs the script in this process with
  // synthesised events (framework/TestDriver.hpp); inert without it. Before
  // the window, so that it records the log of the start-up too.
  mitcad::TestDriver testDriver;
  // The log ring (mcp/LogRing.hpp, mitcad#265, mitcad#269): one handler for
  // the whole run, after the test driver's, which it passes every message
  // on to; the debug log's file (framework/DebugLog.hpp) is its sink. The
  // file is closed and the handler removed before the test driver's goes.
  // It holds the hang marker (framework/HangWatchdog.hpp), which so
  // outlives every later local of this function and times the shutdown's
  // steps (framework/ShutdownSteps.hpp, mitcad#2275) up to the session
  // log's clean end.
  struct LogScope {
    LogScope() { mitcad::mcp::installLogRing(); }
    ~LogScope() {
      {
        const mitcad::shutdown::Step step(QStringLiteral("the debug log closes"));
        mitcad::DebugLog::instance().stop();
      }
      // The last step before the session log's lock goes.
      mitcad::shutdown::step(QStringLiteral("the session log ends"));
      mitcad::shutdown::end();
      hangWatchdog.reset();
      mitcad::SessionLog::instance().finish();
      mitcad::mcp::removeLogRing();
    }
    LogScope(const LogScope&) = delete;
    LogScope& operator=(const LogScope&) = delete;
    std::unique_ptr<mitcad::HangWatchdog> hangWatchdog;
  } logScope;
  // The shutdown's steps: its aboutToQuit handler before any other's.
  mitcad::shutdown::install();

  QCommandLineParser parser;
  parser.addHelpOption();
  parser.addVersionOption();
  const QCommandLineOption uiOption(
      QStringLiteral("ui"),
      QStringLiteral("User interface for this run: qt (the default) or native (AppKit, when built; Settings > "
                     "Appearance can choose it for every start)."),
      QStringLiteral("native|qt"));
  parser.addOption(uiOption);
  const QCommandLineOption screenshotOption(
      QStringLiteral("screenshot"),
      QStringLiteral("Save an image of the 3D view to <file> after start-up and exit."),
      QStringLiteral("file"));
  const QCommandLineOption setOption(
      QStringLiteral("set"),
      QStringLiteral("Set parameter <name=value> after start-up, as if typed in the panel."),
      QStringLiteral("name=value"));
  const QCommandLineOption demoOption(
      QStringLiteral("demo"), QStringLiteral("Start with a dimensioned demo block."));
  const QCommandLineOption openOption(
      QStringLiteral("open"),
      QStringLiteral("Open <file> at start-up: a MitCad design (.mitcad), an .f3d or .f3z design, "
                     "a FreeCAD document (.FCStd), an .ipt part, an .iam assembly, an IFC file (.ifc, .ifczip), an "
                     ".rvt project or .rfa family, a SolidCraft design (.sc, .solidcraft), a .dwg drawing's 3D content, "
                     "a .3dm model, a .sldprt part or .sldasm assembly, an XT file (.x_t, .x_b), "
                     "a .par or .psm component, an .asm assembly, "
                     "STEP, IGES, BRep, STL, OBJ, glTF (.glb, .gltf) or DXF as a new document."),
      QStringLiteral("file"));
  const QCommandLineOption qtDialogsOption(
      QStringLiteral("no-native-dialogs"),
      QStringLiteral("Use Qt's own file dialogs instead of the platform's (for UI tests)."));
  const QCommandLineOption noRecoveryOption(
      QStringLiteral("no-recovery"),
      QStringLiteral("Do not offer unsaved work kept after a crash at start-up (File > Recover "
                     "Documents still does; for tests and scripts, as is --screenshot)."));
  const QCommandLineOption chromeOption(
      QStringLiteral("chrome"),
      QStringLiteral("Window layout: docked (panels in docks) or floating (panels over the 3D view; "
                     "the default on macOS)."),
      QStringLiteral("docked|floating"));
  const QCommandLineOption noGlassOption(
      QStringLiteral("no-glass"),
      QStringLiteral("Floating panels paint their own material instead of the system's Liquid Glass "
                     "(macOS 26 and later; elsewhere there is none)."));
  parser.addOption(noGlassOption);
  const QCommandLineOption noMcpOption(QStringLiteral("no-mcp"),
                                      QStringLiteral("Disable the local MCP connection to this application."));
  parser.addOption(noMcpOption);
  // The unfinished features (mitcad#7998, docs/experimental.md).
  const QCommandLineOption experimentalOption(
      QStringLiteral("experimental"),
      QStringLiteral("Show the features that are not finished yet, for this run; the window's title says so."));
  parser.addOption(experimentalOption);
  // Folders for designs for this run only (mitcad#402), besides those of
  // Preferences > AI Assistants; repeatable.
  const QCommandLineOption mcpFolderOption(
      QStringLiteral("mcp-folder"),
      QStringLiteral("Allow an MCP agent to save designs to and open them from <dir> for this run (besides the "
                     "folders of Preferences > AI Assistants); may be given more than once."),
      QStringLiteral("dir"));
  parser.addOption(mcpFolderOption);
  parser.addOption(screenshotOption);
  parser.addOption(setOption);
  parser.addOption(demoOption);
  parser.addOption(openOption);
  parser.addOption(qtDialogsOption);
  parser.addOption(noRecoveryOption);
  parser.addOption(chromeOption);
  // --debug-log [FILE] (mitcad#269): its optional file is taken out of the
  // arguments first (debugLogRequest), the parser sees a plain flag.
  const QCommandLineOption debugLogOption(
      QStringLiteral("debug-log"),
      QStringLiteral("Write a debug log for this run: to FILE when the next argument is a .log file or with "
                     "--debug-log=FILE, else to a new file in the log folder (Help > Open Log Folder). "
                     "MITCAD_DEBUG_LOG=1|<file> does the same."));
  parser.addOption(debugLogOption);
  // The interface language for this run (mitcad#1460): over Preferences ›
  // General › Language and MITCAD_LANGUAGE.
  const QCommandLineOption languageOption(
      QStringLiteral("language"),
      QStringLiteral("Interface language for this run: en, or the code of a language MitCad has (fi); "
                     "Preferences > General > Language chooses it for every start."),
      QStringLiteral("code"));
  parser.addOption(languageOption);
  // MitCad Cloud's address for this run (mitcad-cloud#36): over
  // MITCAD_CLOUD_SERVICE and the preference cloud/service, so that an
  // internal test build talks to staging (tools/cloud-test-build.md).
  const QCommandLineOption cloudServiceOption(
      QStringLiteral("cloud-service"),
      QStringLiteral("MitCad Cloud's address for this run, for example https://cloud-staging.mitcad.org (over "
                     "MITCAD_CLOUD_SERVICE and the preference cloud/service)."),
      QStringLiteral("url"));
  parser.addOption(cloudServiceOption);
  // The layout this run's toolbar and menus are built from, written as JSON
  // to <file> (mitcad#1951): the default with the user's layer, each command
  // as this build has it; for developers comparing layouts.
  QCommandLineOption writeLayoutOption(QStringLiteral("write-layout"),
                                       QStringLiteral("Write the command layout in use to <file> and exit."),
                                       QStringLiteral("file"));
  writeLayoutOption.setFlags(QCommandLineOption::HiddenFromHelp);
  parser.addOption(writeLayoutOption);
  parser.addPositionalArgument(
      QStringLiteral("file"),
      QStringLiteral("Open <file> at start-up, like --open (as a file association passes it)."),
      QStringLiteral("[file]"));
  QStringList arguments = QCoreApplication::arguments();
#ifdef Q_OS_MACOS
  // NSUserDefaults consumes this AppKit launch argument before our parser.
  // UI tests disable saved-state restoration without changing user defaults.
  const qsizetype persistence = arguments.indexOf(QStringLiteral("-ApplePersistenceIgnoreState"));
  if (persistence >= 0 && persistence + 1 < arguments.size()) {
    arguments.removeAt(persistence + 1);
    arguments.removeAt(persistence);
  }
#endif
  // Started from the icon: no file, no link, nothing asked for this run.
  const bool plainStart = arguments.size() <= 1;
  const mitcad::DebugLogRequest debugLog =
      mitcad::debugLogRequest(arguments, qEnvironmentVariable("MITCAD_DEBUG_LOG"));
  // --version and the parser's errors print the application name: the
  // program's name MitCad there ("MitCad 1.2.3", mitcad#1043), the stored
  // name again for everything after (the settings and folders).
  QApplication::setApplicationName(mitcad::programName());
  parser.process(arguments);
  QApplication::setApplicationName(mitcad::storedApplicationName());
  // Before anything asks what this run offers: the layout, the commands, the
  // first design and the agents' connection.
  mitcad::unfinished::start(parser.isSet(experimentalOption));
  // The AppImage's TLS (mitcad#1208): the system's OpenSSL configuration,
  // or the AppImage's own where the bundled OpenSSL cannot load it; before
  // anything uses TLS, and after --version and --help, which print only
  // themselves.
  mitcad::checkOpenSslConfiguration();
  // The interface language (mitcad#1460): its catalogues installed before
  // any window or command definition takes its texts.
  mitcad::startInterfaceLanguage(parser.value(languageOption));
  // A scripted UI test can pin numeric formatting without changing the
  // user's system locale or the language used by the interface.
  if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") && qEnvironmentVariableIntValue("MITCAD_TEST_C_LOCALE") == 1) {
    QLocale::setDefault(QLocale::c());
  }
  // Names written as raw bytes of a legacy code page in STEP files
  // (mitcad#5274): the code page of the system's language is tried first
  // (on Linux the environment's says UTF-8 and nothing of the language).
  mitcad::io::set_step_name_language(QLocale::system().bcp47Name().toStdString());
#ifdef Q_OS_MACOS
  const QString installing = mitcad::macUpdateInProgress(mitcad::UpdateSource::fromEnvironment().currentVersion);
  if (!installing.isEmpty()) {
    qInfo().noquote() << "Update: installation already in progress, closing this start for" << installing;
    if (!mitcad::headlessUiTest()) {
      QMessageBox message(QMessageBox::Information, QStringLiteral("MitCad"),
                          QCoreApplication::translate("Update", "MitCad is being updated to %1. It will reopen after the update.")
                              .arg(installing),
                          QMessageBox::Ok);
      QTimer::singleShot(3000, &message, &QDialog::accept);
      message.exec();
    }
    return 0;
  }
#endif

  if (parser.isSet(uiOption)) {
    const QString ui = parser.value(uiOption);
    if (ui != QStringLiteral("native") && ui != QStringLiteral("qt")) {
      qCritical() << "Invalid --ui argument (native or qt)";
      return 2;
    }
#ifndef MITCAD_MACOS_NATIVE_UI
    if (ui == QStringLiteral("native")) {
      qCritical() << "Native UI was not built (MITCAD_MACOS_NATIVE_UI=ON is required on macOS)";
      return 2;
    }
#endif
    nativeUiRequested = ui == QStringLiteral("native");
    frontendSource = QStringLiteral("--ui");
    if (nativeUiRequested && parser.isSet(chromeOption)) {
      qCritical() << "--chrome selects a Qt layout; use --ui=qt with it";
      return 2;
    }
  }
  if (mitcad::headlessUiTest() && nativeUiRequested) {
    qCritical("Headless UI tests cannot use the native frontend");
    return 2;
  }
  qInfo().noquote() << QStringLiteral("Frontend: %1 (%2)")
                           .arg(nativeUiRequested ? QStringLiteral("native") : QStringLiteral("qt"), frontendSource);
  qInfo().noquote() << QStringLiteral("Interface size: %1").arg(mitcad::interfaceScaleDescription(interfaceScale));
#ifdef _WIN32
  for (const QString& line : gpuLog) {
    qInfo().noquote() << line;
  }
  // How the window's frames reach the screen, and the MITCAD_DIAG_*
  // switches set (mitcad#2874).
  for (const QString& line : mitcad::present::startLines()) {
    qInfo().noquote() << line;
  }
#endif
#ifdef __linux__
  {
    // Native Wayland with NVIDIA's EGL (mitcad#4344): emptied document
    // windows are kept hidden and used again instead of destroyed, as
    // destroying their EGL window crashed in the driver.
    QString eglVendor;
#ifdef MITCAD_OCCT_EGL
    if (!mitcad::headlessUiTest()) {
      eglVendor = mitcad::qtEglVendor();
    }
#endif
    mitcad::setKeptDocumentWindows(mitcad::keepsDocumentWindows(
        QGuiApplication::platformName(), eglVendor, qEnvironmentVariable("MITCAD_TEST_KEEP_DOCUMENT_WINDOWS")));
    QString display = mitcad::displayPlatformDescription(displayPlatform, QGuiApplication::platformName());
    if (mitcad::keptDocumentWindows()) {
      display += QStringLiteral("; emptied document windows are kept for reuse");
    }
    // For the reports' Diagnostics, a crash's too (written in its report).
    mitcad::setDisplayPlatformLine(display);
    mitcad::crash::setDisplay(display.toUtf8().constData());
  }
  qInfo().noquote() << QStringLiteral("Display platform: %1").arg(mitcad::displayPlatformLine());
  // The session, the graphics cards and what the launch asked of them (a
  // hybrid laptop's render offload, Qt's scaling; mitcad#2031). The GPU
  // that draws is the "OpenGL renderer:" line once the view starts.
  qInfo().noquote() << QStringLiteral("Graphics environment: %1")
                           .arg(mitcad::graphicsEnvironmentDescription(mitcad::graphicsEnvironment()));
#endif
  for (const QString& line : std::as_const(graphicsLog)) {
    qInfo().noquote() << line;
  }
#ifdef __linux__
  // NVIDIA's libraries updated while the running kernel keeps the older
  // module (mitcad#3155): after the graphics check, which loaded them.
  if (const QString mismatch = mitcad::currentNvidiaDriverMismatch(); !mismatch.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Graphics driver: %1").arg(mismatch);
  }
#endif

  // The layout (mitcad#419): --chrome for this run, else Preferences' Layout,
  // else the platform's. The native macOS frontend has a layout of its own.
  const std::optional<mitcad::ChromeStyle> layoutPreference = mitcad::layoutPreference();
  QString chromeSource = QStringLiteral("the platform's default");
  if (parser.isSet(chromeOption)) {
    const QString chrome = parser.value(chromeOption);
    if (chrome == QLatin1String("docked")) {
      mitcad::setChromeStyle(mitcad::ChromeStyle::Docked);
    } else if (chrome == QLatin1String("floating")) {
      mitcad::setChromeStyle(mitcad::ChromeStyle::Floating);
    } else {
      qCritical().noquote() << "Invalid --chrome argument (docked or floating):" << chrome;
      return 2;
    }
    chromeSource = layoutPreference ? QStringLiteral("--chrome; the preference %1")
                                          .arg(mitcad::chromeStyleName(*layoutPreference))
                                    : QStringLiteral("--chrome");
  } else if (layoutPreference && !nativeUiRequested) {
    mitcad::setChromeStyle(*layoutPreference);
    chromeSource = QStringLiteral("the preference");
  }
  mitcad::setLayoutChoosable(!nativeUiRequested);
  if (parser.isSet(noGlassOption)) {
    mitcad::setGlassRequested(false);
  }
  qInfo().noquote() << "Style:" << mitcad::applicationStyleKey() << "Chrome:"
                    << mitcad::chromeStyleName(mitcad::chromeStyle()) << QStringLiteral("(%1)").arg(chromeSource);
  // The toolbar panel on Windows and Linux shows the buttons' labels under
  // their icons unless the user chose Icons only (mitcad#1990, the owner's
  // choice for the panel layout), in both layouts (mitcad#2082: the Docked
  // layout has the same panel).
  if (!nativeUiRequested && mitcad::floatingTopCards()) {
    mitcad::setDefaultRibbonLabels(mitcad::RibbonLabels::UnderIcons);
  }
  // Windows 10's dark app mode (mitcad#1282): Qt's own style with a dark palette
  // while it is dark, before the first window; nothing elsewhere.
  mitcad::win::followAppColorScheme();
  // Windows: the drop-down menus, Command Search and the other pop-ups shown
  // over a full-screen window too (mitcad#4097, platform/WindowsFullScreen),
  // set before the first window; nothing elsewhere.
  if (const QString popups = mitcad::win::showPopupsOverFullScreen(); !popups.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Full screen pop-ups: %1").arg(popups);
  }
  // Preferences' Theme (mitcad#1330): System, Light or Dark, before the
  // first window too; after Windows 10's path, which reacts first to the
  // scheme it asks for.
  mitcad::startThemePreference();
  // Preferences › Display › Text size, Icon size and Font (mitcad#1556): the
  // application font and the code's icon sizes on top of Interface size,
  // before the first window takes its fonts and icons. The system's own
  // text size first (Windows' Text size, or a UI test's
  // MITCAD_TEST_SYSTEM_TEXT_SIZE; mitcad#2956): the rooms grow with it.
  if (const mitcad::SystemTextSize systemText = mitcad::applySystemTextSize(); !systemText.source.isEmpty()) {
    qInfo().noquote() << QStringLiteral("System text size (%1): %2%").arg(systemText.source).arg(systemText.percent);
  }
  const mitcad::TextAndIconSize textAndIconSize = mitcad::applyTextAndIconSize();
  qInfo().noquote() << QStringLiteral("Text and icon size: %1")
                           .arg(mitcad::textAndIconSizeDescription(textAndIconSize));
  // The icons Qt's style sizes (menus, tool and combo boxes, line edits'
  // actions) at Icon size too (mitcad#1561): the application's style inside
  // Icon size's proxy, also before the first window.
  qInfo().noquote() << QStringLiteral("Style icon size: %1").arg(mitcad::applyIconSizeToApplicationStyle());
  // What this run started with of the preferences read only at a start
  // (mitcad#3008): a change in Preferences is compared with it to ask
  // whether to restart.
  mitcad::rememberStartupPreferences(mitcad::savedStartupPreferences());
  // What a restart keeps of this run's arguments (framework/Restart.hpp): its
  // settings, not its start actions nor --chrome.
  {
    QStringList kept;
    if (parser.isSet(uiOption)) {
      kept << QStringLiteral("--ui=%1").arg(parser.value(uiOption));
    }
    if (parser.isSet(languageOption)) {
      kept << QStringLiteral("--language=%1").arg(parser.value(languageOption));
    }
    if (parser.isSet(cloudServiceOption)) {
      kept << QStringLiteral("--cloud-service=%1").arg(parser.value(cloudServiceOption));
    }
    for (const QCommandLineOption* flag : {&qtDialogsOption, &noRecoveryOption, &noGlassOption, &noMcpOption, &experimentalOption}) {
      if (parser.isSet(*flag)) {
        kept << QStringLiteral("--") + flag->names().constFirst();
      }
    }
    for (const QString& folder : parser.values(mcpFolderOption)) {
      kept << QStringLiteral("--mcp-folder=%1").arg(folder);
    }
    if (debugLog.on) {
      kept << QStringLiteral("--debug-log"); // a new file: a given one would be overwritten
    }
    mitcad::setRestartArguments(kept);
  }
  qInfo().noquote() << "Glass:" << (mitcad::glassActive() ? "on" : "off");
  if (parser.isSet(cloudServiceOption)) {
    mitcad::setCloudServiceOption(parser.value(cloudServiceOption));
  }

  if (parser.isSet(qtDialogsOption)) {
    QApplication::setAttribute(Qt::AA_DontUseNativeDialogs);
  }

  // Explicit QoS on OCCT's default pool before windows start model and
  // section workers. Starts the same pool first used by parallel meshing.
  mitcad::mac::initializeComputeThreads();

  // The file to open: --open or the positional argument, not both.
  const QStringList positional = parser.positionalArguments();
  if (positional.size() > 1 || (parser.isSet(openOption) && !positional.isEmpty())) {
    qCritical().noquote() << "Give one file only: either --open <file> or a file argument.";
    return 2;
  }
  bool hasStartFile = parser.isSet(openOption) || !positional.isEmpty();
  QString startFile = parser.isSet(openOption) ? parser.value(openOption)
                                               : (positional.isEmpty() ? QString() : positional.first());
  // A file a Linux desktop passes as a URL (the desktop file's %u, which is
  // there for the links below): its path.
  if (startFile.startsWith(QStringLiteral("file:"), Qt::CaseInsensitive)) {
    startFile = QUrl(startFile).toLocalFile();
  }
  // A MitCad link (mitcad#2403, cloud/CloudLinks.hpp), as the system starts
  // MitCad for a clicked mitcad:// link on Windows and Linux: never a file.
  // A running MitCad of this user takes it (and comes to the front), and
  // this start ends; else this one opens it once its window is ready. Not
  // with --experimental: the running MitCad may hide what the option shows,
  // so this start opens the link itself, as it opens a file.
  QString startLink;
  if (hasStartFile && mitcad::links::isLink(startFile)) {
    QString why;
    if (!mitcad::unfinished::experimental() && mitcad::forwardLink(startFile, &why)) {
      return 0;
    }
    if (!why.isEmpty()) {
      qWarning().noquote() << QStringLiteral("Links: not forwarded: %1").arg(mitcad::logname::text(why));
    }
    startLink = startFile;
    hasStartFile = false;
  }

  // A start that ends in a window for a person: not one that writes a file or
  // checks something and ends (mitcad#8097).
  const bool interactive = !parser.isSet(screenshotOption) && !parser.isSet(writeLayoutOption) &&
                           !mitcad::headlessUiTest() &&
                           qEnvironmentVariableIntValue("MITCAD_TEST_DEFAULT_SHORTCUTS") != 1 &&
                           qEnvironmentVariableIntValue("MITCAD_TEST_LAYOUT_COVERAGE") != 1;
  // A run of a test: a UI test script's, or a UI test's driven from outside
  // (its sync key or logged addresses, as the hang watchdog tells them).
  const bool testRun = testDriver.active() || qEnvironmentVariableIntValue("MITCAD_TEST_SYNC") == 1 ||
                       qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") == 1;
  // Started from the icon again while MitCad is still starting: that one
  // takes this start, which ends (cloud/StartupHandover.hpp, mitcad#8097).
  // This one answers later starts until its first window shows.
  mitcad::StartupHandover startupHandover(mitcad::links::startSocketName());
  if (interactive && startupHandover.claim() == mitcad::StartupHandover::Claim::Other && plainStart &&
      !testDriver.active() && startupHandover.handOver()) {
    return 0;
  }

  // The debug log (mitcad#269): for this run (--debug-log, MITCAD_DEBUG_LOG) or
  // by Preferences' switch; before the window, so that the start-up is in it.
  mitcad::DebugLog& debugLogFile = mitcad::DebugLog::instance();
  if (hasStartFile) {
    debugLogFile.setFact(QStringLiteral("Design"), QFileInfo(startFile).absoluteFilePath());
  }
  if (debugLog.on || mitcad::DebugLog::settingOn()) {
    QString error;
    if (!debugLogFile.start(debugLog.on ? debugLog.file : QString(),
                            debugLog.on ? debugLog.source : QStringLiteral("Preferences"), &error)) {
      qWarning().noquote() << "Debug log not started:" << mitcad::logname::text(error);
    }
  }
  // The session log (framework/SessionLog.hpp, mitcad#1896): every run's
  // log on disk, with the start-up's lines; not for a screenshot run.
  if (!parser.isSet(screenshotOption) && mitcad::SessionLog::wanted()) {
    QString error;
    if (!mitcad::SessionLog::instance().start(mitcad::DebugLog::defaultFolder(), &error)) {
      qWarning().noquote() << "Session log not started:" << mitcad::logname::text(error);
    } else {
      // What Windows knows of a last session that ended unexpectedly.
      mitcad::end_record::logEndOf(mitcad::SessionLog::instance().endedUnexpectedly());
    }
  }

  // Files the system asks to open (macOS: Finder, the Dock, `open -a`) can
  // arrive from the first event loop on, while the window and its start-up
  // questions are still there: they wait for the handler set further down.
  mitcad::FileOpenFilter fileOpenFilter;
  app.installEventFilter(&fileOpenFilter);

  // Who reads the window through UI Automation, in the log (mitcad#2227):
  // before the first window's accessible interface is made.
  mitcad::installAccessibilityClientLog();
  // macOS: Qt's native elements for those readers corrected (mitcad#7362).
  mitcad::mac::guardAccessibilityElements();

  // A screenshot run offers no crash reports either (mitcad#62).
  mitcad::ReportCenter::setOfferEarlierCrashes(!parser.isSet(screenshotOption));
  // The view's small circles as Preferences has them (mitcad#879), before
  // any body is meshed for display.
  mitcad::applySavedSmallCircles();
  qDebug().noquote() << QStringLiteral("Small circles: %1").arg(mitcad::smallCirclesId(mitcad::viewSmallCircles()));
  // The component colour palette as Preferences has it (mitcad#3134),
  // before any window shows a component.
  mitcad::applySavedComponentColors();
  qDebug().noquote() << QStringLiteral("Component color palette: %1")
                            .arg(mitcad::savedComponentColors().describe());
  startupTimes.mark(QStringLiteral("settings and style"));
  // The splash screen (framework/StartupSplash.hpp, mitcad#8097), after the
  // file open filter above: it turns the event loop to be drawn. Gone with
  // this function where the start ends early. Not in a test's run, unless
  // the test is of the splash (MITCAD_TEST_SPLASH=1).
  std::unique_ptr<mitcad::StartupSplash> splash;
  if (const QString why = mitcad::splashSkipped(
          interactive && (!testRun || qEnvironmentVariableIntValue("MITCAD_TEST_SPLASH") == 1),
          mitcad::GeneralSettings::load().showSplash, mitcad::savedFirstWindowMs(QSettings()));
      why.isEmpty()) {
    splash = std::make_unique<mitcad::StartupSplash>();
    splash->present();
    startupHandover.setFrontWindow(static_cast<quintptr>(splash->winId()));
    startupHandover.setFront([&splash] {
      if (splash) splash->bringToFront();
    });
  } else {
    qInfo().noquote() << QStringLiteral("Splash screen: not shown (%1)").arg(mitcad::logname::text(why));
  }
  startupTimes.mark(QStringLiteral("splash screen"));
  mitcad::WindowManager manager(nativeUiRequested);
  mitcad::DocumentFrame::install(manager);
  // The end of the user's session asks nothing (mitcad#5442): every
  // window's recovery copy is written, and kept once the session ends.
  mitcad::session_end::install([](bool ending) {
    // The manager ends before the application: none then.
    if (const mitcad::WindowManager* windows = mitcad::WindowManager::instance()) {
      for (mitcad::MainWindow* each : windows->windows()) {
        each->writeRecoveryCopy(ending);
      }
    }
  });
  // Open dialogs and windows follow the screens' changes (mitcad#5442).
  mitcad::followScreenChanges();
  mitcad::MainWindow* ownedWindow = nullptr;
  try {
    ownedWindow = manager.createWindow(parser.isSet(demoOption));
  } catch (const std::exception& error) {
    qCritical().noquote() << "Could not create the application window:" << mitcad::logname::text(error.what());
    return 2;
  }
  mitcad::MainWindow& window = *ownedWindow;
  if (qEnvironmentVariableIntValue("MITCAD_TEST_START_HOLD") == 1) {
    startupHandover.holdForTest();
  }
  startupTimes.mark(QStringLiteral("window"));
  // Check the actual registered defaults before showing a window or creating GL.
  if (qEnvironmentVariableIntValue("MITCAD_TEST_DEFAULT_SHORTCUTS") == 1) {
    const auto* registry = window.findChild<mitcad::CommandRegistry*>();
    if (registry == nullptr) return 1;
    const auto conflicts = registry->defaultShortcutConflicts();
    for (const auto& conflict : conflicts) qCritical().noquote() << conflict.description();
    if (!conflicts.isEmpty()) return 1;
    // The sketch constraints' keys (mitcad#1229), in sketches only; Add
    // Comment keeps Shift+N; Home and 1 to 7 are the view's (mitcad#1684).
    static const char* const expected[][2] = {
        {"sketch.constraint.horizontal_vertical", "Shift+V"}, {"sketch.constraint.coincident", "Shift+C"},
        {"sketch.constraint.tangent", "Shift+T"},             {"sketch.constraint.equal", "Shift+E"},
        {"sketch.constraint.parallel", "Shift+P"},            {"sketch.constraint.perpendicular", "Shift+R"},
        {"sketch.constraint.fix", "Shift+F"},                 {"sketch.constraint.midpoint", "Shift+M"},
        {"sketch.constraint.concentric", "Shift+O"},          {"sketch.constraint.collinear", "Shift+L"},
        {"sketch.constraint.symmetric", "Shift+S"},           {"sketch.constraint.smooth", "Shift+G"},
        {"comment.add", "Shift+N"},
        {"view.home", "Home"},                                {"view.front", "1"},
        {"view.back", "2"},                                   {"view.left", "3"},
        {"view.right", "4"},                                  {"view.top", "5"},
        {"view.bottom", "6"},                                 {"view.iso", "7"},
        // Hide/Show of the selection (mitcad#2356), in the 3D view.
        {"view.toggle_visibility", "V"},
        // Isolate and Unisolate (mitcad#2482): no key; the user binds them.
        {"view.isolate", ""},                                 {"view.unisolate", ""},
        // Invert Selection (mitcad#2647): no key; the user binds it.
        {"edit.invert_selection", ""},
        // Hide/Show Bodies in a sketch and over its panels (mitcad#3236);
        // Fade Bodies has no key.
        {"sketch.toggle_bodies", "V"},                        {"sketch.fade_bodies", ""},
        // Show dimensions and Show constraints together (mitcad#3205), in
        // sketches only: A (V is Hide/Show Bodies there).
        {"sketch.toggle_annotations", "A"},
        // Cycle Bodies in the 3D view (mitcad#3251); End Cycle has no key.
        {"view.cycle_bodies", "N"},                           {"view.end_body_cycle", ""},
        // Command Search and Recent Commands (mitcad#3492): Ctrl+R (Cmd+R)
        // everywhere, sketches included (mitcad#4127), and R as its
        // alternate outside sketches only (2-Point Rectangle's there).
        {"tools.search", "S"},                                {"tools.recent", "Ctrl+R"},
        // Invert Visibility and the quick selection filters (mitcad#3857):
        // no key; the user binds them.
        {"view.invert_visibility", ""},                       {"view.selection_filter_unrestricted", ""},
        {"view.selection_filter_only_faces", ""},             {"view.selection_filter_only_bodies", ""},
        // Select Parent and Select Child (mitcad#5212): no key; the user
        // binds them, Ctrl+Shift+wheel runs them in the 3D view.
        {"view.select_parent", ""},                           {"view.select_child", ""},
        // Quick Snapshot (mitcad#5432): Ctrl+Alt+E (Cmd+Option+E).
        {"view.quick_snapshot", "Ctrl+Alt+E"},
        // The drawing's Dimension (mitcad#5674): D in the Drawing context,
        // Sketch Dimension's D in sketches.
        {"drawing.dimension", "D"},                           {"sketch.dimension", "D"},
        // Open Linked Design (mitcad#6574): no key; the user binds it.
        {"assemble.open_linked_design", ""},
        // Transparent of the selection (mitcad#7412): Ctrl+T (Cmd+T).
        {"view.toggle_transparent", "Ctrl+T"}};
    bool expectedKeys = true;
    for (const auto& entry : expected) {
      const QString id = QString::fromLatin1(entry[0]);
      const QString key = registry->defaultShortcut(id).toString(QKeySequence::PortableText);
      const QString wanted = QString::fromLatin1(entry[1]);
      if (key != wanted) {
        qCritical().noquote() << QStringLiteral("%1 has the default key '%2', expected %3").arg(id, key, wanted);
        expectedKeys = false;
      }
      if ((id.startsWith(QLatin1String("sketch.constraint.")) || id == QLatin1String("sketch.toggle_annotations")) &&
          registry->shortcutContexts(id) != unsigned(mitcad::SketchShortcutContext)) {
        qCritical().noquote() << QStringLiteral("%1 has a key outside sketches").arg(id);
        expectedKeys = false;
      }
      // In a sketch and over a sketch's panel, never in the 3D view, where
      // V is Hide/Show of the selection (mitcad#3236).
      if (id == QLatin1String("sketch.toggle_bodies") &&
          registry->shortcutContexts(id) !=
              unsigned(mitcad::SketchShortcutContext | mitcad::CommandShortcutContext)) {
        qCritical().noquote() << QStringLiteral("%1 is not in the Sketch and Command Panel contexts").arg(id);
        expectedKeys = false;
      }
      // The drawing's D in drawings only (mitcad#6800), the sketch's in
      // sketches (mitcad#5674): the same key in no shared context.
      if ((id == QLatin1String("drawing.dimension") &&
           registry->shortcutContexts(id) != unsigned(mitcad::DrawingShortcutContext)) ||
          (id == QLatin1String("sketch.dimension") &&
           (registry->shortcutContexts(id) & unsigned(mitcad::ModelShortcutContext)) != 0)) {
        qCritical().noquote() << QStringLiteral("%1 has its key in another context").arg(id);
        expectedKeys = false;
      }
      // Ctrl+R in every context, R only in the 3D view, a drawing and over
      // a command's panel, never in a sketch (mitcad#4127).
      if (id == QLatin1String("tools.recent")) {
        const mitcad::CommandDef* recent = registry->find(id);
        if (registry->shortcutContexts(id) != unsigned(mitcad::AllShortcutContexts)) {
          qCritical().noquote() << QStringLiteral("%1 is not in every context").arg(id);
          expectedKeys = false;
        }
        if (recent == nullptr || recent->alternates != QList<QKeySequence>{QKeySequence(Qt::Key_R)} ||
            recent->alternateContexts != unsigned(mitcad::ModelShortcutContext | mitcad::CommandShortcutContext |
                                                  mitcad::DrawingShortcutContext)) {
          qCritical().noquote()
              << QStringLiteral("%1 has not R as its alternate outside the Sketch context only").arg(id);
          expectedKeys = false;
        }
      }
    }
    // Every command of a drawing has its keys in the Drawing context alone
    // (mitcad#6800, CommandDef::inDrawing), and Keyboard Shortcuts names it
    // apart from every other command.
    const auto drawingOwn = [](const mitcad::CommandDef& def) {
      return def.id.startsWith(QLatin1String("drawing.")) || def.id.startsWith(QLatin1String("drafting.")) ||
             def.id.startsWith(QLatin1String("cut_sheet."));
    };
    QSet<QString> names;
    for (const auto& def : registry->commands()) {
      if (!drawingOwn(*def)) names.insert(registry->shortcutName(*def));
    }
    for (const auto& def : registry->commands()) {
      const bool drawingOnly = registry->shortcutContexts(def->id) == unsigned(mitcad::DrawingShortcutContext);
      if (drawingOwn(*def) != drawingOnly) {
        qCritical().noquote() << (drawingOnly ? QStringLiteral("%1 is no drawing's command, but has keys only there")
                                              : QStringLiteral("%1 has a key outside drawings"))
                                     .arg(def->id);
        expectedKeys = false;
      }
      if (!drawingOnly) continue;
      const QString name = registry->shortcutName(*def);
      if (names.contains(name)) {
        qCritical().noquote() << QStringLiteral("%1 has another command's name in Keyboard Shortcuts: %2")
                                     .arg(def->id, name);
        expectedKeys = false;
      }
      names.insert(name);
    }
    // A command that runs beside a drawing keeps clashing with the
    // drawing's; one that would leave it does not.
    const auto inDrawings = [registry](const char* id) {
      return (registry->shortcutContexts(QString::fromLatin1(id)) & unsigned(mitcad::DrawingShortcutContext)) != 0;
    };
    if (!inDrawings("edit.undo") || !inDrawings("view.fit") || !inDrawings("solid.parameters") ||
        inDrawings("make.dimension") || inDrawings("solid.extrude") || inDrawings("sketch.dimension")) {
      qCritical() << "The commands that run beside an open drawing are not the ones with keys in it";
      expectedKeys = false;
    }
    if (!expectedKeys) return 1;
    qInfo().noquote() << QStringLiteral("Default keys: tools.search %1, tools.recent %2 (R outside sketches)")
                             .arg(registry->defaultShortcut(QStringLiteral("tools.search")).toString(QKeySequence::PortableText),
                                  registry->defaultShortcut(QStringLiteral("tools.recent")).toString(QKeySequence::PortableText));
    qInfo() << "Registered default shortcuts have no conflicts";
    return 0;
  }
  // The command layout (mitcad#1951): every registered command placed or
  // listed as on no toolbar, every id of the default layout a command,
  // every key a caption to translate (ctest app.layout_coverage).
  if (qEnvironmentVariableIntValue("MITCAD_TEST_LAYOUT_COVERAGE") == 1) {
    const auto* registry = window.findChild<mitcad::CommandRegistry*>();
    if (registry == nullptr) return 1;
    return mitcad::checkLayoutCoverage(*registry) ? 0 : 1;
  }
  if (parser.isSet(writeLayoutOption)) {
    const auto* registry = window.findChild<mitcad::CommandRegistry*>();
    if (registry == nullptr) return 1;
    const mitcad::CommandLayout written =
        mitcad::commandLayout().resolved([registry](const QString& id) {
          const mitcad::CommandDef* def = registry->find(id);
          return def != nullptr ? def->id : QString();
        });
    QFile file(parser.value(writeLayoutOption));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) ||
        file.write(QJsonDocument(written.toJson()).toJson(QJsonDocument::Indented)) < 0) {
      qCritical().noquote() << QStringLiteral("Could not write the layout to %1")
                                   .arg(mitcad::logname::file(file.fileName()));
      return 2;
    }
    qInfo().noquote() << QStringLiteral("Layout written to %1").arg(mitcad::logname::file(file.fileName()));
    return 0;
  }
  // The window's size and place are set as it was made: where it was when
  // MitCad last closed, else startWindowSize() (WindowManager::createWindow,
  // mitcad#1710).
  if (hasStartFile) {
    const QString& path = startFile;
    QString error;
    // Cancelled (error empty): the window starts with an empty document.
    if (!window.openFile(path, error) && !error.isEmpty()) {
      qCritical().noquote() << "Could not open" << mitcad::logname::file(path) + QLatin1Char(':') << mitcad::logname::text(error);
      return 2;
    }
  }
  startupTimes.mark(QStringLiteral("launch file"));
  // The Start tab at launch (mitcad#1258), at every launch (mitcad#2344:
  // no Show start page at launch any more), unless the start
  // opens a file, the demo block or a screenshot, sets parameters, or is a
  // test's: MITCAD_START_PAGE=0 (the UI test libraries set it), or a UI
  // test script's run unless MITCAD_START_PAGE=1.
  {
    const QByteArray startPage = qgetenv("MITCAD_START_PAGE");
    QString skip;
    if (hasStartFile) {
      skip = QStringLiteral("a file opens");
    } else if (parser.isSet(demoOption)) {
      skip = QStringLiteral("--demo");
    } else if (parser.isSet(screenshotOption)) {
      skip = QStringLiteral("--screenshot");
    } else if (!parser.values(setOption).isEmpty()) {
      skip = QStringLiteral("--set");
    } else if (startPage == "0") {
      skip = QStringLiteral("MITCAD_START_PAGE=0");
    } else if (startPage != "1" && testDriver.active()) {
      skip = QStringLiteral("a UI test script");
    }
    window.showStartPageAtLaunch(skip);
  }
  // The theme the first frame is drawn with (mitcad#2922), in the log.
  if (!window.usesNativeUi()) {
    mitcad::logThemeAtFirstFrame(&window);
  }
  startupTimes.mark(QStringLiteral("Start page"));
  manager.present(&window);
  // The first window shows (mitcad#8097): the splash goes, later starts are
  // MitCads of their own, one that handed over just before gets this window,
  // and the log says where the start's time went.
  splash.reset();
  startupHandover.finish();
  startupHandover.setFront([&manager] {
    if (auto* current = manager.activeWindow()) manager.present(current);
  });
  startupTimes.mark(QStringLiteral("present"));
  qInfo().noquote() << startupTimes.line();
  if (interactive) {
    QSettings settings;
    mitcad::saveFirstWindowMs(settings, startupTimes.total());
  }
  // What the first window does not need, off the UI thread (mitcad#8097);
  // the application waits for the pool's threads before it is gone.
  QThreadPool::globalInstance()->start([] {
    // The component browser's downloads that an earlier run left behind (a
    // crash, a run killed): no running MitCad holds them (mitcad#1579).
    if (const int removed = mitcad::WebDownloadFolders::removeLeftovers(); removed > 0) {
      qInfo().noquote() << QStringLiteral("Component browser: removed %1 earlier run(s)' downloads").arg(removed);
    }
    // The web browser components other than the one in use: an update's
    // predecessor, which the run that installed the update still had loaded.
    if (const int removed = mitcad::removeOldBrowserComponents(mitcad::browserComponentsRoot(), QString());
        removed > 0) {
      qInfo().noquote() << QStringLiteral("Component from Web: removed %1 earlier web browser component(s)").arg(removed);
    }
  });
  // The window's layout once it shows, which tools/check-all.sh compares
  // to decide whether the UI tests must run (tools/ui-layout.sh, mitcad#412).
  if (!window.usesNativeUi()) {
    mitcad::TestSync::singleShot(0, &window, [&window] { window.logLayout(); });
  }
  // The device pixel ratio the window and the 3D view draw at, with the
  // Interface size and the system's scaling (mitcad#1495).
  mitcad::TestSync::singleShot(0, &window, [&window] {
    const QScreen* screen = window.screen();
    const QSize logical = screen != nullptr ? screen->geometry().size() : QSize();
    qInfo().noquote() << QStringLiteral("Device pixel ratio: %1, screen %2x%3 logical")
                             .arg(window.devicePixelRatioF())
                             .arg(logical.width())
                             .arg(logical.height());
    // The application font as the window took it (Text size and Font,
    // mitcad#1556), and the code's icon sizes at Icon size.
    qInfo().noquote() << QStringLiteral("Application font: %1").arg(mitcad::applicationFontDescription());
    qInfo().noquote() << QStringLiteral("Icon sizes: %1% (the Browser's 18-pixel icons at %2 px)")
                             .arg(mitcad::ui_sizes_detail::iconPercent)
                             .arg(mitcad::uiIconSize(18));
  });

  mitcad::mcp::LiveServer mcpServer(&manager);
  if (!parser.isSet(noMcpOption)) {
    mitcad::mcp::setRunAgentFolders(parser.values(mcpFolderOption));
    QString error;
    if (!mcpServer.start(&error)) {
      qWarning().noquote() << "Local MCP connection unavailable:" << mitcad::logname::text(error);
      // The agent indicator's menu says why, first.
      window.setMcpUnavailable(QCoreApplication::translate("main", "The listener for assistants did not start: %1").arg(error));
    }
  } else {
    const QString reason = QCoreApplication::translate("main", "Assistants are switched off (MitCad was started with --no-mcp)");
    window.setMcpUnavailable(reason);
    QObject::connect(&manager, &mitcad::WindowManager::windowAdded, &manager,
                     [reason](mitcad::MainWindow* document) { document->setMcpUnavailable(reason); });
  }

  // For tests (framework/Diagnostics.hpp): the theme switched while the
  // window shows.
  const QString scheme = mitcad::testColorScheme();
  if (!scheme.isEmpty()) {
    if (mitcad::headlessUiTest()) {
      setHeadlessTestPalette(scheme == QStringLiteral("dark"));
      qInfo().noquote() << QStringLiteral("Headless Qt component palette: %1").arg(scheme);
    } else QTimer::singleShot(0, &window, [scheme] {
      qDebug().noquote() << QStringLiteral("Asking the platform for the %1 colour scheme").arg(scheme);
      // Where the platform keeps its palette (Qt's GTK theme under Xvfb,
      // mitcad#2404), MitCad's own; logged as "Colour scheme in effect: …".
      mitcad::applyTestColorScheme(scheme == QStringLiteral("dark"));
    });
  }

  for (const QString& assignment : parser.values(setOption)) {
    const QString name = assignment.section(QLatin1Char('='), 0, 0);
    const std::optional<double> value = mitcad::parsePlainNumber(assignment.section(QLatin1Char('='), 1));
    if (!value || !window.setParameterValue(name, *value)) {
      qCritical().noquote() << "Invalid --set argument:" << assignment;
      return 2;
    }
  }

  // Unsaved work of sessions that did not end normally (P8c), once the
  // window shows; a screenshot run asks nothing.
  // Then Preferences' Start action (mitcad#3546), in the same turn so that it
  // never runs while the recovery question waits: not when the launch opens
  // a link (its own or one the system sends) or a file the system sends, nor
  // when recovery found work to offer.
  const bool recoverAtStart = !parser.isSet(noRecoveryOption) && !parser.isSet(screenshotOption);
  QTimer::singleShot(0, &window, [&window, &fileOpenFilter, recoverAtStart, linkAtStart = !startLink.isEmpty()] {
    if (recoverAtStart) {
      window.recoverAtStart();
    }
    QString before;
    if (linkAtStart) {
      before = QStringLiteral("a link opens");
    } else if (fileOpenFilter.received()) {
      before = QStringLiteral("the system opens a file");
    }
    window.runStartActionAtLaunch(before);
  });
  // The point data of full imports that earlier runs closed without saving
  // or left behind (mitcad#3434), in the background; what the recovery
  // folder's autosaved designs name stays.
  QTimer::singleShot(0, &window, [] { mitcad::MainWindow::sweepPointData(false); });
  if (!mitcad::trialIdentityProblem().isEmpty()) {
    // A trial package whose identity file is not valid (mitcad#5973): said
    // in words; the log has what is wrong with the file.
    QTimer::singleShot(0, &window, [&window] {
      window.showStatus(QCoreApplication::translate("Trial", "This is a trial package, but the file that says which "
                                                             "trial it is cannot be used, so it runs as an ordinary "
                                                             "MitCad. Install the trial again."),
                        mitcad::NoticeLevel::Warning);
    });
  }
  // Own design presets renamed at the start (mitcad#5953): said in the message
  // band once, as information (mitcad#6189: nothing is lost and nothing is
  // left to do); the list is already saved under the new names.
  if (!ownPresetNotices.isEmpty()) {
    QTimer::singleShot(0, &window, [&window, ownPresetNotices] {
      window.showStatus(ownPresetNotices.join(QLatin1Char(' ')), mitcad::NoticeLevel::Information);
    });
  }

  // The default material for new designs was not found (mitcad#6570).
  QTimer::singleShot(0, &window, [&window] { window.showNewDesignMaterialNotice(); });

  // The library sources with Auto-update are fetched in the background a
  // moment after the window shows (mitcad#576): no dialog, nothing waits
  // for it. Not in a run of a UI test script (MITCAD_TEST_INPUT) nor a
  // screenshot run, so that no test touches the network; the CLI and the
  // MCP server have no such start.
  if (!testDriver.active() && !parser.isSet(screenshotOption)) {
    QTimer::singleShot(1000, &manager, [&manager] {
      if (auto* current = manager.activeWindow()) current->updateLibrariesAtStart();
    });
  }

  // MitCad links (mitcad#2403, cloud/CloudLinks.hpp): the links of later
  // starts through the local socket, the start's own, and those the
  // system sends (macOS); each opened by the active window, brought to
  // the front, after the recovery question like a file.
  mitcad::LinkReceiver linkReceiver;
  if (!parser.isSet(screenshotOption)) {
    linkReceiver.listen();
  }
  if (!startLink.isEmpty()) {
    linkReceiver.deliver(startLink, mitcad::LinkReceiver::Source::Argument);
  }
  linkReceiver.setHandler([&manager](const QString& link, mitcad::LinkReceiver::Source source) {
    if (auto* current = manager.activeWindow()) {
      manager.present(current);
      current->openLink(link, mitcad::LinkReceiver::sourceName(source));
    }
  });

  // While a design opens, what comes from outside waits for it, in its
  // order (mitcad#6763: a second file opened inside the first one's open);
  // a file also for the link that came before it.
  linkReceiver.setBusy([&manager] { return manager.openMustWait(); });
  fileOpenFilter.setBusy([&manager, &linkReceiver] { return linkReceiver.waiting() || manager.openMustWait(); });
  // After the recovery question (queued above): a file the system opens
  // waits for it, like for any other dialog; a link goes to the links'.
  fileOpenFilter.setHandler([&manager, &linkReceiver](const QString& path) {
    if (mitcad::links::isLink(path)) {
      linkReceiver.deliver(path, mitcad::LinkReceiver::Source::System);
      return;
    }
    if (auto* current = manager.activeWindow()) current->openExternalFile(path);
  });
  // The links' receiver goes before the windows, whose end may still turn
  // the event loop (RemoteTask::finishOwn, mitcad#6839): a file the system
  // sends then opens nothing.
  const auto fileOpensEnd = qScopeGuard([&fileOpenFilter] {
    fileOpenFilter.setHandler({});
    fileOpenFilter.setBusy({});
  });

  // Whether MitCad Cloud links reach this MitCad (mitcad#2450,
  // cloud/LinkScheme.hpp): asked once, after the recovery question and any
  // link's, once the window shows and no dialog is open; never in a
  // screenshot, headless or test run, unless a UI test of the question gives
  // a scheme location of its own (MITCAD_TEST_LINK_SCHEME).
  if (const QString why = mitcad::links::runBlocker(parser.isSet(screenshotOption), mitcad::headlessUiTest(),
                                                    testRun, mitcad::links::testSchemeLocationSet());
      !why.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Links: not asking (%1)").arg(why);
  } else {
    QTimer::singleShot(500, &window, [&window] { window.askLinkSchemeAtStart(); });
  }

  if (parser.isSet(screenshotOption)) {
    const QString path = parser.value(screenshotOption);
    QTimer::singleShot(2000, &window, [&window, path] {
      const bool saved = window.viewerWidget()->grabPicture().save(path);
      QCoreApplication::exit(saved ? 0 : 1);
    });
  }

  // Each window owns one document. Closing the last document ends this
  // process, also on macOS; Quit applies every window's save/lock guard.
  // The hang marker (framework/HangWatchdog.hpp, mitcad#1896): from the
  // event loop's first turn to its end, then the shutdown's steps
  // (mitcad#2275) until the session log's clean end (LogScope).
  logScope.hangWatchdog = std::make_unique<mitcad::HangWatchdog>(mitcad::HangWatchdog::thresholdFromEnvironment());
  // A window that does not answer still leaves its designs' last finished
  // states for the next start (mitcad#5863).
  logScope.hangWatchdog->setRecoveryWriter([] { return mitcad::RecoveryFiles::writeAllHeld().offered(); });
  mitcad::shutdown::setStepTimer([watchdog = logScope.hangWatchdog.get()](const QString& step, int limitMs) {
    watchdog->timeStep(step, limitMs);
  });
  // A UI test script that already ended (mitcad#1933): a step that failed
  // while the start-up open still computed asked for its exit before this
  // loop ran, and the loop would never end; its status instead.
  const int status = testDriver.left() ? testDriver.exitStatus() : QApplication::exec();
  keptWindowsEnd.status = status;
  // The loop turns no more (its aboutToQuit handlers have run, the first
  // of them switched the watchdog already; not when the loop never ran).
  mitcad::shutdown::eventLoopEnded();
  mitcad::shutdown::step(QStringLiteral("the event loop returned %1").arg(status));
  {
    // Display meshes still to be stored after an open (mitcad#880): the
    // body being written is finished, the others are dropped (the next
    // open meshes and stores them).
    const mitcad::shutdown::Step step(QStringLiteral("display mesh writes"));
    mitcad::finishDisplayMeshWrites();
  }
  // Then this function's locals go, the window manager with every window
  // (its steps: WindowManager's destructor), and LogScope's steps last.
  mitcad::shutdown::step(QStringLiteral("the window manager and the start-up's objects go"));
  return status;
}

} // namespace

int main(int argc, char* argv[]) {
  // A trial package's identity (mitcad#5973) before anything asks for the
  // version or the folders, also in the import worker.
  mitcad::loadTrialIdentity();
  // --version answers before any window, display or log is set up (a run
  // without a display, as in the release's build root, and its output
  // reaches a pipe even if a later teardown would crash).
  for (int index = 1; index < argc; ++index) {
    if (std::strcmp(argv[index], "--version") == 0 || std::strcmp(argv[index], "-v") == 0) {
      std::printf("%s %s\n", qPrintable(mitcad::programName()), qPrintable(mitcad::runningVersion(MITCAD_VERSION)));
      for (const QString& line : mitcad::trialVersionLines()) {
        std::printf("%s\n", qPrintable(line));
      }
      std::fflush(stdout);
      return 0;
    }
    // Which chat references this installation reads (mitcad#5480), as the
    // chat panel logs it, without a window or a display: Qt's plugin
    // folders (qt.conf) need only the core application. The package checks
    // read it from the installed program.
    if (std::strcmp(argv[index], "--chat-references") == 0) {
      int coreArgc = 1;
      QCoreApplication core(coreArgc, argv);
      std::printf("%s\n", qPrintable(mitcad::agent::referenceFormatsLine()));
      std::fflush(stdout);
      return 0;
    }
    // Whether this installation can read gamepads (mitcad#7318): the package
    // checks ask the installed program, which looks where Test Flight does.
    if (std::strcmp(argv[index], "--gamepads") == 0) {
      int coreArgc = 1;
      QCoreApplication core(coreArgc, argv);
      std::printf("%s\n", qPrintable(mitcad::gamepadsLine(mitcad::gamepadLibraryName())));
      std::fflush(stdout);
      return 0;
    }
  }
  // The window, the document session and the autosave are gone here, and
  // QApplication's post routines have run (a staged restart or update was
  // started); a face of a cancelled display meshing that never ended, or
  // an import call the watchdog gave up, or a lock's release the service
  // did not answer (mitcad#6469), must not see the static
  // destructors (mitcad#936).
  const int status = runApplication(argc, argv);
  return mitcad::endProcess(status, mitcad::RemoteTask::abandonedAny());
}
