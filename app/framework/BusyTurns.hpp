// SPDX-License-Identifier: MIT
#pragma once

// Turns of the event loop inside a long step on the UI thread (mitcad#5372).
//
// An open's UI-thread part after its job (MainWindow::installDocument: the
// scene with its bodies, profiles, sketches and datums, the Browser and the
// timeline, the first fit) took seconds for a design of many bodies, and
// the event loop did not turn meanwhile: Windows greys a window whose loop
// has not turned for 5 s ("Not Responding"), and the hang watchdog logs "UI
// not responding for N s" on every platform (HangWatchdog.hpp). Such a step
// holds a Scope. At points where its state is whole (between the scene's
// parts, after each body the view draws, between the Browser's tree and its
// timeline) it calls turnIfDue(): once the step has run for everyMs since
// it began or since the loop last turned, the loop turns once without the
// user's input and the sockets (as a job's wait turns it before its
// progress dialog shows): the window answers the system, other widgets
// draw, the watchdog's timer beats. The input waits until the step ends and
// is handled then, in its order; the wait cursor (WaitCursor.hpp) stays.
//
// While the loop turns (turning()), what would start or change something
// waits for the step's end: no model job starts (DocumentSession refuses it
// as busy), the session's idle calls wait, the window's modelBusy() is
// true, the scene is not refreshed again inside its own refresh, a body
// list the view gets meanwhile is drawn once its current one is
// (OcctViewer::setBodies), the in-process test driver takes no step, a file
// or a link from outside is not opened (DeliveryWait.hpp). While
// a scope holds (active()), the 3D view draws no frame: its frames and its
// first fit wait for the step's end (OcctViewer::requestFrame), so that no
// half-drawn scene and no fit before the open's own view shows.
// afterScope() queues such a call for the end of the outermost scope.
//
// The outermost scope's end logs, when the loop turned or could have,
// "Event loop during <label>: turned N times, at most M ms between turns"
// (M: the longest stretch of the step without a turn, its last part to the
// scope's end included).
//
// everyMs: kEveryMs unless the environment sets MITCAD_BUSY_TURN_MS (tests:
// a short time makes a step of a small design turn too). UI thread only;
// elsewhere every call does nothing.

#include <functional>

#include <QString>
#include <QtGlobal>

class QObject;

namespace mitcad {

class BusyTurns {
public:
  // Well within the 5 s after which Windows greys a window and the hang
  // watchdog logs: a turn's frames of other widgets cost little this often.
  static constexpr int kEveryMs = 500;

  class Scope {
  public:
    // `everyMs` < 0: everyFromEnvironment().
    explicit Scope(const QString& label, int everyMs = -1);
    ~Scope();
    Scope(const Scope&) = delete;
    Scope& operator=(const Scope&) = delete;
  };

  // A point of the step where its state is whole: the loop turns once if
  // it is due (see above); nothing outside a scope or inside a turn.
  static void turnIfDue();
  // Inside a turn of a step's loop.
  static bool turning();
  // A step that lets the loop turn runs (a scope holds).
  static bool active();
  // `call` once the outermost scope has ended, queued on `context`'s
  // thread; queued at once when no scope holds. One call per context and
  // `key` while waiting: a second one replaces the first.
  static void afterScope(QObject* context, const QString& key, std::function<void()> call);
  // The turns of the outermost scope that ended last, and its longest
  // stretch without a turn (tests).
  static int lastTurns();
  static qint64 lastLongestMs();
  static int everyFromEnvironment();
};

} // namespace mitcad
