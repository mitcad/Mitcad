// SPDX-License-Identifier: MIT
// Pop-ups over a full-screen window on Windows (mitcad#4097); the header
// platform/WindowsFullScreen.hpp says why.
#include "../WindowsFullScreen.hpp"

#include <QGuiApplication>
#include <QWidget>
#include <QWindow>

// Qt's Windows interfaces for the border in full screen
// (QNativeInterface::Private::QWindowsApplication and QWindowsWindow): the
// way Qt documents for OpenGL windows in full screen ("Qt for Windows -
// Specific Issues"), only in these private headers (Qt6::GuiPrivate).
#include <QtGui/private/qguiapplication_p.h>
#include <QtGui/qpa/qplatformwindow_p.h>

#include <windows.h>

namespace mitcad::win {

QString showPopupsOverFullScreen() {
  using QNativeInterface::Private::QWindowsApplication;
  using QNativeInterface::Private::QWindowsWindow;
  auto* windows = qGuiApp != nullptr ? qGuiApp->nativeInterface<QWindowsApplication>() : nullptr;
  if (windows == nullptr) {
    // Another Qt platform (offscreen for the headless tests).
    return QStringLiteral("not set (the %1 platform)").arg(QGuiApplication::platformName());
  }
  // Every window made from now on, the design's windows recreated by Qt
  // included.
  windows->setHasBorderInFullScreenDefault(true);
  // And any that has its native window already.
  const QWindowList existing = QGuiApplication::allWindows();
  for (QWindow* window : existing) {
    if (auto* native = window->nativeInterface<QWindowsWindow>()) {
      native->setHasBorderInFullScreen(true);
    }
  }
  return QStringLiteral("a border in full screen for every window");
}

QString fullScreenPopupState(const QWidget* window) {
  if (window == nullptr || !window->isFullScreen()) {
    return {};
  }
  // The native window as it is (winId() would create one).
  const HWND hwnd = reinterpret_cast<HWND>(window->internalWinId());
  if (hwnd == nullptr || IsWindow(hwnd) == FALSE) {
    return {};
  }
  const LONG_PTR style = GetWindowLongPtrW(hwnd, GWL_STYLE);
  return (style & WS_BORDER) != 0 ? QStringLiteral("shown over it (the window has a border)")
                                  : QStringLiteral("may stay unseen (the window has no border)");
}

} // namespace mitcad::win
