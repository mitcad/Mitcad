// SPDX-License-Identifier: MIT
#include "DraftConstraintMarks.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <utility>

#include <QFontMetricsF>
#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QLineF>
#include <QPainter>
#include <QPen>
#include <QPolygonF>

#include "../sketch/ConstraintSymbolStrokes.hpp"

namespace mitcad::drawings {
namespace {

constexpr double kPi = 3.14159265358979323846;
// A label's padding beside its text and its height, the sketch's
// dimension box (SketchOverlay::paintDimension).
constexpr double kLabelPadX = 4.0;
constexpr double kLabelHeight = 16.0;
// An extension line's gap off its point and its reach past the dimension
// line; an arrowhead's length and half width; pixels.
constexpr double kExtensionGap = 2.0;
constexpr double kExtensionBeyond = 4.0;
constexpr double kArrowLength = 8.0;
constexpr double kArrowHalfWidth = 2.5;
// A symbol's row starts this far right of and below its point.
constexpr double kSymbolOffset = 6.0;
// The arc of an angle in this many pieces at most.
constexpr int kArcPieces = 48;

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

double length(const QPointF& v) { return std::hypot(v.x(), v.y()); }

QPointF unit(const QPointF& v, const QPointF& fallback) {
  const double l = length(v);
  return l > 1e-12 ? v / l : fallback;
}

double dot(const QPointF& a, const QPointF& b) { return a.x() * b.x() + a.y() * b.y(); }

QPointF polar(const QPointF& center, double radius, double angle) {
  return {center.x() + radius * std::cos(angle), center.y() + radius * std::sin(angle)};
}

// An arrowhead with its tip at `tip`, pointing along `along` (a unit
// vector).
QPolygonF arrowHead(const QPointF& tip, const QPointF& along) {
  const QPointF across(-along.y(), along.x());
  const QPointF back = tip - along * kArrowLength;
  return QPolygonF{tip, back + across * kArrowHalfWidth, back - across * kArrowHalfWidth};
}

// A dynamic constraint laid out on the widget.
struct Layout {
  QVector<QLineF> lines;
  QVector<QPolygonF> arcs;
  QVector<QPolygonF> arrows;
  // Where its label's middle is.
  QPointF label;
};

Layout linearLayout(const DraftConstraintDynamic& d, const std::function<QPointF(const QPointF&)>& toWidget) {
  Layout out;
  const DraftConstraintShape& s = d.shape;
  const QPointF a = toWidget(s.a);
  const QPointF b = toWidget(s.b);
  const QPointF along = unit(toWidget(s.a + QPointF(std::cos(s.angle), std::sin(s.angle))) - a, QPointF(1.0, 0.0));
  QPointF normal(-along.y(), along.x());
  // Off the objects upwards on the screen (rightwards for a vertical one).
  if (normal.y() > 1e-9 || (std::abs(normal.y()) <= 1e-9 && normal.x() < 0.0)) {
    normal = -normal;
  }
  const QPointF middle = (a + b) / 2.0;
  QPointF lineAt;
  if (d.textAt) {
    lineAt = toWidget(*d.textAt);
  } else {
    // Past the farther of the two along the normal.
    const double reach = std::max(dot(a - middle, normal), dot(b - middle, normal));
    lineAt = middle + normal * (reach + kDraftDimensionOffset);
  }
  const QPointF footA = a + normal * dot(lineAt - a, normal);
  const QPointF footB = b + normal * dot(lineAt - b, normal);
  for (const auto& [from, to] : {std::pair{a, footA}, std::pair{b, footB}}) {
    const QPointF dir = unit(to - from, normal);
    if (length(to - from) > kExtensionGap) {
      out.lines.append(QLineF(from + dir * kExtensionGap, to + dir * kExtensionBeyond));
    }
  }
  out.lines.append(QLineF(footA, footB));
  const QPointF ab = unit(footB - footA, along);
  out.arrows.append(arrowHead(footA, -ab));
  out.arrows.append(arrowHead(footB, ab));
  out.label = d.textAt ? lineAt : (footA + footB) / 2.0;
  return out;
}

Layout angularLayout(const DraftConstraintDynamic& d, const std::function<QPointF(const QPointF&)>& toWidget) {
  Layout out;
  const DraftConstraintShape& s = d.shape;
  const QPointF c = toWidget(s.center);
  const double reach = length(toWidget(polar(s.center, s.reach, s.start)) - c);
  const double radius = d.textAt ? std::max(length(toWidget(*d.textAt) - c), 1.0) : reach + kDraftDimensionOffset;
  // The arc's points on the widget: the space's directions mapped.
  const auto at = [&](double angle) {
    const QPointF dir = unit(toWidget(polar(s.center, std::max(s.reach, 1e-9), angle)) - c, QPointF(1.0, 0.0));
    return c + dir * radius;
  };
  const int pieces = std::clamp(static_cast<int>(std::ceil(std::abs(s.sweep) / (kPi / 24.0))), 2, kArcPieces);
  QPolygonF arc;
  for (int k = 0; k <= pieces; ++k) {
    arc.append(at(s.start + s.sweep * k / pieces));
  }
  out.arcs.append(arc);
  // The extension lines from the objects' reach to the arc.
  for (const double angle : {s.start, s.start + s.sweep}) {
    const QPointF end = at(angle);
    const QPointF dir = unit(end - c, QPointF(1.0, 0.0));
    if (radius > reach + kExtensionGap) {
      out.lines.append(QLineF(c + dir * (reach + kExtensionGap), end + dir * kExtensionBeyond));
    }
  }
  if (arc.size() >= 2) {
    out.arrows.append(arrowHead(arc.first(), unit(arc.at(0) - arc.at(1), QPointF(1.0, 0.0))));
    out.arrows.append(
        arrowHead(arc.last(), unit(arc.at(arc.size() - 1) - arc.at(arc.size() - 2), QPointF(1.0, 0.0))));
  }
  out.label = d.textAt ? toWidget(*d.textAt) : at(s.start + s.sweep / 2.0);
  return out;
}

Layout roundLayout(const DraftConstraintDynamic& d, const std::function<QPointF(const QPointF&)>& toWidget) {
  Layout out;
  const DraftConstraintShape& s = d.shape;
  const QPointF c = toWidget(s.center);
  const QPointF rim = toWidget(polar(s.center, s.radius, kPi / 4.0));
  const double radius = length(rim - c);
  const QPointF dir = d.textAt ? unit(toWidget(*d.textAt) - c, unit(rim - c, QPointF(1.0, 0.0)))
                               : unit(rim - c, QPointF(1.0, -1.0) / std::sqrt(2.0));
  const QPointF onRim = c + dir * radius;
  const QPointF end = d.textAt ? toWidget(*d.textAt) : onRim + dir * kDraftDimensionOffset;
  if (s.diameter) {
    const QPointF opposite = c - dir * radius;
    out.lines.append(QLineF(opposite, end));
    out.arrows.append(arrowHead(onRim, dir));
    out.arrows.append(arrowHead(opposite, -dir));
  } else {
    out.lines.append(QLineF(c, end));
    out.arrows.append(arrowHead(onRim, dir));
  }
  out.label = end;
  return out;
}

// The box of a label at `middle`.
QRectF labelBox(const QPointF& middle, double textWidth) {
  const double w = textWidth + 2.0 * kLabelPadX;
  return QRectF(middle.x() - w / 2.0, middle.y() - kLabelHeight / 2.0, w, kLabelHeight);
}

} // namespace

DraftConstraintMarks parseDraftConstraintMarks(const QJsonObject& json) {
  DraftConstraintMarks out;
  if (json.isEmpty()) {
    return out;
  }
  out.present = true;
  out.symbolsShown = json.value(QStringLiteral("symbols_shown")).toBool(true);
  out.dynamicShown = json.value(QStringLiteral("dynamic_shown")).toBool(true);
  for (const QJsonValue& v : json.value(QStringLiteral("symbols")).toArray()) {
    const QJsonObject o = v.toObject();
    out.symbols.append(DraftConstraintSymbol{o.value(QStringLiteral("constraint")).toString(),
                                             o.value(QStringLiteral("kind")).toString(),
                                             o.value(QStringLiteral("entity")).toString(),
                                             pointOf(o.value(QStringLiteral("at"))),
                                             o.value(QStringLiteral("state")).toString()});
  }
  for (const QJsonValue& v : json.value(QStringLiteral("dynamic")).toArray()) {
    const QJsonObject o = v.toObject();
    const QJsonObject shape = o.value(QStringLiteral("shape")).toObject();
    DraftConstraintDynamic d;
    d.constraint = o.value(QStringLiteral("constraint")).toString();
    d.kind = o.value(QStringLiteral("kind")).toString();
    d.name = o.value(QStringLiteral("name")).toString();
    d.expression = o.value(QStringLiteral("expression")).toString();
    d.text = o.value(QStringLiteral("text")).toString();
    d.state = o.value(QStringLiteral("state")).toString();
    if (o.value(QStringLiteral("text_at")).isArray()) {
      d.textAt = pointOf(o.value(QStringLiteral("text_at")));
    }
    d.shape.type = shape.value(QStringLiteral("type")).toString();
    d.shape.a = pointOf(shape.value(QStringLiteral("a")));
    d.shape.b = pointOf(shape.value(QStringLiteral("b")));
    d.shape.angle = shape.value(QStringLiteral("angle")).toDouble();
    d.shape.center = pointOf(shape.value(QStringLiteral("center")));
    d.shape.start = shape.value(QStringLiteral("start")).toDouble();
    d.shape.sweep = shape.value(QStringLiteral("sweep")).toDouble();
    d.shape.reach = shape.value(QStringLiteral("reach")).toDouble();
    d.shape.radius = shape.value(QStringLiteral("radius")).toDouble();
    d.shape.diameter = shape.value(QStringLiteral("diameter")).toBool();
    out.dynamic.append(d);
  }
  for (const QJsonValue& v : json.value(QStringLiteral("fully_constrained")).toArray()) {
    const QJsonArray flat = v.toArray();
    QVector<QPointF> points;
    for (int i = 0; i + 1 < flat.size(); i += 2) {
      points.append(QPointF(flat.at(i).toDouble(), flat.at(i + 1).toDouble()));
    }
    out.fullyConstrained.append(points);
  }
  out.groups = json.value(QStringLiteral("groups")).toInt();
  out.unmet = json.value(QStringLiteral("unmet")).toInt();
  out.fully = json.value(QStringLiteral("fully")).toInt();
  // The annotational constraints' labels (mitcad#5926).
  for (const QJsonValue& v : json.value(QStringLiteral("labels")).toArray()) {
    const QJsonObject o = v.toObject();
    out.labels.append(DraftConstraintLabel{
        o.value(QStringLiteral("constraint")).toString(), o.value(QStringLiteral("kind")).toString(),
        o.value(QStringLiteral("name")).toString(), o.value(QStringLiteral("expression")).toString(),
        pointOf(o.value(QStringLiteral("at")))});
  }
  return out;
}

DraftConstraintPlaced placeDraftConstraintMarks(QPainter* painter, const DraftConstraintMarks& marks,
                                                const std::function<QPointF(const QPointF&)>& toWidget,
                                                const QRectF& area, const DraftConstraintLook& look,
                                                const QString& selected, const QString& hovered,
                                                const std::function<double(const QString&)>& labelWidth) {
  DraftConstraintPlaced out;
  if (!marks.present) {
    return out;
  }
  const QRectF reach = area.adjusted(-kDraftDimensionOffset, -kDraftDimensionOffset, kDraftDimensionOffset,
                                     kDraftDimensionOffset);
  const auto width = [&](const QString& text) {
    if (labelWidth) {
      return labelWidth(text);
    }
    if (painter != nullptr) {
      return QFontMetricsF(painter->font()).horizontalAdvance(text);
    }
    return 7.0 * static_cast<double>(text.size());
  };
  if (painter != nullptr) {
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);
  }

