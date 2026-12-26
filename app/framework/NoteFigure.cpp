// SPDX-License-Identifier: MIT
// A dimensioned figure in a panel's note row (mitcad#6571): see
// NoteFigure.hpp.
#include "NoteFigure.hpp"

#include <algorithm>
#include <cmath>

#include <QFont>
#include <QFontMetricsF>
#include <QLineF>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QStringList>

namespace mitcad {
namespace {

constexpr double kDegree = 3.14159265358979323846 / 180.0;
// In pixels: an arrow's length and how far an extension line runs past the
// dimension's line.
constexpr double kArrow = 7.0;
constexpr double kPast = 4.0;

QPointF along(double degrees, double length) {
  return QPointF(length * std::cos(degrees * kDegree), length * std::sin(degrees * kDegree));
}

double lengthOf(const QPointF& v) { return std::hypot(v.x(), v.y()); }

// An open arrowhead at `tip`, its sides towards `back` (pixels).
void arrow(QPainter& painter, const QPointF& tip, const QPointF& back) {
  const double length = lengthOf(back - tip);
  if (length < 1e-6) {
    return;
  }
  const QPointF way = (back - tip) / length;
  const QPointF across(-way.y(), way.x());
  painter.drawLine(QLineF(tip, tip + kArrow * way + 0.3 * kArrow * across));
  painter.drawLine(QLineF(tip, tip + kArrow * way - 0.3 * kArrow * across));
}

// An extension line from `from` through `to` and a little on (pixels).
void extension(QPainter& painter, const QPointF& from, const QPointF& to) {
  const double length = lengthOf(to - from);
  if (length < 1e-6) {
    return;
  }
  painter.drawLine(QLineF(from, to + kPast * (to - from) / length));
}

void label(QPainter& painter, const QRectF& area, const QPointF& middle, const QString& text) {
  const QFontMetricsF metrics(painter.font());
  QRectF room(QPointF(), QSizeF(metrics.horizontalAdvance(text) + 2.0, metrics.height()));
  room.moveCenter(middle);
  room.moveLeft(std::max(area.left(), std::min(room.left(), area.right() - room.width())));
  room.moveTop(std::max(area.top(), std::min(room.top(), area.bottom() - room.height())));
  painter.drawText(room, Qt::AlignCenter, text);
}

} // namespace

QString figureLog(const NoteFigure& figure) {
  QStringList set;
  QStringList shown;
  for (const NoteFigure::Size& size : figure.sizes) {
    (size.reference ? shown : set) << size.label;
  }
  for (const NoteFigure::Angle& angle : figure.angles) {
    (angle.reference ? shown : set) << angle.label;
  }
  const QString text = QStringLiteral("%1: %2").arg(figure.id, set.join(QStringLiteral(", ")));
  return shown.isEmpty() ? text : text + QStringLiteral("; reference ") + shown.join(QStringLiteral(", "));
}

QPointF figurePlace(const QPointF& point, const NoteFigure& figure, const QRectF& area) {
  const QRectF& bounds = figure.bounds;
  if (bounds.width() <= 0.0 || bounds.height() <= 0.0) {
    return area.center();
  }
  const double scale = std::min(area.width() / bounds.width(), area.height() / bounds.height());
  const QPointF off = point - bounds.center();
  return area.center() + QPointF(off.x() * scale, -off.y() * scale);
}

void paintFigure(QPainter& painter, const QRectF& area, const NoteFigure& figure, const NoteFigureColors& colors) {
  if (figure.isEmpty() || area.width() < 10.0 || area.height() < 10.0) {
    return;
  }
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  const QFont upright = painter.font();
  QFont italic = upright;
  italic.setItalic(true);
  const auto place = [&figure, &area](const QPointF& p) { return figurePlace(p, figure, area); };
  painter.setPen(QPen(colors.ink, 1.0));
  for (const NoteFigure::Area& part : figure.areas) {
    QPolygonF outline;
    for (const QPointF& p : part.outline) {
      outline << place(p);
    }
    painter.setBrush(part.made ? colors.made : colors.part);
    painter.drawPolygon(outline);
  }
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(colors.ink, 1.0, Qt::DashLine));
  for (const NoteFigure::Line& line : figure.dashed) {
    painter.drawLine(QLineF(place(line.from), place(line.to)));
  }
  for (const NoteFigure::Size& size : figure.sizes) {
    const double length = lengthOf(size.shift);
    if (length < 1e-6) {
      continue;
    }
    // The line's ends: `from` shifted, and `to` on the line across the shift.
    const QPointF way = size.shift / length;
    const QPointF first = size.from + size.shift;
    const QPointF rest = size.to - first;
    const QPointF last = size.to - (rest.x() * way.x() + rest.y() * way.y()) * way;
    const QColor color = size.reference ? colors.quiet : colors.ink;
    painter.setPen(QPen(color, 0.75));
    extension(painter, place(size.from), place(first));
    extension(painter, place(size.to), place(last));
    painter.setPen(QPen(color, 1.25));
    painter.drawLine(QLineF(place(first), place(last)));
    arrow(painter, place(first), place(last));
    arrow(painter, place(last), place(first));
    painter.setFont(size.reference ? italic : upright);
    label(painter, area, place(size.at), size.label);
  }
  for (const NoteFigure::Angle& angle : figure.angles) {
    constexpr int kSteps = 48;
    QPolygonF arc;
    for (int i = 0; i <= kSteps; ++i) {
      arc << place(angle.center + along(angle.start + (angle.end - angle.start) * i / kSteps, angle.radius));
    }
    const QColor color = angle.reference ? colors.quiet : colors.ink;
    painter.setPen(QPen(color, 0.75));
    for (const double side : {angle.start, angle.end}) {
      // A side along the parts' face needs no line of its own.
      if (std::abs(std::sin(side * kDegree)) > 1e-6) {
        extension(painter, place(angle.center + along(side, angle.inner)),
                  place(angle.center + along(side, angle.radius)));
      }
    }
    painter.setPen(QPen(color, 1.25));
    painter.drawPolyline(arc);
    arrow(painter, arc.first(), arc.at(4));
    arrow(painter, arc.last(), arc.at(kSteps - 4));
    painter.setFont(angle.reference ? italic : upright);
    label(painter, area, place(angle.at), angle.label);
  }
  painter.setFont(upright);
  painter.setPen(colors.ink);
  for (const NoteFigure::Name& name : figure.names) {
    label(painter, area, place(name.at), name.text);
  }
  painter.restore();
}

} // namespace mitcad
