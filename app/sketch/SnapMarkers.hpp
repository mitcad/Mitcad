// SPDX-License-Identifier: MIT
#pragma once

// The sketch snap markers (mitcad#4442, docs/ui-conventions.md "Sketch
// snap markers"): what the 2D sketch overlay draws where a drawing tool's
// pick snaps (SketchOverlay::paintSnap), the constraint tools' midpoint cue
// (mitcad#3356) and the 3D sketch's snapped points. Thin (1 px at device
// ratio 1, the line scaled with the ratio) and about 19 px across, all of
// one scale so that the set looks alike:
// - a point (a sketch point, the origin, a body vertex, a section curve's
//   end): a square around it, 19 px a side;
// - on a curve (a sketch curve, a body edge, a section curve, one
//   alignment guide): a small x, 17 px across;
// - an intersection (of two curves, of two alignment guides): an x inside
//   the point's square, told apart from both;
// - a centre: a circle with a small cross in it; a midpoint: a triangle;
//   a quadrant: a diamond;
// - the 2D drafting snaps' own (mitcad#4738, drawings/DraftSnap.hpp): a
//   tangent point: a circle under a line touching it; a perpendicular
//   foot: a right angle's sign; a node (a point entity): a circle with an
//   x in it; an insertion point: two overlapping squares; the nearest
//   point: an hourglass; parallel: two slanted parallel lines.
// The shapes are paths a unit test can read (snapMarkerPath); the overlay
// strokes them with snapMarkerPen.

#include <QColor>
#include <QPainterPath>
#include <QPen>
#include <QPointF>

class QPainter;

namespace mitcad::sketch {

struct Snap;

enum class SnapMarker {
  None,
  Point,
  OnCurve,
  Intersection,
  Center,
  Midpoint,
  Quadrant,
  Tangent,
  Perpendicular,
  Node,
  Insertion,
  Nearest,
  Parallel
};

// Sizes in view pixels (device independent), from the marker's centre to
// its lines' middles: the point's square 2 x 9 + 1 = 19 px across its
// outer edges, the on-curve x 2 x 8 (17 px with its 1 px line), the x in
// the intersection's square 2 x 5.
constexpr double kSnapMarkerHalf = 9.0;
constexpr double kSnapCurveHalf = 8.0;
constexpr double kSnapIntersectionHalf = 5.0;
constexpr double kSnapCentreArm = 3.0;
constexpr double kSnapMarkerLine = 1.0;

// The marker a drawing tool's snap shows: Point for Point, Origin,
// BodyVertex and BodySectionVertex; OnCurve for OnCurve, BodyOnEdge,
// BodySection and Aligned on one guide; Intersection for Intersection and
// Aligned where two guides cross; Center for Center, BodyEdgeCenter and
// BodySectionCenter; Midpoint for Midpoint and BodyMidpoint; Quadrant;
// None for no snap and the grid.
SnapMarker snapMarkerOf(const Snap& snap);

// A name for logs and tests: "point", "on curve", "intersection",
// "centre", "midpoint", "quadrant", "tangent", "perpendicular", "node",
// "insertion", "nearest", "parallel", "none".
const char* snapMarkerName(SnapMarker marker);

// Where a marker at `at` is drawn: the middle of its pixel, so that the
// 1 px lines lie on whole pixels at ratio 1 and 2.
QPointF snapMarkerCentre(const QPointF& at);

// The marker's outline around `at` (snapMarkerCentre), to be stroked.
QPainterPath snapMarkerPath(SnapMarker marker, const QPointF& at);

// The pen of the markers: 1 px in `color`, square caps, mitred corners.
QPen snapMarkerPen(const QColor& color);

// Strokes the marker in `color` (no fill).
void paintSnapMarker(QPainter& painter, SnapMarker marker, const QPointF& at, const QColor& color);

} // namespace mitcad::sketch
