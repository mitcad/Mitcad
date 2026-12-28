// SPDX-License-Identifier: MIT
// The Chromium Embedded Framework in the web browser component's module
// (mitcad#1579): see CefEngine.hpp.
#include "CefEngine.hpp"

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <map>
#include <string>
#include <utility>
#include <vector>

#include <QAbstractEventDispatcher>
#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QHash>
#include <QList>
#include <QMetaEnum>
#include <QMetaObject>
#include <QObject>
#include <QPointer>
#include <QStringList>
#include <QThread>
#include <QTimer>
#include <QtGlobal>
#include <QtLogging>

#include "CefMainLoop.hpp"
#include "CefView.hpp"
#include "framework/ShutdownModuleStep.hpp"
#include "mcp/LogNames.hpp"
#include "webbrowser/BrowserDiagnostics.hpp"
#include "webbrowser/BrowserSandbox.hpp"
#include "webbrowser/TutorialPageRules.hpp"
#include "include/base/cef_callback.h"
#include "include/cef_app.h"
#include "include/cef_command_line.h"
#include "include/cef_request_context_handler.h"
#include "include/cef_task.h"
#include "include/cef_values.h"
#include "include/cef_version.h"
#include "include/wrapper/cef_closure_task.h"
#if defined(__APPLE__)
#include "include/wrapper/cef_library_loader.h"
#endif

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <sys/resource.h>
#include <unistd.h>
#endif

namespace mitcad::cef {
namespace {

// What the helper is called in the component's folder.
QString helperPath(const QString& folder) {
#if defined(_WIN32)
  return QDir(folder).filePath(QStringLiteral("mitcad-webbrowser-helper.exe"));
#elif defined(__APPLE__)
  return QDir(folder).filePath(QStringLiteral("MitCad Browser Helper.app/Contents/MacOS/MitCad Browser Helper"));
#else
  return QDir(folder).filePath(QStringLiteral("mitcad-webbrowser-helper"));
#endif
}

std::string utf8(const QString& text) { return text.toStdString(); }

// The loop's pace (mitcad#5745): a regular call every 30 ms while CEF works,
// twice as late after each call in which nothing happened, up to once a
// second; a call that ran this long used up CEF's time slice (10 ms), so
// that CEF has more to do at once.
constexpr int kLoopFastMs = 30;
constexpr int kLoopQuietMs = 1000;
constexpr qint64 kLoopSliceNs = qint64(8) * 1000 * 1000;
// A delay CEF asks for is honoured up to a day (a QTimer's int).
constexpr std::int64_t kLoopLongestAskMs = std::int64_t(24) * 60 * 60 * 1000;

// CEF's requests (OnScheduleMessagePumpWork), numbered as they are made, on
// any thread: a call that began after a request was made has done its work.
std::atomic<std::uint64_t> g_asked{0};

// The processor time of MitCad's own process so far (all its threads, not
// CEF's helper processes), for the loop's report; -1 where it is not known.
qint64 processCpuMs() {
#if defined(_WIN32)
  FILETIME created;
  FILETIME ended;
  FILETIME kernel;
  FILETIME user;
  if (!GetProcessTimes(GetCurrentProcess(), &created, &ended, &kernel, &user)) {
    return -1;
  }
  const auto ticks = [](const FILETIME& time) {
    return (static_cast<std::uint64_t>(time.dwHighDateTime) << 32) | time.dwLowDateTime;
  };
  return static_cast<qint64>((ticks(kernel) + ticks(user)) / 10000);
#else
  rusage usage{};
  if (getrusage(RUSAGE_SELF, &usage) != 0) {
    return -1;
  }
  return static_cast<qint64>(usage.ru_utime.tv_sec + usage.ru_stime.tv_sec) * 1000 +
         static_cast<qint64>(usage.ru_utime.tv_usec + usage.ru_stime.tv_usec) / 1000;
#endif
}

#if defined(__linux__)
// A thread's name and its processor time so far.
struct ThreadTime {
  QString name;
  qint64 ms = 0;
};

// Each thread of MitCad's process by its id, from /proc/self/task: which
// threads the process's time went to (mitcad#5745).
std::map<qint64, ThreadTime> threadTimes() {
  std::map<qint64, ThreadTime> times;
  const long ticksPerSecond = sysconf(_SC_CLK_TCK);
  if (ticksPerSecond <= 0) {
    return times;
  }
  const QDir tasks(QStringLiteral("/proc/self/task"));
  const QStringList ids = tasks.entryList(QDir::Dirs | QDir::NoDotAndDotDot);
  for (const QString& id : ids) {
    QFile file(tasks.filePath(id + QStringLiteral("/stat")));
    if (!file.open(QIODevice::ReadOnly)) {
      continue;
    }
    const QByteArray text = file.readAll();
    const qsizetype open = text.indexOf('(');
    const qsizetype close = text.lastIndexOf(')');
    if (open < 0 || close <= open) {
      continue;
    }
    // After the name: the state (the line's 3rd field), ..., the user time
    // (14th) and the system time (15th), in clock ticks.
    const QList<QByteArray> fields = text.mid(close + 2).split(' ');
    if (fields.size() < 13) {
      continue;
    }
    ThreadTime time;
    time.name = QString::fromUtf8(text.mid(open + 1, close - open - 1));
    time.ms = (fields.at(11).toLongLong() + fields.at(12).toLongLong()) * 1000 / ticksPerSecond;
    times[id.toLongLong()] = time;
  }
  return times;
}
#endif

// What Qt's main thread was given to do, by event type and, for timer and
// queued-call events, by receiver (mitcad#5745: the main thread busy while
// the browser's loop had nearly nothing to do). Only with the environment
// variable MITCAD_TEST_LOOP_EVENTS (the tests), as an application-wide
// event filter sees every event.
class EventTally : public QObject {
public:
  bool eventFilter(QObject* watched, QEvent* event) override {
    const QEvent::Type type = event->type();
    ++m_types[static_cast<int>(type)];
    if (type == QEvent::Timer || type == QEvent::MetaCall) {
      ++m_receivers[describe(watched, type)];
    }
    return QObject::eventFilter(watched, event);
  }
  // "Timer 2900, MetaCall 40, …; receivers: Timer QTimer 'name' of Foo
  // 2800, …", the most frequent first, then counted afresh.
  QString take() {
    QString text = QStringLiteral("events: %1; receivers: %2").arg(top(m_types), top(m_receivers));
    m_types.clear();
    m_receivers.clear();
    return text;
  }

private:
  static QString describe(const QObject* watched, QEvent::Type type) {
    QString text = type == QEvent::Timer ? QStringLiteral("Timer ") : QStringLiteral("MetaCall ");
    if (watched == nullptr) {
      return text + QStringLiteral("(none)");
    }
    text += QString::fromLatin1(watched->metaObject()->className());
    if (!watched->objectName().isEmpty()) {
      text += QStringLiteral(" '%1'").arg(watched->objectName());
    }
    if (const auto* timer = qobject_cast<const QTimer*>(watched)) {
      text += QStringLiteral(" (%1 ms)").arg(timer->interval());
    }
    if (const QObject* parent = watched->parent()) {
      text += QStringLiteral(" of %1").arg(QString::fromLatin1(parent->metaObject()->className()));
      if (!parent->objectName().isEmpty()) {
        text += QStringLiteral(" '%1'").arg(parent->objectName());
      }
    }
    return text;
  }
  template <typename Key>
  static QString top(const QHash<Key, std::uint64_t>& counts) {
    std::vector<std::pair<std::uint64_t, QString>> sorted;
    for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
      sorted.emplace_back(it.value(), name(it.key()));
    }
    std::sort(sorted.begin(), sorted.end(),
              [](const std::pair<std::uint64_t, QString>& a, const std::pair<std::uint64_t, QString>& b) {
                return a.first > b.first;
              });
    QStringList parts;
    for (std::size_t i = 0; i < sorted.size() && i < 8; ++i) {
      parts << QStringLiteral("%1 %2").arg(sorted[i].second).arg(sorted[i].first);
    }
    return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(", "));
  }
  static QString name(int type) {
    const char* key = QMetaEnum::fromType<QEvent::Type>().valueToKey(type);
    return key != nullptr ? QString::fromLatin1(key) : QString::number(type);
  }
  static QString name(const QString& receiver) { return receiver; }

