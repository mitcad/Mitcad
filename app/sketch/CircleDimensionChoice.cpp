// SPDX-License-Identifier: MIT
#include "CircleDimensionChoice.hpp"

#include <cmath>
#include <optional>

#include <QJsonValue>
#include <QString>

#include "SketchGeometry.hpp"
#include "SketchModel.hpp"

namespace mitcad::sketch {

namespace {

constexpr double kHalfTurn = 3.14159265358979323846;
// The sketch's default tolerances, as Auto Constrain starts with them
// (core/sketch/src/auto_constrain.rs, DEFAULT_ANGLE_TOLERANCE and
// DEFAULT_LENGTH_TOLERANCE): 0.5 degrees and 0.01 mm.
constexpr double kAngleTolerance = 0.5 * kHalfTurn / 180.0;
constexpr double kLengthTolerance = 0.01;

// One end of a curve: its point and where it is.
struct End {
  QString point;
  V2 at;
  V2 direction; // of travel along the curve there
};

// The end of the open curve `c` at `end` (the same point, or within the
// length tolerance); none when neither end is there.
std::optional<End> endAt(const CurveData& c, const End& end) {
  if (c.curve.isClosed()) {
    return std::nullopt;
  }
  const V2 start = c.curve.startPoint();
  const V2 last = c.curve.endPoint();
  const bool atStart = (!c.start.isEmpty() && c.start == end.point) || dist(start, end.at) <= kLengthTolerance;
  const bool atEnd = (!c.end.isEmpty() && c.end == end.point) || dist(last, end.at) <= kLengthTolerance;
  if (atStart) {
    return End{c.start, start, c.curve.tangent(c.curve.t0())};
  }
  if (atEnd) {
    return End{c.end, last, c.curve.tangent(c.curve.t1())};
  }
  return std::nullopt;
}

// Whether a tangent or smooth constraint holds `arc` and `other` tangent
// where they join at `end` (an `at` point, when it names one, is that
// joint).
bool constrainedTangent(const std::vector<ConstraintData>& constraints, const QString& arc, const QString& other,
                        const End& arcEnd, const End& otherEnd) {
  for (const ConstraintData& k : constraints) {
    if (!k.active || (k.type != QStringLiteral("tangent") && k.type != QStringLiteral("smooth"))) {
      continue;
    }
    if (!k.refs.contains(arc) || !k.refs.contains(other)) {
      continue;
    }
    const QString at = k.json.value(QStringLiteral("at")).toString();
    if (at.isEmpty() || at == arcEnd.point || at == otherEnd.point) {
      return true;
    }
  }
  return false;
}

// Whether two directions lie on one line within the angle tolerance.
bool parallel(const V2& a, const V2& b) {
  if (norm(a) <= 0.0 || norm(b) <= 0.0) {
    return false;
  }
  return std::abs(cross(unit(a), unit(b))) <= std::sin(kAngleTolerance);
}

// Whether another curve of `curves` joins `arc` tangentially at `end`.
bool joinedTangent(const CurveData& arc, const End& end, const std::vector<CurveData>& curves,
                   const std::vector<ConstraintData>& constraints) {
  for (const CurveData& other : curves) {
    if (other.id == arc.id || !other.axis.isEmpty()) {
      continue;
    }
    const auto otherEnd = endAt(other, end);
    if (!otherEnd) {
      continue;
    }
    if (constrainedTangent(constraints, arc.id, other.id, end, *otherEnd) ||
        parallel(end.direction, otherEnd->direction)) {
      return true;
    }
  }
  return false;
}

} // namespace

bool circleDimensionIsDiameter(CircleDimension choice, bool arc, bool slotEnd) {
  switch (choice) {
  case CircleDimension::Radius:
    return false;
  case CircleDimension::Diameter:
    return true;
  case CircleDimension::Auto:
    break;
  }
  return !arc || slotEnd;
}

bool isSlotEnd(const CurveData& arc, const std::vector<CurveData>& curves,
               const std::vector<ConstraintData>& constraints) {
  if (!arc.isArc() || arc.curve.type != Curve2::Type::Arc || !(arc.curve.radius > 0.0)) {
    return false;
  }
  if (std::abs(sweep(arc.curve.start, arc.curve.end) - kHalfTurn) > kAngleTolerance) {
    return false;
  }
  const End first{arc.start, arc.curve.startPoint(), arc.curve.tangent(arc.curve.t0())};
  const End last{arc.end, arc.curve.endPoint(), arc.curve.tangent(arc.curve.t1())};
  return joinedTangent(arc, first, curves, constraints) && joinedTangent(arc, last, curves, constraints);
}

} // namespace mitcad::sketch
