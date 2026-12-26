// SPDX-License-Identifier: MIT
#include "DrawingSketchOverlay.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QJsonArray>
#include <QJsonValue>
#include <QLineF>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QStringList>

namespace mitcad::drawings {
namespace {

constexpr double kPi = 3.14159265358979323846;
// An arc in pieces of at most this angle, and at most this many.
constexpr double kArcStep = kPi / 24.0;
constexpr int kArcPieces = 96;

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// A curve's points on the sheet: a line's ends, an arc's pieces
// (counter-clockwise from `start` to `end`, radians, y up).
QVector<QPointF> curvePoints(const QJsonObject& curve) {
  QVector<QPointF> points;
  const QJsonArray line = curve.value(QStringLiteral("line")).toArray();
  if (line.size() == 2) {
    points << pointOf(line.at(0)) << pointOf(line.at(1));
    return points;
  }
  // A piece of a curve cut at a view's break (mitcad#6318).
  const QJsonArray polyline = curve.value(QStringLiteral("polyline")).toArray();
  if (!polyline.isEmpty()) {
    for (const QJsonValue& p : polyline) {
      points << pointOf(p);
    }
    return points;
  }
  const QJsonObject arc = curve.value(QStringLiteral("arc")).toObject();
  if (arc.isEmpty()) {
    return points;
  }
  const QPointF center = pointOf(arc.value(QStringLiteral("center")));
  const double radius = arc.value(QStringLiteral("radius")).toDouble();
  const double start = arc.value(QStringLiteral("start")).toDouble();
  double end = arc.value(QStringLiteral("end")).toDouble();
  while (end <= start) {
    end += 2.0 * kPi;
  }
  const double sweep = std::min(end - start, 2.0 * kPi);
  const int pieces = std::clamp(static_cast<int>(std::ceil(sweep / kArcStep)), 2, kArcPieces);
  for (int k = 0; k <= pieces; ++k) {
    const double a = start + sweep * k / pieces;
    points << QPointF(center.x() + radius * std::cos(a), center.y() + radius * std::sin(a));
  }
  return points;
}

QString listed(const QStringList& ids) { return ids.isEmpty() ? QStringLiteral("none") : ids.join(QStringLiteral(", ")); }

} // namespace

DrawingSketchOverlay parseDrawingSketchOverlay(const QJsonObject& answer) {
  DrawingSketchOverlay out;
  if (answer.isEmpty()) {
    return out;
  }
  out.present = true;
  QSet<QString> free;
  for (const QJsonValue& v : answer.value(QStringLiteral("free")).toArray()) {
    free.insert(v.toString());
  }
  for (const QJsonValue& v : answer.value(QStringLiteral("curves")).toArray()) {
    const QJsonObject o = v.toObject();
    DrawingSketchCurve curve;
    curve.id = o.value(QStringLiteral("id")).toString();
    curve.points = curvePoints(o);
    curve.construction = o.value(QStringLiteral("construction")).toBool();
    curve.hidden = o.value(QStringLiteral("hidden")).toBool();
    curve.reference = o.value(QStringLiteral("reference")).toBool();
    curve.free = free.contains(curve.id);
    if (o.contains(QStringLiteral("pieces"))) {
      for (const QJsonValue& p : o.value(QStringLiteral("pieces")).toArray()) {
        const QVector<QPointF> piece = curvePoints(p.toObject());
        if (piece.size() >= 2) {
          curve.pieces.append(piece);
        }
      }
    } else {
      curve.pieces.append(curve.points);
    }
    if (curve.points.size() >= 2) {
      out.curves.append(curve);
    }
  }
  for (const QJsonValue& v : answer.value(QStringLiteral("points")).toArray()) {
    const QJsonObject o = v.toObject();
    if (o.value(QStringLiteral("in_break")).toBool()) {
      continue; // in a part the view's breaks leave out (mitcad#6318)
    }
    DrawingSketchHandle handle;
    handle.id = o.value(QStringLiteral("id")).toString();
    handle.at = pointOf(o.value(QStringLiteral("sheet")));
    handle.fixed = o.value(QStringLiteral("reference")).toBool() || o.value(QStringLiteral("fixed")).toBool();
    out.handles.append(handle);
  }
  for (const QJsonValue& v : answer.value(QStringLiteral("dimensions")).toArray()) {
    const QJsonObject o = v.toObject();
    if (o.value(QStringLiteral("driven")).toBool()) {
      out.driven.insert(o.value(QStringLiteral("id")).toString());
    }
  }
  out.marks = parseDraftConstraintMarks(answer.value(QStringLiteral("marks")).toObject());
  out.solved = answer.value(QStringLiteral("solved")).toBool();
  out.dof = out.solved && answer.value(QStringLiteral("dof")).isDouble() ? answer.value(QStringLiteral("dof")).toInt()
                                                                         : -1;
  return out;
}

QVector<DrawingSketchHandleHit> placeDrawingSketchOverlay(QPainter* painter, const DrawingSketchOverlay& overlay,
                                                          const std::function<QPointF(const QPointF&)>& toWidget,
                                                          const QRectF& area, const DrawingSketchLook& look,
                                                          const QString& hovered, const QString& dragged,
                                                          const std::optional<QPointF>& draggedAt) {
  QVector<DrawingSketchHandleHit> hits;
  if (!overlay.present) {
    return hits;
  }
  if (painter != nullptr) {
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);
    painter->setBrush(Qt::NoBrush);
    // The curves the sheet leaves out or draws as the view's, dimmed, and
    // those not yet held in place over the sheet's own lines.
    for (const DrawingSketchCurve& curve : overlay.curves) {
      QVector<QPolygonF> lines;
      for (const QVector<QPointF>& piece : curve.pieces) {
        QPolygonF line;
        for (const QPointF& p : piece) {
          line.append(toWidget(p));
        }
        if (line.boundingRect().adjusted(-1.0, -1.0, 1.0, 1.0).intersects(area)) {
          lines.append(line);
        }
      }
      if (lines.isEmpty()) {
        continue;
      }
      QPen pen;
      pen.setCosmetic(true);
      pen.setCapStyle(Qt::RoundCap);
      pen.setJoinStyle(Qt::RoundJoin);
      if (curve.reference) {
        pen.setColor(look.projected);
        pen.setWidthF(1.0);
      } else if (curve.construction) {
        pen.setColor(look.construction);
        pen.setWidthF(1.0);
        pen.setStyle(Qt::DashLine);
      } else if (curve.hidden) {
        pen.setColor(look.hidden);
        pen.setWidthF(1.0);
        pen.setStyle(Qt::DotLine);
      } else if (curve.free) {
        pen.setColor(look.free);
        pen.setWidthF(1.5);
      } else {
        continue;
      }
      painter->setPen(pen);
      for (const QPolygonF& line : std::as_const(lines)) {
        painter->drawPolyline(line);
      }
    }
  }
  // The handles over the curves; the dragged one where the pointer is.
  for (const DrawingSketchHandle& handle : overlay.handles) {
    const bool isDragged = !dragged.isEmpty() && handle.id == dragged;
    const QPointF at = isDragged && draggedAt ? *draggedAt : toWidget(handle.at);
    if (!area.contains(at)) {
      continue;
    }
    const QRectF box(at.x() - kSketchHandleSize / 2.0, at.y() - kSketchHandleSize / 2.0, kSketchHandleSize,
                     kSketchHandleSize);
    hits.append(DrawingSketchHandleHit{handle.id, box, handle.fixed});
    if (painter == nullptr) {
      continue;
    }
    const bool isHovered = handle.id == hovered;
    const QColor frame = isDragged ? look.dragged : isHovered ? look.hovered : handle.fixed ? look.fixed : look.handle;
    QPen pen(frame, isDragged || isHovered ? 2.0 : 1.2);
    pen.setCosmetic(true);
    painter->setPen(pen);
    painter->setBrush(handle.fixed ? frame : look.handleFill);
    if (handle.fixed) {
      // A projected point: a small filled square, not a handle to drag.
      painter->drawRect(box.adjusted(1.5, 1.5, -1.5, -1.5));
    } else {
      painter->drawEllipse(box);
    }
  }
  if (painter != nullptr) {
    painter->restore();
  }
  return hits;
}

