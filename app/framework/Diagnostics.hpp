// SPDX-License-Identifier: MIT
#pragma once

#include <QByteArray>
#include <QElapsedTimer>
#include <QDebug>
#include <QFile>
#include <QHash>
#include <QList>
#include <QString>
#include <QtGlobal>
#include <QtLogging>

#include "StepTimings.hpp"

namespace mitcad {

// Logs for tests and measurements, switched on by environment variables
// (as MITCAD_LOG_PICKS is):
//
// - MITCAD_LOG_VOLUMES=1: the bodies' volumes before and after each model
//   change, "Body Body1 (F2.b0): volume a -> b mm3" (app/COMMANDS.md). The
//   UI tests set it; it is off otherwise, because the first change after
//   opening a large design would measure every body (seconds).
// - MITCAD_LOG_TIMING=1: how long the application's steps take,
//   "Timing <step>: <ms> ms[, <detail>]", for tools/perf-measure.sh.
// - MITCAD_LOG_EDGE_PLACES=1: in sketch mode, once the camera rests, where
//   a click hits each body edge in sight and behind faces, "Sketch pick
//   edge F1.b0/<edge> visible at x,y" (mitcad#217,
//   tools/ui-sketch-select-test.sh); every edge is tried in the view.
//
// And where things are in the window (mitcad#6626):
//
// - MITCAD_LOG_PLACES=1: the "X at x,y" lines the UI tests click by, for a
//   person who debugs. The UI tests need not set it: the lines are also made
//   with MITCAD_TEST_SYNC=1 or a MITCAD_TEST_INPUT script. For a user none
//   is worked out: they pushed what the user did out of a problem report's
//   newest log lines. A function that only makes places returns early
//   without uiPlacesLogged(), after any layout it settles for the user.
//
// And for background computation (P7, MainWindow::runJob):
//
// - MITCAD_TEST_RECOMPUTE_DELAY_MS=n[,<label>=m...]: for tests, every
//   feature a job evaluates or restores from the result store takes n ms
//   longer, so that opening a small
//   design shows the progress dialog and can be cancelled
//   (tools/ui-compute-test.sh); in a job named <label> m ms instead: a
//   model command's name ("undo", "set_parameter"), "preview", or the file
//   an open reads ("400,preview=1500,set_parameter=0"). The .f3d import's
//   worker takes "import_f3d" for the definitions it tries
//   (files/F3dImport.cpp; tools/ui-import-test.sh stops it so).
// - MITCAD_TEST_JOB_SLEEP_MS=<label>=m[,<label>=m...]: for tests, the job
//   named <label> (a model command's name: "redo") takes m ms longer on
//   the worker after its work, whether it evaluates features or not, so
//   that a test can watch what the window does while it waits for a job
//   that only changes a drawing (tools/ui-drawings-test.sh: the hover's
//   question while a redo runs, mitcad#753). Also a job in the background
//   ("bed plan": Send to Slicer's, tools/ui-print-bed-test.sh, mitcad#1121).
// - MITCAD_TEST_JOB_HOLD=<label>=<file>: for tests, the job in the
//   background named <label> is held on the worker after its work while
//   <file> exists, until it gives way (is cancelled), so that a test can
//   start something else while the job still runs ("bed plan", mitcad#7183,
//   tools/ui-print-settings-test.sh).
// - MITCAD_COMPUTE_INLINE=1: jobs run on the UI thread, with the same
//   progress and cancel in the model but without waiting for them (no
//   dialog, no drawing meanwhile): for a debugger, or to compare.
// - MITCAD_TEST_WAIT_CURSOR=1: the wait cursor's test commands, Nested Wait
//   (Test) and Leave Wait Cursor On (Test) (framework/WaitCursor.hpp,
//   mitcad#268; tools/ui-compute-test.sh).
//
// And for autosave (P8, app/files/Autosave.hpp):
//
// - MITCAD_TEST_AUTOSAVE_SECONDS=n: for tests, autosave every n seconds
//   instead of the minutes in Preferences (tools/ui-autosave-test.sh).
//   MITCAD_AUTOSAVE_DIR (AppSettings.hpp) moves the recovery folder.
//
// And for the theme (mitcad#14):
//
// - MITCAD_TEST_COLOR_SCHEME=dark|light: once the window shows, the
//   application asks the platform for that colour scheme, as when the
//   desktop's setting changes while Mitcad runs (QStyleHints::
//   setColorScheme; Qt's GTK platform theme follows it, the generic one
//   does not; tools/ui-theme-test.sh). On Linux, where the platform keeps
//   its palette (the generic theme, or the GTK one under Xvfb with the
//   caller's desktop session, mitcad#2404), MitCad's own palette of that
//   scheme after a moment, as for Preferences' Theme
//   (applyTestColorScheme, AppTheme.hpp); logged as "Colour scheme in
//   effect: dark (...)". The test driver's color-scheme step asks the
//   platform only.
// - MITCAD_TEST_WINDOWS10=1: Windows 10's dark app mode path (Qt's own
//   style with a dark palette while the app mode is dark, mitcad#1282) on
//   Windows 11 too, the build VM's (platform/WindowsTheme.hpp;
//   tools/ui-windows-windows10-dark-test.ps1).
inline QString testColorScheme() { return qEnvironmentVariable("MITCAD_TEST_COLOR_SCHEME"); }
// Component workflows keep the real model and Qt controls, without a GPU
// viewport or system windows. Pixel/input acceptance uses the normal UI.
inline bool headlessUiTest() {
  return qEnvironmentVariableIntValue("MITCAD_TEST_HEADLESS") != 0 &&
         !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") &&
         qEnvironmentVariable("QT_QPA_PLATFORM").section(QLatin1Char(':'), 0, 0) == QStringLiteral("offscreen");
}
// Whether the places the UI tests click by are logged (above). Read each time
// and not kept, so that a unit test can switch it.
inline bool uiPlacesLogged() {
  return qEnvironmentVariableIntValue("MITCAD_TEST_SYNC") != 0 ||
         !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") ||
         qEnvironmentVariableIntValue("MITCAD_LOG_PLACES") != 0;
}

inline bool volumesLogged() {
  static const bool logged = qEnvironmentVariableIntValue("MITCAD_LOG_VOLUMES") != 0;
  return logged;
}

inline bool timingLogged() {
  static const bool logged = qEnvironmentVariableIntValue("MITCAD_LOG_TIMING") != 0;
  return logged;
}

inline int testRecomputeDelay(const QString& label) {
  static const QHash<QString, int> delays = [] {
    QHash<QString, int> parsed;
    const QString spec = qEnvironmentVariable("MITCAD_TEST_RECOMPUTE_DELAY_MS");
    for (const QString& part : spec.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
      const qsizetype equals = part.lastIndexOf(QLatin1Char('='));
      parsed.insert(equals < 0 ? QString() : part.left(equals).trimmed(), part.mid(equals + 1).trimmed().toInt());
    }
    return parsed;
  }();
  return delays.value(label, delays.value(QString()));
}

inline int testJobSleep(const QString& label) {
  static const QHash<QString, int> sleeps = [] {
    QHash<QString, int> parsed;
    const QString spec = qEnvironmentVariable("MITCAD_TEST_JOB_SLEEP_MS");
    for (const QString& part : spec.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
      const qsizetype equals = part.lastIndexOf(QLatin1Char('='));
      if (equals > 0) {
        parsed.insert(part.left(equals).trimmed(), part.mid(equals + 1).trimmed().toInt());
      }
    }
    return parsed;
  }();
  return sleeps.value(label, 0);
}

// The file that holds the job named `label` (MITCAD_TEST_JOB_HOLD), empty
// for none.
inline QString testJobHold(const QString& label) {
  static const QString spec = qEnvironmentVariable("MITCAD_TEST_JOB_HOLD");
  const qsizetype equals = spec.indexOf(QLatin1Char('='));
  return equals > 0 && spec.left(equals) == label ? spec.mid(equals + 1) : QString();
}

inline bool computeInline() {
  static const bool inlined = qEnvironmentVariableIntValue("MITCAD_COMPUTE_INLINE") != 0;
  return inlined;
}

inline int testAutosaveSeconds() {
  static const int seconds = qEnvironmentVariableIntValue("MITCAD_TEST_AUTOSAVE_SECONDS");
  return seconds;
}

// The calling thread's time ready to run but waiting for a processor since
// it started, in ms (mitcad#5495): on Linux the second field of
// /proc/thread-self/schedstat; -1 elsewhere or where the system does not
// tell it. A UI test's goal for a stage takes off the time a loaded machine
// gave the window's thread to other work (tools/ui-dense-dxf-test.sh).
//
// Its first field is the time the thread ran. What neither of them has, of a
// step's time, the thread was blocked: waiting for the software renderer's
// threads or for another one (mitcad#6489).
struct ProcessorTimes {
  double ranMs = -1.0;
  double waitedMs = -1.0;
  bool known() const { return ranMs >= 0.0 && waitedMs >= 0.0; }
};

inline ProcessorTimes processorTimes() {
  ProcessorTimes times;
#ifdef Q_OS_LINUX
  QFile file(QStringLiteral("/proc/thread-self/schedstat"));
  if (!file.open(QIODevice::ReadOnly)) {
    return times;
  }
  const QList<QByteArray> fields = file.readAll().simplified().split(' ');
  if (fields.size() < 2) {
    return times;
  }
  bool ranRead = false;
  bool waitedRead = false;
  const qulonglong ran = fields.at(0).toULongLong(&ranRead);
  const qulonglong waited = fields.at(1).toULongLong(&waitedRead);
  if (ranRead && waitedRead) {
    times.ranMs = static_cast<double>(ran) / 1.0e6;
    times.waitedMs = static_cast<double>(waited) / 1.0e6;
  }
#endif
  return times;
}

inline double processorWaitMs() { return processorTimes().waitedMs; }

// Logs the time from its construction to its destruction (or finish()).
// While a UI test's driver runs it also adds the time to the step's timed
// parts (StepTimings, mitcad#5772), logged or not, so that a slow step's
// line names where its time went.
class ScopedTiming {
public:
  explicit ScopedTiming(const char* step) : m_step(step) {
    if (timingLogged() || StepTimings::enabled()) {
      m_timer.start();
    }
  }
  ~ScopedTiming() { finish(); }
  ScopedTiming(const ScopedTiming&) = delete;
  ScopedTiming& operator=(const ScopedTiming&) = delete;

  void setDetail(const QString& detail) { m_detail = detail; }
  // The name the time is added under in a UI test driver step's timed parts
  // (StepTimings) once it is known what the step does (mitcad#5877: a frame
  // that draws the scene again or keeps it), a static string as the
  // constructor's; the log's "Timing <step>" line keeps the step's name.
  void setStepPart(const char* part) { m_part = part; }

  void finish() {
    if (!m_timer.isValid()) {
      return;
    }
    const double milliseconds = static_cast<double>(m_timer.nsecsElapsed()) / 1.0e6;
    m_timer.invalidate();
    StepTimings::add(QString::fromLatin1(m_part != nullptr ? m_part : m_step), static_cast<qint64>(milliseconds));
    if (!timingLogged()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Timing %1: %2 ms%3")
                              .arg(QString::fromLatin1(m_step))
                              .arg(milliseconds, 0, 'f', 2)
                              .arg(m_detail.isEmpty() ? QString() : QStringLiteral(", ") + m_detail);
  }

private:
  const char* m_step;
  const char* m_part = nullptr; // setStepPart
  QString m_detail;
  QElapsedTimer m_timer;
};

} // namespace mitcad