  QHash<int, std::uint64_t> m_types;
  QHash<QString, std::uint64_t> m_receivers;
};

// What the loop did since its last report (mitcad#5745, ComponentBrowser's
// logLoop for the tests).
struct LoopCounts {
  std::uint64_t calls = 0;         // CefDoMessageLoopWork
  std::uint64_t askedCalls = 0;    // of them on a request (CEF's, or MitCad's pumpSoon)
  std::uint64_t regularCalls = 0;  // of them the regular call
  std::uint64_t sliced = 0;        // of them used CEF's whole time slice
  std::uint64_t nested = 0;        // asked for inside a call (a nested event loop), run after it
  std::uint64_t requests = 0;      // CEF's requests
  std::uint64_t atOnce = 0;        // of them for work at once (no delay)
  std::uint64_t alreadyDone = 0;   // of those, made before a call that had begun
  std::uint64_t otherThread = 0;   // of all requests, made on another thread than Qt's main one
  std::uint64_t frames = 0;        // pages' frames painted
  std::uint64_t wakeups = 0;       // Qt's main event loop woken (QAbstractEventDispatcher::awake)
  qint64 workingNs = 0;
};

// The loop's driver on Qt's main thread (mitcad#5745): CefDoMessageLoopWork
// when CEF asks for it (OnScheduleMessagePumpWork, from any thread: at once,
// or after the delay it asks for), and a regular call besides, as CEF does
// not ask for the delayed work a call of its own leaves behind, nor for what
// a call ran out of time for. The regular call comes every 30 ms while CEF
// works (a request for work at once, a page's frame, the view's input or
// visibility, a call that used its whole time slice, a call asked for inside
// a call) and twice as late after each call in which nothing of that
// happened, up to once a second: a page at rest and a closed window's hidden
// browser wake MitCad once a second, not every 30 ms. A request for work at
// once made before a call began was done by that call: when it arrives
// after it, it is counted, not run, so a pending callback never brings the
// fast pace back by itself. A request with a delay is run at its time and
// does not change the pace. One timer for both.
class Pump : public QObject {
public:
  Pump() {
    m_timer.setSingleShot(true);
    m_timer.setTimerType(Qt::PreciseTimer);
    connect(&m_timer, &QTimer::timeout, this, [this] { due(); });
    m_clock.start();
    m_reportClock.start();
    m_reportCpuMs = processCpuMs();
    busiestThreads();
    if (QAbstractEventDispatcher* dispatcher = QAbstractEventDispatcher::instance()) {
      connect(dispatcher, &QAbstractEventDispatcher::awake, this, [this] { ++m_counts.wakeups; });
    }
    // The main loop's turns (Linux, mitcad#5745): Qt's glib loop that never
    // waits turns without waking, which the count above does not see.
    mainloop::startCounting();
    if (qEnvironmentVariableIsSet("MITCAD_TEST_LOOP_EVENTS") && QCoreApplication::instance() != nullptr) {
      m_tally = new EventTally();
      m_tally->setParent(this);
      QCoreApplication::instance()->installEventFilter(m_tally);
    }
  }
  void start() {
    m_stopped = false;
    m_interval = kLoopFastMs;
    m_regularAt = now() + m_interval;
    arm();
  }
  ~Pump() override { mainloop::stopCounting(); }
  void halt() {
    m_stopped = true;
    m_timer.stop();
    mainloop::stopCounting();
    m_askedAt = -1;
    m_regularAt = -1;
    if (m_logTimer != nullptr) {
      m_logTimer->stop();
    }
    if (m_tally != nullptr && QCoreApplication::instance() != nullptr) {
      QCoreApplication::instance()->removeEventFilter(m_tally);
    }
  }
  // CEF's request, with its number (g_asked) and whether a thread other than
  // Qt's main thread made it.
  void ask(std::int64_t delayMs, std::uint64_t number, bool otherThread) {
    if (m_stopped) {
      return;
    }
    ++m_counts.requests;
    if (otherThread) {
      ++m_counts.otherThread;
    }
    if (delayMs <= 0) {
      ++m_counts.atOnce;
      if (number <= m_covered) {
        ++m_counts.alreadyDone;
        return;
      }
      active();
      callIn(0);
      return;
    }
    callIn(static_cast<int>(std::min(delayMs, kLoopLongestAskMs)));
  }
  // MitCad's own: CEF has work (a browser asked for, the view's input).
  void soon() {
    if (m_stopped) {
      return;
    }
    active();
    callIn(0);
  }
  void frame() {
    ++m_counts.frames;
    active();
  }
  // Read every 2 s while the loop works (readLog), not while it is quiet.
  void setLogTimer(QTimer* timer) { m_logTimer = timer; }
  // The counts since the last report, then counted afresh.
  QString report(const QString& period) {
    const LoopCounts counts = m_counts;
    m_counts = LoopCounts();
    const qint64 elapsed = m_reportClock.restart();
    const qint64 cpu = processCpuMs();
    const QString cpuText = cpu >= 0 && m_reportCpuMs >= 0
                                ? QStringLiteral("%1 ms").arg(cpu - m_reportCpuMs)
                                : QStringLiteral("unknown");
    m_reportCpuMs = cpu;
    const QString head = QStringLiteral("Component browser loop (%1): ").arg(period);
    // Where the process's time went and where CEF's requests came from
    // (mitcad#5745: the loop's own working time is only part of it).
    QString tail = QStringLiteral("; %1 of CEF's requests made on other threads than Qt's main one; Qt's main "
                                  "event loop woken %2 time(s)")
                       .arg(counts.otherThread)
                       .arg(counts.wakeups);
    const qint64 turns = mainloop::takeTurns();
    if (turns >= 0) {
      tail += QStringLiteral("; Qt's main loop turned %1 time(s)").arg(turns);
    }
    const QString threads = busiestThreads();
    if (!threads.isEmpty()) {
      tail += QStringLiteral("; the busiest threads: %1").arg(threads);
    }
    if (m_tally != nullptr) {
      tail += QStringLiteral("; the main thread's %1").arg(m_tally->take());
    }
    return head + QStringLiteral("%1 work call(s) in %2 ms (%3 asked for, %4 regular, %5 used the whole time "
                                 "slice, %6 asked for inside a call; %7 ms working), %8 request(s) of CEF (%9 for "
                                 "work at once, %10 of them already done), %11 frame(s); a regular call every %12 "
                                 "ms; MitCad's processor time %13")
        .arg(counts.calls)
        .arg(elapsed)
        .arg(counts.askedCalls)
        .arg(counts.regularCalls)
        .arg(counts.sliced)
        .arg(counts.nested)
        .arg(counts.workingNs / 1000000)
        .arg(counts.requests)
        .arg(counts.atOnce)
        .arg(counts.alreadyDone)
        .arg(counts.frames)
        .arg(m_interval)
        .arg(cpuText) + tail;
  }

private:
  qint64 now() const { return m_clock.elapsed(); }
  // The threads that used the most processor time since the last call, as
  // "name ms" (the main thread marked), where the system tells it (Linux);
  // empty elsewhere.
  QString busiestThreads() {
#if defined(__linux__)
    const std::map<qint64, ThreadTime> times = threadTimes();
    const qint64 mainId = static_cast<qint64>(getpid());
    std::vector<std::pair<qint64, QString>> used;
    for (const auto& entry : times) {
      const auto before = m_threadMs.find(entry.first);
      const qint64 ms = entry.second.ms - (before != m_threadMs.end() ? before->second : 0);
      if (ms >= 10) {
        used.emplace_back(ms, entry.first == mainId ? entry.second.name + QStringLiteral(" (main)")
                                                    : entry.second.name);
      }
    }
    m_threadMs.clear();
    for (const auto& entry : times) {
      m_threadMs[entry.first] = entry.second.ms;
    }
    std::sort(used.begin(), used.end(),
              [](const std::pair<qint64, QString>& a, const std::pair<qint64, QString>& b) {
                return a.first > b.first;
              });
    QStringList parts;
    for (std::size_t i = 0; i < used.size() && i < 6; ++i) {
      parts << QStringLiteral("%1 %2 ms").arg(used[i].second).arg(used[i].first);
    }
    return parts.isEmpty() ? QStringLiteral("none over 10 ms") : parts.join(QStringLiteral(", "));
#else
    return QString();
#endif
  }
  void active() {
    if (m_stopped) {
      return;
    }
    m_active = true;
    if (m_logTimer != nullptr && !m_logTimer->isActive()) {
      m_logTimer->start();
    }
  }
  // A call asked for in `ms`: the earliest one asked for is kept.
  void callIn(int ms) {
    const qint64 at = now() + ms;
    if (m_askedAt < 0 || at < m_askedAt) {
      m_askedAt = at;
    }
    arm();
  }
  // The timer set for the next call, asked for or regular.
  void arm() {
    if (m_stopped) {
      m_timer.stop();
      return;
    }
    qint64 next = m_regularAt;
    if (m_askedAt >= 0 && (next < 0 || m_askedAt < next)) {
      next = m_askedAt;
    }
    if (next < 0) {
      m_timer.stop();
      return;
    }
    if (m_timer.isActive() && m_armedAt == next) {
      return;
    }
    m_armedAt = next;
    m_timer.start(static_cast<int>(std::max<qint64>(0, next - now())));
  }
  void due() {
    const qint64 time = now();
    const bool asked = m_askedAt >= 0 && m_askedAt <= time;
    const bool regular = m_regularAt >= 0 && m_regularAt <= time;
    if (!asked && !regular) {
      arm();
      return;
    }
    if (asked) {
      m_askedAt = -1;
      ++m_counts.askedCalls;
    } else {
      ++m_counts.regularCalls;
    }
    work();
  }
  void work() {
    if (m_stopped) {
      return;
    }
    if (m_working) {
      // From an event loop nested in a call (a dialog CEF's callback
      // opened): CEF does not run inside it; once the call has returned.
      ++m_counts.nested;
      m_nested = true;
      return;
    }
    m_working = true;
    m_covered = g_asked.load();
    QElapsedTimer took;
    took.start();
    CefDoMessageLoopWork();
    const qint64 ns = took.nsecsElapsed();
    m_working = false;
    ++m_counts.calls;
    m_counts.workingNs += ns;
    if (m_stopped) {
      return;
    }
    // Outside a call of CEF's loop: the engine's idle source on Qt's main
    // loop looked for and taken off (Linux, mitcad#5745, CefMainLoop.hpp).
    mainloop::quietEngineSource();
    if (ns >= kLoopSliceNs) {
      ++m_counts.sliced;
      active();
    }
    if (m_nested) {
      m_nested = false;
      active();
      callIn(0);
    }
    ++m_callsSinceQuiet;
    if (m_active) {
      m_active = false;
      m_interval = kLoopFastMs;
    } else if (m_interval < kLoopQuietMs) {
      m_interval = std::min(m_interval * 2, kLoopQuietMs);
      if (m_interval == kLoopQuietMs) {
        qDebug().noquote() << QStringLiteral("Component browser loop: quiet, a regular call every %1 ms after "
                                             "%2 work call(s) in %3 ms")
                                  .arg(kLoopQuietMs)
                                  .arg(m_callsSinceQuiet)
                                  .arg(m_sinceQuiet.isValid() ? m_sinceQuiet.elapsed() : now());
        m_callsSinceQuiet = 0;
        m_sinceQuiet.start();
      }
    }
    m_regularAt = now() + m_interval;
    arm();
  }

