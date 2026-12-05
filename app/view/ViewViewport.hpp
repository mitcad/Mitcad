// SPDX-License-Identifier: MIT
#pragma once

// The 3D view's viewport at a fractional display scale (mitcad#2975, GitHub
// mitcad/Mitcad#979): before paintGL() Qt sets the viewport to the widget's
// size times the device pixel ratio cut down to whole pixels, while it made
// the view's framebuffer at that size rounded to the nearest pixel. At 125 %
// a view 1522 logical pixels wide gets a framebuffer 1903 pixels wide (1902.5
// rounded) and a viewport 1902 wide (cut). OCCT wraps Qt's framebuffer at
// the viewport's size (OpenGl_FrameBuffer::InitWrapper reads GL_VIEWPORT),
// so it drew and picked one pixel short of the framebuffer Qt shows: the
// last column or row kept whatever the framebuffer held, and the view's
// drawn size differed from the window's.
//
// OcctViewer::paintView sets the viewport to the size of the framebuffer
// Qt bound (its colour attachment, read from OpenGL) before OCCT wraps it,
// when the two differ by the rounding only. A larger difference is not a
// rounding: it is left as Qt set it, and the view's size line says the
// drawn size does not fit (logViewSizes).
//
// Pure, so that the unit test (tests/view_viewport.cpp) checks it from given
// sizes.

#include <cstdlib>
#include <optional>

#include <QSize>
#include <QString>
#include <QtGlobal>

namespace mitcad {

// Qt's viewport for paintGL(): each side times the ratio, cut to whole
// pixels (QOpenGLWidget sets glViewport from int * qreal).
inline QSize qtPaintViewport(const QSize& logical, qreal ratio) {
  return QSize(static_cast<int>(logical.width() * ratio), static_cast<int>(logical.height() * ratio));
}

// Qt's framebuffer for the view: each side times the ratio, rounded
// (QSize * qreal).
inline QSize qtViewFramebuffer(const QSize& logical, qreal ratio) { return logical * ratio; }

// The viewport the view draws with: the framebuffer's size where Qt's
// viewport is short of it by the rounding (at most a pixel on each side),
// nothing (Qt's viewport kept) where they agree, the framebuffer's size is
// not known or the difference is more than a rounding.
inline std::optional<QSize> fittedViewport(const QSize& viewport, const QSize& framebuffer) {
  if (framebuffer.width() <= 0 || framebuffer.height() <= 0 || viewport == framebuffer) {
    return std::nullopt;
  }
  if (std::abs(framebuffer.width() - viewport.width()) > 1 || std::abs(framebuffer.height() - viewport.height()) > 1) {
    return std::nullopt;
  }
  return framebuffer;
}

// The log line when the viewport was set to the framebuffer's size: once
// for each pair of sizes, so that a report's log shows a fractional scale's
// rounding.
inline QString viewportFitLine(const QSize& viewport, const QSize& framebuffer, qreal ratio) {
  return QStringLiteral("View viewport: Qt's %1x%2 set to the framebuffer's %3x%4 (scale %5)")
      .arg(viewport.width())
      .arg(viewport.height())
      .arg(framebuffer.width())
      .arg(framebuffer.height())
      .arg(ratio);
}

} // namespace mitcad
