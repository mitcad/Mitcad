// SPDX-License-Identifier: MIT
#include "ReportCenter.hpp"

#ifdef _WIN32
#include <stdlib.h>
#endif

#include <algorithm>
#include <cstddef>
#include <exception>
#include <utility>
#include <vector>

#include <QApplication>
#include <QGuiApplication>
#include <QKeySequence>
#include <QCheckBox>
#include <QClipboard>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QEvent>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QImage>
#include <QJsonArray>
#include <QLocale>
#include <QMainWindow>
#include <QMessageBox>
#include <QPixmap>
#include <QPushButton>
#include <QScreen>
#include <QSettings>
#include <QStandardPaths>
#include <QSysInfo>
#include <QTemporaryFile>
#include <QTime>
#include <QTimer>
#include <QtLogging>

#include <Standard_Version.hxx>

#include "cloud/CloudClient.hpp"
#include "cloud/CloudConsent.hpp"
#include "files/RecentDesigns.hpp"
#include "framework/AppSettings.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DebugLog.hpp"
#include "framework/DisplayPlatform.hpp"
#include "framework/Dialogs.hpp"
#include "framework/HangWatchdog.hpp"
#include "framework/OutsideProgram.hpp"
#include "framework/PaintWatch.hpp"
#include "framework/SessionLog.hpp"
#include "framework/TestSync.hpp"
#include "platform/MacChrome.hpp"
#include "report/CrashHandler.hpp"
#include "report/FeedbackRegion.hpp"
#include "report/RegionPicker.hpp"
#include "report/ReportDialogs.hpp"
#include "mcp/LogRing.hpp"
#include "render/RenderClient.hpp"
#include "render/RenderDevice.hpp"
#include "render/RenderWorkerChoice.hpp"
#include "render/RenderWorkerFailure.hpp"
#include "webbrowser/BrowserDiagnostics.hpp"
#include "webbrowser/BrowserModuleLoad.hpp"
#include "../mcp/LogNames.hpp"

// The Rust panic hook's sink (core/ffi/src/panic_note.rs).
extern "C" void mitcad_set_panic_sink(void (*sink)(const char* message, std::size_t length));

namespace mitcad {
namespace {

// Offered reports kept in the crash folder.
constexpr int kKeptReports = 20;
// Recent actions kept for reports.
constexpr int kActions = 32;
// The log ring's lines a design's zip takes (mitcad#1795): all it keeps.
constexpr int kZipLogLines = 5000;
// Whether the start offers the crashes of earlier runs.
bool g_offerEarlier = true;
// Send Feedback on a Region (mitcad#2616): the time the system takes to
// draw again what the hidden overlay covered, before the screen is read.
constexpr int kRegionSettleMs = 200;

void notePanic(const char* message, std::size_t length) { crash::noteMessage(message, length); }

// The web browser component's state into the crash handler as the module
// publishes it (mitcad#5139): a crash inside the browser's runtime then
// says what the browser was doing. The module sets the application
// object's property; its change reaches the application's own event
// filters.
class BrowserStateWatch : public QObject {
public:
  using QObject::QObject;

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::DynamicPropertyChange && watched == QCoreApplication::instance() &&
        static_cast<QDynamicPropertyChangeEvent*>(event)->propertyName() ==
            QByteArray(browserdiag::kStateProperty)) {
      const QStringList lines = browserdiag::componentBrowserDiagnostics(watched);
      crash::setBrowser(lines.join(QStringLiteral(" | ")).toUtf8().constData());
    }
    return QObject::eventFilter(watched, event);
  }
};

// CEF's log in the browsing profile (CefEngine.cpp): its last whole lines
// (at most 64 KB) and when it last changed (seconds since 1970; 0: no
// log), for the report of a crash inside the browser's runtime.
qint64 readBrowserLog(QByteArray* tail) {
  QFile file(QDir(browserProfileFolder()).filePath(QStringLiteral("cef.log")));
  if (!file.open(QIODevice::ReadOnly)) {
    return 0;
  }
  constexpr qint64 kTail = 64 * 1024;
  const qint64 start = std::max<qint64>(0, file.size() - kTail);
  if (!file.seek(start)) {
    return 0;
  }
  *tail = file.read(kTail);
  if (start > 0) {
    // Begun inside a line: from the next one.
    const qsizetype end = tail->indexOf('\n');
    *tail = end < 0 ? QByteArray() : tail->mid(end + 1);
  }
  return std::max<qint64>(1, QFileInfo(file.fileName()).lastModified().toSecsSinceEpoch());
}

QString processLabel(const QString& process) {
  if (process == QStringLiteral("import-worker")) {
    return ReportCenter::tr("import process");
  }
  if (process == QStringLiteral("render-worker")) {
    return ReportCenter::tr("render process");
  }
  return ReportCenter::tr("application");
}

// "mitcad::MainWindow::save" of a frame's "mitcad::MainWindow::save() const".
QString shortSymbol(const QString& symbol) {
  QString name = symbol.section(QLatin1Char('('), 0, 0);
  return name.size() > 80 ? name.left(77) + QStringLiteral("…") : name;
}

QString oneLine(const QString& text) { return QString(text).replace(QLatin1Char('\n'), QStringLiteral(" | ")); }

// Send Feedback's form moved off the chat Refine with AI showed
// (mitcad#2626): beside it, on its left where the screen has the room,
// else on its right; left where it is when it does not cover the chat or
// neither side has the room.
void keepBeside(QWidget* form, const QRect& chat) {
  if (form == nullptr || chat.isNull()) {
    return;
  }
  const QRect frame = form->frameGeometry();
  if (!frame.intersects(chat)) {
    return;
  }
  const QScreen* screen = form->screen();
  const QRect room = screen != nullptr ? screen->availableGeometry() : QRect();
  if (room.isNull()) {
    return;
  }
  const int left = chat.left() - frame.width();
  const int right = chat.right() + 1;
  int x = frame.left();
  if (left >= room.left()) {
    x = left;
  } else if (right + frame.width() <= room.right() + 1) {
    x = right;
  } else {
    return;
  }
  form->move(x, frame.top());
  qInfo().noquote() << QStringLiteral("Send Feedback: the form moved beside the chat");
}

// The names a report's log is masked for (mitcad#6885): those this run has
// read, the recent files and the projects MitCad knows (mitcad#3072: Open
// Recent, the Open dialog and the Projects panel list them by their
// folders' names).
report::KnownNames knownNames() {
  report::KnownNames names = report::rememberedNames();
  names.files << QSettings().value(recent::recentFilesKey()).toStringList();
  for (const QString& root : ProjectsSettings::load().known) {
    names.projects << QFileInfo(QDir::cleanPath(root)).fileName();
  }
  return names;
}

} // namespace

void openExternalUrl(const QUrl& url) {
  if (qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") != 0) {
    qInfo().noquote() << QStringLiteral("Open URL (test, not opened): %1").arg(QString::fromLatin1(url.toEncoded()));
    return;
  }
  QDesktopServices::openUrl(url);
}

ReportCenter::ReportCenter(QMainWindow& window, Host host, QObject* parent)
    : QObject(parent), m_window(window), m_host(std::move(host)) {}

QString ReportCenter::crashDirectory() {
  const QString set = qEnvironmentVariable("MITCAD_CRASH_DIR");
  if (!set.isEmpty()) {
    return set;
  }
  return QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + QStringLiteral("/crashes");
}

void ReportCenter::prepareCrashReports() {
  const QString directory = crashDirectory();
  QDir().mkpath(directory);
  // MitCad's own variables, not passed to outside programs (mitcad#4099).
  keepUserValue("MITCAD_CRASH_DIR");
#ifdef _WIN32
  crash::setDirectory(QDir::toNativeSeparators(directory).toUtf8().constData());
  // The workers inherit the folder and whose they are (wide, for folders
  // outside the code page).
  _wputenv_s(L"MITCAD_CRASH_DIR", reinterpret_cast<const wchar_t*>(QDir::toNativeSeparators(directory).utf16()));
#else
  crash::setDirectory(QFile::encodeName(directory).constData());
  qputenv("MITCAD_CRASH_DIR", QFile::encodeName(directory));
#endif
  setOwnVariable("MITCAD_CRASH_PARENT", QByteArray::number(QCoreApplication::applicationPid()));
  // Windows minidumps beside the session logs (mitcad#1896), the workers'
  // too.
  const QString dumps = DebugLog::defaultFolder();
  QDir().mkpath(dumps);
#ifdef _WIN32
  crash::setDumpDirectory(QDir::toNativeSeparators(dumps).toUtf8().constData());
  _wputenv_s(L"MITCAD_CRASH_DUMP_DIR", reinterpret_cast<const wchar_t*>(QDir::toNativeSeparators(dumps).utf16()));
#else
  crash::setDumpDirectory(QFile::encodeName(dumps).constData());
#endif
  notePanics();
  // The web browser component's state for a crash's report (mitcad#5139).
  static bool watching = false;
  if (!watching && QCoreApplication::instance() != nullptr) {
    watching = true;
    QCoreApplication::instance()->installEventFilter(new BrowserStateWatch(QCoreApplication::instance()));
  }
}

