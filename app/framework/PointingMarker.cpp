// SPDX-License-Identifier: MIT
#include "PointingMarker.hpp"

#include <cmath>

#include <QFontMetrics>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QRectF>
#include <QSizeF>

#include <gp_Lin.hxx>
#include <gp_Vec.hxx>

#include "Command.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

constexpr double kStrokeHalo = 2.5; // the halo's width beyond a stroke
constexpr int kHaloAlpha = 200;
constexpr double kPi = 3.14159265358979323846;
constexpr double kSameWay = 1e-6; // radians
constexpr double kOnLine = 1e-3;  // mm

QPointF unitOf(const QPointF& p) {
  const double n = std::hypot(p.x(), p.y());
  return n > 1e-9 ? QPointF(p.x() / n, p.y() / n) : QPointF(0, -1);
}

// A stroke over its halo.
template <typename Draw> void stroke(QPainter& painter, const QPen& pen, const QColor& halo, Draw draw) {
  QPen under(pen);
  under.setColor(halo);
  under.setWidthF(pen.widthF() + kStrokeHalo);
  painter.setPen(under);
  draw();
  painter.setPen(pen);
  draw();
}

} // namespace

QColor pointingMarkerInk(bool backgroundDark) { return viewColor(ColorRole::ViewMarker, backgroundDark); }

QColor pointingMarkerHalo(bool backgroundDark) {
  QColor halo = viewColor(ColorRole::ViewMarker, !backgroundDark);
  halo.setAlpha(kHaloAlpha);
  return halo;
}

QColor markerBoxFill() { return QColor(0xff, 0xf7, 0xe8, 235); }

void markerLabelBox(QPainter& painter, const QRectF& box) {
  painter.setPen(Qt::NoPen);
  painter.setBrush(markerBoxFill());
  painter.drawRoundedRect(box, 3, 3);
}

void pointerCaption(QPainter& painter, const QPointF& origin, const QPointF& tip, const QString& text,
                    const QColor& swatch) {
  constexpr double kSwatch = 4.0; // the strip's width
  const double strip = swatch.isValid() ? kSwatch : 0.0;
  const QRectF label = QRectF(painter.fontMetrics().boundingRect(text)).adjusted(-5, -3, 5 + strip, 3);
  const QPointF away = tip != origin ? -unitOf(tip - origin) : QPointF(1, 0);
  // Clear of the dot (and of the end-on ring, 7 px) by a gap, the box's
  // half extent along `away` beyond that.
  const double gap = swatch.isValid() ? 15.0 : 14.0;
  const double reach = gap + 0.5 * (std::abs(away.x()) * label.width() + std::abs(away.y()) * label.height());
  QRectF box(QPointF(0, 0), label.size());
  box.moveCenter(origin + away * reach);
  markerLabelBox(painter, box);
  if (swatch.isValid()) {
    painter.setBrush(swatch);
    painter.drawRect(QRectF(box.topLeft(), QSizeF(strip, box.height())));
  }
  painter.setPen(viewColor(ColorRole::ViewInk, false));
  painter.drawText(box.adjusted(strip, 0, 0, 0), Qt::AlignCenter, text);
}

bool pointingMarkerEndOn(const gp_Dir& way, const gp_Dir& viewDirection) {
  return std::abs(way.Dot(viewDirection)) >= std::cos(15.0 * kPi / 180.0);
}

void drawPointingMarker(QPainter& painter, const PointingMarkerPlace& place, bool backgroundDark) {
  const QColor ink = pointingMarkerInk(backgroundDark);
  const QColor halo = pointingMarkerHalo(backgroundDark);
  const QPointF at = place.origin;
  painter.setBrush(Qt::NoBrush);
  if (place.tip != place.origin) {
    stroke(painter, QPen(ink, 2.0, Qt::SolidLine, Qt::RoundCap), halo,
           [&painter, &place] { painter.drawLine(place.origin, place.tip); });
    const QPointF along = unitOf(place.tip - place.origin);
    const QPointF across(-along.y(), along.x());
    QPolygonF head;
    head << place.tip + along * 8.0 << place.tip + across * 4.5 << place.tip - across * 4.5;
    painter.setPen(QPen(halo, 1.5));
    painter.setBrush(ink);
    painter.drawPolygon(head);
    painter.drawEllipse(at, 3.0, 3.0);
  } else {
    stroke(painter, QPen(ink, 1.5), halo, [&painter, &at] { painter.drawEllipse(at, 7.0, 7.0); });
    if (place.away) {
      stroke(painter, QPen(ink, 1.5), halo, [&painter, &at] {
        painter.drawLine(at + QPointF(-4.5, -4.5), at + QPointF(4.5, 4.5));
        painter.drawLine(at + QPointF(-4.5, 4.5), at + QPointF(4.5, -4.5));
      });
    } else {
      painter.setPen(QPen(halo, 1.5));
      painter.setBrush(ink);
      painter.drawEllipse(at, 2.5, 2.5);
    }
  }
  if (!place.caption.isEmpty()) {
    pointerCaption(painter, place.origin, place.tip, place.caption);
  }
}

bool arrowShowsWay(const Manipulator& manipulator, const gp_Pnt& at, const gp_Dir& way) {
  return manipulator.kind == Manipulator::Kind::Arrow && manipulator.direction.IsEqual(way, kSameWay) &&
         gp_Lin(manipulator.origin, manipulator.direction).Distance(at) <= kOnLine;
}

} // namespace mitcad
