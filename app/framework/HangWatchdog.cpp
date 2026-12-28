// SPDX-License-Identifier: MIT
#include "HangWatchdog.hpp"

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <dbghelp.h> // after windows.h
#endif

#include <algorithm>
#include <atomic>
#include <chrono>
#include <ctime>
#include <functional>
#include <string>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QDebug>
#include <QDir>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtLogging>

#include "AccessibilityClients.hpp"
#include "HangDumpHelper.hpp"
#include "SessionLog.hpp"
#include "mcp/AssistantSetup.hpp"
#include "mcp/LogNames.hpp"
#include "mcp/LogRing.hpp"

namespace mitcad {

#ifdef _WIN32
// The process that writes the dump (mitcad#6553), made on the dump's standby
// thread as its first errand, so that the start does not wait for it.
struct HangDumpWriter {
  std::mutex mutex;
  std::condition_variable changed;
  std::unique_ptr<HangDumpHelper> helper;
  QString problem = QStringLiteral("it was not ready yet"); // why there is none
  bool ready = false;                                       // made or not, or the hang came first
  bool ended = false;                                       // the watchdog stopped

  void prepare(const QString& program) {
    QString why;
    std::unique_ptr<HangDumpHelper> made = HangDumpHelper::start(program, why);
    if (made) {
      qInfo().noquote() << QStringLiteral("Hang dump: mitcad-cli.exe (process %1) is ready to write one")
                               .arg(static_cast<qulonglong>(made->processId()));
    } else {
      qInfo().noquote() << QStringLiteral("Hang dump: mitcad-cli.exe cannot write one: %1").arg(logname::text(why));
    }
    {
      const std::lock_guard<std::mutex> lock(mutex);
      if (!ended) {
        helper = std::move(made);
        problem = why;
      }
      ready = true;
    }
    changed.notify_all();
  }
  // For the dump: the process, or nullptr and why there is none.
  std::unique_ptr<HangDumpHelper> take(QString& why) {
    const std::lock_guard<std::mutex> lock(mutex);
    ready = true;
    why = problem;
    return std::move(helper);
  }
  // The watchdog stops: a process that never had to write goes. One being
  // made is waited for, a moment only.
  void end() {
    std::unique_ptr<HangDumpHelper> unused;
    std::unique_lock<std::mutex> lock(mutex);
    changed.wait_for(lock, std::chrono::seconds(2), [this] { return ready; });
    ended = true;
    problem = QStringLiteral("MitCad was ending");
    unused = std::move(helper);
    lock.unlock();
  }
};
#endif

namespace {

// A hang still going on is logged again every this many ms.
constexpr qint64 kRepeatMs = 30000;
// The longest the hang's line quotes of the last action and log line.
constexpr qsizetype kQuoted = 200;

std::mutex g_activityMutex;
QString g_activity;
// The graphics call the UI thread is in (noteGraphicsStep), "" none; under
// g_activityMutex.
QString g_graphicsStep;
// The UI thread's own step (UiStep), "" none; under g_activityMutex.
QString g_uiStep;
// A graphics failure the 3D view cannot recover from (noteGraphicsLost).
std::atomic<bool> g_graphicsLost{false};

// How far the hang dump got (mitcad#5587).
enum DumpState : int { kDumpNone = 0, kDumpAsked = 1, kDumpWriting = 2, kDumpEnded = 3, kDumpHelped = 4 };
std::atomic<int> g_dumpState{kDumpNone};
// A dump not ended this long after it was asked for is logged once.
constexpr qint64 kDumpLateMs = 30000;

// How far the recovery copies of a hang got (mitcad#5863): being written,
// or done with a copy of every changed design in the recovery folder or not.
enum CopiesState : int { kCopiesAsked = 0, kCopiesStand = 1, kCopiesMissing = 2 };
// The dump and the message box wait for the copies no longer than this: a
// disk that does not answer must not hold them back.
constexpr qint64 kCopiesWaitMs = 10000;
// Of a standby thread (HangStandby): the design files are made on one, and
// a system's default for a thread may be small (512 KB on macOS).
constexpr uint kStandbyStack = 8U << 20;

qint64 steadyMs() {
  return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch())
      .count();
}

QString quoted(const QString& text) {
  QString line = text.simplified();
  return line.size() > kQuoted ? line.left(kQuoted - 1) + QStringLiteral("…") : line;
}

// The UI thread's newest log line (of the lines the ring keeps), "" none.
QString lastUiLine() {
  const std::vector<mcp::LogLine> lines = mcp::logLines(0, 50);
  for (auto it = lines.rbegin(); it != lines.rend(); ++it) {
    if (it->thread.isEmpty()) {
      return it->text;
    }
  }
  return QString();
}

#ifdef _WIN32
// The hang's minidump (mitcad#2874): `<log folder>\hang-<time>-<pid>.dmp`,
// so that a hang inside a graphics driver shows where every thread waits.
// Called on a thread of its own (HangWatchdog::watch): a dump of a process
// whose UI thread holds a lock the dump needs may wait itself, and the
// watchdog's lines go on meanwhile. Another process writes it, which needs
// none of this one's locks (mitcad#6553); this one only without it.
void writeHangDump(const QString& folder, HangDumpWriter& writer) {
  const QString path = QDir(folder).filePath(QStringLiteral("hang-%1-%2.dmp")
                                                 .arg(static_cast<qint64>(std::time(nullptr)))
                                                 .arg(static_cast<qulonglong>(GetCurrentProcessId())));
  const QString shown = QDir::toNativeSeparators(path);
  // Said before anything is asked (mitcad#5587): a dump that waits itself
  // is then told apart from one whose thread never ran.
  g_dumpState = kDumpWriting;
  qWarning().noquote() << QStringLiteral("Hang dump: writing %1").arg(shown);
  QString why;
  if (const std::unique_ptr<HangDumpHelper> helper = writer.take(why)) {
    g_dumpState = kDumpHelped;
    qWarning().noquote() << QStringLiteral("Hang dump: mitcad-cli.exe (process %1) writes it")
                                .arg(static_cast<qulonglong>(helper->processId()));
    if (helper->write(shown, why)) {
      g_dumpState = kDumpEnded;
      qWarning().noquote() << QStringLiteral("Hang dump written: %1").arg(shown);
      return;
    }
  }
  g_dumpState = kDumpWriting;
  qWarning().noquote() << QStringLiteral("Hang dump: MitCad writes it itself (mitcad-cli.exe did not: %1)")
                              .arg(logname::text(why));
  const std::wstring wide = shown.toStdWString();
  const HANDLE file =
      CreateFileW(wide.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    g_dumpState = kDumpEnded;
    qWarning().noquote() << QStringLiteral("Hang dump not written: %1 could not be made (error %2)")
                                .arg(shown)
                                .arg(static_cast<qulonglong>(GetLastError()));
    return;
  }
  // Every thread's stack and state and the modules: what a debugger needs
  // to tell where the UI thread waits.
  const auto type = static_cast<MINIDUMP_TYPE>(MiniDumpNormal | MiniDumpWithThreadInfo);
  const BOOL written =
      MiniDumpWriteDump(GetCurrentProcess(), GetCurrentProcessId(), file, type, nullptr, nullptr, nullptr);
  const DWORD error = written ? 0 : GetLastError();
  CloseHandle(file);
  g_dumpState = kDumpEnded;
  if (!written) {
    DeleteFileW(wide.c_str());
    qWarning().noquote() << QStringLiteral("Hang dump not written: MiniDumpWriteDump failed (error %1)")
                                .arg(static_cast<qulonglong>(error));
    return;
  }
  qWarning().noquote() << QStringLiteral("Hang dump written: %1").arg(shown);
}

// The graphics failure's words (HangWatchdog::graphicsLostText) in a system
// message box (mitcad#5587), drawn by Windows, not by the window that does
// not answer; on its own thread, which waits until the user closes it.
void showGraphicsLostBox(const QString& message) {
  const std::wstring text = message.toStdWString();
  MessageBoxW(nullptr, text.c_str(), L"MitCad", MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST);
}
#endif

} // namespace