void ReportCenter::notePanics() { mitcad_set_panic_sink(&notePanic); }

QString ReportCenter::issueTracker() {
  const QString set = QSettings().value(QStringLiteral("reports/issueUrl")).toString().trimmed();
  return set.isEmpty() ? QStringLiteral(MITCAD_ISSUE_URL) : set;
}

void ReportCenter::registerCommands(CommandRegistry& registry) {
  CommandDef feedback;
  feedback.id = QStringLiteral("help.send_feedback");
  feedback.name = tr("Send Feedback…");
  feedback.icon = QStringLiteral("feedback");
  feedback.kind = CommandDef::Kind::Action;
  feedback.mode = CommandDef::Mode::Any;
  feedback.tooltip = tr("Report a problem or suggest an improvement");
  feedback.keywords = {QStringLiteral("bug"), QStringLiteral("report"), QStringLiteral("issue"),
                       QStringLiteral("tweak"), QStringLiteral("feature"), QStringLiteral("problem"),
                       QStringLiteral("feedback"), QStringLiteral("question")};
  feedback.duringCommands = true;
  // Also while the model computes (mitcad#4673): the form, the screenshot
  // and the logs read nothing of the design; the design itself is taken
  // once the computation ends (previewAndSend).
  feedback.whileModelBusy = true;
  feedback.run = [this] { sendFeedback(); };
  registry.add(feedback);

  // Help › My Reports (mitcad#1961): the reports sent to MitCad Cloud.
  CommandDef reports;
  reports.id = QStringLiteral("help.my_reports");
  reports.name = tr("My Reports…");
  reports.icon = QStringLiteral("my-reports");
  reports.kind = CommandDef::Kind::Action;
  reports.mode = CommandDef::Mode::Any;
  reports.tooltip = tr("The reports you sent to MitCad Cloud, their status and the replies");
  reports.keywords = {QStringLiteral("bug"), QStringLiteral("report"), QStringLiteral("feedback"),
                      QStringLiteral("status"), QStringLiteral("reply"), QStringLiteral("mitcad cloud")};
  reports.duringCommands = true;
  reports.run = [this] {
    // My Reports shows the new notices and marks them read.
    if (m_unread != 0) {
      m_unread = 0;
      emit noticesChanged();
    }
    // With MitCad Cloud on, My Reports is the account's page on the web
    // (owner 23.11.2026: no dialog): signed in through the one-time link,
    // else the page as it is. The dialog stays for reports without the
    // cloud's account: the app's own identity has no page on the web.
    if (cloudOn() && !cloudInstallation() && m_cloud.service) {
      const QString path = QStringLiteral("/account/reports");
      const QString page = m_cloud.service() + path;
      qInfo().noquote() << QStringLiteral("My reports: opened in MitCad Cloud");
      if (m_cloud.openInCloud) {
        m_cloud.openInCloud(path, [page](bool opened, const QString&) {
          if (!opened) {
            openExternalUrl(QUrl(page));
          }
        });
      } else {
        openExternalUrl(QUrl(page));
      }
      return;
    }
    showMyReports();
  };
  registry.add(reports);

  // Send Feedback on a Region (mitcad#2616): F9, then a drag over MitCad.
  m_registry = &registry;
  CommandDef region;
  region.id = QStringLiteral("help.send_feedback_region");
  region.name = tr("Send Feedback on a Region…");
  region.icon = QStringLiteral("feedback-region");
  region.kind = CommandDef::Kind::Action;
  region.mode = CommandDef::Mode::Any;
  region.shortcut = QKeySequence(Qt::Key_F9);
  region.tooltip = tr("Reports a problem with the part of MitCad you drag over as the screenshot");
  region.keywords = {QStringLiteral("bug"),        QStringLiteral("report"), QStringLiteral("issue"),
                     QStringLiteral("screenshot"), QStringLiteral("region"), QStringLiteral("area"),
                     QStringLiteral("snip"),       QStringLiteral("problem"), QStringLiteral("feedback")};
  region.duringCommands = true;
  region.whileModelBusy = true; // as Send Feedback (mitcad#4673)
  region.run = [this] { sendFeedbackOnRegion(); };
  registry.add(region);
}

void ReportCenter::setOfferEarlierCrashes(bool offer) { g_offerEarlier = offer; }

void ReportCenter::startUp() {
  const QString directory = crashDirectory();
  m_watcher = new QFileSystemWatcher(this);
  if (QDir(directory).exists()) {
    m_watcher->addPath(directory);
  }
  connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, [this] { scanCrashes(false); });
  m_offerTimer = new QTimer(this);
  m_offerTimer->setInterval(250);
  // Leave timer delivery before a modal report enters its nested event loop:
  // other Qt timers must keep running while the report waits for input.
  connect(m_offerTimer, &QTimer::timeout, this, &ReportCenter::offerNext, Qt::QueuedConnection);
  QTimer::singleShot(0, this, [this] {
    scanCrashes(g_offerEarlier);
    offerEndedSession();
  });
  // MitCad Cloud (mitcad#1961): reports that waited go once signed in.
  m_waitingTimer = new QTimer(this);
  m_waitingTimer->setInterval(10 * 60 * 1000);
  connect(m_waitingTimer, &QTimer::timeout, this, [this] { sendWaiting(true); });
  m_waitingTimer->start();
  QTimer::singleShot(30 * 1000, this, [this] { sendWaiting(true); });

  // Test crashes (MITCAD_TEST_CRASH), once the window shows.
  if (crash::testCrashRequested("app")) {
    QTimer::singleShot(500, this, [] {
      qInfo().noquote() << QStringLiteral("Crashing for a test (MITCAD_TEST_CRASH=app)");
      crash::crashNow();
    });
  } else if (crash::testCrashRequested("app-exception")) {
    // Exercise an uncaught exception (mitcad#773). A noexcept slot keeps it
    // from reaching Application::notify's recoverable event boundary.
    QTimer::singleShot(500, this, []() noexcept {
      qInfo().noquote() << QStringLiteral("Throwing for a test (MITCAD_TEST_CRASH=app-exception)");
      crash::throwNow();
    });
  } else if (crash::testCrashRequested("model-worker")) {
    QTimer::singleShot(500, this, [this] {
      qInfo().noquote() << QStringLiteral("Crashing the model's worker thread for a test (MITCAD_TEST_CRASH=model-worker)");
      m_host.onModelWorker([] { crash::crashNow(); });
    });
  } else if (const char* end = crash::testEndRequested("app")) {
    // An end that no handler of MitCad's is called for (mitcad#7060).
    QTimer::singleShot(500, this, [end] {
      qInfo().noquote() << QStringLiteral("Ending for a test (MITCAD_TEST_CRASH=app-%1)").arg(QLatin1String(end));
      crash::endNow(end);
    });
  }
}

void ReportCenter::noteAction(const QString& action) {
  m_actions << QTime::currentTime().toString(QStringLiteral("HH:mm:ss")) + QLatin1Char(' ') + action;
  while (m_actions.size() > kActions) {
    m_actions.removeFirst();
  }
  crash::noteAction(action.toUtf8().constData());
  // What a hang's line names (mitcad#1896).
  HangWatchdog::noteActivity(action);
}

void ReportCenter::setGraphics(const QString& renderer, const QString& version) {
  m_renderer = renderer;
  m_glVersion = version;
}

QString ReportCenter::recentActions() const { return m_actions.join(QLatin1Char('\n')); }

