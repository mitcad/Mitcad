// SPDX-License-Identifier: MIT
#pragma once

// The orbit styles MitCad turns itself (mitcad#5956, GitHub
// mitcad/Mitcad#1845; OrbitStyle in Navigation.hpp): Trackball Classic,
// Trackball and Rounded Arcball. Free and Turntable are OCCT's orbits.
// Each move of an orbit drag (a mouse drag, the trackpad's scroll orbit)
// turns the view by the turn of that move, from the pointer's last position
// to its new one, so the styles depend on the path the pointer takes.
//
// The view's frame: x to the right of the screen, y up, z towards the
// viewer. A turn is the model's as the user sees it, about the orbit's
// center; OcctViewer::styledOrbit turns the camera the other way. Pointer
// positions are the view's pixels from its top left corner, y down. The
// orbit speed multiplies each turn's angle. The unit tests are in
// tests/navigation_settings.cpp.

#include <algorithm>
#include <cmath>

#include <QPointF>
#include <QSizeF>

#include "Navigation.hpp"

namespace mitcad::OrbitTurn {

constexpr double kPi = 3.14159265358979323846;

struct Vector {
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
};

inline double dot(const Vector& a, const Vector& b) {
  return a.x * b.x + a.y * b.y + a.z * b.z;
}

inline Vector cross(const Vector& a, const Vector& b) {
  return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x};
}

inline double length(const Vector& v) {
  return std::sqrt(dot(v, v));
}

// The vector scaled to length 1; the zero vector stays zero.
inline Vector normalized(const Vector& v) {
  const double size = length(v);
  return size > 0.0 ? Vector{v.x / size, v.y / size, v.z / size} : Vector{};
}

// A turn as a unit quaternion: `w` the cosine of half its angle, (x, y, z)
// its axis times the sine of half its angle. The default is no turn.
struct Rotation {
  double w = 1.0;
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;

  // The angle in radians, 0 to pi.
  double radians() const {
    return 2.0 * std::atan2(std::sqrt(x * x + y * y + z * z), std::abs(w));
  }
  // The unit axis the angle turns about (right-handed); the zero vector
  // for no turn.
  Vector axis() const {
    const double sign = w < 0.0 ? -1.0 : 1.0;
    return normalized({sign * x, sign * y, sign * z});
  }
};

// The turn by `radians` about `axis` (right-handed); no turn about a zero
// axis.
inline Rotation about(const Vector& axis, double radians) {
  const Vector unit = normalized(axis);
  if (length(unit) == 0.0 || !std::isfinite(radians)) {
    return {};
  }
  const double half = 0.5 * radians;
  const double sine = std::sin(half);
  return {std::cos(half), unit.x * sine, unit.y * sine, unit.z * sine};
}

// `a` after `b`.
inline Rotation operator*(const Rotation& a, const Rotation& b) {
  return {a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z, a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
          a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x, a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w};
}

// `v` turned by `r`.
inline Vector rotated(const Rotation& r, const Vector& v) {
  const Vector u{r.x, r.y, r.z};
  const Vector t = cross(u, v);
  const Vector twice{2.0 * t.x, 2.0 * t.y, 2.0 * t.z};
  const Vector c = cross(u, twice);
  return {v.x + r.w * twice.x + c.x, v.y + r.w * twice.y + c.y, v.z + r.w * twice.z + c.z};
}

// Trackball Classic: a move from `from` to `to` in a view of `size` turns
// the view about the screen's horizontal axis by pi for the view's height
// moved up or down, then about its vertical axis by pi for the view's width
// moved left or right (the rate of OCCT's Free orbit, so that a straight
// horizontal or vertical drag turns as far in both), times `speed`. The
// model follows the pointer: a move to the right turns its front to the
// right, a move up turns it up. A drag along a straight line turns about
// the screen's axis across it; a closed circle leaves the view rolled.
inline Rotation classicStep(const QSizeF& size, const QPointF& from, const QPointF& to, double speed) {
  if (!(size.width() > 0.0) || !(size.height() > 0.0)) {
    return {};
  }
  const double right = speed * kPi * (to.x() - from.x()) / size.width();
  const double down = speed * kPi * (to.y() - from.y()) / size.height();
  return about({0.0, 1.0, 0.0}, right) * about({1.0, 0.0, 0.0}, down);
}

// The virtual ball of Trackball and Rounded Arcball: centred in the view,
// its radius this share of half the view's shorter side.
constexpr double kBallFraction = 0.8;

inline double ballRadius(const QSizeF& size) {
  return kBallFraction * 0.5 * std::min(size.width(), size.height());
}

// The ball's point under a pointer position, as a unit vector from the
// ball's centre. Trackball: on the ball, or past its rim the rim's point
// towards the pointer. Rounded Arcball (`rounded`): on the ball out to
// where it meets the sheet z = 1 / (2 d) smoothly (d the distance from the
// middle in radii, there 1 / sqrt(2)), on the sheet beyond.
inline Vector ballPoint(const QSizeF& size, const QPointF& at, bool rounded) {
  const double radius = ballRadius(size);
  if (!(radius > 0.0)) {
    return {0.0, 0.0, 1.0};
  }
  const double x = (at.x() - 0.5 * size.width()) / radius;
  const double y = (0.5 * size.height() - at.y()) / radius;
  const double square = x * x + y * y;
  if (rounded) {
    const double z = square <= 0.5 ? std::sqrt(1.0 - square) : 0.5 / std::sqrt(square);
    return normalized({x, y, z});
  }
  if (square <= 1.0) {
    return {x, y, std::sqrt(1.0 - square)};
  }
  const double distance = std::sqrt(square);
  return {x / distance, y / distance, 0.0};
}

// Trackball and Rounded Arcball: the turn taking the ball's point under
// `from` to the one under `to`, its angle times `speed`. At speed 1 the
// model point under the pointer on the ball follows the pointer; past the
// Trackball's rim a move round the view rolls it about the line of sight.
inline Rotation ballStep(const QSizeF& size, const QPointF& from, const QPointF& to, double speed, bool rounded) {
  const Vector a = ballPoint(size, from, rounded);
  const Vector b = ballPoint(size, to, rounded);
  const Vector axis = cross(a, b);
  const double sine = length(axis);
  if (!(sine > 1e-15)) {
    return {};
  }
  return about(axis, speed * std::atan2(sine, dot(a, b)));
}

// Whether MitCad turns the style itself (not OCCT).
inline bool turnsItself(OrbitStyle style) {
  return style == OrbitStyle::TrackballClassic || style == OrbitStyle::Trackball ||
         style == OrbitStyle::RoundedArcball;
}

// The turn of one move of an orbit drag in `style`; no turn for the styles
// OCCT turns.
inline Rotation step(OrbitStyle style, const QSizeF& size, const QPointF& from, const QPointF& to, double speed) {
  switch (style) {
  case OrbitStyle::TrackballClassic: return classicStep(size, from, to, speed);
  case OrbitStyle::Trackball: return ballStep(size, from, to, speed, false);
  case OrbitStyle::RoundedArcball: return ballStep(size, from, to, speed, true);
  case OrbitStyle::Free:
  case OrbitStyle::Turntable: break;
  }
  return {};
}

} // namespace mitcad::OrbitTurn