// A thread started with the watchdog that waits for one errand at a time
// (mitcad#5587): the recovery copies (mitcad#5863), the hang dump, the
// graphics failure's message box. A thread started only once the UI thread
// hangs inside a graphics driver may not get to run at all (on Windows a
// new thread's start takes the loader lock, which a driver's code may
// hold). Never waited for: an errand may not return (a dump that waits, a
// box the user leaves open).
class HangStandby {
public:
  static std::shared_ptr<HangStandby> start(const QString& name) {
    auto standby = std::make_shared<HangStandby>();
    QThread* thread = QThread::create([standby] { standby->serve(); });
    thread->setObjectName(name);
    thread->setStackSize(kStandbyStack);
    standby->m_thread = thread;
    thread->start();
    return standby;
  }
  // Hands the errand over and returns at once.
  void run(std::function<void()> errand) {
    {
      const std::lock_guard<std::mutex> lock(m_mutex);
      m_errand = std::move(errand);
    }
    m_wake.notify_one();
  }
  // The thread ends: at once when it has no errand, which is waited for, so
  // that it is gone before the process takes its globals down. One in an
  // errand ends after it and is left to the system.
  void stop() {
    bool idle = false;
    {
      const std::lock_guard<std::mutex> lock(m_mutex);
      m_stopping = true;
      idle = !m_running && !m_errand;
    }
    m_wake.notify_one();
    if (idle) {
      m_thread->wait();
      delete m_thread;
      m_thread = nullptr;
    }
  }

private:
  void serve() {
    std::unique_lock<std::mutex> lock(m_mutex);
    for (;;) {
      m_wake.wait(lock, [this] { return m_stopping || static_cast<bool>(m_errand); });
      if (m_errand) {
        std::function<void()> errand = std::move(m_errand);
        m_errand = nullptr;
        m_running = true;
        lock.unlock();
        errand();
        lock.lock();
        m_running = false;
        continue;
      }
      return;
    }
  }