  QTimer m_timer;
  QPointer<QTimer> m_logTimer;
  EventTally* m_tally = nullptr; // with MITCAD_TEST_LOOP_EVENTS; a child of the pump
  QElapsedTimer m_clock;
  QElapsedTimer m_reportClock;
  QElapsedTimer m_sinceQuiet;
  qint64 m_reportCpuMs = -1;
#if defined(__linux__)
  std::map<qint64, qint64> m_threadMs; // each thread's processor time at the last report
#endif
  qint64 m_askedAt = -1;   // the call asked for, on m_clock; -1: none
  qint64 m_regularAt = -1; // the regular call
  qint64 m_armedAt = -1;
  int m_interval = kLoopFastMs;
  std::uint64_t m_covered = 0; // g_asked when the last call began
  std::uint64_t m_callsSinceQuiet = 0;
  LoopCounts m_counts;
  bool m_active = false;
  bool m_working = false;
  bool m_nested = false;
  bool m_stopped = false;
};

Pump* g_pump = nullptr;

// How WebGL is drawn this run (mitcad#1906): chosen before CEF starts, read
// as CEF makes its command line.
browserdiag::GpuChoice g_gpu;
// Whether WebGL may be drawn in software (SwiftShader) this run: only in a
// CEF started for Component from Web (mitcad#2679).
bool g_softwareWebgl = false;

