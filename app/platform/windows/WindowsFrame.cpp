// SPDX-License-Identifier: MIT
#include "../WindowsFrame.hpp"

#include <QFontDatabase>
#include <QOperatingSystemVersion>
#include <QPoint>
#include <QRect>
#include <QStringList>
#include <QWidget>

#include <windows.h>
#include <dwmapi.h>

namespace mitcad::win {
namespace {

// The attributes by number, so that an SDK older than Windows 11's builds
// too (DWMWINDOWATTRIBUTE).
constexpr DWORD kWindowCornerPreference = 33; // DWMWA_WINDOW_CORNER_PREFERENCE
constexpr DWORD kCaptionColor = 35;           // DWMWA_CAPTION_COLOR
constexpr DWORD kTextColor = 36;              // DWMWA_TEXT_COLOR
constexpr DWORD kSystemBackdropType = 38;     // DWMWA_SYSTEMBACKDROP_TYPE, from build 22621
// Mica before build 22621, which has no backdrop types yet: the attribute
// the system's own applications used then (not in the SDK).
constexpr DWORD kMicaEffect = 1029;
constexpr int kRoundCorners = 2; // DWMWCP_ROUND
constexpr int kMica = 2;         // DWMSBT_MAINWINDOW

constexpr int kWindows11 = 22000;
constexpr int kBackdropTypes = 22621;

QRect rectOf(const RECT& rect) {
  return QRect(QPoint(rect.left, rect.top), QPoint(rect.right - 1, rect.bottom - 1));
}

RECT rectFrom(const QRect& rect) {
  return RECT{rect.left(), rect.top(), rect.right() + 1, rect.bottom() + 1};
}

// The window's native handle as it is (winId() would create one), or null.
HWND handleOf(const QWidget* window) {
  const WId id = window != nullptr ? window->internalWinId() : 0;
  const HWND hwnd = reinterpret_cast<HWND>(id);
  return hwnd != nullptr && IsWindow(hwnd) ? hwnd : nullptr;
}

COLORREF colorRef(const QColor& color) {
  return RGB(static_cast<BYTE>(color.red()), static_cast<BYTE>(color.green()), static_cast<BYTE>(color.blue()));
}

} // namespace

QString applyWindowFrame(QWidget* window, const QColor& caption, const QColor& text) {
  // The build number (QOperatingSystemVersion asks the system, not the
  // manifest's compatibility).
  const int build = QOperatingSystemVersion::current().microVersion();
  if (build < kWindows11) {
    return QStringLiteral("skipped (Windows build %1)").arg(build);
  }
  if (window == nullptr) {
    return QStringLiteral("not applied (no window)");
  }
  // The native window as it is (winId() would create one).
  const HWND hwnd = reinterpret_cast<HWND>(window->internalWinId());
  if (hwnd == nullptr || !IsWindow(hwnd)) {
    return QStringLiteral("not applied (no native window)");
  }
  HRESULT failed = S_OK;
  const auto set = [hwnd, &failed](DWORD attribute, const void* value, DWORD size) {
    const HRESULT result = DwmSetWindowAttribute(hwnd, attribute, value, size);
    if (FAILED(result) && SUCCEEDED(failed)) {
      failed = result;
    }
  };
  const COLORREF captionColor = colorRef(caption);
  set(kCaptionColor, &captionColor, static_cast<DWORD>(sizeof(captionColor)));
  const COLORREF textColor = colorRef(text);
  set(kTextColor, &textColor, static_cast<DWORD>(sizeof(textColor)));
  if (build >= kBackdropTypes) {
    const int backdrop = kMica;
    set(kSystemBackdropType, &backdrop, static_cast<DWORD>(sizeof(backdrop)));
  } else {
    const BOOL mica = TRUE;
    set(kMicaEffect, &mica, static_cast<DWORD>(sizeof(mica)));
  }
  const int corners = kRoundCorners;
  set(kWindowCornerPreference, &corners, static_cast<DWORD>(sizeof(corners)));
  if (FAILED(failed)) {
    return QStringLiteral("not applied (DWM error 0x%1)")
        .arg(static_cast<quint32>(failed), 8, 16, QLatin1Char('0'));
  }
  return QStringLiteral("Windows 11 caption colour, Mica, rounded corners");
}

QString uiFontFamily() {
  // The Text optical size, as the system's own interface uses it; the font
  // database may list the variable font by its family alone.
  for (const QString& family : QStringList{QStringLiteral("Segoe UI Variable Text"), QStringLiteral("Segoe UI Variable")}) {
    if (QFontDatabase::hasFamily(family)) {
      return family;
    }
  }
  return {};
}

bool windowZoomed(const QWidget* window) {
  const WId id = window != nullptr ? window->internalWinId() : 0;
  return id != 0 && IsZoomed(reinterpret_cast<HWND>(id)) != FALSE;
}

bool nativeWindowRects(const QWidget* window, QRect& frame, QRect& client, QRect& monitor, QRect& work) {
  const HWND hwnd = handleOf(window);
  if (hwnd == nullptr) {
    return false;
  }
  RECT whole{};
  RECT inner{};
  if (GetWindowRect(hwnd, &whole) == FALSE || GetClientRect(hwnd, &inner) == FALSE) {
    return false;
  }
  // The client area from its own origin to the screen's.
  POINT corners[2] = {{inner.left, inner.top}, {inner.right, inner.bottom}};
  SetLastError(0);
  if (MapWindowPoints(hwnd, HWND_DESKTOP, corners, 2) == 0 && GetLastError() != 0) {
    return false;
  }
  MONITORINFO info{};
  info.cbSize = sizeof(info);
  const HMONITOR hmonitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
  if (hmonitor == nullptr || GetMonitorInfoW(hmonitor, &info) == FALSE) {
    return false;
  }
  frame = rectOf(whole);
  client = rectOf(RECT{corners[0].x, corners[0].y, corners[1].x, corners[1].y});
  monitor = rectOf(info.rcMonitor);
  work = rectOf(info.rcWork);
  return true;
}

bool normalPlacement(const QWidget* window, QRect& normal) {
  const HWND hwnd = handleOf(window);
  if (hwnd == nullptr) {
    return false;
  }
  WINDOWPLACEMENT placement{};
  placement.length = sizeof(placement);
  if (GetWindowPlacement(hwnd, &placement) == FALSE) {
    return false;
  }
  normal = rectOf(placement.rcNormalPosition);
  return true;
}

bool setNormalPlacement(const QWidget* window, const QRect& normal) {
  const HWND hwnd = handleOf(window);
  if (hwnd == nullptr || !normal.isValid()) {
    return false;
  }
  WINDOWPLACEMENT placement{};
  placement.length = sizeof(placement);
  if (GetWindowPlacement(hwnd, &placement) == FALSE) {
    return false;
  }
  // Its state as it is (showCmd as read: SW_SHOWMAXIMIZED for a maximized
  // window), only the normal place changed.
  placement.rcNormalPosition = rectFrom(normal);
  return SetWindowPlacement(hwnd, &placement) != FALSE;
}

bool restoreNormalPlacement(const QWidget* window, const QRect& normal) {
  const HWND hwnd = handleOf(window);
  if (hwnd == nullptr || !normal.isValid()) {
    return false;
  }
  WINDOWPLACEMENT placement{};
  placement.length = sizeof(placement);
  if (GetWindowPlacement(hwnd, &placement) == FALSE) {
    return false;
  }
  placement.rcNormalPosition = rectFrom(normal);
  placement.flags &= ~static_cast<UINT>(WPF_RESTORETOMAXIMIZED);
  placement.showCmd = SW_RESTORE;
  if (SetWindowPlacement(hwnd, &placement) == FALSE) {
    return false;
  }
  if (IsZoomed(hwnd) != FALSE) {
    ShowWindow(hwnd, SW_RESTORE);
  }
  // The normal place is in workspace coordinates: from the monitor's work
  // area's top left, the screen's where the task bar is not at the top or
  // the left.
  MONITORINFO info{};
  info.cbSize = sizeof(info);
  const HMONITOR hmonitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
  if (hmonitor == nullptr || GetMonitorInfoW(hmonitor, &info) == FALSE) {
    return true;
  }
  const QRect wanted =
      normal.translated(info.rcWork.left - info.rcMonitor.left, info.rcWork.top - info.rcMonitor.top);
  RECT whole{};
  if (IsZoomed(hwnd) == FALSE && GetWindowRect(hwnd, &whole) != FALSE && rectOf(whole) != wanted) {
    SetWindowPos(hwnd, nullptr, wanted.x(), wanted.y(), wanted.width(), wanted.height(),
                 SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
  }
  return true;
}

} // namespace mitcad::win
