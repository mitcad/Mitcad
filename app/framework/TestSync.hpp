// SPDX-License-Identifier: MIT
#pragma once

#include <QAbstractNativeEventFilter>
#include <QElapsedTimer>
#include <QObject>
#include <QString>
#include <QTimer>

#include <cstdint>
#include <functional>
#include <utility>

class QWidget;

namespace mitcad {

// The UI tests' sync (tools/ui-test-lib.sh, ui_sync), with MITCAD_TEST_SYNC=1:
// instead of pausing for a fixed time after each step, a test presses the
// Pause key (through XTest, after the input before it) and waits for
// "Sync <n>" in the log. The key never reaches Qt's widgets (an X event
// filter takes it, also while a modal dialog blocks the window that has
// the keyboard), and its line is logged once the input before it is
// handled (X events are handled in order), at least 20 ms later (what
// that input set going at once, such as a frame, has run), and when no
// watched timer runs: the timers after which the application logs what a
// test reads next (a panel's layout, the camera at rest, a preview). A
// long job does not hold it up: while a job keeps the input waiting, the
// key waits too, and once the progress dialog shows, ui_wait_idle waits
// for the job.
//
// With MITCAD_LOG_TIMING the answer says how long after the key it comes
// (mitcad#6088): "Sync waited: 312 ms from the key to its answer, 40 ms of
// them reading the visible texts", so that a test that times a step can
// tell the application's work before it took the key from what the sync
// itself waits for. A key sent straight to a window (ui_sync's second one,
// when the first was not taken) is named.
//
// Linux (X11), and Windows, where the Windows UI test library posts the
// Pause key to a window (tools/ui-windows-lib.ps1, Ui-Sync; Qt's event loop
// keeps it with the other input while a job waits, mitcad#271); elsewhere,
// and without the variable, nothing is installed and watching costs
// nothing.
class TestSync : public QObject, public QAbstractNativeEventFilter {
public:
  // Installs the sync on the application when MITCAD_TEST_SYNC is set.
  static void installIfRequested();

  // A timer whose timeout logs something UI tests read next: the sync waits
  // while it runs. Also kept while the in-process test driver runs
  // (MITCAD_TEST_INPUT, macOS's ui-macos tests), for `settling`.
  // `canLog`, when given: whether the timer can come to its log now. While
  // it cannot, nothing waits for it: the camera's rest starts again for as
  // long as a mouse button is down, and a sync asked for in a held drag
  // waited its whole 5 s for it (mitcad#7669).
  static void watch(QTimer* timer, std::function<bool()> canLog = {});
  // Whether a watched timer runs now: what it logs (a panel's places that
  // moved, mitcad#528) is not logged yet. The in-process test driver waits
  // for it before it clicks a logged place, as the Linux and Windows steps
  // wait for the sync.
  static bool settling();

  // As QTimer::singleShot(milliseconds, context, function), watched.
  template <typename Function>
  static void singleShot(int milliseconds, QObject* context, Function function) {
    auto* timer = new QTimer(context);
    timer->setSingleShot(true);
    QObject::connect(timer, &QTimer::timeout, context, [timer, function = std::move(function)] {
      timer->deleteLater();
      function();
    });
    watch(timer);
    timer->start(milliseconds);
  }

  // A wait that keeps the user's input in Qt's queue (a job's wait before
  // its progress dialog shows, QEventLoop::ExcludeUserInputEvents) holds
  // an InputHeld while its loop turns. The in-process test driver, whose
  // input is sent from its timer and so is not kept back by the loop, sends
  // no key or click of a step that waits for the model meanwhile, as a
  // person's key waits; its "-now" steps go on (mitcad#5991: the driver's
  // Escape stopped an animation inside an animation frame's preview job,
  // whose panel then read the document the job computed). UI thread only.
  class InputHeld {
  public:
    explicit InputHeld(bool held = true) : m_held(held) {
      if (m_held) {
        ++inputHeldDepth();
      }
    }
    ~InputHeld() {
      if (m_held) {
        --inputHeldDepth();
      }
    }
    InputHeld(const InputHeld&) = delete;
    InputHeld& operator=(const InputHeld&) = delete;