class App : public CefApp, public CefBrowserProcessHandler {
public:
  CefRefPtr<CefBrowserProcessHandler> GetBrowserProcessHandler() override { return this; }

  void OnBeforeCommandLineProcessing(const CefString& processType, CefRefPtr<CefCommandLine> commandLine) override {
    if (!processType.empty()) {
      return;
    }
    // The page is composited in software into the off-screen buffer
    // (OnPaint), which the view paints into its widget: no GPU texture to
    // share with Qt, the same on a machine without a GPU.
    commandLine->AppendSwitch("disable-gpu-compositing");
    // WebGL (mitcad#1861): model sites draw their 3D previews with it, and
    // fail without it. The GPU process renders it on the machine's GPU
    // where there is one that Chromium accepts, and in software
    // (SwiftShader) where there is none or Chromium refuses its driver (VMs,
    // test sessions); the canvas then reaches the software compositor as
    // any other picture. Chromium no longer falls back to SwiftShader for
    // WebGL by itself, and calls the switch that allows it unsafe for
    // untrusted content: its shader compiler and rasteriser run on the CPU
    // in the GPU process. Allowed here, as a site without WebGL does not
    // work at all, the GPU is used wherever it can be, and the pages are
    // the supplier sites the user chose (app/COMMANDS.md, "Component from
    // Web", The browser). Not "disable-gpu" by default, which leaves only
    // SwiftShader (and without this switch no WebGL at all). Only when CEF
    // is started for Component from Web (mitcad#2679): a CEF started for a
    // tutorial has no software WebGL for the rest of the run, and a
    // tutorial of another source than MitCad's own is not opened in a CEF
    // that has it (TutorialPageRules.hpp). A tutorial's page has no WebGL
    // at all (CefView::createBrowser, mitcad#2615).
    if (g_softwareWebgl) {
      commandLine->AppendSwitch("enable-unsafe-swiftshader");
    }
    // A WebGL context lost on the GPU (the GPU process ended or reset) does
    // not block WebGL for the page's site for the rest of the run (mitcad#1906,
    // GitHub mitcad/Mitcad#364): Chromium does that by default, and the
    // site's preview then failed sooner after each Reload.
    commandLine->AppendSwitch("disable-domain-blocking-for-3d-apis");
    // The GPU path failed in an earlier session of this CEF (its marker in
    // the profile), or MITCAD_WEB_GPU=software: no GPU, WebGL in software
    // (SwiftShader, allowed above) as on a machine without a usable GPU; in
    // a CEF started for a tutorial no WebGL at all.
    if (g_gpu.software) {
      commandLine->AppendSwitch("disable-gpu");
    }
    commandLine->AppendSwitch("no-first-run");
    commandLine->AppendSwitch("no-default-browser-check");
    // None of the engine's own background requests to the internet
    // (component, variation and other updates of a desktop browser's
    // services): the browser shows the pages the user opens, and MitCad
    // sends nothing to anyone besides them. Their replies also kept a
    // closed window's hidden browser busy (0.94.0's release check: its loop
    // called 183 times in 3 s on a machine that reaches the internet, against
    // a few times a second at rest, mitcad#5745). The pages' own requests,
    // downloads and sign-ins are not affected.
    commandLine->AppendSwitch("disable-background-networking");
    commandLine->AppendSwitch("disable-component-update");
    qInfo().noquote() << QStringLiteral(
        "Component browser: no background networking (engine updates and services off)");
#if defined(__APPLE__)
    // Chrome's updater clones its application and starts a cleanup helper
    // at shutdown without CEF's external-framework arguments. MitCad and
    // this separately installed component use their own update mechanism.
    std::string disabledFeatures = commandLine->GetSwitchValue("disable-features").ToString();
    if (!disabledFeatures.empty()) {
      disabledFeatures += ",";
    }
    disabledFeatures += "MacAppCodeSignClone";
    commandLine->AppendSwitchWithValue("disable-features", disabledFeatures);
    // The browsing profile's passwords not in the user's keychain.
    commandLine->AppendSwitch("use-mock-keychain");
#elif defined(__linux__)
    commandLine->AppendSwitchWithValue("password-store", "basic");
    // The same windowing system as Qt's (mitcad#1716): Qt runs on xcb or,
    // in a Wayland session, on Wayland (app/main.cpp, mitcad#2031), and a
    // Chromium left to itself may pick the other one beside it. Not when
    // the command line names one already.
    if (!commandLine->HasSwitch("ozone-platform")) {
      const QString platform = QGuiApplication::platformName();
      if (platform == QLatin1String("xcb")) {
        commandLine->AppendSwitchWithValue("ozone-platform", "x11");
        qInfo().noquote() << QStringLiteral("Component browser: CEF on X11 as Qt (ozone-platform x11)");
      } else if (platform.startsWith(QLatin1String("wayland"))) {
        commandLine->AppendSwitchWithValue("ozone-platform", "wayland");
        qInfo().noquote() << QStringLiteral("Component browser: CEF on Wayland as Qt (ozone-platform wayland)");
      }
    }
#endif
  }