QString ReportCenter::diagnostics(const report::CrashReport* crash) const {
  QStringList lines;
  lines << QStringLiteral("MitCad %1").arg(QApplication::applicationVersion());
  if (const QString trial = trialReportLine(); !trial.isEmpty()) {
    lines << trial; // which trial, and its commit (mitcad#5973)
  }
  lines << QStringLiteral("System: %1 (%2 %3, %4)")
               .arg(QSysInfo::prettyProductName(), QSysInfo::kernelType(), QSysInfo::kernelVersion(),
                    QSysInfo::currentCpuArchitecture());
  lines << QStringLiteral("Qt %1, Open CASCADE Technology %2").arg(QString::fromLatin1(qVersion()),
                                                                   QString::fromLatin1(OCC_VERSION_COMPLETE));
  lines << QStringLiteral("Graphics: %1%2")
               .arg(m_renderer.isEmpty() ? QStringLiteral("not known yet") : m_renderer,
                    m_glVersion.isEmpty() ? QString() : QStringLiteral(", OpenGL ") + m_glVersion);
  // Which platform Qt ran on (Linux: native Wayland, or X11 and its OpenGL
  // integration; mitcad#4344), a crash's as the crashed run wrote it.
  if (const QString display = report::displayPlatformDiagnosticsLine(
          displayPlatformLine(), crash != nullptr, crash != nullptr ? crash->display : QString());
      !display.isEmpty()) {
    lines << display;
  }
  // The worker as shipped or the user's own (mitcad#1332), without its path;
  // the device the setting renders on, the build's GPU types and why none
  // of them was found (mitcad#5527). A report of a crash does not start the
  // worker to list them: it gives what this run listed, if anything.
  const render::RenderDeviceList listed = render::RenderClient::deviceList(crash == nullptr);
  lines << QStringLiteral("Rendered view: render device setting %1, %2, %3 render worker")
               .arg(listed.settingDiagnostics(render::renderDeviceChoice()),
                    listed.gpuTypesDiagnostics(m_renderer),
                    render::pickedWorker().isEmpty() ? QStringLiteral("the shipped") : QStringLiteral("an own"));
  // Not listed for a crash's report: the GPU types that a worker which
  // rendered in this run skipped (mitcad#8167).
  if (const QString skipped = render::workerSkippedGpuTypes(); listed.devices.isEmpty() && !skipped.isEmpty()) {
    lines << QStringLiteral("Rendered view: GPU types not used: %1").arg(skipped);
  }
  // The worker's renderer thread that failed last in this run (mitcad#2686):
  // why, the render device, the stage it reached and the memory figures.
  if (const QString& failure = render::lastWorkerFailure(); !failure.isEmpty()) {
    lines << QStringLiteral("Rendered view: the render worker stopped: %1").arg(failure);
  }
  // The ratio the window draws at now, read when the report is made (after a
  // scale or display change too), as the log's "Device pixel ratio" line
  // has it (mitcad#2923): with fractional scaling the screen's own ratio can
  // be the next whole number (2 while the window draws at 1.35).
  lines << report::windowDiagnosticsLine(
      chromeStyle() == ChromeStyle::Floating ? QStringLiteral("floating") : QStringLiteral("docked"),
      m_window.width(), m_window.height(), m_window.devicePixelRatioF());
  lines << QStringLiteral("Locale: %1").arg(QLocale::system().name());
  // Whether the window's widgets reached the screen the last time it was
  // shown or left the Start page (mitcad#3565, framework/PaintWatch.hpp):
  // a page that seems to stay after New Design was left or not.
  if (const QString check = PaintWatch::lastCheck(); !check.isEmpty()) {
    lines << QStringLiteral("Paint check %1").arg(check);
  }
  // Component from Web's browser when the window was used this run (mitcad#1906):
  // how it draws WebGL, the GPU process's failures, the pages' last errors.
  lines << browserdiag::componentBrowserDiagnostics(QCoreApplication::instance());
  // A crash's: the browser as the crashed run recorded it, and for a crash
  // inside the browser's runtime the end of CEF's log, where Chromium
  // writes the check that failed (mitcad#5139).
  if (crash != nullptr) {
    QByteArray tail;
    const qint64 changed = report::crashInBrowserRuntime(crash->stack) ? readBrowserLog(&tail) : 0;
    lines << report::crashBrowserDiagnostics(*crash, tail, changed);
  }
  return lines.join(QLatin1Char('\n'));
}

// ---------------------------------------------------------------------------
// Help > Send Feedback

void ReportCenter::sendFeedback() {
  if (m_sendingFiles) {
    qInfo().noquote() << QStringLiteral("Send Feedback: a report is being sent");
    m_host.showHint(tr("A report is being sent. Send another one when it is done."));
    return;
  }
  // One form at a time (mitcad#2626): it does not block the window, so a
  // second Send Feedback brings the open one to the front. When the
  // account changed since it opened, the form follows it in place with
  // what the user wrote and chose (mitcad#3295); it is never closed for it.
  if (!m_feedbackForm.isNull()) {
    const QString account = cloudEnabled() ? cloudAccount() : QString();
    if (account == m_feedbackAccount) {
      qInfo().noquote() << QStringLiteral("Send Feedback: the form is open already");
    } else {
      refreshFeedbackForm();
    }
    m_feedbackForm->raise();
    m_feedbackForm->activateWindow();
    return;
  }
  // The window as it is, before the form covers it.
  showFeedbackForm(m_window.grab().toImage(), report::FeedbackStart::Window);
}

void ReportCenter::refreshFeedbackForm() {
  if (m_feedbackForm.isNull() || m_feedbackPreviewing) {
    return;
  }
  // The same account: the form is as it should be (a sign-in that did not
  // finish gives its strip back itself).
  const QString account = cloudEnabled() ? cloudAccount() : QString();
  if (account == m_feedbackAccount) {
    return;
  }
  if (account.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Send Feedback: the form keeps its draft without an account now");
  } else {
    qInfo().noquote() << QStringLiteral("Send Feedback: the form keeps its draft for the account signed in now");
  }
  m_feedbackAccount = account;
  const report::FeedbackCloud cloud = feedbackCloud();
  resetCloudPolicy();
  loadCloudPolicy(static_cast<bool>(cloud.withoutAccount));
  m_feedbackForm->setCloud(cloud);
}

void ReportCenter::showFeedbackForm(const QImage& screenshot, report::FeedbackStart start, bool screenshotEmpty) {
  // A region's form (mitcad#2616) replaces a form left open: the form does
  // not block the window (mitcad#2626), so F9 can come while it shows.
  if (!m_feedbackForm.isNull()) {
    qInfo().noquote() << QStringLiteral("Send Feedback: the open form gives way to the region's");
    m_feedbackForm->reject();
  }
  m_feedbackAccount = cloudEnabled() ? cloudAccount() : QString();
  const bool designOpen = m_host.designOpen && m_host.designOpen();
  // The file the open design was imported from (mitcad#4670), as the form
  // shows it.
  const report::ImportedFile imported =
      designOpen && m_host.importedFile ? m_host.importedFile() : report::ImportedFile();
  m_withoutAccount = false;
  const auto preview = [this, imported](const report::Feedback& feedback) {
    report::Report report;
    report.kind = feedback.kind;
    const QString summary = feedback.summary.isEmpty() ? tr("Feedback") : feedback.summary;
    report.title = report::feedbackTitle(feedback.kind, summary);
    report.sections << report::Section{QStringLiteral("description"), QStringLiteral("Description"),
                                       feedback.description, true, false, true};
    if (!feedback.contact.isEmpty()) {
      report.sections << report::Section{QStringLiteral("contact"), QStringLiteral("Contact"), feedback.contact,
                                         true, false, false};
    }
    if (feedback.kind == QStringLiteral("bug") && !m_actions.isEmpty()) {
      report.sections << report::Section{QStringLiteral("actions"), QStringLiteral("Recent actions"),
                                         recentActions(), true, true, true};
    }
    // Refine with AI filled the form (mitcad#2626): the triage knows it;
    // nothing of the chat's conversation goes with the report.
    const QString diagnosed = feedback.aiRefined
                                  ? diagnostics() + QLatin1Char('\n') + feedback_refine::diagnosticsLine()
                                  : diagnostics();
    report.sections << report::Section{QStringLiteral("diagnostics"), QStringLiteral("Diagnostics"), diagnosed,
                                       feedback.diagnostics, true, true};
    // The route as it is now (mitcad#3295): the preview names it and takes
    // only what the form holds for it; the form follows a sign-in in the
    // preview once that is cancelled.
    m_feedbackPreviewing = true;
    m_feedbackClosed = false;
    const bool sent = previewAndSend(report, feedback.screenshot, m_feedbackForm.data(), feedback.includeDesign,
                                     feedback.includeLogs, feedback.files, feedback.screenshotPrivate,
                                     feedback.includeImported ? imported : report::ImportedFile());
    m_feedbackPreviewing = false;
    m_feedbackClosed = false;
    if (!sent) {
      if (!m_feedbackForm.isNull() && m_feedbackForm->isHidden()) {
        // Hidden while its files were packed (mitcad#7096): with its draft.
        showDialog(m_feedbackForm.data());
        m_feedbackForm->raise();
        m_feedbackForm->activateWindow();
        qInfo().noquote() << QStringLiteral("Send Feedback: the form shows again with its draft");
      }
      refreshFeedbackForm();
    }
    return sent;
  };
  const report::FeedbackCloud cloud = feedbackCloud();
  // Read the current limit while the form is filled (mitcad#5194).
  resetCloudPolicy();
  loadCloudPolicy(static_cast<bool>(cloud.withoutAccount));
  // Not modal (mitcad#2626): the window, and the chat's panel or card in
  // either layout, take input while the form is open, so that Refine with
  // AI's conversation runs beside it. The preview and the questions it
  // opens are modal as before.
  auto* dialog = new report::FeedbackDialog(screenshot, designOpen, preview, &m_window, cloud, start);
  dialog->setImportedFile(imported);
  dialog->setAttribute(Qt::WA_DeleteOnClose);
  dialog->setModal(false);
  m_feedbackForm = dialog;
  if (screenshotEmpty) {
    // A region's picture that shows nothing (mitcad#3961): not attached;
    // the form says so and offers Try Again.
    dialog->setScreenshot(screenshot, true);
  }
  connect(dialog, &report::FeedbackDialog::regionAgain, this, [this, dialog] { pickRegionAgain(dialog); });
  connect(dialog, &QDialog::finished, this, [this, dialog](int result) {
    // Deleted later (WA_DeleteOnClose; once its preview has returned,
    // FeedbackDialog::preview); done now.
    if (m_feedbackForm == dialog) {
      m_feedbackForm.clear();
      if (m_feedbackPreviewing) {
        // Closed while its preview waited for MitCad Cloud's policy: the
        // wait ends now (mitcad#7095).
        m_feedbackClosed = true;
        if (m_cloudWait != nullptr) {
          m_cloudWait->quit();
        }
      }
    }
    if (result != QDialog::Accepted) {
      qInfo().noquote() << QStringLiteral("Send Feedback cancelled");
    } else {
      qInfo().noquote() << QStringLiteral("Send Feedback: the form closed after Send");
    }
    m_withoutAccount = false;
    // A chat Refine with AI showed goes with the form.
    if (m_ai.done) {
      m_ai.done();
    }
  });
  if (m_ai.ready && m_ai.ask) {
    report::FeedbackAi ai;
    ai.ready = m_ai.ready;
    ai.lookFor = m_ai.lookFor;
    ai.design = m_ai.design ? m_ai.design() : QString();
    QPointer<report::FeedbackDialog> form(dialog);
    ai.ask = [this, form](const QString& text, const QString& context, const QByteArray& shot) {
      m_ai.ask(text, context, shot);
      // The form off the chat it showed, beside it on the screen.
      if (!form.isNull() && m_ai.chatArea) {
        keepBeside(form.data(), m_ai.chatArea());
      }
    };
    dialog->setAi(std::move(ai));
  }
  qInfo().noquote() << QStringLiteral("Send Feedback: the form shows");
  showDialog(dialog);
  dialog->raise();
  dialog->activateWindow();
  qInfo().noquote() << QStringLiteral("Send Feedback: the window takes input beside the form: %1")
                           .arg(QApplication::activeModalWidget() == nullptr ? QStringLiteral("yes")
                                                                             : QStringLiteral("no"));
}

