// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QtGlobal>

class QWidget;

// Pop-ups over a full-screen window on Windows (mitcad#4097, GitHub
// mitcad/Mitcad#1394; app/COMMANDS.md "Full Screen on Windows: pop-ups over
// the window"). The design's window draws with OpenGL. On Windows, a
// top-level OpenGL window without a frame that covers its whole monitor is
// shown by the graphics driver past the desktop's compositor, and every
// other top-level window of MitCad stays unseen under it: the drop-down
// menus (the toolbar panel's group arrows, the menu button's menu, the
// sketch palette's families), Command Search, the workspace list, the
// combo boxes' lists, tool tips and dialogs opened and took the input, but
// did not show. Qt's own setting for this gives the window a one-pixel
// border in full screen (WS_BORDER), which keeps it composited. Portable
// code calls these functions without #ifdefs: on other platforms they are
// inline stubs that do nothing. The Windows implementation is
// platform/windows/WindowsFullScreen.cpp.
namespace mitcad::win {

#ifdef Q_OS_WIN

// Turns Qt's border in full screen on for every window made from now on
// (QWindowsApplication::setHasBorderInFullScreenDefault) and for those that
// exist already (QWindowsWindow::setHasBorderInFullScreen). Only the
// full-screen state changes: a normal or maximized window keeps its frame
// as before. Call it once, after the QApplication exists and before the
// first window, so that a window recreated later (Qt makes a window again
// when it first holds an OpenGL widget) and a full screen restored at the
// start (mitcad#3392) have it too. Returns what was done, for the log:
// "a border in full screen for every window" or "not set (...)".
QString showPopupsOverFullScreen();

// For a top-level window in full screen with its native handle: whether
// the system has it with the border that keeps the pop-ups visible
// (GWL_STYLE has WS_BORDER), for the log "Full screen pop-ups: ...":
// "shown over it (the window has a border)" or "may stay unseen (the
// window has no border)". Empty for a window that is not in full screen or
// has no native handle.
QString fullScreenPopupState(const QWidget* window);

#else

inline QString showPopupsOverFullScreen() { return {}; }
inline QString fullScreenPopupState(const QWidget*) { return {}; }

#endif

} // namespace mitcad::win