  std::mutex m_mutex;
  std::condition_variable m_wake;
  std::function<void()> m_errand;
  bool m_running = false; // in an errand
  bool m_stopping = false;
  QThread* m_thread = nullptr; // of the one that started it
};

int HangWatchdog::thresholdFromEnvironment() {
  const QByteArray set = qgetenv("MITCAD_HANG_WATCHDOG_MS").trimmed();
  if (!set.isEmpty()) {
    bool ok = false;
    const int value = set.toInt(&ok);
    return ok && value > 0 ? value : 0;
  }
  // The UI tests' slow steps (a software renderer, a debug build) are no
  // hangs: off unless a test asks for it.
  if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") || qEnvironmentVariableIntValue("MITCAD_TEST_SYNC") == 1 ||
      qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") == 1) {
    return 0;
  }
  return 5000;
}

HangWatchdog::HangWatchdog(int thresholdMs, QObject* parent) : QObject(parent), m_threshold(std::max(thresholdMs, 0)) {
  if (m_threshold == 0) {
    return;
  }
  const int interval = std::clamp(m_threshold / 4, 50, 250);
  // A turn of the event loop: a timer's tick.
  m_timer = new QTimer(this);
  m_timer->setInterval(interval);
  connect(m_timer, &QTimer::timeout, this, &HangWatchdog::beat);
  m_timer->start();
  m_thread = QThread::create([this] { watch(); });
  m_thread->setObjectName(QStringLiteral("hang watchdog"));
#ifdef _WIN32
  // The first hang's minidump beside the session log (mitcad#2874), unless
  // MITCAD_HANG_DUMP=0 or no session log is written.
  if (qgetenv("MITCAD_HANG_DUMP").trimmed() != "0" && SessionLog::instance().running()) {
    m_dumpFolder = SessionLog::instance().folder();
    m_dumpStandby = HangStandby::start(QStringLiteral("hang dump"));
    m_dumpWriter = std::make_shared<HangDumpWriter>();
    m_dumpStandby->run([writer = m_dumpWriter, program = mcp::installedBridge(QCoreApplication::applicationDirPath())] {
      writer->prepare(program);
    });
  }
  m_noticeStandby = HangStandby::start(QStringLiteral("hang notice"));
#endif
  m_recoveryStandby = HangStandby::start(QStringLiteral("recovery copies"));
  m_thread->start();
  qInfo().noquote() << QStringLiteral("Hang watchdog: %1 ms").arg(m_threshold);
}

