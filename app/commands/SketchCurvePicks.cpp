// SPDX-License-Identifier: MIT
#include "SketchCurvePicks.hpp"

#include <algorithm>
#include <exception>
#include <optional>

#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QRegularExpression>
#include <QSet>

#include "SpatialPaths.hpp"

namespace mitcad::cmd {
namespace {

// The region key without its face boundary pieces (`b{...}`, a sketch on
// a body face, mitcad#1138), whose edge names hold other sketches' curve
// ids.
QString ownSegments(const QString& key) {
  QString kept;
  kept.reserve(key.size());
  int skipping = 0; // brace depth inside a `b{...}`
  for (qsizetype i = 0; i < key.size(); ++i) {
    const QChar c = key.at(i);
    if (skipping > 0) {
      if (c == QLatin1Char('{')) {
        ++skipping;
      } else if (c == QLatin1Char('}')) {
        --skipping;
      }
      continue;
    }
    if (c == QLatin1Char('b') && i + 1 < key.size() && key.at(i + 1) == QLatin1Char('{') &&
        (i == 0 || !key.at(i - 1).isLetterOrNumber())) {
      skipping = 1;
      ++i;
      continue;
    }
    kept.append(c);
  }
  return kept;
}

// The `profiles` rows that hold a sketch's; none when the model cannot
// say. The query's `sketch` does not take a 3D sketch: every sketch's
// rows then, its own among them.
std::optional<QJsonArray> profileRows(const QString& sketch, const CommandContext& context) {
  if (!isSpatialSketch(sketch, context)) {
    try {
      return context
          .query({{QStringLiteral("query"), QStringLiteral("profiles")}, {QStringLiteral("sketch"), sketch}})
          .toArray();
    } catch (const std::exception&) {
      // Every sketch's rows below.
    }
  }
  try {
    return context.queryArray(QStringLiteral("profiles"));
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// The ids of the curves that bound a sketch's profiles, gathered once for
// each state of the model; none when the model cannot say, which is asked
// again.
std::optional<QSet<QString>> boundingCurves(const QString& sketch, const CommandContext& context) {
  if (const std::optional<QSet<QString>>& known = context.sketchFacts(sketch).boundingCurves) {
    return known;
  }
  const std::optional<QJsonArray> rows = profileRows(sketch, context);
  if (!rows) {
    return std::nullopt;
  }
  static const QRegularExpression curveId(QStringLiteral("(?<![\\w.])c\\d+"));
  QSet<QString> curves;
  for (const QJsonValue& value : *rows) {
    const QJsonObject row = value.toObject();
    if (row.value(QStringLiteral("sketch")).toString() != sketch) {
      continue;
    }
    const QString segments = ownSegments(row.value(QStringLiteral("region")).toString());
    QRegularExpressionMatchIterator ids = curveId.globalMatch(segments);
    while (ids.hasNext()) {
      curves.insert(ids.next().captured(0));
    }
  }
  context.sketchFacts(sketch).boundingCurves = curves;
  return curves;
}

// What the pick tests need of a 3D sketch's curves, from one `sketch3d`
// query for each state of the model (mitcad#6639); none for anything else
// and when the model cannot say, which is asked again.
std::optional<CommandContext::SpatialCurves> spatialCurvesOf(const QString& uid, const CommandContext& context) {
  if (const std::optional<CommandContext::SpatialCurves>& known = context.sketchFacts(uid).spatialCurves) {
    return known;
  }
  const QJsonObject sketch = spatialSketchOf(uid, context);
  if (sketch.isEmpty()) {
    return std::nullopt;
  }
  CommandContext::SpatialCurves curves;
  curves.name = sketch.value(QStringLiteral("name")).toString(uid);
  for (const QJsonValue& value : sketch.value(QStringLiteral("curves")).toArray()) {
    const QJsonObject curve = value.toObject();
    curves.types.insert(curve.value(QStringLiteral("id")).toString(), curve.value(QStringLiteral("type")).toString());
  }
  if (sketch.contains(QStringLiteral("plane_curves"))) {
    QSet<QString> inPlane;
    for (const QJsonValue& value : sketch.value(QStringLiteral("plane_curves")).toArray()) {
      inPlane.insert(value.toString());
    }
    curves.inPlane = inPlane;
  }
  curves.oneRoute = !wholeRoute(sketch).isEmpty();
  context.sketchFacts(uid).spatialCurves = curves;
  return curves;
}

// What the `sketch` query says of a 2D sketch's curves, asked once for each
// state of the model (mitcad#6640); none when the model cannot say, which is
// asked again.
std::optional<CommandContext::PlanarCurves> planarCurvesOf(const QString& uid, const CommandContext& context) {
  if (const std::optional<CommandContext::PlanarCurves>& known = context.sketchFacts(uid).planarCurves) {
    return known;
  }
  CommandContext::PlanarCurves curves;
  try {
    const QJsonObject answer = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}});
    for (const QJsonValue& value : answer.value(QStringLiteral("entities")).toArray()) {
      const QJsonObject entity = value.toObject();
      curves.types.insert(entity.value(QStringLiteral("id")).toString(), entity.value(QStringLiteral("type")).toString());
    }
    // A join where a closed outline is lost to the regions (`loop_break`,
    // mitcad#7298) is listed with them and is no open end.
    for (const QJsonValue& value : answer.value(QStringLiteral("open_ends")).toArray()) {
      const QJsonObject end = value.toObject();
      if (!end.value(QStringLiteral("loop_break")).toBool()) {
        curves.openEnds.insert(end.value(QStringLiteral("curve")).toString());
      }
    }
  } catch (const std::exception&) {
    return std::nullopt; // an unknown sketch, or the model is busy
  }
  context.sketchFacts(uid).planarCurves = curves;
  return curves;
}

// A row of the `spatial_profiles` query as the loop it lists.
CommandContext::SpatialLoop loopOfRow(const QJsonObject& row) {
  return {row.value(QStringLiteral("profile_curves")).toArray().at(0).toObject(),
          row.value(QStringLiteral("frame")).toObject()};
}

// The loops of a 3D sketch out of its sketch plane by profile name, from one
// `spatial_profiles` query for each state of the model (mitcad#7383); none
// when the model cannot say, which is asked again.
std::optional<QHash<QString, CommandContext::SpatialLoop>> loopsOf(const QString& uid, const CommandContext& context) {
  if (const std::optional<QHash<QString, CommandContext::SpatialLoop>>& known = context.sketchFacts(uid).loops) {
    return known;
  }
  QHash<QString, CommandContext::SpatialLoop> loops;
  try {
    const QJsonArray rows =
        context
            .query({{QStringLiteral("query"), QStringLiteral("spatial_profiles")}, {QStringLiteral("sketch"), uid}})
            .toArray();
    for (const QJsonValue& value : rows) {
      const QJsonObject row = value.toObject();
      loops.insert(row.value(QStringLiteral("region")).toString(), loopOfRow(row));
    }
  } catch (const std::exception&) {
    return std::nullopt; // the model is busy
  }
  context.sketchFacts(uid).loops = loops;
  return loops;
}

// Geometry from outside the sketch, which neither a path nor a wall takes.
bool isReference(const CommandContext::SpatialCurves& curves, const QString& id) {
  return curves.types.value(id) == QStringLiteral("reference");
}

} // namespace