  void OnScheduleMessagePumpWork(std::int64_t delayMs) override {
    // From any thread: onto Qt's main thread, numbered as it was made
    // (mitcad#5745: one made before a call began was done by that call).
    if (g_pump == nullptr) {
      return;
    }
    const std::uint64_t number = ++g_asked;
    const bool otherThread = QThread::currentThread() != g_pump->thread();
    QMetaObject::invokeMethod(
        g_pump, [delayMs, number, otherThread] {
          if (g_pump != nullptr) {
            g_pump->ask(delayMs, number, otherThread);
          }
        },
        Qt::QueuedConnection);
  }

private:
  IMPLEMENT_REFCOUNTING(App);
};

struct Engine {
  bool tried = false;
  bool running = false;
  QString error;
  CefRefPtr<CefRequestContext> context;
  QList<QPointer<CefView>> views;
  std::vector<CefRefPtr<CefBrowser>> browsers;
  // Browsers asked for whose OnAfterCreated has not come yet (mitcad#5139):
  // CEF ends only after them too.
  int creating = 0;
  QHash<int, CefRefPtr<CefRequestContext>> closingTutorialContexts;
  // The diagnostics (mitcad#1906, webbrowser/BrowserDiagnostics.hpp): the
  // state the application object carries, the profile (the GPU's marker),
  // CEF's log read from where it ended before this start, and whether the
  // GPU path failed with WebGL drawn on the GPU.
  browserdiag::State diag;
  QString profile;
  QString logPath;
  qint64 logOffset = 0;
  QByteArray logPartial;
  QTimer* logTimer = nullptr;
  bool seenGpuWebgl = false;
  bool failurePending = false;
  bool markerFailed = false; // the marker could not be written: not tried again
  bool softwareMissingNoted = false; // WebGL off in a run without software WebGL (mitcad#2679)
  QString failure;
  QString testFailure; // MITCAD_TEST_WEB_GPU_FAILURE
};

Engine& engine() {
  static Engine state;
  return state;
}

// The state into the application object's property, where Help › Send
// Feedback's diagnostics read it.
void publish() {
  if (QCoreApplication* application = QCoreApplication::instance()) {
    application->setProperty(browserdiag::kStateProperty, browserdiag::toVariant(engine().diag));
  }
}

QString webglText(const QString& webgl, const QString& detail) {
  if (webgl == QLatin1String("gpu")) {
    return QStringLiteral("on the GPU, ") + detail;
  }
  if (webgl == QLatin1String("software")) {
    return QStringLiteral("in software, ") + detail;
  }
  return QStringLiteral("off, ") + detail;
}

// After a failure of the GPU process where WebGL had been drawn on the GPU
// this run (or is off), or when a page found WebGL off with the GPU in use
// (Chromium refused a context there without falling back to SwiftShader):
// the next start of CEF draws it in software (CEF starts once per process,
// so not this run), and the windows say so
// (browserdiag::softwareNextWanted). Not where WebGL was in software all
// along (a machine whose GPU Chromium refused at once): nothing to gain
// there.
void fallBackIfFailed() {
  Engine& state = engine();
  if (!g_softwareWebgl) {
    // Started for a tutorial (mitcad#2679): no software path this run to
    // fall back to, and nothing learnt of the GPU for the next start; a
    // page of Component from Web that found WebGL off is told that a
    // restart brings it (noteScriptMessage).
    return;
  }
  if (state.markerFailed || !browserdiag::softwareNextWanted(state.diag, state.seenGpuWebgl, state.failurePending)) {
    return;
  }
  if (!state.failurePending) {
    state.failure = QStringLiteral("WebGL unavailable on the GPU: %1").arg(state.diag.webglDetail);
  }
  const QString marker = QDir(state.profile).filePath(QLatin1String(browserdiag::kSoftwareMarker));
  if (!browserdiag::writeSoftwareMarker(marker, QStringLiteral(CEF_VERSION), state.failure)) {
    qWarning().noquote() << QStringLiteral("Component browser: the GPU's marker could not be written: %1")
                                .arg(logname::file(QDir::toNativeSeparators(marker)));
    state.failurePending = false;
    state.markerFailed = true;
    return;
  }
  state.diag.softwareNext = true;
  qInfo().noquote() << QStringLiteral("Component browser: the GPU failed (%1); WebGL in software from the next start")
                           .arg(state.failure);
  publish();
  for (const QPointer<CefView>& view : std::as_const(state.views)) {
    if (!view.isNull()) {
      view->gpuFailedNotice();
    }
  }
}

// A line of CEF's log: the GPU's kept, a failure of its process counted.
void noteLogLine(const QString& line) {
  const browserdiag::GpuLogLine kind = browserdiag::classifyGpuLogLine(line);
  if (kind == browserdiag::GpuLogLine::Other) {
    return;
  }
  Engine& state = engine();
  const QString text = browserdiag::gpuLogText(line);
  browserdiag::addGpuLine(state.diag, text);
  if (kind == browserdiag::GpuLogLine::Failure) {
    ++state.diag.gpuFailures;
    state.failurePending = true;
    state.failure = text;
    qInfo().noquote() << QStringLiteral("Component browser GPU failure: %1").arg(text);
    fallBackIfFailed();
  }
  publish();
}

