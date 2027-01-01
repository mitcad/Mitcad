// SPDX-License-Identifier: MIT
// The id of an X11 window as EGL takes it (mitcad#8180, GitHub mitcad/Mitcad#2161).
//
// eglCreatePlatformWindowSurfaceEXT on X11 takes a pointer to an Xlib Window,
// an unsigned long of 64 bits. Qt's xcb_egl integration passes a pointer to
// its 32-bit window id. Mesa's EGL makes the surface all the same; NVIDIA's
// made none on the reported computer, but did for the same id in 64 bits, so a start on the offload GPU (prime-run) went on to X11 with GLX,
// where each frame of the 3D view is copied into the window.
//
// Qt finds that function with eglGetProcAddress. X11WindowSurface.cpp defines
// eglGetProcAddress in the program itself, exported so that Qt's libraries
// take it before libEGL's: it answers libEGL's function for every name but
// this one, whose window id it hands on as a whole Window. Only where Qt runs
// on X11 and the launch asks for a render offload (launchRenderOffload): any
// other start keeps the surface, or the start again on GLX, that it had.
#pragma once

#include <cstdint>
#include <cstring>

namespace mitcad {

// Calls `create` (eglCreatePlatformWindowSurfaceEXT) with a pointer to a whole
// Window. `nativeWindow` points to the id in 32 bits (Qt) or to a Window: an
// X11 id has 29 bits, which are the first four bytes of both on the
// little-endian processors that MitCad runs on.
template <typename Surface, typename Display, typename Config, typename Attribute>
Surface createX11WindowSurface(Surface (*create)(Display, Config, void*, const Attribute*), Display display,
                               Config config, const void* nativeWindow, const Attribute* attributes) {
  std::uint32_t id = 0;
  std::memcpy(&id, nativeWindow, sizeof(id));
  unsigned long window = id;
  return create(display, config, &window, attributes);
}

// Whether a surface was asked for in this way in this run, for the log.
bool x11WindowIdsWidened();

} // namespace mitcad
