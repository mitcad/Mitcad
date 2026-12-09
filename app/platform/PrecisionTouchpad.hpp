// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QCoreApplication>
#include <QGuiApplication>
#include <QNativeGestureEvent>
#include <QPointF>
#include <QPointingDevice>
#include <QString>
#include <QWidget>
#include <QtGlobal>

#include "PrecisionTouchpadReports.hpp"
#include "../view/Navigation.hpp"

// The three-finger scroll on Windows (mitcad#3624, GitHub
// mitcad/Mitcad#1084): Qt gives a precision touchpad's two-finger scroll as
// wheel events without a finger count and its three-finger swipes not at
// all, so MitCad reads the touchpad's own HID reports through Raw Input
// (platform/windows/PrecisionTouchpadWindows.cpp) and hands the view the
// slide as Linux's platforms do: pan gestures counting three fingers
// (OcctViewer::nativeGesture). Portable code calls this without #ifdefs:
// on other platforms the functions are inline stubs (no touchpad, nothing
// started).
namespace mitcad {

#ifdef Q_OS_WIN

// Whether a precision touchpad (a HID top-level collection of the
// digitizer page 0x0D, usage 0x05) is attached now; read at most every two
// seconds.
bool precisionTouchpadPresent();

// Whether Windows' three-finger swipes are set to Nothing (Settings ›
// Bluetooth & devices › Touchpad › Three-finger gestures › Swipes): the
// value ThreeFingerSlideEnabled under the key
// HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad
// is 0. A missing value is
// Windows' default (switching apps), so false; read at most every two
// seconds.
bool systemThreeFingerSwipesOff();

// Starts reading the touchpad's reports for the process (once; later calls
// do nothing): each slide's begin, steps and end while MitCad is the
// foreground application go to `step`, from Qt's event loop. A slide under
// way when MitCad leaves the foreground ends.
void startPrecisionTouchpadInput(std::function<void(const ThreeFingerStep&)> step);

// Whether the wheel message the view handles now is a precision touchpad's
// two-finger scroll (mitcad#3794): asked once per wheel message, from the
// frames the reading above has seen (TwoFingerScrollWatch); false before
// it started or without a touchpad.
bool precisionTouchpadTwoFingerScroll();

#else

inline bool precisionTouchpadPresent() { return false; }
inline bool systemThreeFingerSwipesOff() { return false; }
inline void startPrecisionTouchpadInput(std::function<void(const ThreeFingerStep&)>) {}
inline bool precisionTouchpadTwoFingerScroll() { return false; }

#endif

// The Three-finger scroll row's offer now (view/Navigation.hpp,
// threeFingerScrollOffer): the touchpad and the system's setting are read
// on Windows only.
inline ThreeFingerOffer currentThreeFingerScrollOffer() {
  const QString platform = QGuiApplication::platformName();
  if (platform != QLatin1String("windows")) {
    return threeFingerScrollOffer(platform, false, false);
  }
  return threeFingerScrollOffer(platform, precisionTouchpadPresent(), systemThreeFingerSwipesOff());
}

// A step of the slide handed to `view` at `at` (its own logical pixels) as
// the pan gestures Linux's platforms give for three fingers: a begin with
// its first pan step, the pan steps, and an end that counts no fingers.
inline void deliverThreeFingerStep(QWidget* view, const QPointF& at, const ThreeFingerStep& step,
                                   quint64 timestamp) {
  if (!view || step.kind == ThreeFingerStep::Kind::None) {
    return;
  }
  const QPointF global(view->mapToGlobal(at));
  const QPointF scene(view->window() ? view->window()->mapFromGlobal(global) : at);
  const auto send = [&](Qt::NativeGestureType type, int fingers, const QPointF& delta) {
    QNativeGestureEvent event(type, QPointingDevice::primaryPointingDevice(), fingers, at, scene, global, 0.0,
                              delta);
    event.setTimestamp(timestamp);
    QCoreApplication::sendEvent(view, &event);
  };
  switch (step.kind) {
  case ThreeFingerStep::Kind::Begin:
    send(Qt::BeginNativeGesture, 3, QPointF());
    send(Qt::PanNativeGesture, 3, QPointF(step.dx, step.dy));
    break;
  case ThreeFingerStep::Kind::Move:
    send(Qt::PanNativeGesture, 3, QPointF(step.dx, step.dy));
    break;
  case ThreeFingerStep::Kind::End:
    send(Qt::EndNativeGesture, 0, QPointF());
    break;
  case ThreeFingerStep::Kind::None:
    break;
  }
}

} // namespace mitcad