bool isSpatialSketch(const QString& uid, const CommandContext& context) {
  if (uid.isEmpty()) {
    return false;
  }
  if (const std::optional<bool> known = context.sketchFacts(uid).spatial) {
    return *known;
  }
  bool spatial = false;
  try {
    spatial = context
                  .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                {QStringLiteral("uid"), uid},
                                {QStringLiteral("brief"), true}})
                  .value(QStringLiteral("type"))
                  .toString() == QStringLiteral("spatial_sketch");
  } catch (const std::exception&) {
    return false; // not a feature, or the model is busy: asked again
  }
  context.sketchFacts(uid).spatial = spatial;
  return spatial;
}

QJsonObject spatialSketchOf(const QString& uid, const CommandContext& context) {
  if (!isSpatialSketch(uid, context)) {
    return QJsonObject();
  }
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch3d")}, {QStringLiteral("uid"), uid}});
  } catch (const std::exception&) {
    return QJsonObject();
  }
}

QString sketchCurveType(const QString& sketch, const QString& curve, const CommandContext& context) {
  // A 3D sketch's curve in the planar form too (a rib's, thin walls', a
  // surface's curves, mitcad#1550).
  if (const std::optional<CommandContext::SpatialCurves> spatial = spatialCurvesOf(sketch, context)) {
    return spatial->types.value(curve);
  }
  const std::optional<CommandContext::PlanarCurves> planar = planarCurvesOf(sketch, context);
  return planar ? planar->types.value(curve) : QString();
}

bool planeCurveTakes(const SelectionItem& item, const CommandContext& context) {
  return planeCurveRefusal(item, context).isEmpty();
}

QString planeCurveRefusal(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::SketchCurve) {
    return QString();
  }
  const std::optional<CommandContext::SpatialCurves> curves = spatialCurvesOf(item.owner, context);
  // A 2D sketch's curve, or a 3D sketch that did not solve: the model says
  // what is wrong with it.
  if (!curves || !curves->inPlane) {
    return QString();
  }
  if (isReference(*curves, item.name)) {
    // In words: the curve's id is not for the person (mitcad#1612).
    return QObject::tr("This curve of %1 is a reference curve, geometry from outside the sketch: draw a curve "
                       "on it.")
        .arg(curves->name);
  }
  if (curves->inPlane->contains(item.name)) {
    return QString();
  }
  return QObject::tr("This curve of %1 does not lie in its sketch plane: walls and surfaces grow from a 3D "
                     "sketch's curves in its sketch plane.")
      .arg(curves->name);
}

