// SPDX-License-Identifier: MIT
#include "SketchSnap.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QRegularExpression>
#include <QStringList>

namespace mitcad::sketch {
namespace {

// Screen distances, logical pixels.
constexpr double kPointPixels = 10.0;
constexpr double kSpecialPixels = 8.0; // midpoints, quadrants, intersections
constexpr double kCurvePixels = 6.0;
// Curves this near the cursor are tried for intersections.
constexpr double kNearPixels = 40.0;
// Body geometry is this much further than it is, so that the sketch's own
// geometry wins ties (mitcad#258).
constexpr double kBodyTiePixels = 1.0;
// The curves where the plane cuts a body a little further still
// (mitcad#2324): a body edge or vertex at the same place (a sketch on a
// face, whose boundary is also the face's section) wins, and so does the
// centre of a body's circular edge over its section's (a cylinder cut
// parallel to its cap).
constexpr double kSectionTiePixels = 1.5;
// So are the sketch's axes (mitcad#948): a sketch curve along an axis wins.
constexpr double kAxisTiePixels = 1.0;
// And the acquired lines' extensions and where they meet (mitcad#2035):
// the sketch's own points, curves and intersections win, as over the axes.
constexpr double kExtensionTiePixels = kAxisTiePixels;
// And the guides level and plumb with the acquired points (mitcad#4282) a
// little further still: the extensions and the axes win ties too.
constexpr double kAlignTiePixels = 1.5;
// A control polygon segment (mitcad#6573) within half a pixel of a curve
// of the sketch lies on it (a Degree 1 spline, a line drawn along the
// segment): the curve wins, as in the constraint tools' picks
// (SketchController::segmentOr); the axes and the bodies give way to it.
constexpr double kSegmentTiePixels = 0.5;

double screenDistance(const QPointF& a, const QPointF& b) { return std::hypot(a.x() - b.x(), a.y() - b.y()); }

// The model's curve `id`, looked up here: test_app links SketchSnap.cpp
// without SketchModel.cpp (SketchModel::curve).
const CurveData* curveOf(const SketchModel& model, const QString& id) {
  for (const CurveData& c : model.curves) {
    if (c.id == id) {
      return &c;
    }
  }
  return nullptr;
}

// Whether `p` on the endless line of the line `c` lies beyond its ends.
bool beyondEnds(const CurveData& c, const V2& p) {
  double t = 0.0;
  lineFoot(c.curve, p, &t);
  constexpr double e = 1e-9;
  return t < -e || t > 1.0 + e;
}

// The line or arc whose midpoint `id` names (`c4:mid`, mitcad#5755), else
// null: another id, a curve the sketch no longer has, a curve of another
// kind or an axis.
const CurveData* alignMidpointCurve(const SketchModel& model, const QString& id) {
  static const QString suffix = QStringLiteral(":mid");
  if (!id.endsWith(suffix)) {
    return nullptr;
  }
  const CurveData* c = curveOf(model, id.left(id.size() - suffix.size()));
  return c != nullptr && (c->isLine() || c->isArc()) && c->axis.isEmpty() ? c : nullptr;
}

// Where an acquired point (mitcad#4282) is: a point of the model, the
// origin by its pick when the sketch has no point there, or the midpoint
// of a line or an arc by its midpoint id (mitcad#5755), where the curve
// has it now. None for a source the sketch no longer has.
std::optional<V2> alignAnchor(const SketchModel& model, const QString& id) {
  if (id == originPick()) {
    return V2{};
  }
  for (const PointData& p : model.points) {
    if (p.id == id && p.axis.isEmpty()) {
      return p.at;
    }
  }
  if (const CurveData* c = alignMidpointCurve(model, id)) {
    return c->curve.middle();
  }
  return std::nullopt;
}

// What a snap is level or plumb with, for describe(): "level with p3",
// "plumb with p4", "level with p3 and plumb with p4".
QString alignmentText(const Snap& s) {
  QStringList parts;
  if (!s.level.isEmpty()) {
    parts << QStringLiteral("level with %1").arg(s.level);
  }
  if (!s.plumb.isEmpty()) {
    parts << QStringLiteral("plumb with %1").arg(s.plumb);
  }
  return parts.join(QStringLiteral(" and "));
}

// What the sketch's point `id` at `at` is to the object snaps (snapRuns()).
bool pointRuns(const SketchModel& model, const QString& id, const V2& at, const QSet<QString>& off) {
  if (off.isEmpty()) {
    return true;
  }
  bool end = false;
  bool center = false;
  for (const CurveData& c : model.curves) {
    const bool ends = !id.isEmpty() && (c.start == id || c.end == id);
    end = end || ends;
    center = center || (!id.isEmpty() && c.center == id && !ends);
  }
  const bool origin = norm(at) < 1e-9;
  const auto runs = [&off](const char* kind) { return !off.contains(QLatin1String(kind)); };
  return (end && runs("endpoint")) || (center && runs("center")) || (origin && runs("origin")) ||
         (!end && !center && !origin && runs("node"));
}

struct Candidate {
  const SketchModel* model = nullptr;
  const QSet<QString>* off = nullptr; // SnapSettings::off
  int rank = std::numeric_limits<int>::max(); // lower wins
  double distance = std::numeric_limits<double>::max();
  Snap snap;

