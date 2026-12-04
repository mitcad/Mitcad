// SPDX-License-Identifier: MIT
#pragma once

// View › Turntable (mitcad#3249, app/COMMANDS.md "Turntable"): the live 3D
// view turned on and on about the design's Z axis through the middle of
// the shown bodies' box, from the view it starts at, by Export Turntable's
// camera (turntableCamera: eye, target and up turned together, the zoom and
// the projection kept), at Preferences › Navigation's speed. OcctViewer
// steps it at each frame it draws (view/LiveTurntableView.cpp); this
// header is the plain logic it steps and measures by: the angle after a
// frame, the full turns, and what the camera did against what it should
// have done (the unit tests are in tests/live_turntable.cpp).

#include <algorithm>
#include <cmath>
#include <optional>

#include <Graphic3d_Camera.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>

#include "Turntable.hpp"

namespace mitcad {

// A frame's time counted at most, seconds: a stall (a long frame, a modal
// window) does not make the view jump on by what it missed.
constexpr double kLiveTurntableMaxFrameSeconds = 0.25;

// The angle turned in all after a frame of `seconds` at `degreesPerSecond`
// (Preferences › Navigation's speed, read at each frame, so that a change
// applies at once). No time, or a time that is no number, turns nothing.
inline double liveTurntableAngle(double angle, double degreesPerSecond, double seconds) {
  if (!std::isfinite(seconds) || !(seconds > 0.0) || !std::isfinite(degreesPerSecond)) {
    return angle;
  }
  return angle + degreesPerSecond * std::min(seconds, kLiveTurntableMaxFrameSeconds);
}

// The full turns in an angle turned in all.
inline int liveTurntableTurns(double angle) {
  return std::isfinite(angle) && angle > 0.0 ? static_cast<int>(std::floor(angle / 360.0 + 1e-9)) : 0;
}

// An angle in degrees brought into (-180, 180].
inline double liveTurntableWrap(double degrees) {
  if (!std::isfinite(degrees)) {
    return 0.0;
  }
  double wrapped = std::fmod(degrees, 360.0);
  if (wrapped > 180.0) {
    wrapped -= 360.0;
  } else if (wrapped <= -180.0) {
    wrapped += 360.0;
  }
  return wrapped;
}

// What the camera did from the turn's start to now, measured on the two
// cameras, against the angle turned in all.
struct LiveTurntableMeasure {
  // The camera's turn about the axis, degrees in (-180, 180]: its view
  // direction's, or its up's while it looks along the axis.
  double turned = 0.0;
  // The angle turned in all, in (-180, 180].
  double expected = 0.0;
  // How far the two are apart about the circle, degrees.
  double off = 0.0;
  // The view direction's angle to the axis, degrees, now and at the start:
  // a turn about the axis keeps it.
  double tilt = 0.0;
  double startTilt = 0.0;
  // The target's distance from the axis, mm, now and at the start.
  double target = 0.0;
  double startTarget = 0.0;
  // The zoom: the scale now over the start's (1: kept).
  double zoom = 1.0;
};

inline LiveTurntableMeasure measureLiveTurntable(const Graphic3d_Camera& start, const Graphic3d_Camera& now,
                                                 const gp_Ax1& axis, double angle) {
  constexpr double kDegrees = 180.0 / 3.14159265358979323846;
  LiveTurntableMeasure measure;
  std::optional<double> turned = turnAbout(start.Direction(), now.Direction(), axis.Direction());
  if (!turned) {
    turned = turnAbout(start.Up(), now.Up(), axis.Direction());
  }
  measure.turned = turned.value_or(0.0);
  measure.expected = liveTurntableWrap(angle);
  measure.off = std::abs(liveTurntableWrap(measure.turned - measure.expected));
  measure.tilt = now.Direction().Angle(axis.Direction()) * kDegrees;
  measure.startTilt = start.Direction().Angle(axis.Direction()) * kDegrees;
  const gp_Lin line(axis);
  measure.target = line.Distance(now.Center());
  measure.startTarget = line.Distance(start.Center());
  measure.zoom = start.Scale() > 0.0 ? now.Scale() / start.Scale() : 1.0;
  return measure;
}

} // namespace mitcad
