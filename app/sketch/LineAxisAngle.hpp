// SPDX-License-Identifier: MIT
#pragma once

// The angle dimension that keeps a typed Angle of the first line of a Line
// chain (mitcad#3598). The typed angle places the line from the sketch's x
// axis, counter-clockwise; the dimension measures the angle between the x
// axis's ray (from the origin along +x) and the line's ray (from its start
// to its end), the sector of 0 to 180 degrees the line lies in: the typed
// angle itself for a line above the x axis, 360 degrees less it for one
// below. The expression typed is kept: a number becomes the angle the
// dimension measures, a formula is turned (`360 deg - (…)`, `-(…)`) so that
// the parameters it names still drive the line. Plain text and numbers,
// unit tested in app/tests/line_axis_angle.cpp.

#include <optional>

#include <QString>

namespace mitcad::sketch {

struct AxisAngleDimension {
  // Radians, more than 0 and less than pi.
  double value = 0.0;
  // The value as `sketch.add_dimension` takes it.
  QString expression;
};

// The dimension of the typed angle `typed` (radians, counter-clockwise from
// the sketch's x axis), typed as `expression` (a typed `name = ` before it
// is kept). None for a direction along an axis (0, 90, 180 or 270 degrees
// within 1e-9 rad), which Horizontal or Vertical holds instead.
std::optional<AxisAngleDimension> axisAngleDimension(double typed, const QString& expression);

} // namespace mitcad::sketch