HangWatchdog::~HangWatchdog() { stop(); }

void HangWatchdog::stop() {
  if (m_timer != nullptr) {
    m_timer->stop();
  }
  if (m_thread == nullptr) {
    return;
  }
  {
    const std::lock_guard<std::mutex> lock(m_mutex);
    m_stopping = true;
  }
  m_wake.notify_all();
  m_thread->wait();
  delete m_thread;
  m_thread = nullptr;
#ifdef _WIN32
  if (m_dumpWriter) {
    m_dumpWriter->end();
    m_dumpWriter.reset();
  }
#endif
  // An errand is never waited for.
  for (std::shared_ptr<HangStandby>* standby : {&m_recoveryStandby, &m_dumpStandby, &m_noticeStandby}) {
    if (*standby) {
      (*standby)->stop();
      standby->reset();
    }
  }
}

void HangWatchdog::setRecoveryWriter(std::function<bool()> write) {
  const std::lock_guard<std::mutex> lock(m_mutex);
  m_writeCopies = std::move(write);
}

QString HangWatchdog::graphicsLostText(bool copies) {
  if (copies) {
    return tr("The 3D view lost the connection to the graphics card, and MitCad does not respond. Close MitCad and "
              "start it again. It offers the recovery copies of your designs.");
  }
  return tr("The 3D view lost the connection to the graphics card, and MitCad does not respond. Close MitCad and "
            "start it again.");
}

void HangWatchdog::watchShutdown() {
  if (m_thread == nullptr) {
    return;
  }
  // The loop's timer ticks no more; its last beat must not read as a hang.
  if (m_timer != nullptr) {
    m_timer->stop();
  }
  const std::lock_guard<std::mutex> lock(m_mutex);
  if (!m_shutdown) {
    m_shutdown = true;
    m_reported = false;
  }
}

void HangWatchdog::timeStep(const QString& step, int limitMs) {
  if (m_thread == nullptr) {
    return;
  }
  // The first step: the event loop has ended.
  watchShutdown();
  QString finished;
  {
    const std::lock_guard<std::mutex> lock(m_mutex);
    const qint64 now = steadyMs();
    if (m_stepReported) {
      finished = QStringLiteral("Shutdown step finished after %1 s: %2")
                     .arg((now - m_stepSince) / 1000.0, 0, 'f', 1)
                     .arg(quoted(m_step));
    }
    m_step = step;
    m_stepSince = now;
    m_stepLimit = limitMs > 0 ? limitMs : m_threshold;
    m_stepReported = false;
    m_stepNextReport = 0;
  }
  if (!finished.isEmpty()) {
    qInfo().noquote() << finished;
  }
}

QString HangWatchdog::checkStep() {
  if (m_step.isEmpty()) {
    return QString();
  }
  const qint64 running = steadyMs() - m_stepSince;
  if (running < m_stepLimit) {
    return QString();
  }
  const QString seconds = QString::number(running / 1000.0, 'f', 1);
  if (!m_stepReported) {
    m_stepReported = true;
    m_stepNextReport = running + kRepeatMs;
    return QStringLiteral("Shutdown step not finished after %1 s: %2").arg(seconds, quoted(m_step));
  }
  if (running >= m_stepNextReport) {
    m_stepNextReport += kRepeatMs;
    return QStringLiteral("Shutdown step still not finished after %1 s: %2").arg(seconds, quoted(m_step));
  }
  return QString();
}

