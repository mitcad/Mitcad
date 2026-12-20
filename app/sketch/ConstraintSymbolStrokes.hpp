// SPDX-License-Identifier: MIT
#pragma once

// The strokes of a constraint's symbol in its box, the sketch's
// (SketchOverlay::paintGlyph) and the 2D drafting's (mitcad#4753,
// app/drawings/DraftConstraintMarks.hpp) alike: `center` the box's middle,
// `half` the symbol's half size, `type` the constraint's kind as the
// sketch names it (`horizontal`, `parallel`, `fix`, ...), drawn with the
// painter's pen; filled marks in `ink`. An unknown type draws nothing.

#include <QColor>
#include <QPainter>
#include <QPainterPath>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>
#include <QString>

namespace mitcad::sketch {

inline void paintConstraintSymbolStrokes(QPainter& painter, const QPointF& center, double half,
                                         const QString& type, const QColor& ink) {
  const QPointF& c = center;
  const double s = half;
  const QString& t = type;
  const auto L = [&](double x1, double y1, double x2, double y2) {
    painter.drawLine(QPointF(c.x() + x1 * s, c.y() + y1 * s), QPointF(c.x() + x2 * s, c.y() + y2 * s));
  };
  if (t == QStringLiteral("horizontal") || t == QStringLiteral("horizontal_points")) {
    L(-1, 0, 1, 0);
  } else if (t == QStringLiteral("vertical") || t == QStringLiteral("vertical_points")) {
    L(0, -1, 0, 1);
  } else if (t == QStringLiteral("parallel")) {
    L(-0.9, 0.8, -0.1, -0.8);
    L(0.1, 0.8, 0.9, -0.8);
  } else if (t == QStringLiteral("perpendicular")) {
    L(-1, 0.9, 1, 0.9);
    L(0, 0.9, 0, -1);
  } else if (t == QStringLiteral("coincident")) {
    painter.setBrush(ink);
    painter.drawEllipse(c, s * 0.45, s * 0.45);
  } else if (t == QStringLiteral("tangent")) {
    painter.drawEllipse(QPointF(c.x(), c.y() + s * 0.25), s * 0.6, s * 0.6);
    L(-1, -0.35, 1, -0.35);
  } else if (t == QStringLiteral("equal")) {
    L(-0.9, -0.35, 0.9, -0.35);
    L(-0.9, 0.35, 0.9, 0.35);
  } else if (t == QStringLiteral("concentric")) {
    painter.drawEllipse(c, s, s);
    painter.drawEllipse(c, s * 0.45, s * 0.45);
  } else if (t == QStringLiteral("midpoint")) {
    QPolygonF triangle;
    triangle << QPointF(c.x(), c.y() - s) << QPointF(c.x() + s, c.y() + s * 0.8)
             << QPointF(c.x() - s, c.y() + s * 0.8);
    painter.drawPolygon(triangle);
  } else if (t == QStringLiteral("collinear")) {
    L(-1, 0.6, 1, -0.6);
    painter.setBrush(ink);
    painter.drawEllipse(QPointF(c.x() - s * 0.5, c.y() + s * 0.3), 1.3, 1.3);
    painter.drawEllipse(QPointF(c.x() + s * 0.5, c.y() - s * 0.3), 1.3, 1.3);
  } else if (t == QStringLiteral("symmetric")) {
    L(-1, -1, -0.4, 0);
    L(-0.4, 0, -1, 1);
    L(1, -1, 0.4, 0);
    L(0.4, 0, 1, 1);
  } else if (t == QStringLiteral("smooth")) {
    QPainterPath path(QPointF(c.x() - s, c.y() + s * 0.6));
    path.cubicTo(QPointF(c.x() - s * 0.2, c.y() + s * 0.6), QPointF(c.x() + s * 0.2, c.y() - s * 0.6),
                 QPointF(c.x() + s, c.y() - s * 0.6));
    painter.drawPath(path);
  } else if (t == QStringLiteral("equal_spacing")) {
    // Three ticks equally apart on a line (mitcad#221).
    L(-1, 0, 1, 0);
    L(-1, -0.7, -1, 0.7);
    L(0, -0.7, 0, 0.7);
    L(1, -0.7, 1, 0.7);
  } else if (t == QStringLiteral("fix")) {
    painter.drawRect(QRectF(c.x() - s * 0.75, c.y() - s * 0.05, s * 1.5, s * 1.05));
    painter.drawArc(QRectF(c.x() - s * 0.45, c.y() - s * 0.85, s * 0.9, s * 1.4), 0, 180 * 16);
  }
}

} // namespace mitcad::sketch