report::FeedbackCloud ReportCenter::feedbackCloud() {
  report::FeedbackCloud cloud;
  // MitCad Cloud off (mitcad#2322): Sign In… and Send Without an Account
  // are the one-time connection that turns it on and accepts its terms.
  // The form can read the public report limit without connecting.
  const bool enabled = cloudEnabled();
  // Not available (mitcad#2988): the public issue list only, no offer of
  // the cloud (cloudEnabled() is false, so nothing below reaches it).
  cloud.available = cloudAvailable();
  cloud.turnsOn = !enabled && cloud.available;
  if (!enabled && m_cloud.service) {
    cloud.termsUrl = cloudTermsUrl(m_cloud.service());
  }
  if (enabled) {
    cloud.account = cloudAccount();
    cloud.myReports = [this] { showMyReports(); };
  }
  // While off, the cloud's controller turns it on once the sign-in (or the
  // app's identity, registered at the first Send) succeeds: on means
  // connected (cloud/CloudConsent.hpp), so a cancelled sign-in or a form
  // cancelled before the first Send leaves it off.
  // The sign-in's dialog is modal: once it is over, finished or not, the
  // open form follows the route with its draft (mitcad#3295); the
  // controller's accountChanged comes before it records the cloud as on.
  if (m_cloud.signIn && cloud.available) {
    cloud.signIn = [this] {
      m_cloud.signIn();
      refreshFeedbackForm();
    };
  }
  // Without an account (mitcad-cloud#36): register only on the first Send.
  if (cloud.available && !cloudOn() && m_cloud.registerInstallation && m_cloud.run && m_cloud.service) {
    cloud.withoutAccount = [this] { m_withoutAccount = true; };
  }
  cloud.withoutAccountChosen = m_withoutAccount;
  cloud.openLink = [](const QUrl& url) { openExternalUrl(url); };
  if (cloudOn()) {
    cloud.similar = [this](const QString& query, std::function<void(const QJsonArray&)> done) {
      m_cloud.run({{QStringLiteral("cmd"), QStringLiteral("feedback_similar")},
                   {QStringLiteral("service"), m_cloud.service()},
                   {QStringLiteral("q"), query}},
                  [done = std::move(done)](const QJsonObject& answer) {
                    done(answer.value(QStringLiteral("items")).toArray());
                  });
    };
    cloud.meToo = [this](const QString& issue, std::function<void(bool)> done) {
      m_cloud.run({{QStringLiteral("cmd"), QStringLiteral("feedback_me_too")},
                   {QStringLiteral("service"), m_cloud.service()},
                   {QStringLiteral("issue_id"), issue},
                   {QStringLiteral("diagnostics"), report::mask(diagnostics(), report::currentMaskContext())},
                   {QStringLiteral("version"), QApplication::applicationVersion()},
                   {QStringLiteral("platform"), report::cloudPlatform()}},
                  [done = std::move(done)](const QJsonObject& answer) {
                    done(!answer.value(QStringLiteral("error")).isObject());
                  });
    };
    // The report kinds open to the user now (mitcad#2725); not known (an
    // error): every kind open, the service decides at Send.
    cloud.reportKinds = [this](std::function<void(const QJsonObject&)> done) {
      m_cloud.run({{QStringLiteral("cmd"), QStringLiteral("feedback_report_kinds")},
                   {QStringLiteral("service"), m_cloud.service()}},
                  [done = std::move(done)](const QJsonObject& answer) {
                    if (answer.value(QStringLiteral("error")).isObject()) {
                      qInfo().noquote() << QStringLiteral("Feedback kinds: not read (%1); every kind open")
                                               .arg(cloudErrorClass(answer));
                      done(QJsonObject());
                      return;
                    }
                    done(answer.value(QStringLiteral("open")).toObject());
                  });
    };
  }
  return cloud;
}

void ReportCenter::setAi(AiHooks hooks) {
  m_ai = std::move(hooks);
  aiStateChanged();
}

void ReportCenter::aiStateChanged() {
  if (!m_feedbackForm.isNull()) {
    m_feedbackForm->aiStateChanged();
  }
}

bool ReportCenter::feedbackFormOpen() const { return !m_feedbackForm.isNull() && m_feedbackForm->isVisible(); }

QJsonObject ReportCenter::refineFeedback(const QJsonObject& arguments, QString* error) {
  if (!feedbackFormOpen()) {
    *error = feedback_refine::noFormText();
    return {};
  }
  return m_feedbackForm->refine(arguments, error);
}

// ---------------------------------------------------------------------------
// Send Feedback on a Region (mitcad#2616)

void ReportCenter::sendFeedbackOnRegion() {
  if (m_regionPicker) {
    // Already picking: the key held repeats, or the menu chose it again.
    return;
  }
  if (m_sendingFiles) {
    qInfo().noquote() << QStringLiteral("Feedback region: a report is being sent");
    m_host.showHint(tr("A report is being sent. Send another one when it is done."));
    return;
  }
  if (QApplication::activeModalWidget() != nullptr) {
    qInfo().noquote() << QStringLiteral("Feedback region: not while a dialog is open");
    restoreRegionForm();
    return;
  }
  if (QGuiApplication::mouseButtons() != Qt::NoButton || QWidget::mouseGrabber() != nullptr) {
    qInfo().noquote() << QStringLiteral("Feedback region: not during a drag");
    restoreRegionForm();
    return;
  }
  QWidget* host = m_window.window();
  // What the overlay covers: MitCad's windows that show (the main window,
  // Floating chrome's panels and cards, the chat card, a dialog that is not
  // modal).
  QRect area;
  for (QWidget* top : QApplication::topLevelWidgets()) {
    const Qt::WindowType type = top->windowType();
    if (!top->isVisible() || top->isMinimized() || type == Qt::ToolTip || type == Qt::Popup ||
        top->testAttribute(Qt::WA_DontShowOnScreen)) {
      continue;
    }
    area = area.isNull() ? top->frameGeometry() : area.united(top->frameGeometry());
  }
  QList<QRect> screens;
  for (const QScreen* screen : QGuiApplication::screens()) {
    screens.append(screen->geometry());
  }
  // The command's key, as Keyboard Shortcuts has it: held through the drag,
  // its release takes the region.
  int heldKey = Qt::Key_unknown;
  if (m_registry != nullptr) {
    const QKeySequence key = m_registry->shortcut(QStringLiteral("help.send_feedback_region"));
    if (!key.isEmpty()) {
      heldKey = key[static_cast<uint>(key.count() - 1)].key();
    }
  }
  auto* picker = new report::RegionPicker(area, screens, heldKey, host);
  m_regionPicker = picker;
  connect(picker, &report::RegionPicker::picked, this, [this, picker](const QRect& region) {
    picker->deleteLater();
    regionPicked(region);
  });
  connect(picker, &report::RegionPicker::canceled, this, [this, picker] {
    picker->deleteLater();
    restoreRegionForm();
  });
  if (!picker->start()) {
    qInfo().noquote() << QStringLiteral("Feedback region: canceled (MitCad's windows are on no screen)");
    picker->deleteLater();
    restoreRegionForm();
    return;
  }
  qInfo().noquote() << QStringLiteral("Feedback region: picking");
}

