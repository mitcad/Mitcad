// SPDX-License-Identifier: MIT
// The id of an X11 window as EGL takes it (mitcad#8180): see
// X11WindowSurface.hpp.
#include "framework/X11WindowSurface.hpp"
#include "framework/GraphicsStart.hpp"

// EGL's headers without Xlib's, as in GraphicsStart.cpp.
#ifndef EGL_NO_X11
#define EGL_NO_X11
#endif
#include <EGL/egl.h>
#include <EGL/eglext.h>

#include <QGuiApplication>
#include <QLatin1String>

#include <atomic>
#include <cstring>

#include <dlfcn.h>

namespace {

using Function = __eglMustCastToProperFunctionPointerType;

std::atomic<bool> g_widened{false};

// libEGL's own eglGetProcAddress, the next one after the program's.
Function libraryFunction(const char* name) {
  using GetProcAddress = Function(EGLAPIENTRYP)(const char*);
  static const auto get = reinterpret_cast<GetProcAddress>(dlsym(RTLD_NEXT, "eglGetProcAddress"));
  return get != nullptr ? get(name) : nullptr;
}

EGLSurface EGLAPIENTRY createPlatformWindowSurface(EGLDisplay display, EGLConfig config, void* nativeWindow,
                                                   const EGLint* attributes) {
  static const auto create =
      reinterpret_cast<PFNEGLCREATEPLATFORMWINDOWSURFACEEXTPROC>(libraryFunction("eglCreatePlatformWindowSurfaceEXT"));
  // On Wayland the pointer is a wl_egl_window, not to a window's id.
  if (nativeWindow == nullptr || QGuiApplication::platformName() != QLatin1String("xcb") ||
      !mitcad::launchRenderOffload().asked()) {
    return create(display, config, nativeWindow, attributes);
  }
  g_widened = true;
  return mitcad::createX11WindowSurface(create, display, config, nativeWindow, attributes);
}

} // namespace

// In place of libEGL's for the whole process (exported by app/CMakeLists.txt).
extern "C" __attribute__((visibility("default"))) Function EGLAPIENTRY eglGetProcAddress(const char* name) {
  const Function found = libraryFunction(name);
  if (found != nullptr && name != nullptr && std::strcmp(name, "eglCreatePlatformWindowSurfaceEXT") == 0) {
    return reinterpret_cast<Function>(&createPlatformWindowSurface);
  }
  return found;
}

namespace mitcad {

bool x11WindowIdsWidened() { return g_widened; }

} // namespace mitcad