// CEF's log (every CEF process writes it, from warnings up) since the last
// read: its new whole lines.
void readLog() {
  Engine& state = engine();
  if (!state.testFailure.isEmpty()) {
    // For the test of the fallback: a failure of the GPU process as after
    // WebGL had been drawn on the GPU (the test machines have no GPU).
    const QString line = state.testFailure;
    state.testFailure.clear();
    state.seenGpuWebgl = true;
    qInfo().noquote() << QStringLiteral("Component browser: a GPU failure for a test (MITCAD_TEST_WEB_GPU_FAILURE)");
    noteLogLine(line);
  }
  QFile file(state.logPath);
  if (!file.open(QIODevice::ReadOnly)) {
    return;
  }
  const qint64 size = file.size();
  if (size < state.logOffset) {
    // Started again from nothing.
    state.logOffset = 0;
    state.logPartial.clear();
  }
  if (size == state.logOffset || !file.seek(state.logOffset)) {
    return;
  }
  QByteArray data = file.read(std::min<qint64>(size - state.logOffset, qint64(4) * 1024 * 1024));
  state.logOffset += data.size();
  data.prepend(state.logPartial);
  const qsizetype end = data.lastIndexOf('\n');
  if (end < 0) {
    state.logPartial = data.size() > 65536 ? QByteArray() : data;
    return;
  }
  state.logPartial = data.mid(end + 1);
  const QList<QByteArray> lines = data.left(end).split('\n');
  for (const QByteArray& line : lines) {
    const QString text = QString::fromUtf8(line).trimmed();
    if (!text.isEmpty()) {
      noteLogLine(text);
    }
  }
}

constexpr int kBrowserCloseTimeoutMs = 5000;

// A closed tutorial page's private request context let go (mitcad#5139):
// the last reference ends its in-memory profile and the network context
// with it. Always in a task of its own on CEF's UI thread, after the
// browser's close has returned, never from within a call of that context
// (TutorialConnectionsClosed). `why` for the log.
void releaseTutorialContext(int browserId, const char* why) {
  if (engine().closingTutorialContexts.remove(browserId)) {
    qInfo().noquote() << QStringLiteral("Component browser: a closed tutorial page's context released (%1)")
                             .arg(QLatin1String(why));
  }
}

class ReleaseTutorialContext : public CefTask {
public:
  ReleaseTutorialContext(int browserId, const char* why) : m_browserId(browserId), m_why(why) {}

  void Execute() override { releaseTutorialContext(m_browserId, m_why); }

private:
  int m_browserId;
  const char* m_why;
  IMPLEMENT_REFCOUNTING(ReleaseTutorialContext);
};

// The context's connections closed: told from within the network
// context's own reply, where the context (and with it its profile and that
// network context) must not end. Its release is a task of its own; when CEF
// takes no more tasks (it is ending), the shutdown lets it go.
class TutorialConnectionsClosed : public CefCompletionCallback {
public:
  explicit TutorialConnectionsClosed(int browserId) : m_browserId(browserId) {}

  void OnComplete() override {
    CefPostTask(TID_UI, new ReleaseTutorialContext(m_browserId, "its connections closed"));
  }

private:
  int m_browserId;
  IMPLEMENT_REFCOUNTING(TutorialConnectionsClosed);
};

void shutDown() {
  Engine& state = engine();
  if (!state.running) {
    return;
  }
  // What is left to end, and the loop's last report (mitcad#5745). The
  // pump stops first: from here on the loop runs only below, so that no
  // call of its own comes in between.
  int views = 0;
  for (const QPointer<CefView>& view : std::as_const(state.views)) {
    views += view.isNull() ? 0 : 1;
  }
  qInfo().noquote() << QStringLiteral("Component browser: CEF shuts down with %1 view(s), %2 browser(s) open "
                                      "and %3 being made")
                           .arg(views)
                           .arg(state.browsers.size())
                           .arg(state.creating);
  qDebug().noquote() << g_pump->report(QStringLiteral("at the shutdown"));
  g_pump->halt();
  if (state.logTimer != nullptr) {
    state.logTimer->stop();
  }
  // Every view drops its browser, the browsers close, then CEF ends; within
  // a few seconds, whatever a page does. A browser still being made is
  // waited for too (mitcad#5139): its view went, so it is closed as soon as
  // it is made (CefView.cpp, OnAfterCreated), before CEF ends.
  for (const QPointer<CefView>& view : std::as_const(state.views)) {
    if (!view.isNull()) {
      view->closeBrowser();
    }
  }
  QElapsedTimer waited;
  waited.start();
  while ((!state.browsers.empty() || state.creating > 0 || !state.closingTutorialContexts.isEmpty()) &&
         waited.elapsed() < kBrowserCloseTimeoutMs) {
    CefDoMessageLoopWork();
    QThread::msleep(5);
  }
  if (state.creating > 0) {
    qWarning().noquote() << QStringLiteral("Component browser: %1 browser(s) were still being made when CEF ended")
                                .arg(state.creating);
    state.creating = 0;
  }
  if (!state.browsers.empty()) {
    qWarning().noquote() << QStringLiteral("Component browser: %1 browser(s) did not close before CEF ended")
                                .arg(state.browsers.size());
    state.browsers.clear();
  }
  if (!state.closingTutorialContexts.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Component browser: %1 tutorial context(s) did not finish closing")
                                .arg(state.closingTutorialContexts.size());
    state.closingTutorialContexts.clear();
  }
  state.context = nullptr;
  CefDoMessageLoopWork();
  CefShutdown();
  state.running = false;
#if defined(__APPLE__)
  cef_unload_library();
#endif
  qInfo().noquote() << QStringLiteral("Component browser: CEF ended");
}

} // namespace