void ReportCenter::regionPicked(const QRect& region) {
  const QPoint at = m_window.mapFromGlobal(region.topLeft());
  qInfo().noquote() << QStringLiteral("Feedback region: %1x%2 at the window's (%3, %4)")
                           .arg(region.width())
                           .arg(region.height())
                           .arg(at.x())
                           .arg(at.y());
  // The overlay is hidden: the picture once the system has drawn what it
  // covered again, without the dimming and the rectangle.
  TestSync::singleShot(kRegionSettleMs, this, [this, region] {
    QImage screen;
    if (mac::screenCaptureAllowed()) {
      screen = report::grabScreenRegion(region);
    }
    // macOS without the Screen Recording permission, a session that does
    // not give the screen (Wayland), or a blank grab (mitcad#3961: a
    // compositor, the 3D view drawn by the graphics card): the window's own
    // picture with the 3D view's frame, cropped to the region (the window's
    // separate panels are not in it).
    const report::RegionPicture picture = report::chooseRegionPicture(screen, [this, region] {
      const QPixmap window = m_host.windowPicture ? m_host.windowPicture() : m_window.grab();
      return report::cropWindowPicture(window.toImage(), m_window.mapToGlobal(QPoint(0, 0)), region);
    });
    qInfo().noquote() << QStringLiteral("Feedback region image: %1x%2 from %3")
                             .arg(picture.image.width())
                             .arg(picture.image.height())
                             .arg(picture.source);
    // Test only (mitcad#3961): MITCAD_FEEDBACK_REGION_DUMP=<path> writes the
    // picture as a PNG, so a visible run can show what it holds; the second
    // picture of a run goes to <path without .png>-2.png and so on.
    const QString dump = qEnvironmentVariable("MITCAD_FEEDBACK_REGION_DUMP");
    if (!dump.isEmpty()) {
      static int dumped = 0;
      ++dumped;
      QString path = dump;
      if (dumped > 1) {
        const QString suffix = QStringLiteral(".png");
        const QString base =
            path.endsWith(suffix, Qt::CaseInsensitive) ? path.left(path.size() - suffix.size()) : path;
        path = QStringLiteral("%1-%2%3").arg(base).arg(dumped).arg(suffix);
      }
      QDir().mkpath(QFileInfo(path).absolutePath());
      if (!picture.image.isNull() && picture.image.save(path, "PNG")) {
        qInfo().noquote() << QStringLiteral("Feedback region image written: %1").arg(path);
      } else {
        qInfo().noquote() << QStringLiteral("Feedback region image not written: %1").arg(logname::file(path));
      }
    }
    if (picture.blank) {
      qInfo().noquote() << QStringLiteral("Feedback region: the picture came out empty");
    }
    if (!m_regionRetry.isNull()) {
      // Try Again in the open form: the new picture in it, its draft kept.
      report::FeedbackDialog* form = m_regionRetry.data();
      m_regionRetry.clear();
      form->setScreenshot(picture.image, picture.blank);
      form->show();
      form->raise();
      form->activateWindow();
      qInfo().noquote() << QStringLiteral("Feedback region: the open form takes the new picture");
      return;
    }
    showFeedbackForm(picture.image, report::FeedbackStart::Region, picture.blank);
  });
}

void ReportCenter::pickRegionAgain(report::FeedbackDialog* form) {
  if (form == nullptr || m_regionPicker) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Feedback region: picking again for the open form");
  // Hidden, not closed: its draft stays, and it is not in the new picture.
  m_regionRetry = form;
  form->hide();
  sendFeedbackOnRegion();
}

void ReportCenter::restoreRegionForm() {
  if (m_regionRetry.isNull()) {
    return;
  }
  report::FeedbackDialog* form = m_regionRetry.data();
  m_regionRetry.clear();
  form->show();
  form->raise();
  form->activateWindow();
  qInfo().noquote() << QStringLiteral("Feedback region: the open form shows again as it was");
}

// ---------------------------------------------------------------------------
// The preview and the delivery

QString ReportCenter::reportsFolder() {
  return QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + QStringLiteral("/reports");
}

bool ReportCenter::previewAndSend(const report::Report& report, const QImage& screenshot, QWidget* parent,
                                  bool includeDesign, bool includeLogs, const QStringList& files,
                                  bool screenshotPrivate, const report::ImportedFile& imported) {
  const QString importedFile = imported.path;
  // Signed in to MitCad Cloud (mitcad#1961), or without an account
  // (mitcad-cloud#36): the report goes there.
  const bool toCloud = cloudRoute();
  // Masked before anyone sees it.
  const report::MaskContext context = report::currentMaskContext();
  report::Report masked = report;
  masked.title = report::mask(report.title, context);
  for (report::Section& section : masked.sections) {
    if (section.masked) {
      section.text = report::mask(section.text, context);
    }
  }
  // The log ring's newest lines (mitcad#269), left out unless the user
  // checks them; the debug log's latest file likewise.
  const std::vector<mcp::LogLine> recent = mcp::logLines(0, mcp::kReportLogLines);
  if (!recent.empty()) {
    // Its designs', projects', components' and files' names too, as in the
    // design's zip (mitcad#6885).
    masked.sections << report::Section{QStringLiteral("log"), QStringLiteral("Recent log"),
                                       report::maskedLog(recent, knownNames(), context), false, true, true};
  }
  const QString logFile = DebugLog::instance().latestFile();
  // Include the logs (mitcad#1896): this session's file and the previous
  // session's, asked for in the form.
  const QStringList sessionLogs = includeLogs ? SessionLog::instance().recentFiles(1) : QStringList();
  const QString tracker = issueTracker();
  const QUrl trackerUrl(tracker);
  const QString destination = trackerUrl.host().isEmpty() ? tracker : trackerUrl.host();
  // Include the design (mitcad#1795): the zip made now, for its size;
  // Send makes it again with the report as sent.
  report::DesignZip design;
  if (includeDesign && m_host.busy && m_host.busy()) {
    // The design is the model's job's while it computes (mitcad#4673: a
    // preview that did not end): not read; the report goes without it, or
    // takes it once the computation has ended. (The zip's name, for the
    // preview's Design section, which says why there is none.)
    design.path = QDir(reportsFolder()).filePath(report::designZipName(masked.title, QDateTime::currentDateTime()));
    design.error = tr("the design is still being computed; send the report without it, or preview the report "
                      "again once the computation has ended");
    qInfo().noquote() << QStringLiteral("Report design zip not made: the model computes");
  } else if (includeDesign) {
    const QString folder = reportsFolder();
    QDir().mkpath(folder);
    design.path = QDir(folder).filePath(report::designZipName(masked.title, QDateTime::currentDateTime()));
    report::Report named = masked;
    named.designZip = QFileInfo(design.path).fileName();
    // The screenshot as a file for the zip while it is made.
    QTemporaryFile shot(QDir(folder).filePath(QStringLiteral("preview-XXXXXX.png")));
    QString shotFile;
    if (!screenshot.isNull() && shot.open() && screenshot.save(&shot, "PNG")) {
      shot.close();
      shotFile = shot.fileName();
    }
    // To MitCad Cloud the screenshot and the logs go as parts of their
    // own, each with its visibility: the zip holds the design and the report.
    // To the issue list the imported file goes into the zip (mitcad#4670),
    // its size counted in the zip's.
    design = toCloud ? writeDesignZip(design.path, report::reportBody(named, QApplication::applicationVersion()),
                                      QString(), QStringList(), false)
                     : writeDesignZip(design.path, report::reportBody(named, QApplication::applicationVersion()),
                                      shotFile, sessionLogs, true, importedFile);
  }
  report::CloudPreview cloud = toCloud ? cloudPreview(files) : report::CloudPreview();
  cloud.imported = imported;
  if (m_windowClosed || m_feedbackClosed) {
    // The window (mitcad#6498) or the form (mitcad#7095) closed while the
    // policy was read: nothing is asked.
    if (!design.path.isEmpty() && design.error.isEmpty()) {
      QFile::remove(design.path);
    }
    if (m_feedbackClosed) {
      qInfo().noquote() << QStringLiteral("Report not sent: the form closed before its preview");
    }
    return false;
  }
  // A region's screenshot is for the developers only (mitcad#2616): its
  // Who Sees It starts private unless an organisation's policy decides.
  if (toCloud && screenshotPrivate && cloud.organisation.isEmpty()) {
    cloud.publicByDefault.insert(QStringLiteral("screenshot"), false);
  }
  report::ReportPreviewDialog dialog(masked, screenshot, destination, parent, logFile, design, sessionLogs, cloud,
                                     importedFile);
  prepareModal(&dialog);
  const bool sent = execDialog(&dialog) == QDialog::Accepted;
  const bool withDesign = sent && dialog.designIncluded();
  // The imported file still included at Send (mitcad#4670), and still there.
  const QString withImported = sent ? dialog.importedFile() : QString();
  if (!design.path.isEmpty() && design.error.isEmpty() && !withDesign) {
    // Made for the preview only.
    QFile::remove(design.path);
    qInfo().noquote() << QStringLiteral("Report design zip removed: %1")
                             .arg(logname::file(QFileInfo(design.path).fileName()));
  }
  if (!sent) {
    qInfo().noquote() << QStringLiteral("Report not sent: the preview was cancelled");
    return false;
  }
  if (toCloud) {
    return deliverToCloud(dialog.report(), dialog.screenshot(), parent, dialog.logFile(),
                          withDesign ? design.path : QString(), dialog.sessionLogs(), dialog.addedFiles(), dialog,
                          withImported.isEmpty() ? report::ImportedFile() : imported);
  }
  deliver(dialog.report(), dialog.screenshot(), parent, dialog.logFile(), withDesign ? design.path : QString(),
          dialog.sessionLogs(), withImported);
  return true;
}