  // The fully constrained entities, under the marks.
  if (painter != nullptr && !marks.fullyConstrained.isEmpty()) {
    QPen pen(look.fixed, 2.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    pen.setCosmetic(true);
    painter->setPen(pen);
    painter->setBrush(Qt::NoBrush);
    for (const QVector<QPointF>& outline : marks.fullyConstrained) {
      QPolygonF line;
      for (const QPointF& p : outline) {
        line.append(toWidget(p));
      }
      if (line.boundingRect().intersects(reach)) {
        painter->drawPolyline(line);
      }
    }
  }

  // The dynamic dimensional constraints.
  for (const DraftConstraintDynamic& d : marks.dynamic) {
    Layout layout;
    if (d.shape.type == QLatin1String("linear")) {
      layout = linearLayout(d, toWidget);
    } else if (d.shape.type == QLatin1String("angular")) {
      layout = angularLayout(d, toWidget);
    } else if (d.shape.type == QLatin1String("round")) {
      layout = roundLayout(d, toWidget);
    } else {
      continue;
    }
    if (!reach.contains(layout.label)) {
      continue;
    }
    const QRectF box = labelBox(layout.label, width(d.text));
    out.hits.append(DraftConstraintHit{d.constraint, d.kind, true, d.name, d.expression, box, false});
    if (painter == nullptr) {
      continue;
    }
    const bool conflicting = d.state == QLatin1String("conflicting");
    const QColor color = d.constraint == selected  ? look.selected
                         : d.constraint == hovered ? look.hovered
                         : conflicting             ? look.conflict
                                                   : look.dimension;
    const QColor lines = d.constraint == selected || d.constraint == hovered || conflicting ? color
                                                                                             : look.dimensionLines;
    painter->setPen(QPen(lines, 1.0));
    painter->setBrush(Qt::NoBrush);
    for (const QLineF& line : layout.lines) {
      painter->drawLine(line);
    }
    for (const QPolygonF& arc : layout.arcs) {
      painter->drawPolyline(arc);
    }
    painter->setBrush(lines);
    for (const QPolygonF& arrow : layout.arrows) {
      painter->drawPolygon(arrow);
    }
    QColor fill = conflicting ? look.conflictFill : look.box;
    if (!conflicting) {
      fill.setAlpha(235);
    }
    painter->setPen(QPen(color.lighter(160), 1.0));
    painter->setBrush(fill);
    painter->drawRoundedRect(box, 3.0, 3.0);
    painter->setPen(color);
    painter->drawText(box, Qt::AlignCenter, d.text);
  }

  // The annotational constraints' labels (mitcad#5926): the renderer draws
  // them as dimensions; here only the place they are picked by, outlined
  // while picked or under the pointer.
  for (const DraftConstraintLabel& l : marks.labels) {
    const QPointF at = toWidget(l.at);
    if (!reach.contains(at)) {
      continue;
    }
    const QRectF box = labelBox(at, width(QStringLiteral("%1=%2").arg(l.name, l.expression)));
    out.hits.append(DraftConstraintHit{l.constraint, l.kind, true, l.name, l.expression, box, true});
    if (painter == nullptr || (l.constraint != selected && l.constraint != hovered)) {
      continue;
    }
    painter->setPen(QPen(l.constraint == selected ? look.selected : look.hovered, 1.0));
    painter->setBrush(Qt::NoBrush);
    painter->drawRoundedRect(box, 3.0, 3.0);
  }

  // The symbols: a row per point, in the order they come.
  QVector<std::pair<QPointF, QVector<const DraftConstraintSymbol*>>> rows;
  QHash<QString, int> rowOf;
  for (const DraftConstraintSymbol& s : marks.symbols) {
    const QPointF at = toWidget(s.at);
    if (!reach.contains(at)) {
      continue;
    }
    const QString key = QStringLiteral("%1,%2").arg(std::lround(at.x())).arg(std::lround(at.y()));
    const auto it = rowOf.constFind(key);
    if (it == rowOf.cend()) {
      rowOf.insert(key, static_cast<int>(rows.size()));
      rows.append(std::make_pair(at, QVector<const DraftConstraintSymbol*>{&s}));
    } else {
      rows[*it].second.append(&s);
    }
  }
  for (const auto& [at, symbols] : rows) {
    for (int i = 0; i < symbols.size(); ++i) {
      const DraftConstraintSymbol& s = *symbols.at(i);
      const QRectF box(at.x() + kSymbolOffset + i * (kDraftSymbolSize + kDraftSymbolGap), at.y() + kSymbolOffset,
                       kDraftSymbolSize, kDraftSymbolSize);
      out.hits.append(DraftConstraintHit{s.constraint, s.kind, false, QString(), QString(), box, false});
      if (painter == nullptr) {
        continue;
      }
      const bool conflicting = s.state == QLatin1String("conflicting");
      const bool redundant = s.state == QLatin1String("redundant");
      const bool isSelected = s.constraint == selected;
      const bool isHovered = s.constraint == hovered;
      painter->setPen(conflicting ? QPen(look.conflict, 2.0)
                      : redundant ? QPen(look.inactive, 1.0, Qt::DashLine)
                                  : QPen(look.guide, 1.0));
      QColor fill = look.box;
      fill.setAlpha(225);
      painter->setBrush(isSelected  ? look.selected
                        : isHovered ? look.hovered.lighter(150)
                        : conflicting ? look.conflictFill
                        : redundant   ? look.inactiveFill
                                      : fill);
      painter->drawRoundedRect(box, 2.5, 2.5);
      const QColor ink = isSelected    ? look.box
                         : conflicting ? look.conflict
                         : redundant   ? look.inactive
                                       : look.ink;
      painter->setPen(QPen(ink, 1.4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
      painter->setBrush(Qt::NoBrush);
      sketch::paintConstraintSymbolStrokes(*painter, box.center(), box.width() / 2.0 - 3.0, s.kind, ink);
    }
  }
  if (painter != nullptr) {
    painter->restore();
  }
  out.text = draftConstraintMarksText(marks, out.hits);
  return out;
}

QString draftConstraintMarksText(const DraftConstraintMarks& marks, const QVector<DraftConstraintHit>& hits) {
  QStringList symbols;
  QStringList values;
  QStringList labels;
  for (const DraftConstraintHit& hit : hits) {
    if (hit.annotational) {
      labels.append(QStringLiteral("%1=%2").arg(hit.name, hit.expression));
    } else if (hit.dynamic) {
      values.append(QStringLiteral("%1=%2").arg(hit.name, hit.expression));
    } else {
      symbols.append(hit.kind);
    }
  }
  int conflicting = 0;
  for (const DraftConstraintSymbol& s : marks.symbols) {
    conflicting += s.state == QLatin1String("conflicting") ? 1 : 0;
  }
  for (const DraftConstraintDynamic& d : marks.dynamic) {
    conflicting += d.state == QLatin1String("conflicting") ? 1 : 0;
  }
  const QString shownSymbols = !marks.symbolsShown ? QStringLiteral("hidden")
                               : symbols.isEmpty() ? QStringLiteral("none")
                                                   : symbols.join(QStringLiteral(", "));
  const QString shownValues = !marks.dynamicShown ? QStringLiteral("hidden")
                              : values.isEmpty()  ? QStringLiteral("none")
                                                  : values.join(QStringLiteral(", "));
  const QString text = QStringLiteral("symbols: %1; dynamic: %2; unmet %3; conflicting %4; fully constrained %5")
                           .arg(shownSymbols, shownValues)
                           .arg(marks.unmet)
                           .arg(conflicting)
                           .arg(marks.fully);
  // The annotational constraints' labels (mitcad#5926), only when there are
  // any, so that the line is as before without them.
  if (labels.isEmpty()) {
    return text;
  }
  return text + QStringLiteral("; annotational: %1").arg(labels.join(QStringLiteral(", ")));
}

std::optional<DraftConstraintHit> draftConstraintHitAt(const QVector<DraftConstraintHit>& hits, const QPointF& at) {
  for (auto it = hits.crbegin(); it != hits.crend(); ++it) {
    if (it->box.contains(at)) {
      return *it;
    }
  }
  return std::nullopt;
}

} // namespace mitcad::drawings
