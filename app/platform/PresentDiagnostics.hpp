// SPDX-License-Identifier: MIT
//
// Whether the main window's frames reach the screen on Windows (mitcad#2874,
// mitcad#3502, mitcad#3565; GitHub mitcad/Mitcad#924, #1089, #1275, #1396).
//
// On Windows computers with Intel integrated graphics alone (UHD 620/630,
// HD 620/630), MitCad 0.78.0 and later showed a white window, a black one
// with a white rectangle where the window was before it was maximized, or
// kept showing the Start page after a design opened, while the application
// ran and took input; 0.77.0 drew on the same computers. The session logs
// said Qt had presented the frames (QOpenGLWidget::frameSwapped, the paint
// check's "painted and presented"), which only says that Qt asked the
// driver to swap, not what the screen shows. A copy of Mesa's llvmpipe
// opengl32.dll beside mitcad.exe drew the window.
//
// This file gives the session log what those reports lacked, and a switch
// for each candidate cause, so that one run on an affected computer tells
// them apart:
//
// - "Present diagnostics: …" at the start: the MITCAD_DIAG_* switches set,
//   the executable's export table (NvOptimusEnablement and
//   AmdPowerXpressRequestHighPerformance, mitcad#2743) and Windows' graphics
//   settings that change how windows are presented (hardware-accelerated GPU
//   scheduling, the per-app GPU preference of mitcad.exe, DirectX's global
//   settings such as the windowed swap effect optimization).
// - "Present state <reason>: …" when the main window is shown, resized,
//   maximized or made again: its native window (made again or the same),
//   its styles, the pixel format of its device context, whether DWM cloaks
//   it, the frames Qt swapped, and the process's other visible top-level
//   windows over it; once frames were swapped also the opengl32.dll the
//   process loaded (the system's or a copy beside mitcad.exe) and the
//   OpenGL driver modules (Intel's ig*icd*.dll, NVIDIA's, AMD's, Mesa's).
// - "Screen check <reason>: …" about a second after the window was shown,
//   after it was resized or maximized, after the Start page was left and
//   after a design's first frame: the window's client area as the screen
//   shows it (read from the screen's device context, which holds what DWM
//   composed) compared with the window's own image (QWidget::grab, which
//   draws the 3D view through its framebuffer), on a coarse grid: "presented"
//   when they agree, "not presented" when the screen shows another image
//   while the window is on top, "unknown" when another window covers it.
//   Only numbers go to the log; MITCAD_DIAG_SCREEN_IMAGES=<folder> also
//   saves both images as PNG files there.
//
// The switches (each 1 to turn it on, read at the start):
//
// - MITCAD_DIAG_NO_VIEW_GL: the 3D view never attaches OCCT; it clears its
//   framebuffer to grey and draws nothing else. The window is then
//   composed by Qt alone: a window that draws with it points at what OCCT
//   does with the shared OpenGL contexts, one that does not at Qt's
//   composition on this driver.
// - MITCAD_DIAG_NO_RESET_NOTIFICATION: the OpenGL contexts are made without
//   reset notification (WGL_ARB_create_context_robustness; since 0.82.0,
//   mitcad#3319).
// - MITCAD_DIAG_LIVE_RESIZE_SAMPLES: a live window resize keeps the view's
//   multisampling; no effect now that every resize keeps it (0.81.0 to
//   0.86.0 drew without on Windows, mitcad#2967, mitcad#2874).
// - MITCAD_DIAG_SWAP_INTERVAL=<n>: the swap interval of every OpenGL
//   context, 0 to swap without waiting for the display (Qt's default 1).
// - MITCAD_DIAG_START_NORMAL: the first window shows at its normal place and
//   size, never maximized at the start (the screens kept the image from
//   before the maximize).
// - MITCAD_DIAG_NO_WINDOW_FRAME: no DWM attributes on the main window (the
//   Windows 11 caption colour, Mica backdrop and rounded corners).
// - MITCAD_DIAG_GL_FINISH: the view waits for its frame to be drawn
//   (glFinish) before Qt composes the window with it.
// - MITCAD_DIAG_SCREEN_CHECK=0: no screen checks (they are on by default).
//
// The existing MITCAD_GPU_PREFERENCE=high-performance sets both exports to 1
// as 0.78.0 had them; MITCAD_VIEWPORT_AA=off draws the view without
// multisampling. A build configured with -DMITCAD_GPU_EXPORTS=OFF has no
// export table at all (app/CMakeLists.txt).
//
// Portable code calls these functions without #ifdefs: the switches are
// read on every platform, the checks are Windows only (inline stubs
// elsewhere; platform/windows/PresentDiagnostics.cpp).
#pragma once

#include <QByteArray>
#include <QString>
#include <QStringList>
#include <QtGlobal>

class QOpenGLWidget;
class QWidget;

namespace mitcad::present {

// MITCAD_DIAG_<name> is set to 1 (or yes, true, on).
inline bool diagSwitch(const char* name) {
  const QByteArray value = qgetenv(QByteArray("MITCAD_DIAG_").append(name).constData()).trimmed().toLower();
  return value == "1" || value == "yes" || value == "true" || value == "on";
}

// MITCAD_DIAG_SWAP_INTERVAL as a number of display refreshes, or -1 unset
// or not a number from 0 to 4.
inline int diagSwapInterval() {
  bool ok = false;
  const int interval = qEnvironmentVariableIntValue("MITCAD_DIAG_SWAP_INTERVAL", &ok);
  return ok && interval >= 0 && interval <= 4 ? interval : -1;
}

#ifdef Q_OS_WIN

// The lines for the start of the log ("Present diagnostics: …", with the
// MITCAD_DIAG_* variables set), once the application object exists.
QStringList startLines();

// Watches the top-level window `topLevel` that shows the 3D view `view`
// (a document frame or the main window itself): its native window, its
// resizes and state changes, and the frames Qt swaps for `view`. Safe to
// call again with the same or another view of the window.
void watchWindow(QWidget* topLevel, QOpenGLWidget* view);

// A screen check of `topLevel` about a second later, logged with `reason`
// ("after the window was shown"); checks asked for meanwhile are one.
void checkScreen(QWidget* topLevel, const QString& reason);

#else

inline QStringList startLines() { return {}; }
inline void watchWindow(QWidget*, QOpenGLWidget*) {}
inline void checkScreen(QWidget*, const QString&) {}

#endif

} // namespace mitcad::present
