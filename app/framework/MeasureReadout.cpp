// SPDX-License-Identifier: MIT
#include "framework/MeasureReadout.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iterator>
#include <limits>
#include <vector>

#include <QFontMetricsF>
#include <QObject>
#include <QSettings>

namespace mitcad {

namespace {

// The gap between an anchor and its callout, pixels, for each ring of
// places tried in turn; a place keeps this far inside the view.
constexpr double kRings[] = {28.0, 56.0, 96.0, 150.0};
constexpr double kViewMargin = 4.0;
// Boxes this close count as touching.
constexpr double kBoxGap = 4.0;

gp_Pnt middle(const gp_Pnt& a, const gp_Pnt& b) {
  return gp_Pnt((a.X() + b.X()) / 2.0, (a.Y() + b.Y()) / 2.0, (a.Z() + b.Z()) / 2.0);
}

MeasureReadoutRow componentRow(const MeasureComponent& component) {
  MeasureReadoutRow row;
  row.name = component.name;
  row.value = component.value;
  row.tip = component.tip;
  row.key = component.name;
  row.tag = component.role;
  row.component = true;
  return row;
}

double overlap(const QRectF& a, const QRectF& b) {
  const QRectF both = a.adjusted(-kBoxGap, -kBoxGap, kBoxGap, kBoxGap).intersected(b);
  return both.isEmpty() ? 0.0 : both.width() * both.height();
}

// The part of `box` outside `inside`, as an area.
double outside(const QRectF& box, const QRectF& inside) {
  const QRectF in = box.intersected(inside);
  return box.width() * box.height() - (in.isEmpty() ? 0.0 : in.width() * in.height());
}

// `box` moved the least to lie inside `view` (its top left inside where it
// is larger).
QRectF pushedInside(QRectF box, const QRectF& view) {
  if (box.right() > view.right()) {
    box.moveRight(view.right());
  }
  if (box.bottom() > view.bottom()) {
    box.moveBottom(view.bottom());
  }
  if (box.left() < view.left()) {
    box.moveLeft(view.left());
  }
  if (box.top() < view.top()) {
    box.moveTop(view.top());
  }
  return box;
}

QRectF centredAt(const QPointF& centre, const QSizeF& size) {
  return QRectF(centre.x() - size.width() / 2.0, centre.y() - size.height() / 2.0, size.width(), size.height());
}

} // namespace

std::array<MeasureComponent, 3> measureComponents(const gp_Pnt& p, const gp_Pnt& q, const LengthFormat& unit) {
  return measureComponents(p, q, unit, {gp_Vec(1, 0, 0), gp_Vec(0, 1, 0), gp_Vec(0, 0, 1)}, false);
}

std::array<MeasureComponent, 3> measureComponents(const gp_Pnt& p, const gp_Pnt& q, const LengthFormat& unit,
                                                  const std::array<gp_Vec, 3>& axes, bool sketch) {
  const gp_Vec d(p, q);
  const double deltas[3] = {d.Dot(axes[0]), d.Dot(axes[1]), d.Dot(axes[2])};
  const QString names[3] = {QObject::tr("Δx"), QObject::tr("Δy"), QObject::tr("Δz")};
  const QString tips[3] = {
      sketch ? QObject::tr("Along the sketch's X from point 1 to point 2: point 2 minus point 1")
             : QObject::tr("Along X from point 1 to point 2: point 2 minus point 1"),
      sketch ? QObject::tr("Along the sketch's Y from point 1 to point 2: point 2 minus point 1")
             : QObject::tr("Along Y from point 1 to point 2: point 2 minus point 1"),
      sketch ? QObject::tr("Along the sketch's Z from point 1 to point 2: point 2 minus point 1")
             : QObject::tr("Along Z from point 1 to point 2: point 2 minus point 1")};
  const ColorRole roles[3] = {ColorRole::AxisX, ColorRole::AxisY, ColorRole::AxisZ};
  std::array<MeasureComponent, 3> components;
  gp_Pnt at = p;
  for (int i = 0; i < 3; ++i) {
    const auto index = static_cast<std::size_t>(i);
    MeasureComponent& component = components[index];
    component.name = names[i];
    component.tip = tips[i];
    component.role = roles[i];
    component.millimetres = deltas[i];
    component.value = componentLengthInUnit(deltas[i], unit, kComponentTolerance);
    component.retained = std::isfinite(deltas[i]) && std::abs(deltas[i]) >= kComponentTolerance;
    if (component.retained) {
      // The path goes on from where the last retained segment ended, along
      // the frame's axis.
      const gp_Pnt to = at.Translated(axes[index] * deltas[i]);
      component.from = at;
      component.to = to;
      at = to;
    }
  }
  return components;
}

int retainedComponents(const std::array<MeasureComponent, 3>& components) {
  return static_cast<int>(std::count_if(components.begin(), components.end(),
                                        [](const MeasureComponent& c) { return c.retained; }));
}

void addDistanceReadout(MeasureReadout& readout, const gp_Pnt& p, const gp_Pnt& q, const MeasureReadoutRow& distance,
                        const std::array<MeasureComponent, 3>& components) {
  const int retained = retainedComponents(components);
  MeasureCallout main;
  main.key = QStringLiteral("distance");
  main.rows.push_back(distance);
  if (retained == 0) {
    // The points coincide: the zero value at the one point, no line.
    main.anchor = p;
    readout.callouts.push_back(main);
    return;
  }
  readout.first = p;
  readout.second = q;
  main.anchor = middle(p, q);
  if (retained == 1) {
    // The distance's line is the component's: one callout of both.
    for (const MeasureComponent& component : components) {
      if (component.retained) {
        main.rows.push_back(componentRow(component));
      }
    }
    readout.callouts.push_back(main);
    return;
  }
  readout.callouts.push_back(main);
  static const char* const kKeys[3] = {"dx", "dy", "dz"};
  for (std::size_t i = 0; i < components.size(); ++i) {
    const MeasureComponent& component = components[i];
    if (!component.retained) {
      continue;
    }
    MeasureSegment segment;
    segment.from = component.from;
    segment.to = component.to;
    segment.role = component.role;
    segment.key = component.name;
    readout.segments.push_back(segment);
    MeasureCallout callout;
    callout.key = QString::fromLatin1(kKeys[i]);
    callout.anchor = middle(component.from, component.to);
    callout.rows.push_back(componentRow(component));
    callout.component = true;
    readout.callouts.push_back(callout);
  }
}

void addAxisReadout(MeasureReadout& readout, const gp_Pnt& p, const gp_Pnt& q, const MeasureReadoutRow& axis) {
  MeasureCallout callout;
  callout.key = QStringLiteral("axis");
  // The middle of coincident points is the one point.
  callout.anchor = middle(p, q);
  callout.rows.push_back(axis);
  readout.callouts.push_back(callout);
}

std::vector<QRectF> placeCallouts(const std::vector<CalloutBox>& boxes, const QRectF& view, const QPointF& away,
                                  QHash<QString, QPointF>& kept, const QHash<QString, QPointF>& dragged) {
  const QRectF inside = view.adjusted(kViewMargin, kViewMargin, -kViewMargin, -kViewMargin);
  std::vector<QRectF> placed;
  placed.reserve(boxes.size());
  const auto collides = [&placed](const QRectF& box) {
    double sum = 0.0;
    for (const QRectF& other : placed) {
      sum += overlap(box, other);
    }
    return sum;
  };
  for (const CalloutBox& callout : boxes) {
    // Dragged: where the user put it, only kept inside the view.
    const auto drag = dragged.constFind(callout.key);
    if (drag != dragged.cend()) {
      placed.push_back(pushedInside(centredAt(callout.anchor + drag.value(), callout.size), inside));
      continue;
    }
    // Where it was, while that is free and in the view.
    const auto was = kept.constFind(callout.key);
    if (was != kept.cend()) {
      const QRectF box = centredAt(callout.anchor + was.value(), callout.size);
      if (outside(box, inside) <= 0.0 && collides(box) <= 0.0) {
        placed.push_back(box);
        continue;
      }
    }
    // Off the part: the way from `away` through the anchor first.
    QPointF out = callout.anchor - away;
    const double length = std::hypot(out.x(), out.y());
    out = length > 1e-6 ? out / length : QPointF(std::sqrt(0.5), -std::sqrt(0.5));
    QRectF best;
    double bestScore = std::numeric_limits<double>::infinity();
    for (std::size_t ring = 0; ring < std::size(kRings); ++ring) {
      for (int step = 0; step < 8; ++step) {
        const double angle = step * 3.14159265358979323846 / 4.0;
        const QPointF way(std::cos(angle), std::sin(angle));
        // Its middle beyond the ring by half its extent that way.
        const double half = std::abs(way.x()) * callout.size.width() / 2.0 +
                            std::abs(way.y()) * callout.size.height() / 2.0;
        const QRectF box = centredAt(callout.anchor + way * (kRings[ring] + half), callout.size);
        const double turn = 1.0 - (way.x() * out.x() + way.y() * out.y()); // 0 away, 2 towards
        const double score = 20.0 * collides(box) + 20.0 * outside(box, inside) + 40.0 * turn +
                             60.0 * static_cast<double>(ring);
        if (score < bestScore) {
          bestScore = score;
          best = box;
        }
      }
    }
    best = pushedInside(best, inside);
    kept.insert(callout.key, best.center() - callout.anchor);
    placed.push_back(best);
  }
  return placed;
}

double distanceToSegment(const QPointF& at, const QPointF& a, const QPointF& b) {
  const QPointF ab = b - a;
  const double squared = ab.x() * ab.x() + ab.y() * ab.y();
  double t = 0.0;
  if (squared > 0.0) {
    const QPointF ap = at - a;
    t = std::clamp((ap.x() * ab.x() + ap.y() * ab.y()) / squared, 0.0, 1.0);
  }
  const QPointF nearest = a + ab * t;
  return std::hypot(at.x() - nearest.x(), at.y() - nearest.y());
}

bool measureOtherUnitSetting() {
  const QSettings settings;
  return settings.value(QStringLiteral("measure/show_other_unit"), false).toBool();
}

void setMeasureOtherUnitSetting(bool shown) {
  QSettings settings;
  settings.setValue(QStringLiteral("measure/show_other_unit"), shown);
}

CalloutRowsLayout layoutCalloutRows(const std::vector<MeasureReadoutRow>& rows, const QFont& font, double room,
                                    double pad, double rowGap) {
  CalloutRowsLayout laid;
  const QFontMetricsF metrics(font);
  laid.line = metrics.height() + 2.0 * pad;
  double plain = 0.0; // the widest value as plain text: the stacked field
  std::vector<AlignedWidths> values;
  for (const MeasureReadoutRow& row : rows) {
    laid.tagWidth = std::max(laid.tagWidth, metrics.horizontalAdvance(row.name) + 2.0 * pad);
    plain = std::max(plain, metrics.horizontalAdvance(row.value) + 2.0 * pad);
    values.push_back(measureAlignedValue(row.value, font));
  }
  laid.block = layoutAlignedBlock(values, metrics.horizontalAdvance(QLatin1Char(' ')));
  laid.valueWidth = laid.block.width + 2.0 * pad;
  const int count = static_cast<int>(rows.size());
  const double gaps = rowGap * std::max(0, count - 1);
  laid.size = QSizeF(laid.tagWidth + laid.valueWidth, count * laid.line + gaps);
  if (laid.size.width() > room) {
    laid.stacked = true;
    laid.valueWidth = plain;
    laid.size = QSizeF(std::max(laid.tagWidth, plain), 2.0 * count * laid.line + gaps);
  }
  return laid;
}

} // namespace mitcad