void HangWatchdog::noteActivity(const QString& activity) {
  const std::lock_guard<std::mutex> lock(g_activityMutex);
  g_activity = activity;
}

void HangWatchdog::noteGraphicsStep(const QString& step) {
  const std::lock_guard<std::mutex> lock(g_activityMutex);
  g_graphicsStep = step;
}

HangWatchdog::UiStep::UiStep(const QString& step) {
  const std::lock_guard<std::mutex> lock(g_activityMutex);
  m_outer = std::exchange(g_uiStep, step);
}

HangWatchdog::UiStep::~UiStep() {
  const std::lock_guard<std::mutex> lock(g_activityMutex);
  g_uiStep = m_outer;
}

void HangWatchdog::noteGraphicsLost() { g_graphicsLost = true; }

void HangWatchdog::writeCopies() {
  m_afterCopies = true;
  m_copiesAskedAt = steadyMs();
  m_copies = std::make_shared<std::atomic<int>>(kCopiesAsked);
  if (!m_writeCopies || !m_recoveryStandby) {
    *m_copies = kCopiesMissing;
    return;
  }
  // The thread may outlive this object: it holds what it needs.
  m_recoveryStandby->run([write = m_writeCopies, copies = m_copies] {
    *copies = write() ? kCopiesStand : kCopiesMissing;
  });
}

void HangWatchdog::afterCopies() {
  if (!m_afterCopies) {
    return;
  }
  const int copies = *m_copies;
  if (copies == kCopiesAsked && steadyMs() - m_copiesAskedAt < kCopiesWaitMs) {
    return;
  }
  m_afterCopies = false;
  if (copies == kCopiesAsked) {
    qWarning().noquote() << QStringLiteral("Recovery copies not finished after %1 s")
                                .arg((steadyMs() - m_copiesAskedAt) / 1000);
  }
#ifdef _WIN32
  if (!m_dumpFolder.isEmpty() && !m_dumped && m_dumpStandby) {
    m_dumped = true;
    m_dumpAskedAt = steadyMs();
    g_dumpState = kDumpAsked;
    // On the thread started with the watchdog, which may outlive this
    // object (a hang that ends the run).
    m_dumpStandby->run([folder = m_dumpFolder, writer = m_dumpWriter] { writeHangDump(folder, *writer); });
  }
#endif
  // The window cannot be drawn while the UI thread waits: the graphics
  // failure's words where the user sees them (mitcad#5587), once, and not
  // when the window answers again (m_reported).
  if (!g_graphicsLost || m_lostTold || !m_reported) {
    return;
  }
  m_lostTold = true;
  const QString text = graphicsLostText(copies == kCopiesStand);
#ifdef _WIN32
  if (m_noticeStandby) {
    qWarning().noquote() << QStringLiteral("Graphics failure told in a system message box, as the window does not "
                                           "answer: %1")
                                .arg(text);
    m_noticeStandby->run([text] { showGraphicsLostBox(text); });
  }
#else
  // No system message box that needs no window of MitCad's own.
  qWarning().noquote() << QStringLiteral("Graphics failure not told, as the window does not answer: %1").arg(text);
#endif
}

void HangWatchdog::beat() {
  const qint64 now = steadyMs();
  qint64 before = 0;
  bool reported = false;
  {
    const std::lock_guard<std::mutex> lock(m_mutex);
    before = m_lastBeat;
    reported = m_reported;
    m_lastBeat = now;
    m_reported = false;
  }
  if (reported && before > 0) {
    qInfo().noquote() << QStringLiteral("UI responding again after %1 s").arg((now - before) / 1000.0, 0, 'f', 1);
  }
}

