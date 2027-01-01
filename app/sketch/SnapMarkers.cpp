// SPDX-License-Identifier: MIT
#include "SnapMarkers.hpp"

#include <cmath>

#include <QPainter>
#include <QPolygonF>
#include <QRectF>

#include "SketchSnap.hpp"

namespace mitcad::sketch {

SnapMarker snapMarkerOf(const Snap& snap) {
  switch (snap.kind) {
  case Snap::Kind::Point:
  case Snap::Kind::Origin:
  case Snap::Kind::Placed:            // From, Mid Between 2 Points (mitcad#8194)
  case Snap::Kind::BodyVertex:        // a body vertex looks like a point (mitcad#258)
  case Snap::Kind::BodySectionVertex: // and so does a section curve's end (mitcad#2324)
    return SnapMarker::Point;
  case Snap::Kind::Center:
  case Snap::Kind::BodyEdgeCenter:    // a body edge's or a section's centre
  case Snap::Kind::BodySectionCenter: // looks like a centre (mitcad#2324)
    return SnapMarker::Center;
  case Snap::Kind::Midpoint:
  case Snap::Kind::BodyMidpoint:
    return SnapMarker::Midpoint;
  case Snap::Kind::Quadrant:
    return SnapMarker::Quadrant;
  case Snap::Kind::Intersection:
    return SnapMarker::Intersection;
  case Snap::Kind::Aligned:
    // On one guide a curve's marker; where two guides cross, an
    // intersection's (mitcad#4282).
    return !snap.level.isEmpty() && !snap.plumb.isEmpty() ? SnapMarker::Intersection : SnapMarker::OnCurve;
  case Snap::Kind::OnCurve:
  case Snap::Kind::BodyOnEdge:  // along a body edge as along a curve (mitcad#1967)
  case Snap::Kind::BodySection: // and along a section curve (mitcad#2324)
    return SnapMarker::OnCurve;
  case Snap::Kind::None:
  case Snap::Kind::Grid:
    break;
  }
  return SnapMarker::None;
}

const char* snapMarkerName(SnapMarker marker) {
  switch (marker) {
  case SnapMarker::Point:
    return "point";
  case SnapMarker::OnCurve:
    return "on curve";
  case SnapMarker::Intersection:
    return "intersection";
  case SnapMarker::Center:
    return "centre";
  case SnapMarker::Midpoint:
    return "midpoint";
  case SnapMarker::Quadrant:
    return "quadrant";
  case SnapMarker::Tangent:
    return "tangent";
  case SnapMarker::Perpendicular:
    return "perpendicular";
  case SnapMarker::Node:
    return "node";
  case SnapMarker::Insertion:
    return "insertion";
  case SnapMarker::Nearest:
    return "nearest";
  case SnapMarker::Parallel:
    return "parallel";
  case SnapMarker::None:
    break;
  }
  return "none";
}

QPointF snapMarkerCentre(const QPointF& at) { return QPointF(std::floor(at.x()) + 0.5, std::floor(at.y()) + 0.5); }

namespace {

void addCross(QPainterPath& path, const QPointF& c, double half) {
  path.moveTo(c + QPointF(-half, -half));
  path.lineTo(c + QPointF(half, half));
  path.moveTo(c + QPointF(-half, half));
  path.lineTo(c + QPointF(half, -half));
}

void addSquare(QPainterPath& path, const QPointF& c, double half) {
  path.addRect(QRectF(c.x() - half, c.y() - half, 2.0 * half, 2.0 * half));
}

} // namespace

QPainterPath snapMarkerPath(SnapMarker marker, const QPointF& at) {
  const QPointF c = snapMarkerCentre(at);
  const double r = kSnapMarkerHalf;
  QPainterPath path;
  switch (marker) {
  case SnapMarker::Point:
    addSquare(path, c, r);
    break;
  case SnapMarker::OnCurve:
    addCross(path, c, kSnapCurveHalf);
    break;
  case SnapMarker::Intersection:
    addSquare(path, c, r);
    addCross(path, c, kSnapIntersectionHalf);
    break;
  case SnapMarker::Center:
    path.addEllipse(c, r, r);
    path.moveTo(c + QPointF(-kSnapCentreArm, 0.0));
    path.lineTo(c + QPointF(kSnapCentreArm, 0.0));
    path.moveTo(c + QPointF(0.0, -kSnapCentreArm));
    path.lineTo(c + QPointF(0.0, kSnapCentreArm));
    break;
  case SnapMarker::Midpoint: {
    // Its base on whole pixels, as the square's sides.
    QPolygonF triangle;
    triangle << c + QPointF(0.0, -r) << c + QPointF(r, r - 2.0) << c + QPointF(-r, r - 2.0);
    path.addPolygon(triangle);
    path.closeSubpath();
    break;
  }
  case SnapMarker::Quadrant: {
    // A little wider than the square, as a diamond looks smaller.
    const double d = r + 0.5;
    QPolygonF diamond;
    diamond << c + QPointF(0.0, -d) << c + QPointF(d, 0.0) << c + QPointF(0.0, d) << c + QPointF(-d, 0.0);
    path.addPolygon(diamond);
    path.closeSubpath();
    break;
  }
  // The 2D drafting snaps' own (mitcad#4738), of the same scale.
  case SnapMarker::Tangent:
    // A circle under the line along its top.
    path.addEllipse(c + QPointF(0.0, 2.0), r - 2.0, r - 2.0);
    path.moveTo(c + QPointF(-r, -r + 2.0));
    path.lineTo(c + QPointF(r, -r + 2.0));
    break;
  case SnapMarker::Perpendicular:
    // A right angle with its corner's small square.
    path.moveTo(c + QPointF(-r, -r));
    path.lineTo(c + QPointF(-r, r));
    path.lineTo(c + QPointF(r, r));
    path.moveTo(c + QPointF(-r, 1.0));
    path.lineTo(c + QPointF(-1.0, 1.0));
    path.lineTo(c + QPointF(-1.0, r));
    break;
  case SnapMarker::Node:
    path.addEllipse(c, r, r);
    addCross(path, c, kSnapIntersectionHalf);
    break;
  case SnapMarker::Insertion:
    addSquare(path, c + QPointF(-3.0, -3.0), r - 3.0);
    addSquare(path, c + QPointF(3.0, 3.0), r - 3.0);
    break;
  case SnapMarker::Nearest: {
    QPolygonF hourglass;
    hourglass << c + QPointF(-r, -r) << c + QPointF(r, -r) << c + QPointF(-r, r) << c + QPointF(r, r);
    path.addPolygon(hourglass);
    path.closeSubpath();
    break;
  }
  case SnapMarker::Parallel:
    path.moveTo(c + QPointF(-r, r));
    path.lineTo(c + QPointF(r - 6.0, -r));
    path.moveTo(c + QPointF(-r + 6.0, r));
    path.lineTo(c + QPointF(r, -r));
    break;
  case SnapMarker::None:
    break;
  }
  return path;
}

QPen snapMarkerPen(const QColor& color) {
  QPen pen(color, kSnapMarkerLine);
  pen.setCapStyle(Qt::SquareCap);
  pen.setJoinStyle(Qt::MiterJoin);
  return pen;
}

void paintSnapMarker(QPainter& painter, SnapMarker marker, const QPointF& at, const QColor& color) {
  if (marker == SnapMarker::None) {
    return;
  }
  painter.save();
  painter.setPen(snapMarkerPen(color));
  painter.setBrush(Qt::NoBrush);
  painter.drawPath(snapMarkerPath(marker, at));
  painter.restore();
}

} // namespace mitcad::sketch
