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
// places tried in turn; a place keeps this far inside the view. The
// outer rings (mitcad#5664) are the room beside a body the anchor lies on.
constexpr double kRings[] = {28.0, 56.0, 96.0, 150.0, 220.0, 300.0};
constexpr double kViewMargin = 4.0;
// What a pixel of a callout over a body costs against one over another
// callout, a control or out of the view (20): off the bodies first, but
// over a body rather than over another callout (mitcad#5664).
constexpr double kBodyWeight = 1.0;
// What touching a body costs besides that area: as much as going two rings
// farther out. By the area alone a callout cut a body's corner by a pixel
// where the next ring was free (mitcad#7613).
constexpr double kBodyTouch = 120.0;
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

// A callout of one row, keyed `key`, on a leader to the middle of the dashed
// segment from `p` to `q`; the middle of coincident points is the one point.
void addSegmentCallout(MeasureReadout& readout, const QString& key, const gp_Pnt& p, const gp_Pnt& q,
                       const MeasureReadoutRow& row) {
  MeasureCallout callout;
  callout.key = key;
  callout.anchor = middle(p, q);
  callout.rows.push_back(row);
  readout.callouts.push_back(callout);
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

// Around another callout's anchor (mitcad#5663): its dot with room to see
// it, pixels from its centre.
constexpr double kAnchorClear = 4.0;
// A leader through a box counts as an overlap this wide along the length
// it runs inside it, pixels.
constexpr double kLeaderWidth = 6.0;
// Two leaders that cross or touch count as this much overlap, square
// pixels: less than a box over a box, more than any detour.
constexpr double kLeadersMeet = 50.0;

QRectF anchorArea(const QPointF& at) {
  return QRectF(at.x() - kAnchorClear, at.y() - kAnchorClear, 2.0 * kAnchorClear, 2.0 * kAnchorClear);
}

QRectF grown(const QRectF& box) {
  return box.adjusted(-kBoxGap, -kBoxGap, kBoxGap, kBoxGap);
}

// The length of the segment `a`–`b` inside `box` (clipped to it).
double lengthInside(const QPointF& a, const QPointF& b, const QRectF& box) {
  const QPointF d = b - a;
  const double p[4] = {-d.x(), d.x(), -d.y(), d.y()};
  const double q[4] = {a.x() - box.left(), box.right() - a.x(), a.y() - box.top(), box.bottom() - a.y()};
  double t0 = 0.0;
  double t1 = 1.0;
  for (int i = 0; i < 4; ++i) {
    if (std::abs(p[i]) < 1e-12) {
      if (q[i] < 0.0) {
        return 0.0; // parallel to this side and outside it
      }
      continue;
    }
    const double t = q[i] / p[i];
    if (p[i] < 0.0) {
      t0 = std::max(t0, t);
    } else {
      t1 = std::min(t1, t);
    }
  }
  return t1 > t0 ? (t1 - t0) * std::hypot(d.x(), d.y()) : 0.0;
}

double crossProduct(const QPointF& a, const QPointF& b) {
  return a.x() * b.y() - a.y() * b.x();
}

// Whether the segments `a`–`b` and `c`–`d` cross or come closer than
// `gap` to each other.
bool segmentsMeet(const QPointF& a, const QPointF& b, const QPointF& c, const QPointF& d, double gap) {
  const double d1 = crossProduct(b - a, c - a);
  const double d2 = crossProduct(b - a, d - a);
  const double d3 = crossProduct(d - c, a - c);
  const double d4 = crossProduct(d - c, b - c);
  if (((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))) {
    return true;
  }
  const double nearest = std::min(std::min(distanceToSegment(a, c, d), distanceToSegment(b, c, d)),
                                  std::min(distanceToSegment(c, a, b), distanceToSegment(d, a, b)));
  return nearest < gap;
}

} // namespace

QPointF calloutLeaderEnd(const QPointF& anchor, const QRectF& box) {
  return QPointF(std::clamp(anchor.x(), box.left(), box.right()), std::clamp(anchor.y(), box.top(), box.bottom()));
}

