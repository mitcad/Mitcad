// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QObject>
#include <QScopedValueRollback>
#include <QTimer>
#include <QWidget>
#include <QtGlobal>

#include "ModelBusy.hpp"

namespace mitcad {

// What reaches the model from an event handler while a job holds it
// (mitcad#6114). A job's wait runs the timers, the queued calls and the
// paints, and an asynchronous job lets the user's input through as well: a
// handler that reads the document then would read what the worker owns
// (docs/architecture.md, "Background computation"). `Host` is the window's
// CommandHost or DocumentHost: modelHeld() is true while a job that does
// not give way to a read holds the model, whenIdle() calls once none does.

// The user's input (a press in a sketch, a line given to the drafting
// command line) in its order, each once: what comes while the model is held
// waits for the job's end, and what comes after it waits behind it. One per
// receiver, a member of the object that is `context`.
class InputTurn {
public:
  // Whether `call` waits: it is then called once the model is idle, after
  // what waits already. False: nothing holds it back, the caller goes on.
  template <typename Host>
  bool waits(Host& host, QObject* context, std::function<void()> call) {
    // While a call that waited is taken, what it does itself goes on; what
    // comes in the wait of a job it starts finds the model held.
    if (!host.modelHeld() && (m_waiting == 0 || m_taking)) {
      return false;
    }
    ++m_waiting;
    host.whenIdle(context, [this, dropped = m_dropped, call = std::move(call)] {
      if (dropped != m_dropped) {
        return;
      }
      --m_waiting;
      const QScopedValueRollback<bool> taking(m_taking, true);
      call();
    });
    return true;
  }

  // Whether something waits.
  bool any() const { return m_waiting > 0; }

  // What waits is not taken any more (Esc, another tool). How many.
  int drop() {
    ++m_dropped;
    return std::exchange(m_waiting, 0);
  }

private:
  int m_waiting = 0;
  quint64 m_dropped = 0;
  bool m_taking = false;
};

// `call` for a timer that is due: at once, or once the model is idle while
// a job holds it. Given to the timer with the same `context`.
template <typename Host>
std::function<void()> onceReadable(Host& host, QObject* context, std::function<void()> call) {
  return [&host, context, call = std::move(call)] {
    if (host.modelHeld()) {
      host.whenIdle(context, call);
    } else {
      call();
    }
  };
}

// `call` after the current event, as QTimer::singleShot(0), but not while a
// job holds the model: once it is idle then. As afterEventWhenIdle
// (IdleCall.hpp), except that a job which gives way to a read (a sheet's
// picks prepared in the background) does not hold it back.
template <typename Host>
void afterEventWhenReadable(Host& host, QObject* context, std::function<void()> call) {
  QTimer::singleShot(0, context, onceReadable(host, context, std::move(call)));
}

// The model of the design window a widget belongs to, for the dialogs and
// panels that know it only by functions given to them; the main window
// sets both (MainWindowJobs.cpp). Not set (the unit tests), or for a
// window with no design behind it: nothing holds the widget back.
struct WindowModel {
  std::function<bool(const QWidget* widget)> held;
  std::function<void(QWidget* widget, std::function<void()> call)> whenIdle;
};
inline WindowModel& windowModel() {
  static WindowModel model;
  return model;
}
inline bool modelHeldFor(const QWidget* widget) { return windowModel().held && windowModel().held(widget); }

inline std::function<void()> onceReadable(QWidget* widget, std::function<void()> call) {
  return [widget, call = std::move(call)] {
    if (modelHeldFor(widget)) {
      windowModel().whenIdle(widget, call);
    } else {
      call();
    }
  };
}
inline void afterEventWhenReadable(QWidget* widget, std::function<void()> call) {
  QTimer::singleShot(0, widget, onceReadable(widget, std::move(call)));
}

// Refuses a read while the model is held, as the read itself would, for
// callers that handle the refusal (a hover's snap, a value typed).
template <typename Host>
void refuseWhileHeld(const Host& host) {
  if (host.modelHeld()) {
    throw ModelBusy();
  }
}

} // namespace mitcad