void HangWatchdog::watch() {
  const auto interval = std::chrono::milliseconds(std::clamp(m_threshold / 4, 50, 250));
  std::unique_lock<std::mutex> lock(m_mutex);
  while (!m_stopping) {
    m_wake.wait_for(lock, interval);
    if (m_stopping) {
      continue;
    }
    if (m_shutdown) {
      const QString warning = checkStep();
      if (!warning.isEmpty()) {
        // Under the lock: the UI thread's "finished" line comes after it.
        qWarning().noquote() << warning;
      }
      continue;
    }
    // A hang dump that has not ended in time says so once (mitcad#5587),
    // whether the UI answers again meanwhile or not.
    if (m_dumped && !m_dumpLateTold && g_dumpState != kDumpEnded && steadyMs() - m_dumpAskedAt >= kDumpLateMs) {
      m_dumpLateTold = true;
      qWarning().noquote() << QStringLiteral("Hang dump not finished after %1 s: %2")
                                  .arg((steadyMs() - m_dumpAskedAt) / 1000)
                                  .arg(g_dumpState == kDumpHelped ? QStringLiteral("mitcad-cli.exe has not ended")
                                       : g_dumpState == kDumpWriting
                                           ? QStringLiteral("MiniDumpWriteDump has not returned")
                                           : QStringLiteral("its thread has not started writing"));
    }
    afterCopies();
    if (m_lastBeat == 0) {
      continue;
    }
    const qint64 hung = steadyMs() - m_lastBeat;
    if (hung < m_threshold) {
      continue;
    }
    QString text;
    if (!m_reported) {
      m_reported = true;
      m_nextReport = hung + kRepeatMs;
      // First of all the recovery copies (mitcad#5863), from the states the
      // model finished: the dump, which stops every thread, and the message
      // box come after them (afterCopies).
      writeCopies();
      QString activity;
      QString graphicsStep;
      QString uiStep;
      {
        const std::lock_guard<std::mutex> activityLock(g_activityMutex);
        activity = g_activity;
        graphicsStep = g_graphicsStep;
        uiStep = g_uiStep;
      }
      QStringList known;
      known << QStringLiteral("last action: %1").arg(activity.isEmpty() ? QStringLiteral("none") : quoted(activity));
      // Inside a graphics call that has not returned (mitcad#2406).
      if (!graphicsStep.isEmpty()) {
        known << QStringLiteral("in graphics step: %1").arg(quoted(graphicsStep));
      }
      // Inside a step of the UI thread's own (mitcad#5587).
      if (!uiStep.isEmpty()) {
        known << QStringLiteral("in UI step: %1").arg(quoted(uiStep));
      }
      const QString line = lastUiLine();
      if (!line.isEmpty()) {
        // Any other line: its own marks are gone (mitcad#6885).
        known << QStringLiteral("last line: %1").arg(logname::text(quoted(line)));
      }
      // A client reading the window through UI Automation (mitcad#2227).
      // COM does not tell a caller in the multithreaded apartment: the
      // processes that can be reading then (this thread, not the UI's).
      const QString client = currentAccessibilityClient();
      if (!client.isEmpty()) {
        known << QStringLiteral("accessibility client: %1").arg(client);
        if (client.endsWith(QLatin1String("(pid unknown)"))) {
          known << QStringLiteral("UI Automation loaded in %1").arg(accessibilityClientCandidates());
        }
      }
      text = QStringLiteral("UI not responding for %1 s (%2)").arg(hung / 1000).arg(known.join(QStringLiteral("; ")));
    } else if (hung >= m_nextReport) {
      m_nextReport += kRepeatMs;
      text = QStringLiteral("UI not responding for %1 s").arg(hung / 1000);
    } else {
      continue;
    }
    // Under the lock: the UI thread's "responding again" comes after it.
    qWarning().noquote() << text;
  }
}

} // namespace mitcad