std::vector<std::size_t> calloutsInTheWay(const std::vector<CalloutBox>& boxes, const std::vector<QRectF>& placed) {
  std::vector<std::size_t> inTheWay;
  const std::size_t count = std::min(boxes.size(), placed.size());
  for (std::size_t i = 0; i < count; ++i) {
    for (std::size_t j = 0; j < count; ++j) {
      if (i == j) {
        continue;
      }
      const QPointF& anchor = boxes[j].anchor;
      const QPointF end = calloutLeaderEnd(anchor, placed[j]);
      if (placed[i].intersects(anchorArea(anchor)) || lengthInside(anchor, end, placed[i]) > 0.0) {
        inTheWay.push_back(i);
        break;
      }
    }
  }
  return inTheWay;
}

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
  readout.from = p;
  readout.to = q;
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
  addSegmentCallout(readout, QStringLiteral("axis"), p, q, axis);
}

std::optional<MeasureAlong> measureAlong(const gp_Pnt& p, const gp_Pnt& q, const gp_Vec& direction,
                                         const LengthFormat& unit) {
  const double length = direction.Magnitude();
  if (!std::isfinite(length) || length < 1e-12) {
    return std::nullopt;
  }
  MeasureAlong along;
  along.direction = direction / length;
  const double component = gp_Vec(p, q).Dot(along.direction);
  if (!std::isfinite(component)) {
    return std::nullopt;
  }
  along.millimetres = std::abs(component);
  along.value = componentLengthInUnit(along.millimetres, unit, kComponentTolerance);
  along.foot = p.Translated(along.direction * component);
  along.retained = along.millimetres >= kComponentTolerance;
  return along;
}

void addAlongReadout(MeasureReadout& readout, const gp_Pnt& p, const gp_Pnt& foot, const MeasureReadoutRow& along) {
  addSegmentCallout(readout, QStringLiteral("along"), p, foot, along);
}

