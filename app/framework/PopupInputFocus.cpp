// SPDX-License-Identifier: MIT
#include "PopupInputFocus.hpp"

#include <QDebug>
#include <QGuiApplication>
#include <QLatin1String>
#include <QObject>
#include <QPointer>
#include <QVariant>
#include <QWidget>
#include <QWindow>

#ifdef Q_OS_WIN
// The system's foreground window (systemLetsActivate). After every other
// header, so that none of them meets windows.h's macros.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace mitcad {

PopupFocusWay popupFocusWay(const QString& platformName, bool applicationActive, bool systemAllows) {
  if (!applicationActive || !systemAllows) {
    return PopupFocusWay::Grab;
  }
  // Wayland ("wayland", "wayland-egl"): the compositor gives the grabbing
  // popup the keyboard itself. macOS: a popup is a panel that does not
  // become the key window, so asking changes nothing.
  if (platformName.startsWith(QLatin1String("wayland")) || platformName == QLatin1String("cocoa")) {
    return PopupFocusWay::Grab;
  }
  return PopupFocusWay::Activate;
}

bool systemLetsActivate() {
#ifdef Q_OS_WIN
  // A process may bring its own windows to the front while it has the
  // foreground window; without it (another application in front, or no
  // foreground at all as in session 0) the system refuses the activation.
  const HWND foreground = GetForegroundWindow();
  if (foreground == nullptr) {
    return false;
  }
  DWORD process = 0;
  GetWindowThreadProcessId(foreground, &process);
  return process == GetCurrentProcessId();
#else
  return true;
#endif
}

namespace {

// A window's class and object name for the log; "none" for none.
QString windowName(const QWindow* window) {
  return window != nullptr ? QStringLiteral("%1 '%2'").arg(QString::fromLatin1(window->metaObject()->className()),
                                                           window->objectName())
                           : QStringLiteral("none");
}

// Logs the focused window each time it changes while the activated popup
// is open, "<what>: focus window <window>": whether the window system gave
// the popup the focus, and what took it.
void watchFocusWindow(QWidget* popup, const char* what) {
  if (popup->property("popupFocusWatched").toBool()) {
    return;
  }
  popup->setProperty("popupFocusWatched", true);
  const QPointer<QWidget> watched(popup);
  QObject::connect(qGuiApp, &QGuiApplication::focusWindowChanged, popup,
                   [watched, name = QString::fromLatin1(what)](QWindow* window) {
                     if (watched.isNull() || !watched->isVisible()) {
                       return;
                     }
                     qDebug().noquote() << QStringLiteral("%1: focus window %2").arg(name, windowName(window));
                   });
}

} // namespace

void focusPopupField(QWidget* popup, QWidget* field, Qt::FocusReason reason, const char* what) {
  const bool applicationActive =
      QGuiApplication::applicationState() == Qt::ApplicationActive && QGuiApplication::focusWindow() != nullptr;
  const PopupFocusWay way = popupFocusWay(QGuiApplication::platformName(), applicationActive, systemLetsActivate());
  if (way == PopupFocusWay::Activate && popup != nullptr && popup->isVisible()) {
    // The popup becomes the focused window, so that the input method
    // follows its field (mitcad#5556); it stays a popup: a click outside
    // or Esc closes it as before.
    popup->raise();
    popup->activateWindow();
    const QWindow* handle = popup->windowHandle();
    qDebug().noquote() << QStringLiteral("%1: activated for the input method (focus window %2, transient parent %3, "
                                         "modal window %4)")
                              .arg(QLatin1String(what), windowName(QGuiApplication::focusWindow()),
                                   windowName(handle != nullptr ? handle->transientParent() : nullptr),
                                   windowName(QGuiApplication::modalWindow()));
    watchFocusWindow(popup, what);
  } else {
    qDebug().noquote() << QStringLiteral("%1: shown without activation").arg(QLatin1String(what));
  }
  if (field != nullptr) {
    field->setFocus(reason);
  }
}

} // namespace mitcad
