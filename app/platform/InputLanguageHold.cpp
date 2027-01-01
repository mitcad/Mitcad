// SPDX-License-Identifier: MIT
#include "InputLanguageHold.hpp"

#include <QCoreApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QtLogging>

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace mitcad {
#ifdef Q_OS_WIN
namespace {

// The request comes as the keys go up; a language chosen in the taskbar later
// than this is the person's own.
constexpr qint64 kAfterReleaseMs = 500;

} // namespace
#endif

InputLanguageHold& InputLanguageHold::instance() {
  static auto* hold = new InputLanguageHold(QCoreApplication::instance());
  return *hold;
}

InputLanguageHold::InputLanguageHold(QObject* parent) : QObject(parent) {
#ifdef Q_OS_WIN
  if (QCoreApplication* app = QCoreApplication::instance()) {
    app->installNativeEventFilter(this);
    app->installEventFilter(this);
  }
#endif
}

void InputLanguageHold::hold() {
  m_held = true;
  m_released.invalidate();
}

bool InputLanguageHold::eventFilter(QObject* watched, QEvent* event) {
  if (m_held && (event->type() == QEvent::KeyPress || event->type() == QEvent::KeyRelease)) {
    const auto* key = static_cast<const QKeyEvent*>(event);
    if (!key->isAutoRepeat()) {
      if (event->type() == QEvent::KeyPress) {
        m_held = false;
      } else if (!m_released.isValid()) {
        m_released.start();
      }
    }
  }
  return QObject::eventFilter(watched, event);
}

bool InputLanguageHold::nativeEventFilter([[maybe_unused]] const QByteArray& eventType,
                                          [[maybe_unused]] void* message, [[maybe_unused]] qintptr* result) {
#ifdef Q_OS_WIN
  if (m_held && (eventType == "windows_generic_MSG" || eventType == "windows_dispatcher_MSG") &&
      static_cast<const MSG*>(message)->message == WM_INPUTLANGCHANGEREQUEST) {
    if (m_released.isValid() && m_released.elapsed() > kAfterReleaseMs) {
      m_held = false;
      return false;
    }
    qDebug() << "Keyboard language: the change after an Alt+Shift click refused";
    if (result != nullptr) {
      *result = 0;
    }
    return true;
  }
#endif
  return false;
}

} // namespace mitcad
