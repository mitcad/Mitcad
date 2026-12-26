// SPDX-License-Identifier: MIT
// A drawing sketch's plane on the sheet (mitcad#5845, SketchSheetMap.hpp).
#include "SketchSheetMap.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::drawings {
namespace {

constexpr double kRadiansPerDegree = 3.14159265358979323846 / 180.0;

QPointF turnedBy(const QPointF& p, double degrees) {
  if (degrees == 0.0) {
    return p;
  }
  const double s = std::sin(degrees * kRadiansPerDegree);
  const double c = std::cos(degrees * kRadiansPerDegree);
  return {c * p.x() - s * p.y(), s * p.x() + c * p.y()};
}

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// A place on a band's side is shown, whatever turning a sketch point into
// its view's coordinates rounds, mm (as the model's `drawing_sketch`).
constexpr double kOnSide = 1e-6;

double along(const QPointF& p, int axis) { return axis == 0 ? p.x() : p.y(); }

} // namespace

SketchSheetMap SketchSheetMap::fromJson(const QJsonObject& map) {
  SketchSheetMap read;
  read.scale = map.value(QStringLiteral("scale")).toDouble(1.0);
  if (!(read.scale > 0.0) || !std::isfinite(read.scale)) {
    read.scale = 1.0;
  }
  read.anchor = pointOf(map.value(QStringLiteral("anchor")));
  read.place = pointOf(map.value(QStringLiteral("place")));
  read.turn = map.value(QStringLiteral("turn")).toDouble(0.0);
  if (!std::isfinite(read.turn)) {
    read.turn = 0.0;
  }
  const QJsonArray breaks = map.value(QStringLiteral("breaks")).toArray();
  for (const QJsonValue& value : breaks) {
    const QJsonObject o = value.toObject();
    Break band;
    band.axis = o.value(QStringLiteral("axis")).toInt() == 1 ? 1 : 0;
    band.from = o.value(QStringLiteral("from")).toDouble();
    band.to = o.value(QStringLiteral("to")).toDouble();
    band.gap = std::max(0.0, o.value(QStringLiteral("gap")).toDouble());
    if (band.to > band.from) {
      read.breaks.push_back(band);
    }
  }
  std::sort(read.breaks.begin(), read.breaks.end(),
            [](const Break& a, const Break& b) { return a.from < b.from; });
  return read;
}

double SketchSheetMap::closed(int axis, double v) const {
  double out = v;
  for (const Break& b : breaks) {
    if (b.axis != axis) {
      continue;
    }
    const double length = b.to - b.from;
    const double left = b.gap / scale;
    if (v >= b.to) {
      out -= length - left;
    } else if (v > b.from) {
      out -= (v - b.from) * (1.0 - left / length);
    }
  }
  return out;
}

double SketchSheetMap::opened(int axis, double v) const {
  double shift = 0.0;
  for (const Break& b : breaks) {
    if (b.axis != axis) {
      continue;
    }
    const double length = b.to - b.from;
    const double left = b.gap / scale;
    // Where the band starts and ends with the breaks before it closed.
    const double start = b.from - shift;
    if (v <= start) {
      break;
    }
    if (v < start + left) {
      return b.from + (v - start) * (length / left);
    }
    shift += length - left;
  }
  return v + shift;
}

QPointF SketchSheetMap::toSheet(const QPointF& sketch) const {
  const QPointF view = turnedBy(sketch, turn);
  if (breaks.empty()) {
    return place + (view - anchor) * scale;
  }
  return place + QPointF(closed(0, view.x()) - closed(0, anchor.x()), closed(1, view.y()) - closed(1, anchor.y())) *
                     scale;
}

QPointF SketchSheetMap::toSketch(const QPointF& sheet) const {
  const QPointF moved = (sheet - place) / scale;
  if (breaks.empty()) {
    return turnedBy(moved + anchor, -turn);
  }
  return turnedBy(QPointF(opened(0, moved.x() + closed(0, anchor.x())), opened(1, moved.y() + closed(1, anchor.y()))),
                  -turn);
}

QPointF SketchSheetMap::alongSheet(const QPointF& sketch) const { return turnedBy(sketch, turn) * scale; }

bool SketchSheetMap::leavesOut(const QPointF& sketch) const {
  if (breaks.empty()) {
    return false;
  }
  const QPointF view = turnedBy(sketch, turn);
  return std::any_of(breaks.begin(), breaks.end(), [&view](const Break& b) {
    const double v = along(view, b.axis);
    return v > b.from + kOnSide && v < b.to - kOnSide;
  });
}

std::vector<std::pair<double, double>> SketchSheetMap::shownParts(const QPointF& from, const QPointF& to) const {
  std::vector<std::pair<double, double>> parts{{0.0, 1.0}};
  if (breaks.empty()) {
    return parts;
  }
  const QPointF a = turnedBy(from, turn);
  const QPointF b = turnedBy(to, turn);
  for (const Break& band : breaks) {
    const double start = along(a, band.axis);
    const double run = along(b, band.axis) - start;
    // Where the piece is inside the band.
    double enters = 0.0;
    double leaves = 1.0;
    if (std::abs(run) <= kOnSide) {
      if (start <= band.from + kOnSide || start >= band.to - kOnSide) {
        continue;
      }
    } else {
      enters = (band.from - start) / run;
      leaves = (band.to - start) / run;
      if (enters > leaves) {
        std::swap(enters, leaves);
      }
    }
    std::vector<std::pair<double, double>> left;
    for (const auto& [low, high] : parts) {
      if (leaves <= low || enters >= high) {
        left.emplace_back(low, high);
        continue;
      }
      if (enters > low) {
        left.emplace_back(low, enters);
      }
      if (leaves < high) {
        left.emplace_back(leaves, high);
      }
    }
    parts = std::move(left);
  }
  return parts;
}

QString SketchSheetMap::describe() const {
  QString text = QStringLiteral("scale %1, turn %2, anchor %3,%4, place %5,%6")
      .arg(scale, 0, 'g', 6)
      .arg(turn, 0, 'g', 6)
      .arg(anchor.x(), 0, 'f', 3)
      .arg(anchor.y(), 0, 'f', 3)
      .arg(place.x(), 0, 'f', 3)
      .arg(place.y(), 0, 'f', 3);
  for (const Break& b : breaks) {
    text += QStringLiteral(", broken %1 %2 to %3 (gap %4)")
                .arg(b.axis == 0 ? QStringLiteral("x") : QStringLiteral("y"))
                .arg(b.from, 0, 'f', 3)
                .arg(b.to, 0, 'f', 3)
                .arg(b.gap, 0, 'g', 6);
  }
  return text;
}

bool SketchSheetMap::operator==(const SketchSheetMap& other) const {
  return scale == other.scale && anchor == other.anchor && place == other.place && turn == other.turn &&
         breaks == other.breaks;
}

} // namespace mitcad::drawings
