// SPDX-License-Identifier: MIT
#pragma once

// A drawing tool's value fields kept off the geometry the tool previews
// (mitcad#4283, GitHub mitcad/Mitcad#1439): a field placed on its
// dimension's value crosses the preview's curves when the geometry is small
// or turned (a rotated rectangle's sides), and then hides where the
// geometry is being laid down. Such a field moves outward, along its
// dimension's offset direction (away from what it measures), until it is
// clear, by at most a set distance; a field moved off its value's place is
// joined to it by a leader. View pixels throughout. Plain Qt Core: the
// app's unit tests take this file alone.

#include <optional>
#include <vector>

#include <QLineF>
#include <QPointF>
#include <QRectF>

namespace mitcad::sketch {

// What a field keeps clear of: the tool preview's curves (each a run of
// straight pieces, as the overlay draws them) and its points (the small
// squares drawn at them).
struct PreviewInk {
  std::vector<QLineF> segments;
  std::vector<QRectF> points;
};

// Room kept between a field and the preview, and how far a field moves
// for it at most, in field heights.
constexpr double kFieldInkPadding = 4.0;
constexpr double kFieldInkMoveLimit = 3.0;

// Whether `rect` crosses or holds a piece or a point of `ink`.
bool crossesInk(const QRectF& rect, const PreviewInk& ink);

// The field `shown` (its whole rectangle, its buttons included) as far
// along `outward` (the direction away from what its value measures) as it
// must go for it, grown by `padding` on every side, to cross nothing of
// `ink`, and no further than `limit`: `shown` itself when it crosses
// nothing or `outward` has no direction, moved by `limit` when no place up
// to it is clear.
QRectF clearOfInk(const QRectF& shown, const QPointF& outward, const PreviewInk& ink, double padding,
                  double limit);

// The leader of a field to the place of its value (`valueAt`, where its
// dimension is drawn): from the point of the field's edge nearest to that
// place to the place. None while the field still covers its value's place:
// the field then lies on its dimension.
std::optional<QLineF> fieldLeader(const QRectF& field, const QPointF& valueAt);

// Sketch Dimension's value being placed (mitcad#4689, GitHub
// mitcad/Mitcad#1552): its box, centred on the pointer, kept off the
// second picks a click could make, so that the user sees what the click
// takes. Half the side of the square round the pointer that a moved box
// keeps clear of, besides `candidates`.
constexpr double kValuePointerClear = 8.0;

// The box `box` (on the pointer `pointer`) moved off `candidates` (the
// curves and points under or near it that a click would take as the
// second pick) and off the pointer's square, along `outward` (the
// dimension's offset direction), as clearOfInk moves a field, by at most
// `limit`. None while no candidate crosses `box` grown by `padding`, or
// while `outward` has no direction: the box then stays on the pointer.
std::optional<QRectF> valueClearOfPicks(const QRectF& box, const QPointF& pointer, const QPointF& outward,
                                        const PreviewInk& candidates, double padding, double limit);

// The leader from a value box moved off the pointer to the pointer
// (mitcad#4689): fieldLeader's, stopped at the pointer's square
// (kValuePointerClear) so that it does not cross what the pointer is
// over. None while the box covers the pointer or touches its square.
std::optional<QLineF> pointerLeader(const QRectF& box, const QPointF& pointer);

} // namespace mitcad::sketch
