// SPDX-License-Identifier: MIT
#pragma once

// The hang marker (mitcad#1896): a thread of its own notices when the UI
// thread has not run its event loop for a while and writes
// "UI not responding for N s (last action: ...; last line: ...)" to the
// log (a warning, so the session log has it: SessionLog.hpp), again every
// 30 s while it lasts; when the UI thread runs its loop again it writes
// "UI responding again after N.N s". A modal dialog's or a progress
// dialog's own event loop counts as running.
// While a UI Automation client reads the window (AccessibilityClients.hpp,
// mitcad#2227), the first line also names it ("accessibility client:
// <exe name> (pid N)"), and for a client COM does not tell ("unknown (pid
// unknown)") the processes that have UI Automation loaded ("UI Automation
// loaded in <exe> (pid N), ...", found by this thread).
//
// On Windows the first hang of a session also writes a minidump of the
// process (mitcad#2874: a hang inside the graphics driver), every thread's
// stack and state, beside the session log as hang-<time>-<pid>.dmp, and
// logs "Hang dump written: <path>"; once per session, on a thread of its
// own, after the recovery copies, not in the teardown, not without a
// session log, not with MITCAD_HANG_DUMP=0. The session log keeps the
// newest ones as it keeps crash dumps (SessionLog::prune).
// The dump is written by a thread started with the watchdog (mitcad#5587:
// a thread started only once the UI thread hangs inside a graphics driver
// may never run, and the reported session logged nothing about its dump in
// 965 s). It logs "Hang dump: writing <path>" before it asks Windows for
// the dump; a dump not ended 30 s after it was asked for is logged once,
// "Hang dump not finished after N s: <why>" (its thread never started
// writing, or what writes it has not ended).
// mitcad-cli.exe writes it from a process of its own, made ready with the
// watchdog (mitcad#6553, HangDumpHelper.hpp): a hang that holds a lock the
// dump needs, as the loader lock, stops a dump the process writes of itself.
// Only where that process cannot be made or does not write it MitCad writes
// the dump itself. The log says which: "Hang dump: mitcad-cli.exe (process
// N) writes it" or "Hang dump: MitCad writes it itself".
//
// The first thing at a hang is the recovery copies (mitcad#5863,
// setRecoveryWriter): every changed design's last finished state, written by
// a thread of its own started with the watchdog, on every platform. The
// dump and the message box below wait for them, at most 10 s ("Recovery
// copies not finished after N s").
//
// A graphics failure the 3D view cannot recover from (noteGraphicsLost,
// mitcad#5587) is told in the window's message band; where the UI thread
// does not answer after it (the window then cannot be drawn), a system
// message box says it on Windows (graphicsLostText), shown by a thread of
// its own, once per session, logged "Graphics failure told in a system
// message box, as the window does not answer: <its words>". It names the
// recovery copies only when they are there. Other systems have no such box:
// "Graphics failure not told, as the window does not answer: <the words>".
//
// The threshold: MITCAD_HANG_WATCHDOG_MS (milliseconds; 0 turns it off),
// else 5000 ms; off by default under the UI tests (MITCAD_TEST_INPUT,
// MITCAD_TEST_SYNC=1 or MITCAD_TEST_LOG_URLS=1), whose slow steps on a
// software renderer would otherwise log it, unless a test sets the
// variable.
//
// The teardown (mitcad#2275, ShutdownSteps.hpp): once the event loop has
// ended it no longer turns, and watchShutdown() switches the thread from
// the loop to the shutdown's steps: timeStep() names each step as it
// begins, and a step that runs longer than its limit (the threshold unless
// the step has its own) is logged as the warning "Shutdown step not
// finished after N.N s: <step>", again every 30 s while it lasts ("Shutdown
// step still not finished after ..."), and when the next step begins
// "Shutdown step finished after N.N s: <step>". A long teardown whose
// every step is under its limit logs nothing. The object outlives the
// rest of the run (main's LogScope) and stops just before the session
// log's clean end.

#include <atomic>
#include <condition_variable>
#include <functional>
#include <memory>
#include <mutex>

#include <QObject>
#include <QString>
#include <QtGlobal>

class QThread;
class QTimer;

namespace mitcad {

// A thread started with the watchdog that waits for one errand
// (HangWatchdog.cpp).
class HangStandby;
// The process that writes the hang dump, handed from thread to thread
// (HangWatchdog.cpp, Windows).
struct HangDumpWriter;

class HangWatchdog : public QObject {
  Q_OBJECT

public:
  // The threshold from the environment (see above), 0 for off.
  static int thresholdFromEnvironment();

