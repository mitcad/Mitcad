// SPDX-License-Identifier: MIT
#pragma once

// Where an angle dimension's value is drawn when its placed value lies out
// of reach (mitcad#2809, GitHub mitcad/Mitcad#872): a value placed far from
// the corner draws its arc far out too, so zoomed in on the profile the arc
// can cross the view while the value is above it, where it cannot be read,
// clicked, edited or deleted. The value is then drawn on the arc's part in
// the view, and drawing and picking both use that place; the placed value
// (the dimension's `text`) stays as it is and is used again once it is in
// reach. View pixels throughout. Plain Qt Core: the app's unit tests take
// this file alone.

#include <optional>

#include <QPointF>
#include <QPolygonF>
#include <QRectF>

namespace mitcad::sketch {

// Where the value of a dimension drawn along `arc` (its polyline in the
// view) goes when its placed middle `placed` lies outside `reach` (the part
// of the view where a value's middle keeps it readable and clickable): the
// middle, along the arc, of the longest piece of `arc` inside `reach`. None
// when `placed` is inside `reach` (the value stays where it was placed),
// when `reach` is empty, or when no part of `arc` is inside it.
std::optional<QPointF> valueInReach(const QPolygonF& arc, const QPointF& placed, const QRectF& reach);

// An arc dimension's arc run on to its value (mitcad#4437, GitHub
// mitcad/Mitcad#1541): an angle's, an arc's sweep's or an arc length's arc
// is drawn from `start` through `span` (radians, counter-clockwise when
// positive), and its value lies on the arc's circle in the direction
// `value` (radians) from the arc's centre. When that direction lies outside
// the sweep (the value dragged round the circle past an arrow, or left
// where it was while the lines moved), the arc runs on at the same radius
// from its nearer end to the value's middle, as a linear dimension's line
// runs on to a value placed beyond its ends.
struct ArcRunOn {
  double from = 0.0; // the arc's end it leaves: `start` or `start + span`
  double to = 0.0;   // the value's direction, on from `from` (unwrapped)
  bool atStart = false; // it leaves the arc's start
};

// The run-on of an arc from `start` through `span` to a value in the
// direction `value`; none when the value's direction lies within the sweep
// (its ends included) or the sweep is a whole circle.
std::optional<ArcRunOn> arcRunOn(double start, double span, double value);

} // namespace mitcad::sketch
