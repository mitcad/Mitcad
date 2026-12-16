// SPDX-License-Identifier: MIT
#pragma once

// Roll near the edge (mitcad#5006, GitHub mitcad/Mitcad#1650,
// `view/orbitEdgeRoll`): an orbit drag pressed in the band along the edges
// of the 3D view rolls the view about its line of sight through the view's
// centre instead of orbiting, by the angle the pointer sweeps about that
// centre. The band is the outer fifth of the view's shorter side on each
// edge, so the orbit's inner area is the middle three fifths. OcctViewer
// decides the band once, at the press, and keeps it for the whole drag (also
// when the cursor wraps at the screen's edge, view/OrbitWrap.hpp). The unit
// tests are in tests/orbit_roll.cpp.

#include <algorithm>
#include <cmath>

#include <QPointF>
#include <QSizeF>

namespace mitcad::OrbitRoll {

// The band's width as a fraction of the view's shorter side.
constexpr double kBandFraction = 0.2;

// The band's width in the view's units (pixels).
inline double bandWidth(const QSizeF& view) {
  return kBandFraction * std::min(view.width(), view.height());
}

// Whether a press at `press` (from the view's top left corner, y down) lies
// in the band along the edges of a view of size `view`. A press outside the
// view counts as in the band; an empty view has none.
inline bool inBand(const QSizeF& view, const QPointF& press) {
  if (!(view.width() > 0.0) || !(view.height() > 0.0)) {
    return false;
  }
  const double band = bandWidth(view);
  return press.x() < band || press.y() < band || press.x() > view.width() - band ||
         press.y() > view.height() - band;
}

// The signed angle in degrees the pointer swept about `centre` going from
// `from` to `to` (the view's coordinates, y down), clockwise positive as the
// user sees the view, in (-180, 180]. Zero when either point is the centre.
inline double sweptDegrees(const QPointF& centre, const QPointF& from, const QPointF& to) {
  const double ax = from.x() - centre.x();
  const double ay = from.y() - centre.y();
  const double bx = to.x() - centre.x();
  const double by = to.y() - centre.y();
  if ((ax == 0.0 && ay == 0.0) || (bx == 0.0 && by == 0.0)) {
    return 0.0;
  }
  constexpr double kDegreesPerRadian = 57.295779513082320876798;
  // With y down, a positive cross product turns clockwise on the screen.
  return std::atan2(ax * by - ay * bx, ax * bx + ay * by) * kDegreesPerRadian;
}

} // namespace mitcad::OrbitRoll
