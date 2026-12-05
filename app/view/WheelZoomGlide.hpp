// SPDX-License-Identifier: MIT
#pragma once

// Smooth wheel zoom (mitcad#3367): the steps of a detented mouse wheel zoom
// the view over a few frames instead of each in one jump
// (OcctViewer::glideWheelZoom, stepWheelGlide).
//
// The view's zoom of a step `delta` (AIS_ViewController::handleZoom) is the
// factor 1 + |delta| / 100, in for a positive delta and out for a negative
// one. The glide keeps what is left as the logarithm of that factor, so the
// parts it hands out frame by frame multiply to exactly the zoom of the
// wheel's steps taken one by one, however the frames divide them: the final
// zoom is the one the wheel gave without the glide.
//
// A new step adds to what is left; there is no queue of steps behind each
// other that would go on after the wheel stopped. A step the other way
// first takes off what is left of the earlier ones, so the zoom turns as
// soon as the wheel's steps the new way outweigh it: with kTimeConstantMs,
// what is left is less than one step at a wheel's usual speed.
//
// Each frame takes the share of what is left that an exponential approach
// with kTimeConstantMs gives for the time since the last frame, and all of
// it once the rest is below kEndLog. A slow frame (a dense design) takes a
// larger share, never more than what is left: a view that draws a frame in
// a quarter of a second takes all of a step in its first frame. The unit
// tests are in
// tests/wheel_zoom_glide.cpp.

#include <algorithm>
#include <cmath>

namespace mitcad {

class WheelZoomGlide {
public:
  // How fast what is left is taken (ms): about two thirds of it in this
  // time, a wheel step all but whole in five times as long.
  static constexpr double kTimeConstantMs = 45.0;
  // A rest below this (the logarithm of a zoom of 0.2 %, which nobody sees
  // as a jump) is taken at once: a notch glides for about a fifth of a
  // second.
  static constexpr double kEndLog = 0.002;
  // The least time a frame counts (ms), so that a frame right after a wheel
  // step still zooms.
  static constexpr double kMinFrameMs = 1.0;

  // The logarithm of the zoom factor of a view zoom step `delta`, and the
  // step of a logarithm: the inverse of each other.
  static double logOf(double delta) {
    return delta >= 0.0 ? std::log1p(delta / 100.0) : -std::log1p(-delta / 100.0);
  }
  static double deltaOf(double log) {
    return log >= 0.0 ? std::expm1(log) * 100.0 : -std::expm1(-log) * 100.0;
  }

  // A wheel step of the view zoom `delta` (signed, after the zoom direction
  // setting): it adds to what is left.
  void add(double delta) {
    if (std::isfinite(delta)) {
      m_left += logOf(delta);
    }
  }

  // Whether some zoom is left to glide.
  bool active() const { return m_left != 0.0; }

  // What is left, as one view zoom step.
  double left() const { return deltaOf(m_left); }

  // The zoom step of a frame `elapsedMs` after the last one (or after the
  // wheel step that began the glide): its share of what is left, all of it
  // once the rest is below kEndLog; 0 when nothing is left.
  double step(double elapsedMs) {
    if (m_left == 0.0) {
      return 0.0;
    }
    const double ms = std::isfinite(elapsedMs) ? std::max(elapsedMs, kMinFrameMs) : kTimeConstantMs;
    double part = m_left * -std::expm1(-ms / kTimeConstantMs);
    if (std::abs(m_left - part) < kEndLog) {
      part = m_left;
    }
    m_left = part == m_left ? 0.0 : m_left - part;
    return deltaOf(part);
  }

  // All that is left as one view zoom step; the glide ends.
  double finish() {
    const double delta = deltaOf(m_left);
    m_left = 0.0;
    return delta;
  }

  // The glide ends without the rest (something else moved the camera).
  void drop() { m_left = 0.0; }

private:
  double m_left = 0.0; // the logarithm of the zoom factor left
};

} // namespace mitcad