report::DesignZip ReportCenter::writeDesignZip(const QString& path, const QString& markdown,
                                               const QString& screenshotFile, const QStringList& sessionLogs,
                                               bool withRunLog, const QString& importedFile) const {
  report::DesignZip zip;
  zip.path = path;
  if (!m_host.query) {
    zip.error = tr("the design cannot be read here");
    return zip;
  }
  QJsonArray extra;
  extra.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("mitcad-report/report.md")},
                           {QStringLiteral("text"), markdown}});
  if (!screenshotFile.isEmpty()) {
    extra.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("mitcad-report/screenshot.png")},
                             {QStringLiteral("path"), screenshotFile}});
  }
  // The bundled run log (when asked for) is always redacted. The separately requested
  // session logs below still come from disk.
  if (withRunLog) {
    const std::vector<mcp::LogLine> lines = mcp::logLines(0, kZipLogLines);
    if (!lines.empty()) {
      const QString text = report::maskedLog(lines, knownNames(), report::currentMaskContext());
      extra.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("mitcad-report/log.txt")},
                               {QStringLiteral("text"), text + QLatin1Char('\n')}});
    }
  }
  // The session logs asked for (mitcad#1896), as they are on disk.
  for (const QString& log : sessionLogs) {
    const QString name = QStringLiteral("mitcad-report/logs/") + QFileInfo(log).fileName();
    extra.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("path"), log}});
  }
  // The file the design was imported from (mitcad#4670), byte for byte.
  if (!importedFile.isEmpty()) {
    extra.append(QJsonObject{{QStringLiteral("name"), report::importedFileZipName(importedFile)},
                             {QStringLiteral("path"), importedFile}});
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("design_package")},
                      {QStringLiteral("zip"), path},
                      {QStringLiteral("extra"), extra}};
  const QString file = m_host.designFile ? m_host.designFile() : QString();
  if (!file.isEmpty()) {
    request.insert(QStringLiteral("file"), file);
  }
  // A report made while an edit has rolled the timeline back carries the
  // design with the marker the edit restores (mitcad#2853).
  const int marker = m_host.designMarker ? m_host.designMarker() : -1;
  if (marker >= 0) {
    request.insert(QStringLiteral("marker"), marker);
  }
  try {
    const QJsonObject answer = m_host.query(request);
    zip.size = answer.value(QStringLiteral("size")).toInteger();
    QStringList files;
    for (const QJsonValue& name : answer.value(QStringLiteral("files")).toArray()) {
      // The imported file by its kind (mitcad#4670), as masking writes a
      // path: its name is the user's.
      const QString entry = name.toString();
      files << (!importedFile.isEmpty() && entry == report::importedFileZipName(importedFile)
                    ? QStringLiteral("mitcad-report/imported/<file>.%1").arg(QFileInfo(importedFile).suffix())
                    : entry);
    }
    qInfo().noquote() << QStringLiteral("Report design zip: %1, %2 bytes; files %3")
                             .arg(logname::file(path))
                             .arg(zip.size)
                             .arg(logname::file(files).join(QStringLiteral(", ")));
    for (const QString& kind : {QStringLiteral("missing"), QStringLiteral("left_out")}) {
      QStringList names;
      for (const QJsonValue& name : answer.value(kind).toArray()) {
        names << name.toString();
      }
      if (!names.isEmpty()) {
        qInfo().noquote() << QStringLiteral("Report design zip %1: %2")
                                 .arg(kind, logname::file(names).join(QStringLiteral(", ")));
      }
    }
  } catch (const std::exception& e) {
    zip.error = QString::fromUtf8(e.what());
    qWarning().noquote() << QStringLiteral("Report design zip not made: %1").arg(logname::text(zip.error));
  }
  return zip;
}