std::optional<DrawingSketchHandleHit> drawingSketchHandleAt(const QVector<DrawingSketchHandleHit>& hits,
                                                            const QPointF& at) {
  std::optional<DrawingSketchHandleHit> best;
  double nearest = kSketchHandleReach;
  for (const DrawingSketchHandleHit& hit : hits) {
    const double d = QLineF(hit.box.center(), at).length();
    if (d <= nearest) {
      nearest = d;
      best = hit;
    }
  }
  return best;
}

QString drawingSketchOverlayText(const DrawingSketchOverlay& overlay) {
  if (!overlay.present) {
    return QStringLiteral("none");
  }
  QStringList free;
  QStringList construction;
  QStringList hidden;
  QStringList projected;
  for (const DrawingSketchCurve& curve : overlay.curves) {
    if (curve.reference) {
      projected << curve.id;
    } else if (curve.construction) {
      construction << curve.id;
    } else if (curve.hidden) {
      hidden << curve.id;
    }
    if (curve.free && !curve.reference) {
      free << curve.id;
    }
  }
  int fixed = 0;
  for (const DrawingSketchHandle& handle : overlay.handles) {
    fixed += handle.fixed ? 1 : 0;
  }
  return QStringLiteral("curves %1 (free %2; construction %3; hidden %4; projected %5); points %6 (fixed %7); %8")
      .arg(overlay.curves.size())
      .arg(listed(free), listed(construction), listed(hidden), listed(projected))
      .arg(overlay.handles.size())
      .arg(fixed)
      .arg(overlay.dof >= 0 ? QStringLiteral("dof %1").arg(overlay.dof) : QStringLiteral("not solved"));
}

} // namespace mitcad::drawings