std::optional<CommandContext::SpatialLoop> spatialLoopOf(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Profile) {
    return std::nullopt;
  }
  // While a job computes the model, what was last read: the panel looks at
  // its rows then too (a drag let go, a value box closed), and the document
  // is the job's (docs/architecture.md, "Background computation").
  auto& last = context.lastSpatialLoops();
  if (!context.modelBusy()) {
    const auto loops = isSpatialSketch(item.owner, context) ? loopsOf(item.owner, context) : std::nullopt;
    if (loops) {
      last.insert(item.owner, *loops);
    } else {
      last.remove(item.owner);
    }
  }
  const auto loops = last.constFind(item.owner);
  if (loops == last.cend() || !loops->contains(item.name)) {
    return std::nullopt;
  }
  return loops->value(item.name);
}

bool holdsSpatialLoop(const Selection& items, const CommandContext& context) {
  return std::any_of(items.begin(), items.end(),
                     [&context](const SelectionItem& item) { return spatialLoopOf(item, context).has_value(); });
}

std::optional<Selection> spatialLoopItems(const QJsonValue& entries, const CommandContext& context) {
  const QJsonArray saved = entries.toArray();
  if (saved.size() != 1 ||
      !isSpatialSketch(saved.at(0).toObject().value(QStringLiteral("sketch")).toString(), context)) {
    return std::nullopt;
  }
  Selection items;
  try {
    const QJsonArray rows = context
                                .query({{QStringLiteral("query"), QStringLiteral("spatial_profiles")},
                                        {QStringLiteral("profile_curves"), saved}})
                                .toArray();
    for (const QJsonValue& value : rows) {
      const QJsonObject row = value.toObject();
      const QString sketch = row.value(QStringLiteral("sketch")).toString();
      const QString region = row.value(QStringLiteral("region")).toString();
      items.append({SelectKind::Profile, sketch, region, QStringLiteral("plane")});
      // Known to the panel's rows also while the edit's first job runs.
      context.lastSpatialLoops()[sketch].insert(region, loopOfRow(row));
    }
  } catch (const std::exception&) {
    return std::nullopt; // the model says what is wrong with it
  }
  return items.isEmpty() ? std::nullopt : std::optional<Selection>(items);
}

QString profileCurveRefusal(const SelectionItem& item, const CommandContext& context) {
  const QString refused = planeCurveRefusal(item, context);
  if (refused.isEmpty()) {
    return refused;
  }
  const std::optional<CommandContext::SpatialCurves> curves = spatialCurvesOf(item.owner, context);
  if (const auto loops = curves ? loopsOf(item.owner, context) : std::nullopt) {
    for (const CommandContext::SpatialLoop& loop : *loops) {
      if (loop.entry.value(QStringLiteral("curves")).toArray().contains(QJsonValue(item.name))) {
        return QObject::tr("This curve of %1 bounds a profile out of its sketch plane: click inside the profile.")
            .arg(curves->name);
      }
    }
  }
  return refused;
}

// A line, an arc or a spline is a piece in any sketch: no query for those
// while the pointer moves over them.
bool spatialPathTakes(const SelectionItem& item, const CommandContext& context) {
  switch (item.kind) {
  case SelectKind::SketchCurve: {
    if (item.geometry == QStringLiteral("line") || item.geometry == QStringLiteral("arc") ||
        item.geometry == QStringLiteral("spline")) {
      return true;
    }
    // As notAPiece says why.
    const std::optional<CommandContext::SpatialCurves> curves = spatialCurvesOf(item.owner, context);
    return !curves || !isReference(*curves, item.name);
  }
  case SelectKind::Feature:
    if (isFeatureCurve(item)) {
      return true;
    }
    [[fallthrough]];
  case SelectKind::Sketch: {
    const std::optional<CommandContext::SpatialCurves> curves = spatialCurvesOf(item.owner, context);
    return curves && curves->oneRoute;
  }
  default:
    return true;
  }
}

bool boundsNoProfile(const SelectionItem& item, const CommandContext& context) {
  // A curve's id (c12); a text, whose glyphs bound its letters, is none.
  static const QRegularExpression curveName(QStringLiteral("^c\\d+$"));
  if (item.kind != SelectKind::SketchCurve || !curveName.match(item.name).hasMatch()) {
    return false;
  }
  const std::optional<QSet<QString>> bounding = boundingCurves(item.owner, context);
  return bounding && !bounding->contains(item.name);
}

bool openCurveTakes(const SelectionItem& item, const CommandContext& context) {
  return planeCurveTakes(item, context) && boundsNoProfile(item, context);
}

bool hasOpenEnd(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::SketchCurve || isSpatialSketch(item.owner, context)) {
    return false;
  }
  const std::optional<CommandContext::PlanarCurves> curves = planarCurvesOf(item.owner, context);
  return curves && curves->openEnds.contains(item.name);
}

} // namespace mitcad::cmd