  // Watches from the first turn of the event loop on; `thresholdMs` 0 does
  // nothing. On the GUI thread.
  explicit HangWatchdog(int thresholdMs, QObject* parent = nullptr);
  ~HangWatchdog() override;
  HangWatchdog(const HangWatchdog&) = delete;
  HangWatchdog& operator=(const HangWatchdog&) = delete;

  // Stops watching (the end of the run, just before the session log's
  // clean end).
  void stop();

  // The event loop has ended: from now on the shutdown's steps are timed
  // (timeStep), not the loop. Again: nothing. On the GUI thread.
  void watchShutdown();
  // A shutdown step begins (the first one switches to the teardown,
  // watchShutdown): it is timed against `limitMs` (0: the threshold) until
  // the next. On the GUI thread.
  void timeStep(const QString& step, int limitMs = 0);

  // What the UI thread is doing, for the hang's line: a command's or a
  // model command's id (ReportCenter::noteAction), a test step. Any
  // thread; never design content.
  static void noteActivity(const QString& activity);
  // The graphics call the UI thread is about to make, "" when it returned
  // (mitcad#2406: a view paint layer's texture upload and draw): a hang
  // inside it adds "in graphics step: <step>" to the hang's first line, so
  // that the call that stalled is named. Any thread.
  static void noteGraphicsStep(const QString& step);
  // A step of the UI thread's own (mitcad#5587: the 3D view's frame): a
  // hang inside it adds "in UI step: <step>" to the hang's first line.
  // Nested steps name the innermost one, the outer one again once it
  // returns. On the UI thread.
  class UiStep {
  public:
    explicit UiStep(const QString& step);
    ~UiStep();
    UiStep(const UiStep&) = delete;
    UiStep& operator=(const UiStep&) = delete;

  private:
    QString m_outer;
  };
  // The 3D view lost its graphics until MitCad restarts (mitcad#5587): a
  // hang after it is told in a system message box (Windows). Any thread.
  static void noteGraphicsLost();
  // The box's words; `copies`: every changed design has its recovery copy.
  static QString graphicsLostText(bool copies);

  // What writes the recovery copies at a hang (mitcad#5863), on a thread of
  // the watchdog's: true when every changed design has its copy, and there
  // is one. It must not wait for the UI thread.
  void setRecoveryWriter(std::function<bool()> write);

private:
  void beat();
  void watch();
  // Under m_mutex, in the teardown: the step's warning when it is over its
  // limit ("" none).
  QString checkStep();
  // Under m_mutex: a hang's recovery copies asked for; and what waits for
  // them (the dump, the message box) once they are done or late.
  void writeCopies();
  void afterCopies();

  int m_threshold = 0;
  QTimer* m_timer = nullptr;
  QThread* m_thread = nullptr;
  std::mutex m_mutex;
  std::condition_variable m_wake;
  qint64 m_lastBeat = 0;     // steady ms of the event loop's last turn; 0 before the first
  bool m_reported = false;   // the hang since m_lastBeat was logged
  qint64 m_nextReport = 0;   // its next "still" line, in ms of the hang
  QString m_dumpFolder;      // where the first hang's minidump goes, "" none (Windows)
  std::shared_ptr<HangDumpWriter> m_dumpWriter; // with it
  bool m_dumped = false;     // it was asked for
  qint64 m_dumpAskedAt = 0;  // steady ms of that
  bool m_dumpLateTold = false; // "Hang dump not finished" logged
  bool m_lostTold = false;   // the graphics failure's message box shown
  std::function<bool()> m_writeCopies;
  // The recovery copies of the last hang (a CopiesState), shared with the
  // thread that writes them, and since when; m_afterCopies: something waits.
  std::shared_ptr<std::atomic<int>> m_copies;
  qint64 m_copiesAskedAt = 0;
  bool m_afterCopies = false;
  // Started with the watchdog: the recovery copies' thread (mitcad#5863),
  // and on Windows (mitcad#5587) the dump's and the message box's.
  std::shared_ptr<HangStandby> m_recoveryStandby;
  std::shared_ptr<HangStandby> m_dumpStandby;
  std::shared_ptr<HangStandby> m_noticeStandby;
  bool m_stopping = false;
  // The teardown (watchShutdown, timeStep):
  bool m_shutdown = false;
  QString m_step;            // the step timed, "" before the first
  qint64 m_stepSince = 0;    // steady ms of its start
  qint64 m_stepLimit = 0;    // its limit in ms
  bool m_stepReported = false;
  qint64 m_stepNextReport = 0; // its next "still" line, in ms of the step
};

} // namespace mitcad