  void offer(int r, double d, const Snap& s) {
    if ((r < rank || (r == rank && d < distance)) && snapRuns(*model, s, *off)) {
      rank = r;
      distance = d;
      snap = s;
    }
  }
};

} // namespace

QString trackPick() { return QStringLiteral("track"); }

bool snapRuns(const SketchModel& model, const Snap& snap, const QSet<QString>& off) {
  if (off.isEmpty()) {
    return true;
  }
  const auto runs = [&off](const char* kind) { return !off.contains(QLatin1String(kind)); };
  switch (snap.kind) {
  case Snap::Kind::Point:
  case Snap::Kind::Center:
    return pointRuns(model, snap.point, snap.at, off);
  case Snap::Kind::Origin:
    return runs("origin");
  case Snap::Kind::Midpoint:
  case Snap::Kind::BodyMidpoint:
    return runs("midpoint");
  case Snap::Kind::Quadrant:
    return runs("quadrant");
  case Snap::Kind::Intersection:
    return runs("intersection") && (!snap.onExtension() || runs("extension"));
  case Snap::Kind::OnCurve:
    return runs(snap.extended ? "extension" : "nearest");
  case Snap::Kind::BodyVertex:
  case Snap::Kind::BodySectionVertex:
    return runs("endpoint");
  case Snap::Kind::BodyEdgeCenter:
  case Snap::Kind::BodySectionCenter:
    return runs("center");
  case Snap::Kind::BodyOnEdge:
  case Snap::Kind::BodySection:
    return runs("nearest");
  case Snap::Kind::None:
  case Snap::Kind::Grid:
  case Snap::Kind::Aligned:
  case Snap::Kind::Placed:
    break;
  }
  return true;
}

QString Snap::describe() const {
  switch (kind) {
  case Kind::None:
    return QStringLiteral("free");
  case Kind::Grid:
    return QStringLiteral("grid");
  case Kind::Point:
    return QStringLiteral("point %1").arg(point);
  case Kind::Center:
    return QStringLiteral("center %1").arg(point);
  case Kind::Origin:
    return QStringLiteral("origin");
  case Kind::Midpoint:
    return QStringLiteral("midpoint of %1").arg(curve);
  case Kind::Quadrant:
    return QStringLiteral("quadrant of %1").arg(curve);
  case Kind::Intersection:
    if (extended && extended2) {
      return QStringLiteral("where two line extensions meet (%1, %2)").arg(curve, curve2);
    }
    if (extended) {
      return QStringLiteral("where the extension of a line meets a curve (%1, %2)").arg(curve, curve2);
    }
    return QStringLiteral("intersection of %1 and %2").arg(curve, curve2);
  case Kind::OnCurve:
    if (extended) {
      return QStringLiteral("on the extension of a line (%1)").arg(curve);
    }
    if (!axis.isEmpty()) {
      return QStringLiteral("on the %1 axis (%2)").arg(axis, curve);
    }
    if (aligned()) {
      return QStringLiteral("on %1, %2").arg(curve, alignmentText(*this));
    }
    return QStringLiteral("on %1").arg(curve);
  case Kind::BodyVertex:
    return QStringLiteral("body vertex %1").arg(bodyItem.source);
  case Kind::BodyMidpoint:
    return QStringLiteral("midpoint of body edge %1").arg(bodyItem.source);
  case Kind::BodyOnEdge:
    return QStringLiteral("on body edge %1").arg(bodyItem.source);
  case Kind::BodyEdgeCenter:
    return QStringLiteral("center of body edge %1").arg(bodyItem.source);
  case Kind::BodySection:
    return QStringLiteral("on the section of body face %1").arg(bodyItem.source);
  case Kind::BodySectionVertex:
    return QStringLiteral("end of the section of body face %1").arg(bodyItem.source);
  case Kind::BodySectionCenter:
    return QStringLiteral("center of the section of body face %1").arg(bodyItem.source);
  case Kind::Aligned:
    return alignmentText(*this);
  case Kind::Placed:
    return QStringLiteral("placed");
  }
  return QString();
}

Snap snap(const SnapSettings& settings, const V2& raw, const QPointF& screen) {
  const SketchModel& model = *settings.model;
  const auto& toScreen = settings.toScreen;
  Candidate best;
  best.model = &model;
  best.off = &settings.off;
  // Whether a point of the sketch lies at `hit` and takes the snap there:
  // not one whose own object snaps do not run (mitcad#8194).
  const auto pointWins = [&](const V2& hit) {
    return std::any_of(model.points.begin(), model.points.end(), [&](const PointData& p) {
      return dist(p.at, hit) < 1e-6 && (!p.axis.isEmpty() || pointRuns(model, p.id, p.at, settings.off));
    });
  };

  // Points: line ends, centres, free points.
  bool originPoint = false;
  for (const PointData& p : model.points) {
    if (settings.skipPoints.contains(p.id) || !p.axis.isEmpty()) {
      continue;
    }
    if (p.fixed && norm(p.at) < 1e-9) {
      originPoint = true;
    }
    const double d = screenDistance(toScreen(p.at), screen);
    if (d > kPointPixels) {
      continue;
    }
    Snap s;
    s.kind = Snap::Kind::Point;
    s.at = p.at;
    s.point = p.id;
    for (const CurveData& c : model.curves) {
      if (c.center == p.id && c.start != p.id) {
        s.kind = Snap::Kind::Center;
        s.curve = c.id;
        break;
      }
    }
    if (s.kind == Snap::Kind::Center && settings.off.contains(QStringLiteral("center"))) {
      s.kind = Snap::Kind::Point; // what else it is (mitcad#8194)
      s.curve.clear();
    }
    // A projected point (mitcad#3182): what is drawn from it gets a point
    // of its own held on it (Convert to Unlinked Sketch Geometry's test of
    // projected geometry).
    s.projected = model.convertible(p.id);
    best.offer(0, d, s);
  }
  if (!originPoint) {
    const double d = screenDistance(toScreen(V2{}), screen);
    if (d <= kPointPixels) {
      Snap s;
      s.kind = Snap::Kind::Origin;
      best.offer(0, d, s);
    }
  }

  // Midpoints, quadrants, curves near the cursor.
  std::vector<const CurveData*> nearby;
  for (const CurveData& c : model.curves) {
    if (settings.skipCurves.contains(c.id) || !c.axis.isEmpty()) {
      continue;
    }
    const V2 onCurve = c.curve.nearest(raw);
    const double d = screenDistance(toScreen(onCurve), screen);
    if (d <= kNearPixels) {
      nearby.push_back(&c);
    }
    if (c.isLine() || c.isArc()) {
      const V2 middle = c.curve.middle();
      const double dm = screenDistance(toScreen(middle), screen);
      if (dm <= kSpecialPixels) {
        Snap s;
        s.kind = Snap::Kind::Midpoint;
        s.at = middle;
        s.curve = c.id;
        best.offer(1, dm, s);
      }
    }
    if (c.isCircular() || c.isEllipse()) {
      for (int q = 0; q < 4; ++q) {
        const double t = q * kPi / 2.0;
        if (!c.curve.contains(t) && !c.curve.contains(t + kTwoPi)) {
          continue;
        }
        const V2 at = c.curve.at(t);
        const double dq = screenDistance(toScreen(at), screen);
        if (dq <= kSpecialPixels) {
          Snap s;
          s.kind = Snap::Kind::Quadrant;
          s.at = at;
          s.curve = c.id;
          best.offer(1, dq, s);
        }
      }
    }
    if (d <= kCurvePixels) {
      Snap s;
      s.kind = Snap::Kind::OnCurve;
      s.at = onCurve;
      s.curve = c.id;
      best.offer(2, d, s);
    }
    // A Control Point Spline's control polygon segments (mitcad#6573, GitHub
    // mitcad/Mitcad#1920), as lines: their middles and along them. Not one
    // that moves with what the snap leaves out.
    for (const SketchModel::SegmentPick& segment : model.editableSegments(c)) {
      const QString id = SketchModel::segmentId(segment.curve, segment.a, segment.b);
      if (settings.skipCurves.contains(id) || settings.skipPoints.contains(segment.a) ||
          settings.skipPoints.contains(segment.b)) {
        continue;
      }
      const Curve2 span = Curve2::line(segment.from, segment.to);
      Snap s;
      s.curve = id;
      s.segment = true;
      s.at = span.middle();
      const double dm = screenDistance(toScreen(s.at), screen);
      if (dm <= kSpecialPixels) {
        s.kind = Snap::Kind::Midpoint;
        best.offer(1, dm + kSegmentTiePixels, s);
      }
      s.at = span.nearest(raw);
      const double along = screenDistance(toScreen(s.at), screen);
      if (along <= kCurvePixels) {
        s.kind = Snap::Kind::OnCurve;
        best.offer(2, along + kSegmentTiePixels, s);
      }
    }
  }
  // Intersections of the curves near the cursor, away from shared points.
  for (std::size_t i = 0; i < nearby.size(); ++i) {
    for (std::size_t j = i + 1; j < nearby.size(); ++j) {
      for (const V2& hit : intersections(nearby[i]->curve, nearby[j]->curve)) {
        const double d = screenDistance(toScreen(hit), screen);
        if (d > kSpecialPixels) {
          continue;
        }
        if (pointWins(hit)) {
          continue; // a point snap there wins
        }
        Snap s;
        s.kind = Snap::Kind::Intersection;
        s.at = hit;
        s.curve = nearby[i]->id;
        s.curve2 = nearby[j]->id;
        best.offer(1, d, s);
      }
    }
  }

  // The acquired lines' extensions (mitcad#2035): each line's endless line
  // beyond its ends as a curve to snap onto, as the axes below; where two
  // of them meet, and where one crosses another curve near the cursor, as
  // intersections. All a little further than they are, so that the
  // sketch's own geometry wins ties; within a line's extent its own snaps
  // above hold.
  if (settings.extensions && !settings.acquired.isEmpty()) {
    std::vector<const CurveData*> lines;
    for (const QString& id : settings.acquired) {
      const CurveData* c = curveOf(model, id);
      if (lines.size() < 2 && c != nullptr && c->isLine() && c->axis.isEmpty() &&
          !settings.skipCurves.contains(id) && std::find(lines.begin(), lines.end(), c) == lines.end()) {
        lines.push_back(c);
      }
    }
    for (const CurveData* c : lines) {
      double t = 0.0;
      const V2 foot = lineFoot(c->curve, raw, &t);
      if (t >= 0.0 && t <= 1.0) {
        continue; // along the line itself: its own OnCurve
      }
      const double d = screenDistance(toScreen(foot), screen);
      if (d > kCurvePixels) {
        continue;
      }
      Snap s;
      s.kind = Snap::Kind::OnCurve;
      s.at = foot;
      s.curve = c->id;
      s.extended = true;
      best.offer(2, d + kExtensionTiePixels, s);
    }
    const auto offerHit = [&](const V2& hit, const CurveData* a, bool extendedA, const CurveData* b, bool extendedB) {
      const double d = screenDistance(toScreen(hit), screen);
      if (d > kSpecialPixels) {
        return;
      }
      if (pointWins(hit)) {
        return; // a point snap there wins
      }
      if (!extendedA) {
        std::swap(a, b);
        std::swap(extendedA, extendedB);
      }
      Snap s;
      s.kind = Snap::Kind::Intersection;
      s.at = hit;
      s.curve = a->id;
      s.curve2 = b->id;
      s.extended = extendedA;
      s.extended2 = extendedB;
      best.offer(1, d + kExtensionTiePixels, s);
    };
    // Where the two lines' endless lines meet beyond the end of either
    // (within both, an ordinary intersection); parallel lines meet nowhere.
    if (lines.size() == 2) {
      if (const auto hit = lineMeet(lines[0]->curve, lines[1]->curve)) {
        const bool first = beyondEnds(*lines[0], *hit);
        const bool second = beyondEnds(*lines[1], *hit);
        if (first || second) {
          offerHit(*hit, lines[0], first, lines[1], second);
        }
      }
    }
    // Where a line's extension crosses another curve near the cursor.
    for (const CurveData* c : lines) {
      for (const CurveData* other : nearby) {
        if (std::find(lines.begin(), lines.end(), other) != lines.end()) {
          continue;
        }
        for (const V2& hit : lineCrossings(c->curve, other->curve)) {
          if (beyondEnds(*c, hit)) {
            offerHit(hit, c, true, other, false);
          }
        }
      }
    }
  }

  // Level and plumb with the acquired points (mitcad#4282): each point's
  // horizontal and vertical line through it as a guide to snap onto, as
  // the axes below; where one point's horizontal guide crosses the other's
  // vertical one, and where a guide crosses a curve near the cursor, as
  // special points. All a little further than they are, so that the
  // sketch's own geometry, the extensions and the axes win ties; a point
  // of the sketch where they cross wins outright. The Temporary Track Point
  // (mitcad#8194) is one more such point, whatever the setting.
  if (settings.track || (settings.alignment && !settings.alignPoints.isEmpty())) {
    struct Anchor {
      QString id;
      V2 at;
    };
    std::vector<Anchor> anchors;
    if (settings.track) {
      anchors.push_back({settings.trackId.isEmpty() ? trackPick() : settings.trackId, *settings.track});
    }
    for (const QString& id : settings.alignment ? settings.alignPoints : QStringList()) {
      if (anchors.size() >= 2 || settings.skipPoints.contains(id) ||
          std::any_of(anchors.begin(), anchors.end(), [&id](const Anchor& a) { return a.id == id; })) {
        continue;
      }
      // A midpoint of a curve the tool leaves out (its own) gives none.
      if (const CurveData* c = alignMidpointCurve(model, id); c != nullptr && settings.skipCurves.contains(c->id)) {
        continue;
      }
      if (const auto at = alignAnchor(model, id)) {
        anchors.push_back({id, *at});
      }
    }
    const auto alongGrid = [&settings](double along) {
      if (settings.grid && settings.gridStep > 0.0) {
        along = std::round(along / settings.gridStep) * settings.gridStep;
      }
      return along + 0.0; // no -0 in logs and commands
    };
    for (const Anchor& a : anchors) {
      for (int i = 0; i < 2; ++i) {
        const bool level = i == 0;
        const V2 foot = level ? V2{raw.x, a.at.y} : V2{a.at.x, raw.y};
        const double d = screenDistance(toScreen(foot), screen);
        if (d > kCurvePixels) {
          continue;
        }
        Snap s;
        s.kind = Snap::Kind::Aligned;
        s.at = level ? V2{alongGrid(raw.x), a.at.y} : V2{a.at.x, alongGrid(raw.y)};
        (level ? s.level : s.plumb) = a.id;
        best.offer(2, d + kAlignTiePixels, s);
      }
    }
    // One point's horizontal guide across the other's vertical one.
    for (std::size_t i = 0; i < anchors.size(); ++i) {
      for (std::size_t j = 0; j < anchors.size(); ++j) {
        const V2 hit{anchors[j].at.x, anchors[i].at.y};
        if (i == j || pointWins(hit)) {
          continue; // a point snap there wins
        }
        const double d = screenDistance(toScreen(hit), screen);
        if (d > kSpecialPixels) {
          continue;
        }
        Snap s;
        s.kind = Snap::Kind::Aligned;
        s.at = hit;
        s.level = anchors[i].id;
        s.plumb = anchors[j].id;
        best.offer(1, d + kAlignTiePixels, s);
      }
    }
    // A guide across a curve near the cursor: on the curve and level or
    // plumb with the point, exactly so.
    for (const Anchor& a : anchors) {
      for (int i = 0; i < 2; ++i) {
        const bool level = i == 0;
        const Curve2 guide = Curve2::line(a.at, a.at + (level ? V2{1.0, 0.0} : V2{0.0, 1.0}));
        for (const CurveData* other : nearby) {
          for (V2 hit : lineCrossings(guide, other->curve)) {
            (level ? hit.y : hit.x) = level ? a.at.y : a.at.x;
            if (pointWins(hit)) {
              continue;
            }
            const double d = screenDistance(toScreen(hit), screen);
            if (d > kSpecialPixels) {
              continue;
            }
            Snap s;
            s.kind = Snap::Kind::OnCurve;
            s.at = hit;
            s.curve = other->id;
            (level ? s.level : s.plumb) = a.id;
            best.offer(1, d + kAlignTiePixels, s);
          }
        }
      }
    }
  }

  // The x and y axes as lines across the view (mitcad#948), as curves to
  // snap onto, a little further than they are: a sketch curve along an
  // axis wins, and so do points, the origin and the special points.
  // Along the axis the point keeps to the grid while grid snapping is on,
  // as it would off the axis.
  if (settings.axes) {
    for (int i = 0; i < 2; ++i) {
      const bool alongX = i == 0;
      const QString axis = alongX ? QStringLiteral("x") : QStringLiteral("y");
      const QString line = model.axisLine(axis);
      const QString id = line.isEmpty() ? axisPick(axis) : line;
      if (settings.skipCurves.contains(id)) {
        continue;
      }
      const V2 foot = alongX ? V2{raw.x, 0.0} : V2{0.0, raw.y};
      const double d = screenDistance(toScreen(foot), screen);
      if (d > kCurvePixels) {
        continue;
      }
      double along = alongX ? raw.x : raw.y;
      if (settings.grid && settings.gridStep > 0.0) {
        along = std::round(along / settings.gridStep) * settings.gridStep;
      }
      along += 0.0; // no -0 in logs and commands
      Snap s;
      s.kind = Snap::Kind::OnCurve;
      s.at = alongX ? V2{along, 0.0} : V2{0.0, along};
      s.unrounded = foot;
      s.curve = id;
      s.axis = axis;
      best.offer(2, d + kAxisTiePixels, s);
    }
  }

  // Body vertices as points, the middles of body lines and arcs as
  // midpoints (mitcad#258) and the body edges as curves to snap onto
  // (mitcad#1967), a little further than they are: the sketch's own point,
  // midpoint or curve at the same place wins, and so does an axis along
  // the edge.
  // The centre of a circular body edge (mitcad#2324), in the plane or out
  // of it, where it projects to: a point, as a body vertex.
  const auto offerCenter = [&](const BodyItem& item, Snap::Kind kind, double tie) {
    if (!item.hasCenter()) {
      return;
    }
    const double d = screenDistance(toScreen(item.curve.center), screen);
    if (d <= kPointPixels) {
      Snap s;
      s.kind = kind;
      s.at = item.curve.center;
      s.bodyItem = item;
      best.offer(0, d + tie, s);
    }
  };
  if (settings.body != nullptr) {
    for (const BodyItem& item : settings.body->items()) {
      // Only what lies in the plane, but for the centres of circles and
      // arcs out of it: the other items out of the plane (mitcad#866) are
      // the Dimension tool's.
      offerCenter(item, Snap::Kind::BodyEdgeCenter, kBodyTiePixels);
      if (!item.inPlane) {
        continue;
      }
      if (item.isVertex()) {
        const double d = screenDistance(toScreen(item.at), screen);
        if (d <= kPointPixels) {
          Snap s;
          s.kind = Snap::Kind::BodyVertex;
          s.at = item.at;
          s.bodyItem = item;
          best.offer(0, d + kBodyTiePixels, s);
        }
        continue;
      }
      if (item.isPoint() || item.type.isEmpty()) {
        continue; // an edge seen end on (out of the plane only), or nothing read
      }
      if (item.hasMiddle()) {
        const V2 middle = item.curve.middle();
        const double d = screenDistance(toScreen(middle), screen);
        if (d <= kSpecialPixels) {
          Snap s;
          s.kind = Snap::Kind::BodyMidpoint;
          s.at = middle;
          s.bodyItem = item;
          best.offer(1, d + kBodyTiePixels, s);
        }
      }
      const V2 onEdge = item.curve.nearest(raw);
      const double d = screenDistance(toScreen(onEdge), screen);
      if (d <= kCurvePixels) {
        Snap s;
        s.kind = Snap::Kind::BodyOnEdge;
        s.at = onEdge;
        s.bodyItem = item;
        best.offer(2, d + kBodyTiePixels, s);
      }
    }
  }

  // Where the sketch plane cuts the bodies (mitcad#2324): the centres of
  // circles and arcs and the ends of the section curves as points, the
  // curves as curves to snap onto, with the body snaps' ranks and a little
  // further than the body's own edges and vertices.
  if (settings.section != nullptr) {
    for (const BodyItem& item : settings.section->items()) {
      if (item.isPoint() || item.type.isEmpty()) {
        continue;
      }
      offerCenter(item, Snap::Kind::BodySectionCenter, kSectionTiePixels);
      if (item.curve.isOpen()) {
        for (const V2& end : {item.curve.startPoint(), item.curve.endPoint()}) {
          const double d = screenDistance(toScreen(end), screen);
          if (d <= kPointPixels) {
            Snap s;
            s.kind = Snap::Kind::BodySectionVertex;
            s.at = end;
            s.bodyItem = item;
            best.offer(0, d + kSectionTiePixels, s);
          }
        }
      }
      const V2 onCurve = item.curve.nearest(raw);
      const double d = screenDistance(toScreen(onCurve), screen);
      if (d <= kCurvePixels) {
        Snap s;
        s.kind = Snap::Kind::BodySection;
        s.at = onCurve;
        s.bodyItem = item;
        best.offer(2, d + kSectionTiePixels, s);
      }
    }
  }

  Snap result = best.snap;
  if (best.rank == std::numeric_limits<int>::max()) {
    result = Snap();
    result.at = raw;
    if (settings.grid && settings.gridStep > 0.0) {
      result.kind = Snap::Kind::Grid;
      result.unrounded = raw;
      result.at = {std::round(raw.x / settings.gridStep) * settings.gridStep,
                   std::round(raw.y / settings.gridStep) * settings.gridStep};
      // No -0 in logs and commands.
      result.at.x += 0.0;
      result.at.y += 0.0;
    }
  }
  result.screen = screen;
  result.trackAt = settings.track.value_or(V2{});
  return result;
}

std::vector<std::pair<V2, V2>> alignmentGuides(const SketchModel& model, const Snap& snap) {
  std::vector<std::pair<V2, V2>> guides;
  if (snap.kind != Snap::Kind::Aligned && snap.kind != Snap::Kind::OnCurve) {
    return guides;
  }
  for (const QString& id : {snap.level, snap.plumb}) {
    if (id.isEmpty()) {
      continue;
    }
    if (const auto at = id == trackPick() ? snap.trackAt : alignAnchor(model, id)) {
      guides.emplace_back(*at, snap.at);
    }
  }
  return guides;
}

std::vector<std::pair<V2, V2>> extensionGuides(const SketchModel& model, const Snap& snap) {
  std::vector<std::pair<V2, V2>> guides;
  const auto guide = [&](const QString& id) {
    const CurveData* c = curveOf(model, id);
    if (c == nullptr || !c->isLine()) {
      return;
    }
    const V2 a = c->curve.a;
    const V2 b = c->curve.b;
    guides.emplace_back(dist(a, snap.at) <= dist(b, snap.at) ? a : b, snap.at);
  };
  if (snap.kind != Snap::Kind::OnCurve && snap.kind != Snap::Kind::Intersection) {
    return guides;
  }
  if (snap.extended) {
    guide(snap.curve);
  }
  if (snap.extended2) {
    guide(snap.curve2);
  }
  return guides;
}

QString axesAt(const SketchModel& model, const Snap& snap) {
  switch (snap.kind) {
  case Snap::Kind::Origin:
    return QStringLiteral("xy");
  case Snap::Kind::OnCurve:
    return snap.axis;
  case Snap::Kind::Point:
  case Snap::Kind::Center:
    return model.pointAxes(snap.point);
  default:
    return QString();
  }
}

QStringList snapPlaces(const SketchModel& model, const Snap& snap) {
  QStringList places;
  const QString axes = axesAt(model, snap);
  if (axes == QLatin1String("xy")) {
    places << QStringLiteral("origin");
  }
  if (axes.contains(QLatin1Char('x'))) {
    places << QStringLiteral("x_axis");
  }
  if (axes.contains(QLatin1Char('y'))) {
    places << QStringLiteral("y_axis");
  }
  switch (snap.kind) {
  case Snap::Kind::None:
  case Snap::Kind::Placed: places << QStringLiteral("free"); break;
  case Snap::Kind::Grid: places << QStringLiteral("grid"); break;
  case Snap::Kind::Center: places << QStringLiteral("center") << QStringLiteral("point"); break;
  case Snap::Kind::Point:
  case Snap::Kind::Origin: places << QStringLiteral("point"); break;
  case Snap::Kind::Midpoint: places << QStringLiteral("midpoint"); break;
  case Snap::Kind::Quadrant: places << QStringLiteral("quadrant"); break;
  case Snap::Kind::Intersection:
    places << (snap.onExtension() ? QStringLiteral("extension") : QStringLiteral("intersection"));
    break;
  case Snap::Kind::OnCurve:
    // Onto an axis: its name above.
    if (snap.extended) {
      places << QStringLiteral("extension");
    } else if (snap.axis.isEmpty()) {
      places << QStringLiteral("curve");
    }
    break;
  case Snap::Kind::BodyVertex: places << QStringLiteral("body_vertex"); break;
  case Snap::Kind::BodyMidpoint: places << QStringLiteral("body_midpoint"); break;
  case Snap::Kind::BodyOnEdge: places << QStringLiteral("body_edge"); break;
  case Snap::Kind::BodyEdgeCenter:
  case Snap::Kind::BodySectionCenter: places << QStringLiteral("body_center"); break;
  case Snap::Kind::BodySection:
  case Snap::Kind::BodySectionVertex: places << QStringLiteral("body_section"); break;
  case Snap::Kind::Aligned: places << QStringLiteral("alignment"); break;
  }
  // Where a guide crosses a curve (mitcad#4282): on the curve, and level
  // or plumb with the point.
  if (snap.kind == Snap::Kind::OnCurve && snap.aligned()) {
    places << QStringLiteral("alignment");
  }
  return places;
}

std::optional<QJsonObject> axisHold(const QString& point, const Snap& snap,
                                    const std::function<QString(const QString&)>& entity) {
  if (snap.kind != Snap::Kind::OnCurve || snap.axis.isEmpty() || point.isEmpty()) {
    return std::nullopt;
  }
  const QString line = entity(snap.curve);
  if (line.isEmpty()) {
    return std::nullopt;
  }
  return QJsonObject{{QStringLiteral("type"), QStringLiteral("coincident")},
                     {QStringLiteral("point"), point},
                     {QStringLiteral("entity"), line}};
}

std::optional<QJsonObject> segmentHold(const QString& point, const Snap& snap) {
  const bool middle = snap.kind == Snap::Kind::Midpoint;
  if (!snap.segment || point.isEmpty() || !(middle || snap.kind == Snap::Kind::OnCurve)) {
    return std::nullopt;
  }
  const QStringList ends = snap.curve.section(QLatin1Char(':'), 1).split(QLatin1Char('-'));
  if (ends.contains(point)) {
    return std::nullopt;
  }
  return QJsonObject{
      {QStringLiteral("type"), middle ? QStringLiteral("segment_midpoint") : QStringLiteral("segment_coincident")},
      {QStringLiteral("point"), point},
      {QStringLiteral("segment"), snap.curve}};
}

// ---------------------------------------------------------------------------
// What a drawing tool adds automatically (mitcad#1024)

namespace {

// How near an end must lie to a curve, and how nearly the two must run the
// same way there (the sine of the angle between them), to be tried as a
// tangent: the model's own check (no point moves more than 1e-9 mm) has
// the last word.
constexpr double kTouchOn = 1e-6;
constexpr double kTouchSine = 1e-6;
// Coordinates this close are the same for an axis alignment.
constexpr double kAligned = 1e-9;

QJsonObject relation(const QString& type, const QString& a, const QString& b) {
  return {{QStringLiteral("type"), type}, {QStringLiteral("a"), a}, {QStringLiteral("b"), b}};
}

} // namespace

std::optional<Snap> snapHeldAt(const SketchModel& model, const Snap& snap, const V2& place) {
  if (!snap.onGeometry()) {
    return std::nullopt;
  }
  if (dist(place, snap.at) <= kTouchOn) {
    return snap;
  }
  if (!snap.alongCurve()) {
    return std::nullopt;
  }
  Snap held = snap;
  held.at = place;
  held.level.clear();
  held.plumb.clear();
  double off = std::numeric_limits<double>::max();
  if (snap.onBody()) {
    off = snap.bodyItem.curve.distanceTo(place);
  } else if (!snap.axis.isEmpty()) {
    off = std::abs(snap.axis == QStringLiteral("x") ? place.y : place.x);
  } else if (snap.segment) {
    if (const auto segment = model.segment(snap.curve)) {
      off = Curve2::line(segment->from, segment->to).distanceTo(place);
    }
  } else if (const CurveData* curve = curveOf(model, snap.curve)) {
    if (snap.extended) {
      double t = 0.0;
      off = dist(lineFoot(curve->curve, place, &t), place);
      held.extended = t < 0.0 || t > 1.0;
    } else {
      off = curve->curve.distanceTo(place);
    }
  }
  if (off > kTouchOn) {
    return std::nullopt;
  }
  return held;
}

QString axisAlignment(const V2& a, const V2& b) {
  const V2 d = b - a;
  if (norm(d) <= kAligned) {
    return QString();
  }
  if (std::abs(d.y) <= kAligned) {
    return QStringLiteral("horizontal");
  }
  if (std::abs(d.x) <= kAligned) {
    return QStringLiteral("vertical");
  }
  return QString();
}

std::vector<QJsonObject> quadrantHold(const SketchModel& model, const QString& point, const Snap& snap) {
  std::vector<QJsonObject> hold;
  if (snap.kind != Snap::Kind::Quadrant || point.isEmpty() || snap.curve.isEmpty()) {
    return hold;
  }
  hold.push_back({{QStringLiteral("type"), QStringLiteral("coincident")},
                  {QStringLiteral("point"), point},
                  {QStringLiteral("entity"), snap.curve}});
  const CurveData* curve = curveOf(model, snap.curve);
  if (curve == nullptr || curve->center.isEmpty() || curve->center == point) {
    return hold;
  }
  // Level or plumb with the centre: exactly so for a circle or an arc; an
  // ellipse turned off the axes has its quadrants elsewhere.
  const V2 d = snap.at - curve->curve.center;
  const double size = std::max(1.0, norm(d));
  if (std::abs(d.y) <= kAligned * size) {
    hold.push_back(relation(QStringLiteral("horizontal_points"), point, curve->center));
  } else if (std::abs(d.x) <= kAligned * size) {
    hold.push_back(relation(QStringLiteral("vertical_points"), point, curve->center));
  }
  return hold;
}

std::optional<Snap> tangentTouch(const SketchModel& model, const V2& from, const V2& cursor, double tolerance,
                                 const QSet<QString>& skip) {
  std::optional<Snap> best;
  double bestDistance = tolerance;
  const double sides[] = {-1.0, 1.0};
  for (const CurveData& c : model.curves) {
    if (!c.isCircular() || !c.axis.isEmpty() || skip.contains(c.id)) {
      continue;
    }
    const V2 offset = from - c.curve.center;
    const double d = norm(offset);
    const double r = c.curve.radius;
    if (r <= 0.0 || d <= r * (1.0 + 1e-9)) {
      continue; // on or inside: no line from there touches it
    }
    const double spread = std::acos(r / d);
    const double toward = angleOf(offset);
    for (const double side : sides) {
      const double angle = toward + side * spread;
      if (!c.curve.contains(angle)) {
        continue;
      }
      const V2 touch = c.curve.center + polar(angle, r);
      const double off = dist(touch, cursor);
      if (off <= bestDistance) {
        bestDistance = off;
        Snap s;
        s.kind = Snap::Kind::OnCurve;
        s.at = touch;
        s.curve = c.id;
        best = s;
      }
    }
  }
  return best;
}

std::vector<QJsonObject> tangentCandidates(const SketchModel& model, const QString& curve) {
  std::vector<QJsonObject> candidates;
  const CurveData* made = curveOf(model, curve);
  if (made == nullptr || !(made->isLine() || made->isArc())) {
    return candidates;
  }
  // Curves already tangent to it.
  QSet<QString> taken;
  for (const ConstraintData& k : model.constraints) {
    if (k.type == QStringLiteral("tangent") && k.refs.contains(curve)) {
      for (const QString& ref : k.refs) {
        taken.insert(ref);
      }
    }
  }
  const double ends[] = {made->curve.t0(), made->curve.t1()};
  for (const double t : ends) {
    const V2 p = made->curve.at(t);
    const V2 direction = unit(made->curve.tangent(t));
    for (const CurveData& other : model.curves) {
      if (other.id == curve || !other.axis.isEmpty() || taken.contains(other.id)) {
        continue;
      }
      const bool round = other.isCircular();
      if (!round && !(other.isLine() && made->isArc())) {
        continue;
      }
      // An arc on the same circle touches nothing.
      if (round && made->isArc() && dist(other.curve.center, made->curve.center) <= kTouchOn) {
        continue;
      }
      double at = 0.0;
      const V2 foot = other.curve.nearest(p, &at);
      if (dist(foot, p) > kTouchOn) {
        continue;
      }
      const V2 along = unit(other.curve.tangent(at));
      if (std::abs(cross(direction, along)) > kTouchSine) {
        continue;
      }
      candidates.push_back(relation(QStringLiteral("tangent"), other.id, curve));
      taken.insert(other.id);
    }
  }
  return candidates;
}

QString constraintText(const QJsonObject& constraint) {
  const QString type = constraint.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("coincident")) {
    return QStringLiteral("coincident %1 on %2")
        .arg(constraint.value(QStringLiteral("point")).toString(),
             constraint.value(QStringLiteral("entity")).toString());
  }
  QStringList parts{type};
  const char* const keys[] = {"point", "line", "curve", "a", "b", "entity"};
  for (const char* key : keys) {
    const QJsonValue value = constraint.value(QLatin1String(key));
    if (value.isString()) {
      parts << value.toString();
    }
  }
  return parts.join(QLatin1Char(' '));
}