bool startEngine(const QString& componentFolder, const QString& profileFolder, EngineUse use, QString* error) {
  Engine& state = engine();
  if (state.tried) {
    *error = state.error;
    return state.running;
  }
  state.tried = true;
  g_softwareWebgl = use == EngineUse::ComponentBrowser;
  const QString folder = QDir::cleanPath(componentFolder);
#if defined(__APPLE__)
  const QString framework = QDir(folder).filePath(QStringLiteral("Chromium Embedded Framework.framework"));
  if (cef_load_library(utf8(QDir(framework).filePath(QStringLiteral("Chromium Embedded Framework"))).c_str()) != 1) {
    state.error = QStringLiteral("CEF's framework did not load from %1").arg(framework);
    *error = state.error;
    return false;
  }
#endif
#if defined(_WIN32)
  CefMainArgs arguments(GetModuleHandleW(nullptr));
#else
  // The browser process's own arguments are not CEF's.
  static std::string program = utf8(QCoreApplication::applicationFilePath());
  static char* argv[] = {program.data(), nullptr};
  CefMainArgs arguments(1, argv);
#endif
  QDir().mkpath(profileFolder);
  // The helpers in Chromium's sandbox where the system gives one
  // (mitcad#2679, BrowserSandbox.hpp): asked for only then, as Chromium ends
  // the whole process when it finds none.
  const browsersandbox::SandboxChoice& sandbox = browsersandbox::sandboxChoice();
  CefSettings settings;
  settings.no_sandbox = sandbox.state == tutorialrules::BrowserSandbox::On ? 0 : 1;
  settings.multi_threaded_message_loop = false;
  settings.external_message_pump = true;
  settings.windowless_rendering_enabled = true;
  settings.command_line_args_disabled = true;
  settings.log_severity = LOGSEVERITY_WARNING;
  CefString(&settings.root_cache_path) = utf8(QDir::toNativeSeparators(profileFolder));
  CefString(&settings.log_file) = utf8(QDir::toNativeSeparators(QDir(profileFolder).filePath(QStringLiteral("cef.log"))));
  CefString(&settings.browser_subprocess_path) = utf8(QDir::toNativeSeparators(helperPath(folder)));
#if defined(__APPLE__)
  CefString(&settings.framework_dir_path) = utf8(framework);
  // The component's helpers live outside the application's bundle. Give
  // every CEF process the same outer bundle and Mach rendezvous namespace.
  CefString(&settings.main_bundle_path) =
      utf8(QDir(QCoreApplication::applicationDirPath()).absoluteFilePath(QStringLiteral("../..")));
#else
  CefString(&settings.resources_dir_path) = utf8(QDir::toNativeSeparators(folder));
  CefString(&settings.locales_dir_path) = utf8(QDir::toNativeSeparators(QDir(folder).filePath(QStringLiteral("locales"))));
#endif
  if (!QFileInfo::exists(helperPath(folder))) {
    state.error = QStringLiteral("the component has no subprocess helper %1").arg(helperPath(folder));
    *error = state.error;
    return false;
  }
  // How WebGL is drawn this run (mitcad#1906), and CEF's log from where it
  // ends now: what this run adds is read for the GPU's failures.
  state.profile = profileFolder;
  g_gpu = browserdiag::chooseGpu(qEnvironmentVariable("MITCAD_WEB_GPU"),
                                 QDir(profileFolder).filePath(QLatin1String(browserdiag::kSoftwareMarker)),
                                 QStringLiteral(CEF_VERSION));
  state.logPath = QDir(profileFolder).filePath(QStringLiteral("cef.log"));
  state.logOffset = QFileInfo(state.logPath).size();
  state.testFailure = qEnvironmentVariable("MITCAD_TEST_WEB_GPU_FAILURE");
  g_pump = new Pump();
  g_pump->setParent(QCoreApplication::instance());
  CefRefPtr<App> app(new App());
  // The sources CEF attaches to Qt's main loop from here on (Linux,
  // mitcad#5745): its pump's idle one is taken off after its first calls.
  mainloop::markEngineStart();
  if (!CefInitialize(arguments, settings, app.get(), nullptr)) {
    // Another running MitCad uses the same profile, or the runtime does not
    // start here.
    state.error = QStringLiteral("CEF did not start; is another MitCad using the profile %1?")
                      .arg(QDir::toNativeSeparators(profileFolder));
    *error = state.error;
    g_pump->halt();
    return false;
  }
  state.running = true;
  g_pump->start();
  QObject::connect(QCoreApplication::instance(), &QCoreApplication::aboutToQuit, QCoreApplication::instance(), [] {
    // A step of the shutdown's log (mitcad#2275), timed by the application.
    const shutdown::ModuleStep step(QStringLiteral("component browser: CEF shuts down"));
    shutDown();
  });
  qInfo().noquote() << QStringLiteral("Component browser: CEF %1 started from %2, profile %3")
                           .arg(QStringLiteral(CEF_VERSION), QDir::toNativeSeparators(folder),
                                QDir::toNativeSeparators(profileFolder));
  qInfo().noquote() << QStringLiteral("Component browser: sandbox %1").arg(browsersandbox::sandboxWords(sandbox));
  state.diag.cef = QStringLiteral(CEF_VERSION);
  state.diag.softwareOnly = g_gpu.software;
  state.diag.softwareReason = g_gpu.reason;
  publish();
  if (!g_softwareWebgl) {
    qInfo().noquote() << QStringLiteral("Component browser: started for a tutorial, no WebGL in software this run%1")
                             .arg(g_gpu.software ? QStringLiteral(" (and no GPU: %1)").arg(g_gpu.reason) : QString());
  } else if (g_gpu.software) {
    qInfo().noquote() << QStringLiteral("Component browser: WebGL in software only (%1)").arg(g_gpu.reason);
  } else {
    qInfo().noquote() << QStringLiteral("Component browser: WebGL on the GPU where Chromium accepts it, else in software");
  }
  // CEF's log read 2 s after the loop last had work, not on a timer of its
  // own while it is quiet (mitcad#5745): what a process of CEF writes there
  // comes with work for the loop (a failed GPU process ends its channel).
  state.logTimer = new QTimer(QCoreApplication::instance());
  state.logTimer->setSingleShot(true);
  state.logTimer->setInterval(2000);
  QObject::connect(state.logTimer, &QTimer::timeout, state.logTimer, [] { readLog(); });
  state.logTimer->start();
  g_pump->setLogTimer(state.logTimer);
  return true;
}

void notePageMessage(const QString& pageUrl, bool error, const QString& message, const QString& source, int line) {
  if (!browserdiag::keepPageMessage(error, message, source)) {
    return;
  }
  Engine& state = engine();
  const QString text = browserdiag::pageErrorLine(pageUrl, message, source, line);
  if (state.diag.pageErrors.isEmpty() || state.diag.pageErrors.constLast() != text) {
    qDebug().noquote() << QStringLiteral("Component browser page console: %1").arg(text);
  }
  browserdiag::addPageError(state.diag, text);
  publish();
}

