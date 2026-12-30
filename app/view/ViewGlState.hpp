// SPDX-License-Identifier: MIT
#pragma once

// The 3D view's OpenGL state as its first frame after another 3D view let
// go of its context left it (mitcad#5171).
//
// Why: every design's 3D view has an OpenGL context of its own, and all of
// them share their objects (Qt::AA_ShareOpenGLContexts). Closing a design
// tab destroys that design's view and its context while the other designs'
// views stay in the same window. A report (Linux, NVIDIA, XWayland with
// Qt's xcb_egl integration) showed the remaining view black or garbled
// after such a close, until MitCad was started again. The remaining views
// are drawn in full after a close (OcctViewer::noteOtherViewGone), and the
// first such frame reads what it left: whether the context OCCT drew in is
// the current one, the framebuffer bound and its completeness, in a core
// profile the vertex array bound (OCCT binds its own at every frame and
// draws nothing without one) and the errors OpenGL had queued. The log
// says it in one line:
//
//   3D view 1: first frame after 3D view 2 let go of its OpenGL context:
//   drawn in the view's context, framebuffer 3 complete, vertex array 1,
//   no GL errors
//
// A state the view cannot draw with (viewGlBroken) makes the view let go
// of OCCT's resources and attach again, as after a graphics driver reset
// (mitcad#3319); the GL errors alone do not, as a driver may leave some
// that do not hurt.
//
// Pure, so that the unit test (tests/view_gl_state.cpp) checks it from given
// states; OcctViewer::checkAfterOtherViewGone reads them.

#include <vector>

#include <QString>
#include <QStringList>

namespace mitcad {

// glCheckFramebufferStatus's answer for a framebuffer that can be drawn in.
constexpr unsigned int kGlFramebufferComplete = 0x8CD5;

struct ViewGlState {
  // The context OCCT drew the frame in is the thread's current one, as Qt
  // counts it and as the window system's OpenGL library does.
  bool contextCurrent = true;
  // The framebuffer bound after the frame and its status.
  unsigned int framebuffer = 0;
  unsigned int framebufferStatus = kGlFramebufferComplete;
  // A core profile draws nothing without a vertex array: the one bound
  // after the frame and whether that name still is a vertex array. Read
  // in a core profile only.
  bool coreProfile = false;
  unsigned int vertexArray = 0;
  bool vertexArrayValid = false;
  // The errors OpenGL had queued, in their order.
  std::vector<unsigned int> errors;
};

// An OpenGL error's name, its number for one without a name here.
inline QString glErrorName(unsigned int code) {
  switch (code) {
  case 0x0500:
    return QStringLiteral("GL_INVALID_ENUM");
  case 0x0501:
    return QStringLiteral("GL_INVALID_VALUE");
  case 0x0502:
    return QStringLiteral("GL_INVALID_OPERATION");
  case 0x0503:
    return QStringLiteral("GL_STACK_OVERFLOW");
  case 0x0504:
    return QStringLiteral("GL_STACK_UNDERFLOW");
  case 0x0505:
    return QStringLiteral("GL_OUT_OF_MEMORY");
  case 0x0506:
    return QStringLiteral("GL_INVALID_FRAMEBUFFER_OPERATION");
  case 0x0507:
    return QStringLiteral("GL_CONTEXT_LOST");
  default:
    break;
  }
  return QStringLiteral("0x%1").arg(code, 4, 16, QLatin1Char('0'));
}

// Why the view cannot draw with this state, in words (for the log); empty
// when it can.
inline QString viewGlBroken(const ViewGlState& state) {
  QStringList why;
  if (!state.contextCurrent) {
    why << QStringLiteral("another OpenGL context than the view's is current");
  }
  if (state.framebufferStatus != kGlFramebufferComplete) {
    why << QStringLiteral("its framebuffer %1 is incomplete (status 0x%2)")
               .arg(state.framebuffer)
               .arg(state.framebufferStatus, 4, 16, QLatin1Char('0'));
  }
  if (state.coreProfile && (state.vertexArray == 0 || !state.vertexArrayValid)) {
    why << (state.vertexArray == 0
                ? QStringLiteral("no vertex array is bound in its core profile")
                : QStringLiteral("its vertex array %1 is gone").arg(state.vertexArray));
  }
  return why.join(QStringLiteral("; "));
}

// The state in words, for the log lines below.
inline QString viewGlStateText(const ViewGlState& state) {
  QStringList parts;
  parts << (state.contextCurrent ? QStringLiteral("drawn in the view's context")
                                 : QStringLiteral("another context current"));
  parts << (state.framebufferStatus == kGlFramebufferComplete
                ? QStringLiteral("framebuffer %1 complete").arg(state.framebuffer)
                : QStringLiteral("framebuffer %1 incomplete (status 0x%2)")
                      .arg(state.framebuffer)
                      .arg(state.framebufferStatus, 4, 16, QLatin1Char('0')));
  if (state.coreProfile) {
    parts << (state.vertexArray == 0 ? QStringLiteral("no vertex array")
              : state.vertexArrayValid ? QStringLiteral("vertex array %1").arg(state.vertexArray)
                                       : QStringLiteral("vertex array %1 gone").arg(state.vertexArray));
  }
  if (state.errors.empty()) {
    parts << QStringLiteral("no GL errors");
  } else {
    QStringList names;
    for (const unsigned int code : state.errors) {
      names << glErrorName(code);
    }
    parts << QStringLiteral("GL errors %1").arg(names.join(QStringLiteral(", ")));
  }
  return parts.join(QStringLiteral(", "));
}

// The log line of the first frame of view `view` after view `gone` let go
// of its context.
inline QString viewGlStateLine(int view, int gone, const ViewGlState& state) {
  return QStringLiteral("3D view %1: first frame after 3D view %2 let go of its OpenGL context: %3")
      .arg(view)
      .arg(gone)
      .arg(viewGlStateText(state));
}

// The log line of the first frame of view `view` after it was shown: its
// design opened, or its tab chosen (mitcad#7300). `letterPictures`: the axes'
// letters are pictures, not OCCT's text (view/AxisLetters.hpp).
inline QString viewGlShownLine(int view, const ViewGlState& state, bool letterPictures) {
  return QStringLiteral("3D view %1: first frame after it was shown: %2, axis letters as %3")
      .arg(view)
      .arg(viewGlStateText(state), letterPictures ? QStringLiteral("pictures") : QStringLiteral("text"));
}

} // namespace mitcad
