// SPDX-License-Identifier: MIT
#include "DimensionHaloCurves.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QPaintDevice>
#include <QPainter>
#include <QPen>

namespace mitcad::sketch {

namespace {

double cross(const QPointF& a, const QPointF& b) { return a.x() * b.y() - a.y() * b.x(); }

double pointToSegment(const QPointF& p, const QPointF& a, const QPointF& b) {
  const QPointF ab = b - a;
  const double length2 = QPointF::dotProduct(ab, ab);
  double t = length2 > 1e-18 ? QPointF::dotProduct(p - a, ab) / length2 : 0.0;
  t = std::clamp(t, 0.0, 1.0);
  const QPointF d = p - (a + ab * t);
  return std::hypot(d.x(), d.y());
}

bool segmentsCross(const QLineF& s, const QLineF& t) {
  const QPointF r = s.p2() - s.p1();
  const QPointF q = t.p2() - t.p1();
  const double d1 = cross(r, t.p1() - s.p1());
  const double d2 = cross(r, t.p2() - s.p1());
  const double d3 = cross(q, s.p1() - t.p1());
  const double d4 = cross(q, s.p2() - t.p1());
  return ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0));
}

double segmentDistance(const QLineF& s, const QLineF& t) {
  if (segmentsCross(s, t)) {
    return 0.0;
  }
  return std::min({pointToSegment(s.p1(), t.p1(), t.p2()), pointToSegment(s.p2(), t.p1(), t.p2()),
                   pointToSegment(t.p1(), s.p1(), s.p2()), pointToSegment(t.p2(), s.p1(), s.p2())});
}

QRectF lineBounds(const QLineF& line, double grow) {
  return QRectF(line.p1(), line.p2()).normalized().adjusted(-grow, -grow, grow, grow);
}

} // namespace

CurveStroke curveStroke(QPolygonF path, double width) {
  CurveStroke stroke;
  stroke.width = width;
  const double grow = (width + kCurveKeepOutMargin) / 2.0;
  stroke.bounds = path.boundingRect().adjusted(-grow, -grow, grow, grow);
  stroke.path = std::move(path);
  return stroke;
}

bool haloMeetsCurves(const std::vector<QLineF>& pieces, double haloWidth, const std::vector<CurveStroke>& curves) {
  for (const CurveStroke& curve : curves) {
    if (curve.path.isEmpty()) {
      continue;
    }
    const double reach = (haloWidth + curve.width + kCurveKeepOutMargin) / 2.0;
    for (const QLineF& piece : pieces) {
      // The curve's bounds hold its keep-out; the piece's its halo.
      if (!lineBounds(piece, haloWidth / 2.0).intersects(curve.bounds)) {
        continue;
      }
      if (curve.path.size() == 1) {
        if (pointToSegment(curve.path.first(), piece.p1(), piece.p2()) <= reach) {
          return true;
        }
        continue;
      }
      const QRectF around = lineBounds(piece, reach);
      for (int i = 1; i < curve.path.size(); ++i) {
        const QLineF segment(curve.path[i - 1], curve.path[i]);
        if (around.intersects(lineBounds(segment, 0.5)) && segmentDistance(piece, segment) <= reach) {
          return true;
        }
      }
    }
  }
  return false;
}

void appendPieces(std::vector<QLineF>& pieces, const QPolygonF& polyline, bool closed) {
  for (int i = 1; i < polyline.size(); ++i) {
    pieces.emplace_back(polyline[i - 1], polyline[i]);
  }
  if (closed && polyline.size() > 2) {
    pieces.emplace_back(polyline.last(), polyline.first());
  }
}

HaloLayer::HaloLayer(const QPainter& target, const QRectF& area) {
  const QPaintDevice* device = target.device();
  const double ratio = device != nullptr && device->devicePixelRatioF() > 0.0 ? device->devicePixelRatioF() : 1.0;
  if (area.isEmpty()) {
    return;
  }
  // From and to whole device pixels.
  const double left = std::floor(area.left() * ratio) / ratio;
  const double top = std::floor(area.top() * ratio) / ratio;
  const int width = static_cast<int>(std::ceil(area.right() * ratio - left * ratio));
  const int height = static_cast<int>(std::ceil(area.bottom() * ratio - top * ratio));
  if (width <= 0 || height <= 0) {
    return;
  }
  m_image = QImage(width, height, QImage::Format_ARGB32_Premultiplied);
  if (m_image.isNull()) {
    return;
  }
  m_image.setDevicePixelRatio(ratio);
  m_image.fill(Qt::transparent);
  m_origin = QPointF(left, top);
  m_painter = std::make_unique<QPainter>(&m_image);
  m_painter->setRenderHints(target.renderHints());
  m_painter->translate(-m_origin);
}

HaloLayer::~HaloLayer() {
  if (m_painter != nullptr && m_painter->isActive()) {
    m_painter->end();
  }
}

void HaloLayer::keepOff(const std::vector<CurveStroke>& curves) {
  if (m_painter == nullptr) {
    return;
  }
  QPainter& painter = *m_painter;
  painter.setOpacity(1.0);
  painter.setBrush(Qt::NoBrush);
  painter.setCompositionMode(QPainter::CompositionMode_DestinationOut);
  for (const CurveStroke& curve : curves) {
    if (curve.path.isEmpty()) {
      continue;
    }
    painter.setPen(QPen(Qt::black, curve.width + kCurveKeepOutMargin, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    if (curve.path.size() == 1) {
      painter.drawPoint(curve.path.first());
    } else {
      painter.drawPolyline(curve.path);
    }
  }
  painter.end();
}

void HaloLayer::drawOnto(QPainter& target) {
  if (m_image.isNull()) {
    return;
  }
  if (m_painter != nullptr && m_painter->isActive()) {
    m_painter->end();
  }
  target.save();
  target.setOpacity(1.0);
  target.setCompositionMode(QPainter::CompositionMode_SourceOver);
  target.drawImage(m_origin, m_image);
  target.restore();
}

} // namespace mitcad::sketch