bool noteScriptMessage(const QString& message) {
  Engine& state = engine();
  if (message.startsWith(QLatin1String("mitcad:webgl-lost"))) {
    ++state.diag.contextsLost;
    qDebug().noquote() << QStringLiteral("Component browser: a WebGL context of the page was lost");
    publish();
    return true;
  }
  QString webgl;
  QString detail;
  if (!browserdiag::parseWebglProbe(message, &webgl, &detail)) {
    return false;
  }
  if (webgl != state.diag.webgl || detail != state.diag.webglDetail) {
    state.diag.webgl = webgl;
    state.diag.webglDetail = detail;
    qInfo().noquote() << QStringLiteral("Component browser WebGL: %1").arg(webglText(webgl, detail));
  }
  if (webgl == QLatin1String("gpu")) {
    state.seenGpuWebgl = true;
  }
  if (!g_softwareWebgl && webgl == QLatin1String("off") && !state.softwareMissingNoted) {
    // CEF was started for a tutorial (mitcad#2679): no software path this
    // run; Component from Web's windows say that a restart brings it.
    state.softwareMissingNoted = true;
    qInfo().noquote() << QStringLiteral("Component browser: WebGL off and no software WebGL in this run "
                                        "(CEF was started for a tutorial)");
    for (const QPointer<CefView>& view : std::as_const(state.views)) {
      if (!view.isNull()) {
        view->softwareWebglMissingNotice();
      }
    }
  }
  fallBackIfFailed();
  publish();
  return true;
}

bool gpuFailed() { return engine().diag.softwareNext; }

bool softwareWebglMissing() { return engine().softwareMissingNoted; }

int isolation() {
  tutorialrules::BrowserIsolation answer;
  answer.sandbox = browsersandbox::sandboxChoice().state;
  answer.softwareWebgl = engine().running && g_softwareWebgl;
  return tutorialrules::isolationToInt(answer);
}

bool engineRunning() { return engine().running; }

CefRefPtr<CefRequestContext> requestContext() {
  Engine& state = engine();
  if (!state.running) {
    return nullptr;
  }
  if (!state.context) {
    // Tutorials have their own in-memory contexts. Do not start a separate
    // persistent profile unless Component from Web asks for it.
    CefRequestContextSettings settings;
    CefString(&settings.cache_path) =
        utf8(QDir::toNativeSeparators(QDir(state.profile).filePath(QStringLiteral("MitCad"))));
    settings.persist_session_cookies = true;
    state.context = CefRequestContext::CreateContext(settings, nullptr);
  }
  return state.context;
}

namespace {

// A tutorial's request context's preferences, set once it is ready.
class TutorialContextHandler : public CefRequestContextHandler {
public:
  void OnRequestContextInitialized(CefRefPtr<CefRequestContext> context) override {
    const auto set = [&context](const char* name, CefRefPtr<CefValue> value) {
      CefString error;
      if (!context->SetPreference(CefString(name), value, error)) {
        qInfo().noquote() << QStringLiteral("Tutorial page: the preference %1 was not set: %2")
                                 .arg(QString::fromLatin1(name), QString::fromStdString(error.ToString()));
      }
    };
    // No prefetching, preconnecting or DNS prefetching (2: never).
    CefRefPtr<CefValue> never = CefValue::Create();
    never->SetInt(2);
    set("net.network_prediction_options", never);
    // WebRTC tells no local address and uses no UDP of its own.
    CefRefPtr<CefValue> proxied = CefValue::Create();
    proxied->SetString(CefString("disable_non_proxied_udp"));
    set("webrtc.ip_handling_policy", proxied);
  }

private:
  IMPLEMENT_REFCOUNTING(TutorialContextHandler);
};

} // namespace

CefRefPtr<CefRequestContext> tutorialRequestContext() {
  if (!engine().running) {
    return nullptr;
  }
  // No cache path: in memory, as an incognito profile.
  CefRequestContextSettings settings;
  settings.persist_session_cookies = false;
  return CefRequestContext::CreateContext(settings, new TutorialContextHandler());
}

void pumpSoon() {
  if (g_pump != nullptr) {
    g_pump->soon();
  }
}

void noteFrame() {
  if (g_pump != nullptr) {
    g_pump->frame();
  }
}

QString loopReport(const QString& period) {
  if (g_pump == nullptr) {
    return QStringLiteral("Component browser loop (%1): not started").arg(period);
  }
  return g_pump->report(period);
}

void browserShown(bool shown) {
  // What the loop did while a browser's window was open, or closed
  // (mitcad#5745): reported once the state changes, then counted afresh.
  if (engine().running) {
    qDebug().noquote() << loopReport(shown ? QStringLiteral("window closed") : QStringLiteral("window open"));
  }
}

void addView(CefView* view) { engine().views.append(QPointer<CefView>(view)); }

void removeView(CefView* view) {
  engine().views.removeIf([view](const QPointer<CefView>& known) { return known.isNull() || known.data() == view; });
}

void browserCreating(bool asked) {
  Engine& state = engine();
  state.creating = asked ? state.creating + 1 : std::max(0, state.creating - 1);
}

void browserCreated(CefRefPtr<CefBrowser> browser) {
  Engine& state = engine();
  state.creating = std::max(0, state.creating - 1);
  state.browsers.push_back(browser);
}

void browserClosed(CefRefPtr<CefBrowser> browser, bool tutorial) {
  Engine& state = engine();
  if (tutorial) {
    // The browser is leaving its private profile. Finish draining its
    // connections before releasing the profile and shutting down CEF. The
    // context is let go in a task of its own (releaseTutorialContext,
    // mitcad#5139), at the latest after the time limit.
    const int id = browser->GetIdentifier();
    state.closingTutorialContexts.insert(id, browser->GetHost()->GetRequestContext());
    if (!CefPostTask(TID_UI, base::BindOnce([](int browserId) {
          if (auto context = engine().closingTutorialContexts.value(browserId)) {
            context->CloseAllConnections(new TutorialConnectionsClosed(browserId));
          }
        }, id))) {
      // CEF takes no more tasks (it is ending): nothing to drain any more,
      // and nothing may be kept past its end.
      releaseTutorialContext(id, "CEF is ending");
    } else {
      // A disconnected network process may never call the completion.
      CefPostDelayedTask(TID_UI, new ReleaseTutorialContext(id, "after the time limit"), kBrowserCloseTimeoutMs);
    }
  }
  std::vector<CefRefPtr<CefBrowser>>& browsers = state.browsers;
  browsers.erase(std::remove_if(browsers.begin(), browsers.end(),
                                [&browser](const CefRefPtr<CefBrowser>& known) { return known->IsSame(browser); }),
                 browsers.end());
  // Its close ended (mitcad#5745: a view closed while another browser works).
  qDebug().noquote() << QStringLiteral("Component browser: a browser closed, %1 left open").arg(browsers.size());
}

} // namespace mitcad::cef