  private:
    const bool m_held;
  };
  // Whether such a wait's loop turns now.
  static bool inputHeld() { return inputHeldDepth() > 0; }

  bool nativeEventFilter(const QByteArray& eventType, void* message, qintptr* result) override;

private:
  static int& inputHeldDepth() {
    static int depth = 0;
    return depth;
  }
  explicit TestSync(unsigned keycode);
  // `sent`: by XSendEvent, straight to a window.
  void request(bool sent = false);
  void poll();

  [[maybe_unused]] unsigned m_keycode; // read by the X11 key synthesis only
  int m_count = 0;
  int m_answered = 0;
  bool m_sent = false; // the oldest request not answered came `sent`
  QElapsedTimer m_since; // since the oldest request not answered
  QElapsedTimer m_last;  // since the latest request
  QTimer m_poll;
};

// The X server's time for the in-process test driver's input (TestDriver,
// MITCAD_TEST_INPUT; mitcad#4381). A key or a click a person gives comes
// from the X server with its time, and Qt asks for a window's activation
// with the time of the last such event. The driver's input is Qt's own
// events, without one, so the application's time stays that of the last
// timestamped event it had. The X server ignores a focus request older than
// its last focus change, and the UI tests' Xvfb has no window manager: a
// focus that the test library gives with `xdotool windowfocus` (the server's
// current time), or one that reverts as a window closes, left Qt's later
// requests ignored (a floated Command panel's window never got the keys its
// first value field asked for). Each refresh of the window title used to
// bring a fresh time by chance (mitcad#4322 stopped those repeats).
//
// So after each focus change of an application window the X server is
// asked for its time (an empty change to a property of an application
// window, whose notification carries the time and from which Qt takes it),
// and the driver's next input waits until it is there. That alone did not
// bring the floated Command panel's window the keys in
// ui-panel-first-field-keys, so where the application activates a window of
// its own for the keys (a value field's, a value editor's, the 3D view's
// back), activated() asks the server to focus it at the server's current
// time as well. X11 only; elsewhere nothing is installed.
//
// MITCAD_LOG_X_FOCUS=1 logs the X server's focus and time at each focus
// change and activation ("X focus ..." lines), for a test that fails here.
class TestInputTime : public QObject, public QAbstractNativeEventFilter {
public:
  // Installs it when the application runs on X11.
  static void install();
  // Whether the application has the X server's time of the last focus
  // change: false while the asked time is on its way (for one second at the
  // most).
  static bool current();

  // After the application's own window activation (`window->activateWindow()`
  // where the keys follow a value field or a value editor into another
  // window of the same main window): under the test driver on X11 the
  // server is asked to give `window`'s top-level window the keyboard with
  // its current time, which stands in for the time of the driver's input
  // that caused it. Qt asks with the time of the last timestamped event it
  // had, which the server ignores when a focus change it made after that
  // time is newer, and the driver's input has none (mitcad#4381). Nothing
  // without the driver, elsewhere, or for a window not shown.
  static void activated(QWidget* window);

  // Diagnosis (MITCAD_LOG_X_FOCUS=1, mitcad#4381): whether it logs, and a
  // line saying `where` with the X server's input focus and time (asked on
  // a connection of its own), the newest X time among the events the
  // application had, and Qt's active and focus windows. X11 only.
  static bool loggingFocus();
  static void logFocus(const QString& where);

  bool nativeEventFilter(const QByteArray& eventType, void* message, qintptr* result) override;

private:
  explicit TestInputTime(std::uint32_t atom);
  void refresh();

  [[maybe_unused]] std::uint32_t m_atom; // the property changed, an X atom (X11 only)
  bool m_pending = false;
  [[maybe_unused]] bool m_again = false; // another focus change while the time was on its way
  QElapsedTimer m_sent;
};

} // namespace mitcad
