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

} // namespace mitcad::sketch
