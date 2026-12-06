// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QRect>
#include <QString>
#include <QtGlobal>

class QWidget;

// The Windows-only parts of the Docked chrome's window (mitcad#251), which
// need the Windows API. Portable code calls these functions without #ifdefs:
// on other platforms they are inline stubs that do nothing. The Windows
// implementation is platform/windows/WindowsFrame.cpp.
namespace mitcad::win {

#ifdef Q_OS_WIN

// The Windows 11 window frame, through DwmSetWindowAttribute: the title bar
// in `caption` (the menu bar's colour, so that the top edge reads as one
// surface) with its text in `text`, the Mica backdrop and rounded corners.
// Skipped on Windows before 11 (build 22000), decided at run time. The window
// must have its native handle (once it is shown, or from its show event on).
// Safe to call again, e.g. when the theme changes. Returns what was done, for
// the log: "Windows 11 caption colour, Mica, rounded corners", "skipped
// (Windows build N)", "not applied (no native window)" or "not applied (DWM
// error 0x...)".
QString applyWindowFrame(QWidget* window, const QColor& caption, const QColor& text);

// The interface font of Windows 11, Segoe UI Variable, where it is
// installed: its family name, or empty (the platform's default font stays).
QString uiFontFamily();

// Whether the system has the top-level window maximized (IsZoomed), for
// the UI tests' capture-window-state: Qt tells the maximized state asked
// for at once, but a window station that does not maximize the window
// (Windows' session 0, where the Windows UI tests run) keeps it normal,
// and Qt follows the system's state again at the window's next resize.
// False for a window without its native handle.
bool windowZoomed(const QWidget* window);

// The top-level window as the system has it, in the system's pixels: its
// whole rectangle (GetWindowRect), its client area on the screen and its
// monitor's whole area (rcMonitor), for the UI tests'
// expect-window-covers-screen (mitcad#3392). Qt's frameGeometry() of a
// full-screen window on Windows is not the window's: Qt does not measure the
// frame margins again for the frameless full-screen style, and still takes
// off the invisible resize borders of the framed style the window was made
// with, so a window covering its 1024 x 768 monitor exactly was told as a
// frame of 8,0 1008x760 (0.82.0-rc2). `work` is the monitor's work area
// (rcWork: without the task bar), for a maximized window's check
// (mitcad#3503). False for a window without its native handle.
bool nativeWindowRects(const QWidget* window, QRect& frame, QRect& client, QRect& monitor, QRect& work);

// The top-level window's normal place as the system keeps it under its
// maximized and minimized states (WINDOWPLACEMENT's rcNormalPosition, its
// whole frame in workspace coordinates and the system's pixels), the
// place leaving maximized brings it back to (mitcad#3503). False for a
// window without its native handle.
bool normalPlacement(const QWidget* window, QRect& normal);

// Gives the top-level window that normal place again (SetWindowPlacement),
// in its present state: a maximized window stays maximized. False for a
// window without its native handle or when the system refused it.
bool setNormalPlacement(const QWidget* window, const QRect& normal);

// Brings the top-level window back to that normal place out of the
// maximized state (SetWindowPlacement with SW_RESTORE, then the frame set
// there where the system kept it zoomed or elsewhere), for a window first
// shown maximized that the system left at its maximized frame when Qt
// made it normal (Windows' session 0, mitcad#3503). False for a window
// without its native handle or when the system refused it.
bool restoreNormalPlacement(const QWidget* window, const QRect& normal);

#else

inline QString applyWindowFrame(QWidget*, const QColor&, const QColor&) { return {}; }
inline QString uiFontFamily() { return {}; }
inline bool windowZoomed(const QWidget*) { return false; }
inline bool nativeWindowRects(const QWidget*, QRect&, QRect&, QRect&, QRect&) { return false; }
inline bool normalPlacement(const QWidget*, QRect&) { return false; }
inline bool setNormalPlacement(const QWidget*, const QRect&) { return false; }
inline bool restoreNormalPlacement(const QWidget*, const QRect&) { return false; }

#endif

} // namespace mitcad::win