std::vector<QRectF> placeCallouts(const std::vector<CalloutBox>& boxes, const QRectF& view, const QPointF& away,
                                  QHash<QString, QPointF>& kept, const QHash<QString, QPointF>& dragged,
                                  const std::vector<QRectF>& keepClear, const std::vector<QPolygonF>& bodies) {
  const QRectF inside = view.adjusted(kViewMargin, kViewMargin, -kViewMargin, -kViewMargin);
  // Over the shown bodies (mitcad#5664): what the area it hides of them costs,
  // and that it touches one at all (mitcad#7613).
  const auto overBodies = [&bodies](const QRectF& box) {
    double sum = 0.0;
    for (const QPolygonF& body : bodies) {
      sum += areaOver(box, body);
    }
    return sum > 0.0 ? kBodyTouch + kBodyWeight * sum : 0.0;
  };
  std::vector<QRectF> placed;
  placed.reserve(boxes.size());
  // Over another callout or one of the view's controls (mitcad#5504): the
  // area they share, with the gap of boxes that touch. Over another
  // callout's anchor, across its leader, its own leader through another
  // callout or across another's leader (mitcad#5663: the Minimum
  // distance's callout over the Axis distance's anchor, which hid it, and
  // the Axis distance's leader through it): as much again, so that every
  // anchor and leader stays in sight.
  const auto collides = [&placed, &keepClear, &boxes](const QRectF& box, std::size_t index) {
    const QPointF& anchor = boxes[index].anchor;
    const QPointF end = calloutLeaderEnd(anchor, box);
    const QRectF around = grown(box);
    double sum = 0.0;
    for (std::size_t k = 0; k < placed.size(); ++k) {
      const QRectF& other = placed[k];
      sum += overlap(box, other);
      const QPointF& otherAnchor = boxes[k].anchor;
      const QPointF otherEnd = calloutLeaderEnd(otherAnchor, other);
      sum += kLeaderWidth * lengthInside(otherAnchor, otherEnd, around);
      sum += kLeaderWidth * lengthInside(anchor, end, grown(other));
      // Leaders from one place (coincident anchors) only meet there.
      const QPointF apart = anchor - otherAnchor;
      if (std::hypot(apart.x(), apart.y()) > 2.0 * kBoxGap &&
          segmentsMeet(anchor, end, otherAnchor, otherEnd, kBoxGap)) {
        sum += kLeadersMeet;
      }
    }
    for (std::size_t k = 0; k < boxes.size(); ++k) {
      if (k != index) {
        sum += overlap(box, anchorArea(boxes[k].anchor));
      }
    }
    for (const QRectF& control : keepClear) {
      sum += overlap(box, control);
    }
    return sum;
  };
  for (std::size_t index = 0; index < boxes.size(); ++index) {
    const CalloutBox& callout = boxes[index];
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
      if (outside(box, inside) <= 0.0 && collides(box, index) <= 0.0) {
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
        const double score = 20.0 * collides(box, index) + 20.0 * outside(box, inside) + 40.0 * turn +
                             60.0 * static_cast<double>(ring) + overBodies(box);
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

QPolygonF screenOutline(std::vector<QPointF> points) {
  points.erase(std::remove_if(points.begin(), points.end(),
                              [](const QPointF& p) { return !std::isfinite(p.x()) || !std::isfinite(p.y()); }),
               points.end());
  std::sort(points.begin(), points.end(), [](const QPointF& a, const QPointF& b) {
    return a.x() < b.x() || (a.x() == b.x() && a.y() < b.y());
  });
  points.erase(std::unique(points.begin(), points.end(),
                           [](const QPointF& a, const QPointF& b) { return a.x() == b.x() && a.y() == b.y(); }),
               points.end());
  if (points.size() < 3) {
    return QPolygonF(QList<QPointF>(points.begin(), points.end()));
  }
  // The monotone chain: the lower hull left to right, the upper right to
  // left, each turning one way only.
  const auto cross = [](const QPointF& o, const QPointF& a, const QPointF& b) {
    return (a.x() - o.x()) * (b.y() - o.y()) - (a.y() - o.y()) * (b.x() - o.x());
  };
  std::vector<QPointF> hull(2 * points.size());
  std::size_t k = 0;
  for (const QPointF& p : points) {
    while (k >= 2 && cross(hull[k - 2], hull[k - 1], p) <= 0.0) {
      --k;
    }
    hull[k++] = p;
  }
  const std::size_t lower = k + 1;
  for (std::size_t i = points.size() - 1; i > 0; --i) {
    const QPointF& p = points[i - 1];
    while (k >= lower && cross(hull[k - 2], hull[k - 1], p) <= 0.0) {
      --k;
    }
    hull[k++] = p;
  }
  hull.resize(k - 1); // the last is the first again
  if (hull.size() < 3) {
    // All on one line: its two ends.
    return QPolygonF(QList<QPointF>{points.front(), points.back()});
  }
  return QPolygonF(QList<QPointF>(hull.begin(), hull.end()));
}

double areaOver(const QRectF& box, const QPolygonF& outline) {
  if (outline.size() < 3 || box.isEmpty() || !box.intersects(outline.boundingRect())) {
    return 0.0;
  }
  // The outline cut by each side of the box in turn (Sutherland and
  // Hodgman); what is left lies inside the box.
  std::vector<QPointF> polygon(outline.cbegin(), outline.cend());
  for (int side = 0; side < 4 && polygon.size() >= 3; ++side) {
    // How far inside this side a point is.
    const auto in = [&box, side](const QPointF& p) {
      if (side == 0) {
        return p.x() - box.left();
      }
      if (side == 1) {
        return box.right() - p.x();
      }
      if (side == 2) {
        return p.y() - box.top();
      }
      return box.bottom() - p.y();
    };
    std::vector<QPointF> cut;
    cut.reserve(polygon.size() + 4);
    for (std::size_t i = 0; i < polygon.size(); ++i) {
      const QPointF& a = polygon[i];
      const QPointF& b = polygon[(i + 1) % polygon.size()];
      const double da = in(a);
      const double db = in(b);
      if (da >= 0.0) {
        cut.push_back(a);
      }
      if ((da >= 0.0) != (db >= 0.0)) {
        cut.push_back(a + (b - a) * (da / (da - db)));
      }
    }
    polygon.swap(cut);
  }
  if (polygon.size() < 3) {
    return 0.0;
  }
  double twice = 0.0;
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const QPointF& a = polygon[i];
    const QPointF& b = polygon[(i + 1) % polygon.size()];
    twice += a.x() * b.y() - b.x() * a.y();
  }
  return std::abs(twice) / 2.0;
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