QString autoConstraintReason(const QString& error) {
  static const QRegularExpression reason(QStringLiteral("auto constraint(?: k\\d+)?: (.+)$"),
                                         QRegularExpression::DotMatchesEverythingOption);
  const QRegularExpressionMatch match = reason.match(error);
  return match.hasMatch() ? match.captured(1).trimmed() : error.trimmed();
}

std::optional<Snap> alignedLineSnap(const SketchModel& model, const Snap& snap, const V2& from, const V2& toward,
                                    double tolerance) {
  if (snap.kind != Snap::Kind::OnCurve || !snap.axis.isEmpty() || snap.onExtension() || snap.aligned()) {
    return std::nullopt;
  }
  Curve2 line;
  if (snap.segment) {
    const auto segment = model.segment(snap.curve);
    if (!segment) {
      return std::nullopt;
    }
    line = Curve2::line(segment->from, segment->to);
  } else {
    const CurveData* target = curveOf(model, snap.curve);
    if (target == nullptr || !target->isLine() || !target->axis.isEmpty()) {
      return std::nullopt;
    }
    line = target->curve;
  }
  const V2 d = toward - from;
  const V2 a = line.a;
  const V2 e = line.b - a;
  const double denominator = cross(d, e);
  // Parallel (or nearly: sin of the angle between them below 1e-9), or
  // either of them without length: they cross nowhere.
  if (std::abs(denominator) <= 1e-9 * norm(d) * norm(e) || norm(d) <= 0.0) {
    return std::nullopt;
  }
  const V2 w = a - from;
  const double t = cross(w, e) / denominator; // along the direction
  const double u = cross(w, d) / denominator; // along the segment
  if (t <= 0.0 || u < 0.0 || u > 1.0) {
    return std::nullopt;
  }
  // On the direction itself: a level or plumb `d` keeps `from`'s y or x
  // exactly, so the inferred constraint needs no motion.
  const V2 crossing = from + d * t;
  if (dist(crossing, snap.at) > tolerance) {
    return std::nullopt;
  }
  Snap moved = snap;
  moved.at = crossing;
  return moved;
}

std::optional<Snap> alignedGuideSnap(const Snap& snap, const V2& from, const V2& toward, double tolerance) {
  const bool level = !snap.level.isEmpty();
  if (snap.kind != Snap::Kind::Aligned || level == !snap.plumb.isEmpty()) {
    return std::nullopt;
  }
  const V2 d = toward - from;
  // Across the guide: up or down to a level one, sideways to a plumb one.
  const double across = level ? d.y : d.x;
  if (norm(d) <= 0.0 || std::abs(across) <= 1e-9 * norm(d)) {
    return std::nullopt; // along the guide: they cross nowhere
  }
  const double t = (level ? snap.at.y - from.y : snap.at.x - from.x) / across;
  if (t <= 0.0) {
    return std::nullopt;
  }
  V2 crossing = from + d * t;
  (level ? crossing.y : crossing.x) = level ? snap.at.y : snap.at.x;
  if (dist(crossing, snap.at) > tolerance) {
    return std::nullopt;
  }
  Snap moved = snap;
  moved.at = crossing;
  return moved;
}

} // namespace mitcad::sketch