void ReportCenter::deliver(const report::Report& sent, const QImage& screenshot, QWidget* parent,
                           const QString& logFile, const QString& designZip, const QStringList& sessionLogs,
                           const QString& importedFile) {
  report::Report report = sent;
  // The screenshot's file first: the design's zip takes it.
  QString shotPath;
  if (!screenshot.isNull()) {
    const QString folder = reportsFolder();
    QDir().mkpath(folder);
    const QString path =
        folder + QStringLiteral("/screenshot-%1.png")
                     .arg(QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss")));
    if (screenshot.save(path)) {
      shotPath = path;
    }
  }
  // Include the design (mitcad#1795): the zip made again with the report as
  // sent; the body names it once it is there.
  report::DesignZip zip;
  if (!designZip.isEmpty()) {
    report.designZip = QFileInfo(designZip).fileName();
    zip = writeDesignZip(designZip, report::reportBody(report, QApplication::applicationVersion()), shotPath,
                         sessionLogs, true, importedFile);
    if (!zip.error.isEmpty()) {
      report.designZip.clear();
    }
  }
  const QString body = report::reportBody(report, QApplication::applicationVersion());
  const report::IssueLink link = report::issueLink(issueTracker(), report.title, body);
  QStringList included;
  for (const report::Section& section : report.sections) {
    if (section.included && !section.text.trimmed().isEmpty()) {
      included << section.id;
    }
  }
  qInfo().noquote() << QStringLiteral("Report sent: '%1', sections %2; link %3 characters")
                           .arg(report.title, included.join(QStringLiteral(", ")))
                           .arg(link.url.toEncoded().size());
  QStringList notes;
  if (link.shortened) {
    QGuiApplication::clipboard()->setText(link.clipboard);
    qInfo().noquote() << QStringLiteral("Report on the clipboard: %1 characters (too long for the link)")
                             .arg(link.clipboard.size());
    notes << tr("The report was too long for the form's link: the whole report is on the clipboard. Paste it into "
                "the form's description in place of the shortened text.");
  }
  if (!shotPath.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Report screenshot saved: %1 %2x%3")
                             .arg(shotPath)
                             .arg(screenshot.width())
                             .arg(screenshot.height());
    notes << tr("The screenshot is saved as %1: drag it into the form to attach it.")
                 .arg(QDir::toNativeSeparators(shotPath));
  }
  if (!logFile.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Report debug log: %1").arg(logFile);
    notes << tr("The debug log is %1: drag it into the form to attach it.").arg(QDir::toNativeSeparators(logFile));
  }
  // The session logs (mitcad#1896): in the design's zip when it was made,
  // else copied into a folder of their own, opened in the file manager.
  if (!sessionLogs.isEmpty() && (designZip.isEmpty() || !zip.error.isEmpty())) {
    const QString stamp = QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss"));
    const QString folder = QDir(reportsFolder()).filePath(QStringLiteral("logs-%1").arg(stamp));
    QDir().mkpath(folder);
    QStringList copied;
    for (const QString& log : sessionLogs) {
      const QString target = QDir(folder).filePath(QFileInfo(log).fileName());
      QFile::remove(target);
      if (QFile::copy(log, target)) {
        copied << QFileInfo(log).fileName();
      }
    }
    qInfo().noquote() << QStringLiteral("Report session logs: %1 in %2").arg(copied.join(QStringLiteral(", ")), folder);
    if (!copied.isEmpty()) {
      openExternalUrl(QUrl::fromLocalFile(folder));
      notes << tr("The session logs are copied to %1, open in your file manager: drag them into the form to attach "
                  "them.")
                   .arg(QDir::toNativeSeparators(folder));
    }
  } else if (!sessionLogs.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Report session logs: in the design zip");
  }
  // The imported file (mitcad#4670): in the design's zip when it was made,
  // else copied as it is into a folder of its own, opened in the file
  // manager. Logged by its kind and size, never its name.
  if (!importedFile.isEmpty() && (designZip.isEmpty() || !zip.error.isEmpty())) {
    const QString stamp = QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss"));
    const QString folder = QDir(reportsFolder()).filePath(QStringLiteral("imported-%1").arg(stamp));
    QDir().mkpath(folder);
    const QString target = QDir(folder).filePath(QFileInfo(importedFile).fileName());
    if (QFile::copy(importedFile, target)) {
      const qint64 size = QFileInfo(target).size();
      const bool overLimit = size > report::attachmentLimit();
      qInfo().noquote() << QStringLiteral("Report imported file: copied, .%1 file, %2 bytes%3")
                               .arg(QFileInfo(importedFile).suffix().toLower())
                               .arg(size)
                               .arg(overLimit ? QStringLiteral(", over the attachment limit: to be e-mailed")
                                              : QString());
      openExternalUrl(QUrl::fromLocalFile(folder));
      const QString note =
          (overLimit ? tr("The imported file is copied to %1, open in your file manager. It is larger than "
                          "the 25 MB an issue takes: e-mail it to %2 and write its name in the issue.")
                     : tr("The imported file is copied to %1, open in your file manager: drag it into the "
                          "form to attach it, or e-mail it to %2 and write its name in the issue."))
              .arg(QDir::toNativeSeparators(folder), QString::fromLatin1(report::kTestFileAddress));
      // The note names the folder, not the file (mitcad#5115's test reads it).
      qInfo().noquote() << QStringLiteral("Report imported file note: %1").arg(note);
      notes << note;
    } else {
      qWarning().noquote() << QStringLiteral("Report imported file: not copied");
      notes << tr("Could not copy the imported file: it can no longer be read.");
    }
  } else if (!importedFile.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Report imported file: in the design zip, .%1 file, %2 bytes")
                             .arg(QFileInfo(importedFile).suffix().toLower())
                             .arg(QFileInfo(importedFile).size());
  }
  if (!designZip.isEmpty()) {
    if (!zip.error.isEmpty()) {
      notes << tr("Could not make the design's zip: %1").arg(zip.error);
    } else {
      // Shown in the file manager, before the form opens over it.
      const bool overLimit = zip.size > report::attachmentLimit();
      qInfo().noquote() << QStringLiteral("Report design zip shown: %1, %2 bytes%3")
                               .arg(designZip)
                               .arg(zip.size)
                               .arg(overLimit ? QStringLiteral(", over the attachment limit: to be e-mailed")
                                              : QString());
      openExternalUrl(QUrl::fromLocalFile(QFileInfo(designZip).absolutePath()));
      const QString text =
          overLimit ? tr("The design is packed as %1 (%2), and its folder is open in your file manager. It is "
                         "larger than the 25 MB an issue takes: e-mail it to %3 and write its name in the issue.")
                    : tr("The design is packed as %1 (%2), and its folder is open in your file manager. Attach "
                         "the zip to the issue by dragging it into the comment box, or e-mail it to %3 and write "
                         "its name in the issue.");
      const QString note = text.arg(QDir::toNativeSeparators(designZip), report::designZipSizeText(zip.size),
                                    QString::fromLatin1(report::kTestFileAddress));
      qInfo().noquote() << QStringLiteral("Report design zip note: %1").arg(note);
      notes << note;
    }
  }
  openExternalUrl(link.url);
  if (notes.isEmpty()) {
    m_host.showHint(tr("The report's issue form is open in your browser: submit it there to send it."));
    return;
  }
  notes.prepend(tr("The report's issue form is open in your browser: submit it there to send it."));
  sheetInformation(parent != nullptr ? parent : &m_window, tr("Report"), notes.join(QStringLiteral("\n\n")));
}

// ---------------------------------------------------------------------------
// Crashes and internal errors

void ReportCenter::scanCrashes(bool atStart) {
  const QString directory = crashDirectory();
  if (m_watcher != nullptr && m_watcher->directories().isEmpty() && QDir(directory).exists()) {
    m_watcher->addPath(directory);
  }
  const QFileInfoList files =
      QDir(directory).entryInfoList({QStringLiteral("*.crash")}, QDir::Files, QDir::Time); // newest first
  const qint64 self = QCoreApplication::applicationPid();
  QList<report::CrashReport> earlier;
  for (const QFileInfo& info : files) {
    const QString path = info.absoluteFilePath();
    if (m_seenFiles.contains(path)) {
      continue;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
      continue;
    }
    report::CrashReport crash = report::parseCrashReport(file.readAll());
    crash.file = path;
    if (!crash.valid) {
      m_seenFiles.insert(path);
      qWarning().noquote() << QStringLiteral("Crash report %1 is unreadable").arg(info.fileName());
      markOffered({path});
      continue;
    }
    if (crash.parent == self && crash.process != QStringLiteral("app")) {
      // A worker of this application: now.
      m_seenFiles.insert(path);
      qInfo().noquote() << QStringLiteral("Crash report of this application's %1: %2 %3")
                               .arg(crash.process, crash.signal, info.fileName());
      Offer offer;
      offer.kind = QStringLiteral("worker-crash");
      offer.message = tr("The %1 quit unexpectedly (%2).").arg(processLabel(crash.process), crash.signal);
      offer.report = crashReport(crash, 0);
      offer.files = {path};
      queue(offer);
      continue;
    }
    if (atStart) {
      // A crash before this run (another run's worker too).
      m_seenFiles.insert(path);
      earlier << crash;
    }
    // Otherwise another MitCad's, running now: its own, or the next start's.
  }
  if (earlier.isEmpty()) {
    return;
  }
  const report::CrashReport& newest = earlier.first();
  qInfo().noquote() << QStringLiteral("Crash reports of earlier runs: %1, the newest %2 of the %3")
                           .arg(earlier.size())
                           .arg(newest.signal, newest.process);
  Offer offer;
  offer.kind = QStringLiteral("crash");
  offer.message = newest.process == QStringLiteral("app")
                      ? tr("MitCad quit unexpectedly the last time it ran (%1).").arg(newest.signal)
                      : tr("MitCad's %1 quit unexpectedly when it last ran (%2).")
                            .arg(processLabel(newest.process), newest.signal);
  if (earlier.size() > 1) {
    offer.message += QLatin1Char(' ') + tr("%n more crash(es) before it are not offered.", nullptr,
                                           static_cast<int>(earlier.size() - 1));
  }
  offer.report = crashReport(newest, static_cast<int>(earlier.size() - 1));
  for (const report::CrashReport& crash : earlier) {
    offer.files << crash.file;
  }
  // The crash is how the last session ended: its offer says so, with the
  // logs folder's button, in place of the notice of an unexpected end.
  m_crashOfferedAtStart = true;
  queue(offer);
}

void ReportCenter::offerEndedSession() {
  // Once per run, however many windows start.
  static bool offered = false;
  if (offered || !g_offerEarlier) {
    return;
  }
  offered = true;
  const EndedSession ended = SessionLog::instance().endedUnexpectedly();
  if (ended.session.isEmpty()) {
    return;
  }
  // MITCAD_UNEXPECTED_END_NOTICE=0|1; off under the UI tests unless a test
  // asks for it: a test that kills MitCad and starts it again would get it.
  const QString setting = qEnvironmentVariable("MITCAD_UNEXPECTED_END_NOTICE").trimmed();
  const bool underTest = !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") ||
                         qEnvironmentVariableIntValue("MITCAD_TEST_SYNC") == 1 ||
                         qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") == 1;
  if (setting == QStringLiteral("0") || (setting.isEmpty() && underTest)) {
    qInfo().noquote() << QStringLiteral("Unexpected end notice not shown (off): %1").arg(ended.session);
    return;
  }
  if (m_crashOfferedAtStart) {
    qInfo().noquote() << QStringLiteral("Unexpected end notice not shown: a crash report is offered");
    return;
  }
  Offer offer;
  offer.kind = QStringLiteral("ended");
  offer.message = ended.dump.isEmpty()
                      ? tr("MitCad ended unexpectedly the last time it ran: it may have stopped responding and been "
                           "closed, or crashed.")
                      : tr("MitCad ended unexpectedly the last time it ran, and a crash dump was saved.");
  offer.report.key = ended.session;
  queue(offer);
}

report::Report ReportCenter::crashReport(const report::CrashReport& crash, int earlier) const {
  report::Report report;
  report.key = report::crashKey(crash.signal, crash.stack);
  QStringList frames;
  for (const QString& line : report::trimmedStack(crash.stack)) {
    frames << report::describeFrame(report::parseFrame(line));
  }
  // Where it crashed: the top frame's function, else its module.
  const QStringList top = report::normalizedFrames(crash.stack, 1);
  QString where;
  if (!top.isEmpty()) {
    const QString function = top.first().section(QLatin1Char('!'), 1);
    where = QStringLiteral(" in ") +
            (function.startsWith(QLatin1Char('+')) ? top.first().section(QLatin1Char('!'), 0, 0) : shortSymbol(function));
  }
  report.title = crash.process == QStringLiteral("app")
                     ? QStringLiteral("Crash: %1%2 [mitcad-%3]").arg(crash.signal, where, report.key)
                     : QStringLiteral("Crash of the %1: %2%3 [mitcad-%4]")
                           .arg(processLabel(crash.process), crash.signal, where, report.key);
  const QStringList what = report::crashWhatHappened(crash, processLabel(crash.process), earlier);
  report.sections << report::Section{QStringLiteral("description"), QStringLiteral("What I was doing"), QString(),
                                     true, false, true};
  report.sections << report::Section{QStringLiteral("error"), QStringLiteral("What happened"),
                                     what.join(QLatin1Char('\n')), true, false, true};
  report.sections << report::Section{QStringLiteral("stack"), QStringLiteral("Stack"), frames.join(QLatin1Char('\n')),
                                     true, true, true};
  QStringList actions = crash.actions;
  if (crash.process != QStringLiteral("app") && !m_actions.isEmpty()) {
    // A worker's application knows what led to it.
    actions << QStringLiteral("(the application:)") << m_actions;
  }
  report.sections << report::Section{QStringLiteral("actions"), QStringLiteral("Recent actions"),
                                     actions.join(QLatin1Char('\n')), true, true, true};
  report.sections << report::Section{QStringLiteral("diagnostics"), QStringLiteral("Diagnostics"),
                                     diagnostics(&crash), true, true, true};
  return report;
}

void ReportCenter::errorShown(const QString& message) {
  if (report::isKernelCrashMessage(message)) {
    internalError(QStringLiteral("geometry kernel"), message);
  }
}

void ReportCenter::internalError(const QString& context, const QString& message) {
  // Once per run, also when another path reports the same message.
  const QString seen = report::errorKey(QString(), message);
  if (m_seenKeys.contains(seen)) {
    return;
  }
  m_seenKeys.insert(seen);
  const QString key = report::errorKey(context, message);
  const QString masked = report::mask(message, report::currentMaskContext());
  qInfo().noquote() << QStringLiteral("Internal error (%1): %2; key mitcad-%3").arg(context, oneLine(masked), key);
  Offer offer;
  offer.kind = QStringLiteral("error");
  offer.message = tr("An internal error occurred:\n%1").arg(masked);
  report::Report& report = offer.report;
  report.key = key;
  const QString first = message.section(QLatin1Char('\n'), 0, 0).simplified();
  report.title = QStringLiteral("Internal error: %1 [mitcad-%2]")
                     .arg(first.size() > 90 ? first.left(87) + QStringLiteral("…") : first, key);
  report.sections << report::Section{QStringLiteral("description"), QStringLiteral("What I was doing"), QString(),
                                     true, false, true};
  report.sections << report::Section{QStringLiteral("error"), QStringLiteral("What happened"),
                                     QStringLiteral("Internal error in the %1:\n%2").arg(context, message), true,
                                     false, true};
  report.sections << report::Section{QStringLiteral("actions"), QStringLiteral("Recent actions"), recentActions(),
                                     true, true, true};
  report.sections << report::Section{QStringLiteral("diagnostics"), QStringLiteral("Diagnostics"), diagnostics(),
                                     true, true, true};
  queue(offer);
}

bool ReportCenter::offersOn() const {
  return QSettings().value(QStringLiteral("reports/offerErrors"), true).toBool();
}

void ReportCenter::queue(const Offer& offer) {
  // The notice of an unexpected end is no report: Don't Offer Again does
  // not turn it off.
  if (offer.kind != QStringLiteral("ended") && !offersOn()) {
    qInfo().noquote() << QStringLiteral("Error report not offered (turned off): %1")
                             .arg(logname::text(oneLine(offer.message)));
    markOffered(offer.files);
    return;
  }
  m_offers << offer;
  if (m_offerTimer != nullptr && !m_offerTimer->isActive()) {
    m_offerTimer->start();
  }
}

void ReportCenter::offerNext() {
  if (m_offering) {
    return;
  }
  if (m_offers.isEmpty()) {
    m_offerTimer->stop();
    return;
  }
  // Not over another dialog (a recovery question, an import's error), and
  // not while the model computes.
  // Not over Send Feedback's form either, which does not block the window
  // (mitcad#2626).
  if (QApplication::activeModalWidget() != nullptr || QApplication::activePopupWidget() != nullptr ||
      !m_feedbackForm.isNull() || !m_window.isVisible() || (m_host.busy && m_host.busy())) {
    return;
  }
  m_offering = true;
  const Offer offer = m_offers.takeFirst();
  showOffer(offer);
  if (m_windowClosed) {
    return; // not seen: offered again at the next start
  }
  markOffered(offer.files);
  m_offering = false;
}

bool ReportCenter::showOffer(const Offer& offer) {
  if (offer.kind == QStringLiteral("ended")) {
    showEndedNotice(offer);
    return false;
  }
  QMessageBox box(&m_window);
  box.setObjectName(QStringLiteral("errorReportOffer"));
  // A crash or an internal error: an error (mitcad#1040), the Critical icon.
  box.setIcon(QMessageBox::Critical);
  box.setWindowTitle(tr("Error Report"));
  box.setText(offer.message);
  // MitCad Cloud (mitcad#1961): the issue of the same fault, when known.
  const QJsonObject known = cloudOn() ? knownIssue(offer.report.key) : QJsonObject();
  if (m_windowClosed) {
    return false;
  }
  if (!known.isEmpty()) {
    box.setInformativeText(knownIssueText(known) + QLatin1Char(' ') +
                           tr("You will see everything the report contains, choose who sees each part, and can "
                              "change it before anything is sent."));
  } else if (cloudOn()) {
    // The same fault's reports join one issue.
    box.setInformativeText(tr("You can send a report to MitCad Cloud, where reports of the same fault are counted "
                              "together. You will see everything it contains, choose who sees each part, and can "
                              "change it before anything is sent."));
  } else {
    box.setInformativeText(tr("You can send a report to MitCad's developers. You will see everything it contains, "
                              "and can change it, before anything is sent."));
  }
  QPushButton* review = box.addButton(tr("&Review Report…"), QMessageBox::AcceptRole);
  box.addButton(tr("&Don't Send"), QMessageBox::RejectRole);
  // The session logs and crash dumps (mitcad#1896); the offer stays open.
  QPushButton* logs = m_host.openLogFolder ? box.addButton(tr("Open &Log Folder"), QMessageBox::ActionRole)
                                           : nullptr;
  // The known issue's page (mitcad#1961); the offer stays open.
  const QString knownUrl = known.value(QStringLiteral("url")).toString();
  QPushButton* look =
      knownUrl.isEmpty() ? nullptr : box.addButton(tr("Look &at Report…"), QMessageBox::ActionRole);
  box.setDefaultButton(review);
  auto* never = new QCheckBox(tr("Do &not offer error reports again"), &box);
  box.setCheckBox(never);
  prepareModal(&box);
  TestSync::singleShot(100, &box, [never] {
    report::logPlace(QStringLiteral("Error report no more offers"), never, never->rect());
  });
  qInfo().noquote() << QStringLiteral("Error report offered (%1): %2; key mitcad-%3")
                           .arg(offer.kind, logname::text(oneLine(offer.message)), offer.report.key);
  if (look != nullptr) {
    TestSync::singleShot(100, &box, [look] { report::logPlace(QStringLiteral("Error report Look at Report"), look, look->rect()); });
  }
  execDialog(&box);
  while ((logs != nullptr && box.clickedButton() == logs) || (look != nullptr && box.clickedButton() == look)) {
    if (box.clickedButton() == look) {
      qInfo().noquote() << QStringLiteral("Error report: Look at Report");
      openExternalUrl(QUrl(knownUrl));
    } else {
      qInfo().noquote() << QStringLiteral("Error report: Open Log Folder");
      m_host.openLogFolder();
    }
    execDialog(&box);
  }
  if (never->isChecked()) {
    QSettings().setValue(QStringLiteral("reports/offerErrors"), false);
    qInfo().noquote() << QStringLiteral("Error reports: no more offers");
  }
  if (box.clickedButton() != review) {
    qInfo().noquote() << QStringLiteral("Error report declined");
    return false;
  }
  if (cloudOn()) {
    loadCloudPolicy();
  }
  return previewAndSend(offer.report, QImage(), &m_window);
}

void ReportCenter::showEndedNotice(const Offer& offer) {
  QMessageBox box(&m_window);
  box.setObjectName(QStringLiteral("endedSessionNotice"));
  box.setIcon(QMessageBox::Warning);
  box.setWindowTitle(tr("Last Session"));
  box.setText(offer.message);
  box.setInformativeText(tr("Its log is kept in the logs folder and may tell what MitCad was doing. Help › Send "
                            "Feedback can attach it to a report."));
  QPushButton* open =
      m_host.openLogFolder ? box.addButton(tr("&Open Log Folder"), QMessageBox::ActionRole) : nullptr;
  QPushButton* close = box.addButton(tr("&Close"), QMessageBox::RejectRole);
  box.setDefaultButton(close);
  box.setEscapeButton(close);
  prepareModal(&box);
  qInfo().noquote() << QStringLiteral("Unexpected end notice shown: %1; %2")
                           .arg(offer.report.key, logname::text(oneLine(offer.message)));
  execDialog(&box);
  if (open != nullptr && box.clickedButton() == open) {
    qInfo().noquote() << QStringLiteral("Unexpected end notice: Open Log Folder");
    m_host.openLogFolder();
  } else {
    qInfo().noquote() << QStringLiteral("Unexpected end notice closed");
  }
}

void ReportCenter::markOffered(const QStringList& files) {
  for (const QString& file : files) {
    const QString offered = file + QStringLiteral(".offered");
    QFile::remove(offered);
    QFile::rename(file, offered);
  }
  if (files.isEmpty()) {
    return;
  }
  // The newest offered reports stay, for a look at them later.
  const QFileInfoList old =
      QDir(crashDirectory()).entryInfoList({QStringLiteral("*.offered")}, QDir::Files, QDir::Time);
  for (qsizetype i = kKeptReports; i < old.size(); ++i) {
    QFile::remove(old[i].absoluteFilePath());
  }
}

} // namespace mitcad
