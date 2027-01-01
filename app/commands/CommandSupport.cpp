// SPDX-License-Identifier: MIT
#include "CommandSupport.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>

#include <QCoreApplication>
#include <QDebug>
#include <QHash>
#include <QJsonDocument>
#include <QRegularExpression>

#include "mitcad/geometry/datum.hpp"

#include "../browser/DocumentSnapshot.hpp"
#include "../framework/CutTargetsPanel.hpp"
#include "../framework/HandleStep.hpp"
#include "../framework/Language.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/ShownTargets.hpp"
#include "../framework/TextProfiles.hpp"
#include "../mcp/LogNames.hpp"
#include "FeatureComponent.hpp"
#include "FramePicks.hpp"
#include "ProfilePicks.hpp"
#include "SketchNormal.hpp"
#include "SpatialPaths.hpp"

namespace mitcad::cmd {
namespace {

const QString kNewBody = QStringLiteral("new_body");
constexpr double kDegreesPerRadian = 57.29577951308232;

// A face's surface as a pick names it; a planar spline (a sheet body's
// wall, an imported face) is a plane, as the model reads it (mitcad#1537).
QString surfaceType(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face).GetType()) {
  case GeomAbs_Plane:
    return QStringLiteral("plane");
  case GeomAbs_Cylinder:
    return QStringLiteral("cylinder");
  case GeomAbs_Cone:
    return QStringLiteral("cone");
  case GeomAbs_Sphere:
    return QStringLiteral("sphere");
  case GeomAbs_Torus:
    return QStringLiteral("torus");
  default: {
    // And a spline within 1e-6 mm of a cylinder, cone, sphere or torus is
    // that one (mitcad#1855).
    const char* kind = geometry::analytic_kind(face);
    return kind != nullptr ? QString::fromLatin1(kind) : QStringLiteral("other");
  }
  }
}

// An edge's curve as a pick names it; a straight spline (a sheet body's
// edge, an imported line) is a line, as the model reads it (mitcad#1537).
QString curveType(const TopoDS_Edge& edge) {
  switch (BRepAdaptor_Curve(edge).GetType()) {
  case GeomAbs_Line:
    return QStringLiteral("line");
  case GeomAbs_Circle:
    return QStringLiteral("circle");
  case GeomAbs_Ellipse:
    return QStringLiteral("ellipse");
  default:
    if (geometry::is_straight(edge)) {
      return QStringLiteral("line");
    }
    // A round spline is a circle (mitcad#1855).
    return geometry::is_circular(edge) ? QStringLiteral("circle") : QStringLiteral("other");
  }
}

} // namespace

QString label(const Choices& choices, const QString& value) {
  for (const auto& [choice, text] : choices) {
    if (choice == value) {
      return text;
    }
  }
  return value;
}

QString shownLabel(const Choices& choices, const QString& value) { return choiceText(label(choices, value)); }

Choices shownChoices(Choices choices) {
  for (auto& choice : choices) {
    choice.second = choiceText(choice.second);
  }
  return choices;
}

QString number(double value) { return QString::number(value, 'g', 10); }

QString degrees(double radians) { return number(std::round(radians * kDegreesPerRadian * 1e6) / 1e6); }

// ---------------------------------------------------------------------------
// References and selections

QJsonArray refsOf(const Selection& items) {
  QJsonArray refs;
  for (const SelectionItem& item : items) {
    refs.append(item.reference());
  }
  return refs;
}

Selection profilesOf(const QJsonArray& refs) {
  Selection items;
  for (const QJsonValue& value : refs) {
    const QJsonObject ref = value.toObject();
    // A region of another component's sketch where it was picked
    // (mitcad#3553); an own one where the view shows its sketch.
    const QString picked = str(ref.value(QStringLiteral("link")).toObject(), "source");
    items.append({SelectKind::Profile, str(ref, "sketch"), str(ref, "region"), QStringLiteral("plane"), picked});
  }
  return items;
}

namespace {

// The state's object keeping where an edited feature's profile links saw
// its component (`target`, mitcad#3553), for profileRefsOf().
const QString kProfileTarget = QStringLiteral("profile_links_target");

// The component of the feature a profiles input builds and where it is
// seen (an occurrence path, "" for the root).
struct FeatureHome {
  QString component;
  QString path;
};

// Where the feature's component is seen (mitcad#3553, mitcad#3585): an
// edited feature's kept target; for an edited feature whose profiles were
// its own component's, that sketch's component, where the view shows it
// (seenOccurrence(); the feature need not be in the active component);
// else, a new feature, the active component there. None when the model
// cannot say.
std::optional<FeatureHome> featureHome(const CommandState& state, const CommandContext& context) {
  QString home;
  QString homePath;
  const QJsonObject kept = state.object(kProfileTarget);
  if (kept.contains(QStringLiteral("target"))) {
    homePath = str(kept, "target");
    home = occurrenceComponent(homePath, context);
  } else if (kept.contains(QStringLiteral("sketch"))) {
    // Empty when the sketch is gone: as for a new feature.
    home = componentOfFeature(str(kept, "sketch"), context);
    if (!home.isEmpty()) {
      homePath = seenOccurrence(home, context);
    }
  }
  if (home.isEmpty()) {
    try {
      home = componentsOf(context).value(QStringLiteral("active")).toString(QStringLiteral("C0"));
    } catch (const std::exception&) {
      return std::nullopt;
    }
    homePath = seenOccurrence(home, context);
  }
  return FeatureHome{home, homePath};
}

} // namespace

QJsonArray profileRefsOf(const Selection& items, const CommandState& state, const CommandContext& context) {
  // Where the feature's component is seen (featureHome()).
  const std::optional<FeatureHome> found = featureHome(state, context);
  if (!found) {
    return refsOf(items); // left to the model
  }
  const QString& home = found->component;
  const QString& homePath = found->path;
  QHash<QString, QString> sketchComponents;
  QJsonArray refs;
  for (const SelectionItem& item : items) {
    QJsonValue ref = item.reference();
    if (item.kind == SelectKind::Profile) {
      if (!sketchComponents.contains(item.owner)) {
        // Empty for no feature the model knows: left to the model.
        sketchComponents.insert(item.owner, componentOfFeature(item.owner, context));
      }
      const QString component = sketchComponents.value(item.owner);
      if (!component.isEmpty() && component != home) {
        const QString source = linkSource(item, component, context);
        // Empty paths (the root) are left out, as the model saves them.
        QJsonObject link;
        if (!source.isEmpty()) {
          link.insert(QStringLiteral("source"), source);
        }
        if (!homePath.isEmpty()) {
          link.insert(QStringLiteral("target"), homePath);
        }
        QJsonObject linked = ref.toObject();
        linked.insert(QStringLiteral("link"), link);
        ref = linked;
      }
    }
    refs.append(ref);
  }
  return refs;
}

void loadProfiles(CommandState& state, const QString& key, const QJsonArray& refs) {
  state.setItems(key, profilesOf(refs));
  keepProfileLinks(state, refs);
}

void keepProfileLinks(CommandState& state, const QJsonArray& refs) {
  QJsonObject kept;
  for (const QJsonValue& value : refs) {
    const QJsonObject ref = value.toObject();
    if (ref.contains(QStringLiteral("link"))) {
      kept.insert(QStringLiteral("target"), str(ref.value(QStringLiteral("link")).toObject(), "target"));
      break;
    }
  }
  // Profiles of the feature's own component (no link): the feature is in
  // their sketch's component, whichever component is active.
  if (kept.isEmpty() && !refs.isEmpty()) {
    const QString sketch = str(refs.first().toObject(), "sketch");
    if (!sketch.isEmpty()) {
      kept.insert(QStringLiteral("sketch"), sketch);
    }
  }
  state.setObject(kProfileTarget, kept);
}

Selection bodiesOf(const QJsonArray& uids) {
  Selection items;
  for (const QJsonValue& uid : uids) {
    items.append({SelectKind::Body, uid.toString(), QString(), QString()});
  }
  return items;
}

QJsonArray names(const Selection& items, SelectKind kind) {
  QJsonArray result;
  for (const SelectionItem& item : items) {
    if (item.kind == kind) {
      result.append(item.name);
    }
  }
  return result;
}

QString oneSketch(const Selection& items, Built& error, const QString& input, const CommandContext& context) {
  // Named, so that the picks of a sketch shown where another lies can be
  // told apart (mitcad#5378).
  const QString several = cmd::severalSketchesText(items, context);
  if (!several.isEmpty()) {
    error = Built::failure(several, input);
    return QString();
  }
  return items.isEmpty() ? QString() : items.first().owner;
}

QString oneBody(const Selection& items, Built& error, const QString& input) {
  QString body;
  for (const SelectionItem& item : items) {
    if (!body.isEmpty() && item.owner != body) {
      error = Built::failure(QObject::tr("Select edges and faces of one body."), input);
      return QString();
    }
    body = item.owner;
  }
  return body;
}

bool distanceIsZero(const CommandState& state, const QString& key) { return state.value(key) == 0.0; }

Built askDistance(bool arrow, const QString& key) {
  return Built::asking(arrow ? QObject::tr("Type a distance or drag the arrow.") : QObject::tr("Type a distance."), key);
}

SelectionItem itemOf(const QJsonValue& ref, const CommandContext& context) {
  if (ref.isString()) {
    const QString uid = ref.toString();
    if (uid == QStringLiteral("xy") || uid == QStringLiteral("xz") || uid == QStringLiteral("yz")) {
      return {SelectKind::Plane, uid, QString(), QStringLiteral("plane")};
    }
    if (uid == QStringLiteral("x") || uid == QStringLiteral("y") || uid == QStringLiteral("z")) {
      return {SelectKind::Axis, uid, QString(), QStringLiteral("axis")};
    }
    if (uid == QStringLiteral("origin")) {
      return {SelectKind::Point, uid, QString(), QStringLiteral("point")};
    }
    try {
      const QString type = context
                               .queryObject({{QStringLiteral("query"), QStringLiteral("datum")},
                                             {QStringLiteral("uid"), uid}})
                               .value(QStringLiteral("type"))
                               .toString();
      if (type == QStringLiteral("plane")) {
        return {SelectKind::Plane, uid, QString(), QStringLiteral("plane")};
      }
      if (type == QStringLiteral("axis")) {
        return {SelectKind::Axis, uid, QString(), QStringLiteral("axis")};
      }
      if (type == QStringLiteral("point")) {
        return {SelectKind::Point, uid, QString(), QStringLiteral("point")};
      }
    } catch (const std::exception&) {
      // Not a datum.
    }
    return SelectionItem();
  }
  const QJsonObject o = ref.toObject();
  // A curve feature's curve as a line (mitcad#5478), as the view and the
  // Browser pick it.
  if (const auto curve = curveFeatureItemOf(ref)) {
    return *curve;
  }
  if (o.contains(QStringLiteral("sketch"))) {
    const QString sketch = str(o, "sketch");
    if (o.contains(QStringLiteral("region"))) {
      return {SelectKind::Profile, sketch, str(o, "region"), QStringLiteral("plane")};
    }
    if (o.contains(QStringLiteral("curve"))) {
      const QString curve = str(o, "curve");
      return {SelectKind::SketchCurve, sketch, curve, sketchCurveType(sketch, curve, context)};
    }
    if (o.contains(QStringLiteral("point"))) {
      return {SelectKind::SketchPoint, sketch, str(o, "point"), QStringLiteral("point")};
    }
    return SelectionItem();
  }
  if (o.contains(QStringLiteral("body"))) {
    const QString body = str(o, "body");
    const auto shape = context.bodyShape(body);
    if (o.contains(QStringLiteral("face"))) {
      const QString face = str(o, "face");
      QString geometry;
      if (shape) {
        const auto found = shape->find_faces(face.toStdString());
        if (!found.empty()) {
          geometry = surfaceType(shape->face(found.front()));
        }
      }
      return {SelectKind::Face, body, face, geometry};
    }
    if (o.contains(QStringLiteral("edge"))) {
      const QString edge = str(o, "edge");
      QString geometry;
      if (shape) {
        const auto found = shape->find_edges(edge.toStdString());
        if (!found.empty()) {
          geometry = curveType(shape->edge(found.front()));
        }
      }
      return {SelectKind::Edge, body, edge, geometry};
    }
    if (o.contains(QStringLiteral("vertex"))) {
      return {SelectKind::Vertex, body, str(o, "vertex"), QStringLiteral("point")};
    }
    if (o.size() == 1) {
      return {SelectKind::Body, body, QString(), QString()};
    }
  }
  return SelectionItem();
}

std::optional<Selection> itemsOf(const QJsonArray& refs, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& ref : refs) {
    const SelectionItem item = itemOf(ref, context);
    if (!item.isValid()) {
      return std::nullopt;
    }
    items.append(item);
  }
  return items;
}

bool isShowable(const QJsonValue& ref, const CommandContext& context) {
  return itemOf(ref, context).isValid();
}

QJsonValue pathOf(const Selection& items, bool chain, Built& error, const QString& input, PathPicks picks) {
  if (items.isEmpty()) {
    return QJsonValue();
  }
  // Picks of several sources, whichever came first (mitcad#4568): the
  // field keeps them for correction, and an input that takes curve
  // features says to join them with Composite Curve.
  const QString mixed = mixedPathProblem(items, picks);
  if (!mixed.isEmpty()) {
    error = Built::failure(mixed, input);
    return QJsonValue();
  }
  const SelectKind kind = items.first().kind;
  // A curve feature (an Intersection Curve's, mitcad#1405), alone.
  if (kind == SelectKind::Feature) {
    return QJsonObject{{QStringLiteral("feature"), items.first().owner}};
  }
  if (kind == SelectKind::Edge) {
    return QJsonObject{{QStringLiteral("body"), items.first().owner},
                       {QStringLiteral("edges"), names(items, SelectKind::Edge)}};
  }
  QJsonObject path{{QStringLiteral("sketch"), items.first().owner},
                   {QStringLiteral("curves"), names(items, SelectKind::SketchCurve)}};
  if (chain) {
    path.insert(QStringLiteral("chain"), true);
  }
  return path;
}

QJsonValue pathOf(const Selection& items, bool chain, Built& error, const QString& input,
                  const CommandContext& context, bool reversed) {
  // A whole 3D sketch (selected in the Browser before the command): its
  // one open route.
  if (items.size() == 1 && (items.first().kind == SelectKind::Sketch ||
                            (items.first().kind == SelectKind::Feature && !isFeatureCurve(items.first())))) {
    const QJsonObject sketch = spatialSketchOf(items.first().owner, context);
    if (!sketch.isEmpty()) {
      QString why;
      const QStringList route = wholeRoute(sketch, &why);
      if (route.isEmpty()) {
        error = Built::failure(why, input);
        return QJsonValue();
      }
      return spatialPath(items.first().owner, route, false, reversed);
    }
  }
  const bool curves = !items.isEmpty() && std::all_of(items.begin(), items.end(), [&items](const SelectionItem& item) {
    return item.kind == SelectKind::SketchCurve && item.owner == items.first().owner;
  });
  if (!curves || !isSpatialSketch(items.first().owner, context)) {
    return pathOf(items, chain, error, input, PathPicks::CurveFeatures);
  }
  QStringList names;
  for (const SelectionItem& item : items) {
    names << item.name;
  }
  return spatialPath(items.first().owner, names, chain, reversed);
}

std::optional<Selection> pathItems(const QJsonValue& path, const CommandContext& context,
                                   bool* chain, bool* reversed) {
  const QJsonObject o = path.toObject();
  Selection items;
  if (chain != nullptr) {
    *chain = o.value(QStringLiteral("chain")).toBool();
  }
  if (reversed != nullptr) {
    *reversed = o.value(QStringLiteral("reversed")).toBool();
  }
  // Curves of a 3D sketch (mitcad#1527), as the view picks them.
  if (const auto parts = spatialPathParts(path)) {
    if (parts->curves.isEmpty()) {
      return std::nullopt;
    }
    const QJsonObject sketch = spatialSketchOf(parts->sketch, context);
    for (const QString& curve : parts->curves) {
      items.append({SelectKind::SketchCurve, parts->sketch, curve,
                    spatialCurve(sketch, curve).value(QStringLiteral("type")).toString()});
    }
    return items;
  }
  if (o.contains(QStringLiteral("sketch"))) {
    const QString sketch = str(o, "sketch");
    QJsonArray curves = o.value(QStringLiteral("curves")).toArray();
    if (o.contains(QStringLiteral("curve"))) {
      curves = {o.value(QStringLiteral("curve"))};
    }
    if (curves.isEmpty()) {
      return std::nullopt; // all curves of the sketch
    }
    for (const QJsonValue& curve : curves) {
      items.append({SelectKind::SketchCurve, sketch, curve.toString(),
                    sketchCurveType(sketch, curve.toString(), context)});
    }
    return items;
  }
  if (o.contains(QStringLiteral("body")) && o.contains(QStringLiteral("edges"))) {
    for (const QJsonValue& edge : o.value(QStringLiteral("edges")).toArray()) {
      const SelectionItem item = itemOf(
          QJsonObject{{QStringLiteral("body"), str(o, "body")}, {QStringLiteral("edge"), edge}}, context);
      items.append(item);
    }
    return items;
  }
  // The curve of an Intersection Curve (mitcad#1405).
  if (o.contains(QStringLiteral("feature"))) {
    // As its curve, which the inputs that take curves tell (mitcad#1417).
    items.append(featureCurveItem(str(o, "feature")));
    return items;
  }
  return std::nullopt;
}

bool curvesOfSeveralSketches(const Selection& items) {
  if (items.isEmpty()) {
    return false;
  }
  for (const SelectionItem& item : items) {
    if (item.kind != SelectKind::SketchCurve) {
      return false;
    }
  }
  return std::any_of(items.begin(), items.end(),
                     [&items](const SelectionItem& item) { return item.owner != items.first().owner; });
}

QJsonArray profileCurvesOf(const Selection& curves, bool chain) {
  QStringList sketches;
  for (const SelectionItem& item : curves) {
    if (item.kind == SelectKind::SketchCurve && !sketches.contains(item.owner)) {
      sketches << item.owner;
    }
  }
  QJsonArray entries;
  for (const QString& sketch : std::as_const(sketches)) {
    QJsonArray ids;
    for (const SelectionItem& item : curves) {
      if (item.kind == SelectKind::SketchCurve && item.owner == sketch) {
        ids.append(item.name);
      }
    }
    QJsonObject entry{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curves"), ids}};
    if (chain) {
      entry.insert(QStringLiteral("chain"), true);
    }
    entries.append(entry);
  }
  return entries;
}

std::optional<Selection> profileCurvesItems(const QJsonValue& entries, const CommandContext& context,
                                            bool* chain) {
  Selection items;
  std::optional<bool> chained;
  for (const QJsonValue& value : entries.toArray()) {
    const QJsonObject entry = value.toObject();
    const bool own = entry.value(QStringLiteral("chain")).toBool();
    if (entry.contains(QStringLiteral("portions")) || (chained && *chained != own)) {
      return std::nullopt;
    }
    chained = own;
    const auto curves = pathItems(entry, context);
    if (!curves) {
      return std::nullopt;
    }
    items += *curves;
  }
  if (items.isEmpty()) {
    return std::nullopt;
  }
  if (chain != nullptr) {
    *chain = chained.value_or(false);
  }
  return items;
}

QString spatialLoopEntries(const Selection& profiles, const CommandState& state, const CommandContext& context,
                           QJsonArray& entries) {
  entries = QJsonArray();
  if (!holdsSpatialLoop(profiles, context)) {
    return QString();
  }
  const QString sketch = profiles.first().owner;
  const QString name = context.featureName(sketch);
  // No link carries a profile of curves into another component's feature.
  const std::optional<FeatureHome> home = featureHome(state, context);
  const QString component = componentOfFeature(sketch, context);
  if (home && !component.isEmpty() && component != home->component) {
    return QObject::tr("The selected profile lies out of the sketch plane of %1, a sketch of another component: "
                       "activate that component to use it.")
        .arg(name);
  }
  std::optional<PlaneFrame> plane;
  QJsonArray curves;
  QJsonArray portions;
  for (const SelectionItem& item : profiles) {
    const std::optional<CommandContext::SpatialLoop> loop = spatialLoopOf(item, context);
    const std::optional<PlaneFrame> frame = loop ? frameOf(item, context) : std::nullopt;
    if (!frame || (plane && (!plane->normal.IsParallel(frame->normal, 1e-6) ||
                             std::abs(gp_Vec(plane->origin, frame->origin).Dot(gp_Vec(plane->normal))) > 1e-4))) {
      return QObject::tr("The selected profiles of %1 lie in different planes: select profiles of one plane.")
          .arg(name);
    }
    plane = plane ? plane : frame;
    for (const QJsonValue& curve : loop->entry.value(QStringLiteral("curves")).toArray()) {
      if (curves.contains(curve)) {
        return QObject::tr("The selected profiles of %1 share a curve: select profiles that have no curve in common.")
            .arg(name);
      }
      curves.append(curve);
    }
    for (const QJsonValue& portion : loop->entry.value(QStringLiteral("portions")).toArray()) {
      portions.append(portion);
    }
  }
  QJsonObject entry{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curves"), curves}};
  if (!portions.isEmpty()) {
    entry.insert(QStringLiteral("portions"), portions);
  }
  entries.append(entry);
  return QString();
}

bool sketchCurvesAlone(const Selection& items) {
  return !items.isEmpty() && std::all_of(items.begin(), items.end(), [](const SelectionItem& item) {
    return item.kind == SelectKind::SketchCurve;
  });
}

bool sketchesOnOnePlane(const QString& a, const QString& b, const CommandContext& context) {
  if (a == b) {
    return true;
  }
  // The planar `sketch` query's frames, in the sketches' component; a 3D
  // sketch has none (frameOf).
  const auto frame = [&context](const QString& uid) {
    return frameOf(SelectionItem{SelectKind::Sketch, uid, QString(), QString()}, context);
  };
  const std::optional<PlaneFrame> first = frame(a);
  const std::optional<PlaneFrame> second = frame(b);
  if (!first || !second || !first->normal.IsParallel(second->normal, 1e-9)) {
    return false;
  }
  return std::abs(gp_Vec(first->origin, second->origin).Dot(gp_Vec(first->normal))) < 1e-6;
}

// ---------------------------------------------------------------------------
// Kinds of geometry

bool isLine(const SelectionItem& item) { return item.geometry == QStringLiteral("line"); }

bool isPlanar(const SelectionItem& item) {
  return item.kind == SelectKind::Plane ||
         (item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane"));
}

bool isCircular(const SelectionItem& item) {
  return item.geometry == QStringLiteral("circle") || item.geometry == QStringLiteral("arc");
}

bool isPathItem(const SelectionItem& item) { return item.kind != SelectKind::Feature || isFeatureCurve(item); }

bool isAxial(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Axis:
    return true;
  case SelectKind::Edge:
    return isLine(item) || isCircular(item);
  case SelectKind::SketchCurve:
    return isLine(item);
  case SelectKind::Face:
    return item.geometry == QStringLiteral("cylinder") || item.geometry == QStringLiteral("cone") ||
           item.geometry == QStringLiteral("torus");
  default:
    return false;
  }
}

bool isPointLike(const SelectionItem& item) {
  return item.kind == SelectKind::Point || item.kind == SelectKind::Vertex ||
         item.kind == SelectKind::SketchPoint;
}

bool isStraightLine(const SelectionItem& item) {
  return item.kind == SelectKind::Axis ||
         ((item.kind == SelectKind::Edge || item.kind == SelectKind::SketchCurve) &&
          item.geometry == QStringLiteral("line"));
}

// ---------------------------------------------------------------------------
// Operations

const Choices kOperations = {{QStringLiteral("new_body"), QStringLiteral("New Body")},
                             {QStringLiteral("join"), QStringLiteral("Join")},
                             {QStringLiteral("cut"), QStringLiteral("Cut")},
                             {QStringLiteral("intersect"), QStringLiteral("Intersect")},
                             {QStringLiteral("new_component"), QStringLiteral("New Component")}};

const Choices kAreaOperations = {{QStringLiteral("new_body"), QStringLiteral("New Body")},
                                 {QStringLiteral("new_bodies"), QStringLiteral("New Bodies")},
                                 {QStringLiteral("join"), QStringLiteral("Join")},
                                 {QStringLiteral("cut"), QStringLiteral("Cut")},
                                 {QStringLiteral("intersect"), QStringLiteral("Intersect")},
                                 {QStringLiteral("new_component"), QStringLiteral("New Component")},
                                 {QStringLiteral("new_components"), QStringLiteral("New Components")}};

QVector<InputDef> operationInputs(bool newComponent) {
  Choices choices = kOperations;
  if (!newComponent) {
    choices.removeLast();
  }
  return {choiceInput(QStringLiteral("operation"), QObject::tr("Operation"), choices, kNewBody)
              .withTooltip(QObject::tr("Whether the shape makes a new body or joins, cuts or intersects the bodies "
                                       "under Objects")),
          selectionInput(QStringLiteral("objects"), QObject::tr("Objects"), SelectKind::Body, 0, 0)
              .withoutMeshes()
              // None picked: every eligible body (mitcad#3545).
              .withTargetScope()
              .withTooltip(QObject::tr("The bodies the shape joins, cuts or intersects; none picked: all eligible "
                                       "bodies"))
              // A Join or Intersect leaves hidden bodies out (mitcad#8054).
              .withTooltipFor([](const CommandState& state) {
                return hiddenTargetsLeftOut(state)
                           ? QObject::tr("The bodies the shape joins, cuts or intersects; none picked: all shown "
                                         "bodies")
                           : QObject::tr("The bodies the shape joins, cuts or intersects; none picked: all eligible "
                                         "bodies");
              })
              .withVisible([](const CommandState& state) {
                return !operationMakesBodies(state.choice(QStringLiteral("operation")));
              })};
}

QVector<InputDef> areaOperationInputs(std::function<bool(const CommandState&)> oneArea) {
  QVector<InputDef> inputs = operationInputs();
  InputDef& operation = inputs[0];
  operation.choices = kAreaOperations;
  operation.tooltip =
      QObject::tr("New Body joins areas that touch; New Bodies and New Components make one of each area");
  return {inputs[0].withChoices([oneArea](const CommandState& state) {
            const bool one = oneArea(state);
            Choices offered;
            for (const auto& [value, label] : kAreaOperations) {
              if (!one || (value != QStringLiteral("new_bodies") && value != QStringLiteral("new_components"))) {
                const QByteArray source = label.toUtf8();
                offered.append({value, QCoreApplication::translate("Choice", source.constData())});
              }
            }
            return offered;
          }),
          inputs[1]};
}

void keepOfferedOperation(CommandState& state, bool oneArea) {
  const QString operation = state.choice(QStringLiteral("operation"));
  if (!oneArea) {
    return;
  }
  // Of one area the two make what these make.
  if (operation == QStringLiteral("new_bodies")) {
    state.setChoice(QStringLiteral("operation"), kNewBody);
  } else if (operation == QStringLiteral("new_components")) {
    state.setChoice(QStringLiteral("operation"), QStringLiteral("new_component"));
  }
}

void loadOperation(const QJsonObject& def, CommandState& state) {
  state.setChoice(QStringLiteral("operation"), def.value(QStringLiteral("operation")).toString(kNewBody));
  state.setItems(QStringLiteral("objects"),
                 bodiesOf(def.value(QStringLiteral("participants")).toArray()));
}

// Keep Appearances of a join (mitcad#5765): where the join merges several
// bodies into one, the faces of those merged into the first keep their
// looks (the model's `keep_appearances`, reference/solid-features.md "Faces
// keeping tool appearances").
bool joinsByOperation(const CommandState& state) {
  return state.choice(QStringLiteral("operation")) == QStringLiteral("join");
}

InputDef keepAppearancesInput(std::function<bool(const CommandState&)> joins) {
  return checkInput(QStringLiteral("keep_appearances"), QObject::tr("Keep Appearances"), false)
      .withTooltip(QObject::tr("The faces of the bodies joined into the first keep their appearances; off: "
                               "the first's"))
      .withVisible(std::move(joins));
}

void addKeepAppearances(QJsonObject& def, const CommandState& state, bool joins) {
  // Off, or an operation that joins nothing: left out.
  if (joins && state.checked(QStringLiteral("keep_appearances"))) {
    def.insert(QStringLiteral("keep_appearances"), true);
  }
}

void addKeepAppearances(QJsonObject& def, const CommandState& state) {
  addKeepAppearances(def, state, joinsByOperation(state));
}

void loadKeepAppearances(const QJsonObject& def, CommandState& state) {
  state.setChecked(QStringLiteral("keep_appearances"), def.value(QStringLiteral("keep_appearances")).toBool());
}

// ---------------------------------------------------------------------------
// Objects

QVector<InputDef> objectInputs(const QString& suffix, std::function<bool(const CommandState&)> shown,
                               bool points) {
  const QString object = QStringLiteral("object") + suffix;
  // Points and straight lines stand for the plane through them (mitcad#1329).
  const SelectFilter kinds = SelectKind::Plane | SelectKind::Face | SelectKind::Body |
                             (points ? kPointKinds | kStraightLineKinds : SelectFilter(SelectKind::None));
  const auto kindIs = [object](SelectKind kind) {
    return [object, kind](const CommandState& state) {
      const Selection& items = state.items(object);
      return !items.isEmpty() && items.first().kind == kind;
    };
  };
  const auto faceShown = kindIs(SelectKind::Face);
  const auto bodyShown = kindIs(SelectKind::Body);
  return {
      selectionInput(object, QObject::tr("Object"), kinds, 1, 1)
          .withoutMeshes()
          // A face of another component in front of an origin plane is
          // the pick while a component is active (mitcad#762).
          .withPlanesByDepth()
          // Of edges and sketch curves only straight lines.
          .withAccepts([](const SelectionItem& item) {
            return (item.kind != SelectKind::Edge && item.kind != SelectKind::SketchCurve) || isStraightLine(item);
          })
          .withTooltip(points ? QObject::tr("A plane, face, body, sketch or construction point, vertex or straight "
                                            "line the extent ends at")
                              : QObject::tr("A plane, a face or a body the extent ends at"))
          .withVisible(shown),
      choiceInput(object + QStringLiteral("_extend"), QObject::tr("Extend"),
                  {{QStringLiteral("selected"), QStringLiteral("To Selected Face")},
                   {QStringLiteral("adjacent"), QStringLiteral("To Adjacent Faces")}},
                  QStringLiteral("selected"))
          .withTooltip(QObject::tr("The face's surface continued, or the face and the faces next to it"))
          .withVisible([shown, faceShown](const CommandState& s) { return shown(s) && faceShown(s); }),
      choiceInput(object + QStringLiteral("_body"), QObject::tr("Body Extent"),
                  {{QStringLiteral("to_body"), QStringLiteral("To Body")},
                   {QStringLiteral("through_body"), QStringLiteral("Through Body")}},
                  QStringLiteral("to_body"))
          .withTooltip(QObject::tr("To Body: ends at the first face of the body reached. Through Body: at its "
                                   "last one"))
          .withVisible([shown, bodyShown](const CommandState& s) { return shown(s) && bodyShown(s); }),
  };
}

QJsonObject objectOf(const CommandState& state, const QString& suffix) {
  const QString key = QStringLiteral("object") + suffix;
  const SelectionItem& item = state.items(key).first();
  // The model's defaults (false) are left out, as it saves them.
  switch (item.kind) {
  case SelectKind::Face: {
    QJsonObject object{{QStringLiteral("type"), QStringLiteral("face")},
                       {QStringLiteral("body"), item.owner},
                       {QStringLiteral("face"), item.name}};
    if (state.choice(key + QStringLiteral("_extend")) == QStringLiteral("adjacent")) {
      object.insert(QStringLiteral("chained"), true);
    }
    return object;
  }
  case SelectKind::Body: {
    QJsonObject object{{QStringLiteral("type"), QStringLiteral("body")}, {QStringLiteral("body"), item.owner}};
    if (state.choice(key + QStringLiteral("_body")) == QStringLiteral("through_body")) {
      object.insert(QStringLiteral("through"), true);
    }
    return object;
  }
  case SelectKind::Vertex:
  case SelectKind::SketchPoint:
  case SelectKind::Point:
    // The plane through the point (mitcad#1329), kept by the point's name.
    return {{QStringLiteral("type"), QStringLiteral("point")}, {QStringLiteral("point"), item.reference()}};
  case SelectKind::Edge:
  case SelectKind::SketchCurve:
  case SelectKind::Axis:
    // The plane through a straight line parallel to the profiles (mitcad#1329).
    return {{QStringLiteral("type"), QStringLiteral("line")}, {QStringLiteral("line"), item.reference()}};
  default:
    return {{QStringLiteral("type"), QStringLiteral("plane")}, {QStringLiteral("plane"), item.reference()}};
  }
}

bool loadObject(const QJsonObject& object, CommandState& state, const QString& suffix,
                const CommandContext& context) {
  const QString key = QStringLiteral("object") + suffix;
  const QString type = str(object, "type");
  SelectionItem item;
  if (type == QStringLiteral("plane")) {
    item = itemOf(object.value(QStringLiteral("plane")), context);
  } else if (type == QStringLiteral("point")) {
    item = itemOf(object.value(QStringLiteral("point")), context);
    if (!isPointLike(item)) {
      return false;
    }
  } else if (type == QStringLiteral("line")) {
    item = itemOf(object.value(QStringLiteral("line")), context);
    if (!isStraightLine(item)) {
      return false;
    }
  } else if (type == QStringLiteral("face")) {
    item = itemOf(QJsonObject{{QStringLiteral("body"), object.value(QStringLiteral("body"))},
                              {QStringLiteral("face"), object.value(QStringLiteral("face"))}},
                  context);
    state.setChoice(key + QStringLiteral("_extend"), object.value(QStringLiteral("chained")).toBool()
                                                         ? QStringLiteral("adjacent")
                                                         : QStringLiteral("selected"));
  } else if (type == QStringLiteral("body")) {
    item = {SelectKind::Body, str(object, "body"), QString(), QString()};
    state.setChoice(key + QStringLiteral("_body"), object.value(QStringLiteral("through")).toBool()
                                                       ? QStringLiteral("through_body")
                                                       : QStringLiteral("to_body"));
  }
  if (!item.isValid()) {
    return false;
  }
  state.setItems(key, {item});
  return true;
}

bool objectShowable(const QJsonObject& object, const CommandContext& context) {
  const QString type = str(object, "type");
  if (type == QStringLiteral("point")) {
    // A sketch point, a vertex or a construction point (mitcad#1329); a
    // fixed point has no pick to show.
    return isPointLike(itemOf(object.value(QStringLiteral("point")), context));
  }
  if (type == QStringLiteral("line")) {
    // A sketch line, a straight edge or an axis; a fixed axis has no pick.
    return isStraightLine(itemOf(object.value(QStringLiteral("line")), context));
  }
  return type != QStringLiteral("plane") || isShowable(object.value(QStringLiteral("plane")), context);
}

// Objects of other components (mitcad#762).

bool addObjectLink(QJsonObject& links, const SelectionItem& item, const QString& here) {
  if ((item.kind != SelectKind::Face && item.kind != SelectKind::Body) || item.occurrence == here) {
    return true;
  }
  // Empty paths (the root) are left out, as the model saves them.
  QJsonObject link;
  if (!item.occurrence.isEmpty()) {
    link.insert(QStringLiteral("source"), item.occurrence);
  }
  if (!here.isEmpty()) {
    link.insert(QStringLiteral("target"), here);
  }
  if (links.contains(item.owner) && links.value(item.owner).toObject() != link) {
    return false;
  }
  links.insert(item.owner, link);
  return true;
}

void linkObject(SelectionItem& item, const QJsonObject& links) {
  if ((item.kind == SelectKind::Face || item.kind == SelectKind::Body) && links.contains(item.owner)) {
    item.occurrence = str(links.value(item.owner).toObject(), "source");
  }
}

namespace {

// The component of the profiles' sketch (a feature of the model): "C0" for
// the root's; empty when the query fails.
QString sketchComponentOf(const Selection& profiles, const CommandContext& context) {
  return profiles.isEmpty() ? QString() : componentOfFeature(profiles.first().owner, context);
}

// An edited feature's links' target, kept by keepLinksTarget().
const QString kLinksTarget = QStringLiteral("object_links_target");

} // namespace

QString profilesOccurrence(const Selection& profiles, const CommandContext& context) {
  if (profiles.isEmpty()) {
    return QString();
  }
  const SelectionItem& first = profiles.first();
  if (!first.occurrence.isEmpty()) {
    return first.occurrence;
  }
  // A profile the command took itself (the newest one) or loaded: where
  // the view draws its sketch.
  const QString component = sketchComponentOf(profiles, context);
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return QString();
  }
  return linkSource(first, component, context);
}

void keepLinksTarget(CommandState& state, const QJsonObject& links) {
  QJsonObject kept;
  if (!links.isEmpty()) {
    kept.insert(QStringLiteral("target"), str(links.constBegin().value().toObject(), "target"));
  }
  state.setObject(kLinksTarget, kept);
}

QString linksOccurrence(const Selection& profiles, const CommandState& state, const CommandContext& context) {
  // Profiles of another component's sketch (mitcad#3553): the feature is in
  // its own component, where the profiles' links lead (featureHome(): the
  // active one for a new feature, an edited feature's where its links saw
  // it), and so are its objects' links (mitcad#3585). A face or a body
  // picked where the profiles are then gets a link too.
  const QString component = sketchComponentOf(profiles, context);
  if (!component.isEmpty()) {
    const std::optional<FeatureHome> home = featureHome(state, context);
    if (home && home->component != component) {
      return home->path;
    }
  }
  // The session sets a profile's occurrence to the first one of its
  // sketch's component (canonical picks): an edit keeps the target its
  // links had, while that occurrence still places the sketch's component.
  const QJsonObject kept = state.object(kLinksTarget);
  if (kept.contains(QStringLiteral("target"))) {
    const QString target = str(kept, "target");
    if (!component.isEmpty() && component == occurrenceComponent(target, context)) {
      return target;
    }
  }
  return profilesOccurrence(profiles, context);
}

QString occurrenceComponent(const QString& path, const CommandContext& context) {
  if (path.isEmpty()) {
    return QStringLiteral("C0");
  }
  QString component;
  eachOccurrence(context, [&path, &component](const QJsonObject& node, const QString& at) {
    if (at == path) {
      component = str(node, "component");
    }
  });
  return component;
}

QString seenOccurrence(const QString& component, const CommandContext& context) {
  try {
    return seenOccurrencePath(componentsOf(context), component);
  } catch (const std::exception&) {
    return QString(); // no occurrences then
  }
}

QString contextToWrite(const QString& component, const CommandContext& context) {
  try {
    return contextPathToWrite(componentsOf(context), component);
  } catch (const std::exception&) {
    return QString(); // the model takes the first occurrence
  }
}

QString linkSource(const SelectionItem& item, const QString& component, const CommandContext& context) {
  if (occurrenceComponent(item.occurrence, context) == component) {
    return item.occurrence;
  }
  const QString drawn = context.profileOccurrence(item.owner);
  return occurrenceComponent(drawn, context) == component ? drawn : seenOccurrence(component, context);
}

// Construction planes of other components (mitcad#772).

QString planeComponent(const SelectionItem& item, const CommandContext& context) {
  const QString& owner = item.owner;
  if (item.kind != SelectKind::Plane || owner == QStringLiteral("xy") || owner == QStringLiteral("xz") ||
      owner == QStringLiteral("yz")) {
    return QString(); // an origin plane is every component's own
  }
  return componentOfFeature(owner, context);
}

QString foreignPlane(const SelectionItem& item, const Selection& profiles, const CommandState& state,
                     const CommandContext& context) {
  const QString at = planeComponent(item, context);
  if (at.isEmpty()) {
    return QString();
  }
  // The feature is in its own component (featureHome()): its profiles'
  // sketch's, or, for profiles of another component's sketch, the one
  // their links lead to (mitcad#3553), whose planes it takes (mitcad#3585).
  // A face profile's component is not known here: left to the model.
  QString own = sketchComponentOf(profiles, context);
  if (!own.isEmpty()) {
    if (const std::optional<FeatureHome> home = featureHome(state, context)) {
      own = home->component;
    }
  }
  if (own.isEmpty() || own == at) {
    return QString();
  }
  QString name = item.owner;
  try {
    name = context
               .queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), item.owner}})
               .value(QStringLiteral("name"))
               .toString(item.owner);
  } catch (const std::exception&) {
    // Its uid then.
  }
  return QObject::tr("%1 is in %2: pick a plane of %3, or a face of %2.")
      .arg(name, componentName(at, context), componentName(own, context));
}

QString foreignPoint(const SelectionItem& item, const QString& here) {
  // The origin point and axes are every component's own.
  const bool origin = item.owner == QStringLiteral("origin") || item.owner == QStringLiteral("x") ||
                      item.owner == QStringLiteral("y") || item.owner == QStringLiteral("z");
  if ((!isPointLike(item) && !isStraightLine(item)) || origin || item.occurrence == here) {
    return QString();
  }
  return QObject::tr("Pick a point or a line where the profiles are: one of another occurrence is not taken.");
}

QString slantedLine(const SelectionItem& item, const Selection& profiles, const CommandContext& context) {
  if (!isStraightLine(item)) {
    return QString();
  }
  const auto line = axisOf(item, context);
  const auto normal = profileNormal(profiles, context);
  if (!line || !normal) {
    return QString(); // the model's check then says it
  }
  // How far the line leans out of the planes parallel to the profiles
  // (the model's LINE_ANGLE, 1e-6 rad).
  const double off = std::asin(std::min(1.0, std::abs(line->second.Dot(normal->second))));
  if (off <= 1e-6) {
    return QString();
  }
  return QObject::tr("The line is %1 degrees off the profiles' plane: pick a line parallel to it.")
      .arg(off * 180.0 / 3.14159265358979323846, 0, 'f', 3);
}

// ---------------------------------------------------------------------------
// Values

void loadValue(CommandState& state, const QString& key, const QJsonValue& slot,
               const QJsonObject& def, const CommandContext& context) {
  if (slot.isNull() || slot.isUndefined()) {
    return;
  }
  const QString text = context.valueText(slot, def.value(QStringLiteral("uid")).toString());
  state.setText(key, text);
  // The feature's own parameter shows its expression: its name goes with
  // the label (mitcad#231).
  if (slot.isString() && text != slot.toString()) {
    state.setParameterName(key, slot.toString());
  }
}

QString negated(const QString& expression) {
  static const QRegularExpression number(QStringLiteral(R"(^\s*([-+]?)\s*(\d+\.?\d*|\.\d+)(.*)$)"));
  const auto match = number.match(expression);
  if (match.hasMatch() && !match.captured(3).contains(QRegularExpression(QStringLiteral("[-+*/^()]")))) {
    return (match.captured(1) == QStringLiteral("-") ? QString() : QStringLiteral("-")) + match.captured(2) +
           match.captured(3);
  }
  return QStringLiteral("-(%1)").arg(expression);
}

bool nonZero(const CommandState& state, const QString& key) {
  const double value = state.value(key);
  return std::isfinite(value) && value != 0.0;
}

bool zeroOrNone(const QJsonValue& slot) {
  return slot.isUndefined() || slot.isNull() || (slot.isDouble() && slot.toDouble() == 0.0);
}

void loadCount(CommandState& state, const QString& key, const QJsonValue& slot,
               const QJsonObject& def, const CommandContext& context) {
  // A count the definition does not have keeps the input's default (an
  // earlier gear without profile_shift or mate_teeth, mitcad#656).
  if (slot.isNull() || slot.isUndefined()) {
    return;
  }
  if (slot.isDouble()) {
    state.setText(key, number(slot.toDouble()));
    return;
  }
  const QString name = slot.toString();
  const QString owner = def.value(QStringLiteral("uid")).toString();
  for (const QJsonValue& value : context.queryArray(QStringLiteral("parameters"))) {
    const QJsonObject parameter = value.toObject();
    if (parameter.value(QStringLiteral("name")).toString() != name) {
      continue;
    }
    // The feature's own count shows its expression, with its name by the
    // label (its parameter is unitless, mitcad#662); a borrowed one its name.
    if (parameter.value(QStringLiteral("owner")).toString() == owner) {
      state.setText(key, parameter.value(QStringLiteral("expression")).toString());
      state.setParameterName(key, name);
    } else {
      state.setText(key, name);
    }
    return;
  }
  state.setText(key, name);
}

// ---------------------------------------------------------------------------
// The model

// newestProfile: ProfilePicks.cpp (with its unit test, mitcad#2087).

bool hasProfiles(const CommandContext& context) {
  return !context.queryArray(QStringLiteral("profiles")).isEmpty();
}

bool hasBodies(const CommandContext& context) {
  return !context.queryArray(QStringLiteral("bodies")).isEmpty();
}

bool hasSketches(const CommandContext& context, bool spatial) {
  const QJsonArray features = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                  .value(QStringLiteral("features"))
                                  .toArray();
  return std::any_of(features.begin(), features.end(), [spatial](const QJsonValue& feature) {
    const QString type = feature.toObject().value(QStringLiteral("type")).toString();
    return type == QStringLiteral("sketch") || (spatial && type == QStringLiteral("spatial_sketch"));
  });
}

bool hasFeatureCurves(const CommandContext& context) {
  const QJsonArray features = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                  .value(QStringLiteral("features"))
                                  .toArray();
  // The model's mark of a curve feature (mitcad#5358), or its type.
  return std::any_of(features.begin(), features.end(), [](const QJsonValue& feature) {
    const QJsonObject o = feature.toObject();
    return o.value(QStringLiteral("curve_feature")).toBool() ||
           DocumentSnapshot::Feature::makesCurve(o.value(QStringLiteral("type")).toString());
  });
}

QJsonObject componentsOf(const CommandContext& context) {
  return context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
}

QString componentName(const QString& uid, const CommandContext& context) {
  try {
    for (const QJsonValue& value : componentsOf(context).value(QStringLiteral("components")).toArray()) {
      if (str(value.toObject(), "uid") == uid) {
        return str(value.toObject(), "name");
      }
    }
  } catch (const std::exception&) {
    // The uid then.
  }
  return uid;
}

void eachOccurrence(const CommandContext& context,
                    const std::function<void(const QJsonObject&, const QString&)>& visit) {
  std::function<void(const QJsonArray&, const QString&)> walk = [&](const QJsonArray& level, const QString& parent) {
    for (const QJsonValue& value : level) {
      const QJsonObject node = value.toObject();
      const QString path = parent.isEmpty() ? str(node, "uid") : parent + QLatin1Char('/') + str(node, "uid");
      visit(node, path);
      walk(node.value(QStringLiteral("children")).toArray(), path);
    }
  };
  try {
    walk(componentsOf(context).value(QStringLiteral("occurrences")).toArray(), QString());
  } catch (const std::exception&) {
    // No occurrences then.
  }
}

// ---------------------------------------------------------------------------
// Geometry

std::optional<gp_Pnt> centerOf(const Selection& items, const CommandContext& context) {
  Bnd_Box box;
  for (const SelectionItem& item : items) {
    const TopoDS_Shape shape = context.itemShape(item);
    if (!shape.IsNull()) {
      BRepBndLib::Add(shape, box);
    }
  }
  if (box.IsVoid()) {
    return std::nullopt;
  }
  return gp_Pnt((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0);
}

std::optional<PlaneFrame> frameOf(const SelectionItem& item, const CommandContext& context) {
  PlaneFrame frame;
  if (item.kind == SelectKind::Plane) {
    try {
      // A definition's fixed plane has its frame in itself (mitcad#1137).
      const QJsonObject datum =
          isFixedPlane(item) ? fixedPlaneDatum(item.reference().toObject())
                             : context.queryObject({{QStringLiteral("query"), QStringLiteral("datum")},
                                                    {QStringLiteral("uid"), item.owner}});
      if (datum.isEmpty()) {
        return std::nullopt;
      }
      frame.origin = pointOf(datum.value(QStringLiteral("origin")));
      frame.normal = gp_Dir(vectorOf(datum.value(QStringLiteral("normal"))));
      frame.x = gp_Dir(vectorOf(datum.value(QStringLiteral("x_axis"))));
      frame.y = gp_Dir(vectorOf(datum.value(QStringLiteral("y_axis"))));
      return frame;
    } catch (const std::exception&) {
      return std::nullopt;
    }
  }
  if (item.kind == SelectKind::Profile || item.kind == SelectKind::Sketch) {
    try {
      // A 3D sketch's loop out of its sketch plane in its own (mitcad#7383).
      const std::optional<CommandContext::SpatialLoop> loop = spatialLoopOf(item, context);
      const QJsonObject axes =
          loop ? loop->frame
               : context
                     .queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                   {QStringLiteral("uid"), item.owner}})
                     .value(QStringLiteral("frame"))
                     .toObject();
      if (axes.isEmpty()) {
        return std::nullopt;
      }
      frame.origin = pointOf(axes.value(QStringLiteral("origin")));
      frame.x = gp_Dir(vectorOf(axes.value(QStringLiteral("x_axis"))));
      frame.y = gp_Dir(vectorOf(axes.value(QStringLiteral("y_axis"))));
      frame.normal = gp_Dir(vectorOf(axes.value(QStringLiteral("normal"))));
      return frame;
    } catch (const std::exception&) {
      return std::nullopt;
    }
  }
  if (item.kind != SelectKind::Face) {
    return std::nullopt;
  }
  const TopoDS_Shape shape = context.itemShape(item);
  TopExp_Explorer faces(shape, TopAbs_FACE);
  if (!faces.More()) {
    return std::nullopt;
  }
  const TopoDS_Face face = TopoDS::Face(faces.Current());
  // A planar spline too (a sheet body's wall, mitcad#1537); the normal
  // outward.
  const std::optional<gp_Pln> planar = geometry::face_plane(face);
  if (!planar) {
    return std::nullopt;
  }
  const gp_Pln plane = *planar;
  const gp_Dir normal = plane.Axis().Direction();
  // As the model frames a face: the origin projected onto it, x along +X
  // projected (+Y when it faces X).
  const gp_Pnt on = plane.Location();
  frame.origin = gp_Pnt(gp_Pnt(0, 0, 0).XYZ() -
                        normal.XYZ() * gp_Vec(on, gp_Pnt(0, 0, 0)).Dot(gp_Vec(normal)));
  gp_Vec x = gp_Vec(1, 0, 0) - gp_Vec(normal) * normal.X();
  if (x.Magnitude() < 1e-9) {
    x = gp_Vec(0, 1, 0) - gp_Vec(normal) * normal.Y();
  }
  frame.normal = normal;
  frame.x = gp_Dir(x);
  frame.y = normal.Crossed(frame.x);
  return frame;
}

std::optional<std::pair<gp_Pnt, gp_Dir>> faceNormal(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face) {
    return std::nullopt;
  }
  // A planar face as before: its middle, its normal.
  if (const std::optional<PlaneFrame> frame = frameOf(item, context)) {
    const std::optional<gp_Pnt> center = centerOf({item}, context);
    if (!center) {
      return std::nullopt;
    }
    return std::make_pair(*center, frame->normal);
  }
  // A curved face (mitcad#2478): its box's middle may be off the face (a
  // cone's lies on its axis), so a point on it and the normal there.
  const TopoDS_Shape shape = context.itemShape(item);
  TopExp_Explorer faces(shape, TopAbs_FACE);
  if (!faces.More()) {
    return std::nullopt;
  }
  const std::optional<geometry::SurfacePoint> inner = geometry::face_inner_point(TopoDS::Face(faces.Current()));
  if (!inner) {
    return std::nullopt;
  }
  return std::make_pair(inner->point, inner->normal);
}

std::optional<std::pair<gp_Pnt, gp_Dir>> axisOf(const SelectionItem& item,
                                                 const CommandContext& context) {
  if (item.kind == SelectKind::Axis) {
    try {
      // A definition's fixed axis has its line in itself (mitcad#6685).
      const QJsonObject datum =
          isFixedAxis(item) ? fixedAxisDatum(item.reference().toObject())
                            : context.queryObject({{QStringLiteral("query"), QStringLiteral("datum")},
                                                   {QStringLiteral("uid"), item.owner}});
      if (datum.isEmpty()) {
        return std::nullopt;
      }
      return std::make_pair(pointOf(datum.value(QStringLiteral("origin"))),
                            gp_Dir(vectorOf(datum.value(QStringLiteral("direction")))));
    } catch (const std::exception&) {
      return std::nullopt;
    }
  }
  const TopoDS_Shape shape = context.itemShape(item);
  if (shape.IsNull()) {
    return std::nullopt;
  }
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (item.kind != SelectKind::Face && edges.More()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    // A straight spline too (a sheet body's edge, mitcad#1537).
    if (curve.GetType() == GeomAbs_Line || geometry::is_straight(TopoDS::Edge(edges.Current()))) {
      const gp_Pnt a = curve.Value(curve.FirstParameter());
      const gp_Pnt b = curve.Value(curve.LastParameter());
      if (a.Distance(b) > 1e-9) {
        return std::make_pair(a, gp_Dir(gp_Vec(a, b)));
      }
    }
    if (curve.GetType() == GeomAbs_Circle) {
      const gp_Ax1 axis = curve.Circle().Axis();
      return std::make_pair(axis.Location(), axis.Direction());
    }
    return std::nullopt;
  }
  TopExp_Explorer faces(shape, TopAbs_FACE);
  if (!faces.More()) {
    return std::nullopt;
  }
  const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
    return std::make_pair(surface.Cylinder().Axis().Location(), surface.Cylinder().Axis().Direction());
  case GeomAbs_Cone:
    return std::make_pair(surface.Cone().Axis().Location(), surface.Cone().Axis().Direction());
  case GeomAbs_Torus:
    return std::make_pair(surface.Torus().Axis().Location(), surface.Torus().Axis().Direction());
  default:
    return std::nullopt;
  }
}

namespace {

// The middle of a sketch's selected profiles on the cylindrical or conical
// face the sketch lies on (mitcad#1768), and the face's normal out of the
// material there, in the sketch's component's coordinates (mitcad#1908):
// the center of the regions' areas in the sketch's developed coordinates
// (the `profiles` query's measures) put onto the face by the model's map
// (the `sketch_surface` query's points). None when no region is found.
std::optional<std::pair<gp_Pnt, gp_Dir>> profilesOnFace(const Selection& profiles,
                                                        const CommandContext& context) {
  const QString sketch = profiles.first().owner;
  QStringList regions;
  for (const SelectionItem& item : profiles) {
    if (item.kind == SelectKind::Profile && item.owner == sketch) {
      regions << item.name;
    }
  }
  const QJsonArray all = context
                             .query({{QStringLiteral("query"), QStringLiteral("profiles")},
                                     {QStringLiteral("sketch"), sketch},
                                     {QStringLiteral("measures"), true},
                                     {QStringLiteral("texts"), true}})
                             .toArray();
  double area = 0.0;
  double u = 0.0;
  double v = 0.0;
  for (const QJsonValue& value : all) {
    const QJsonObject region = value.toObject();
    // A whole text stands for each of its letters (mitcad#7368).
    const QJsonArray texts = region.value(QStringLiteral("text_ink")).toArray();
    const bool picked = regions.contains(region.value(QStringLiteral("region")).toString()) ||
                        std::any_of(texts.begin(), texts.end(), [&](const QJsonValue& text) {
                          return regions.contains(textProfileItem(sketch, text.toString()).name);
                        });
    if (!picked) {
      continue;
    }
    const double a = region.value(QStringLiteral("area")).toDouble();
    const QJsonArray center = region.value(QStringLiteral("center")).toArray();
    if (!(a > 0.0) || center.size() != 2) {
      continue;
    }
    area += a;
    u += a * center.at(0).toDouble();
    v += a * center.at(1).toDouble();
  }
  if (!(area > 0.0)) {
    return std::nullopt;
  }
  QJsonArray points;
  points.append(QJsonArray{u / area, v / area});
  const QJsonObject onFace = context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch_surface")},
                                                  {QStringLiteral("sketch"), sketch},
                                                  {QStringLiteral("points"), points}});
  const QJsonArray answered = onFace.value(QStringLiteral("points")).toArray();
  if (answered.isEmpty()) {
    return std::nullopt;
  }
  const QJsonObject point = answered.first().toObject();
  const QJsonValue at = point.value(QStringLiteral("at"));
  const QJsonValue outward = point.value(QStringLiteral("normal"));
  if (!at.isArray() || !outward.isArray()) {
    return std::nullopt;
  }
  const gp_Vec normal = vectorOf(outward);
  if (normal.Magnitude() < 1e-12) {
    return std::nullopt;
  }
  return std::make_pair(pointOf(at), gp_Dir(normal));
}

} // namespace

std::optional<std::pair<gp_Pnt, gp_Dir>> profileNormal(const Selection& profiles,
                                                       const CommandContext& context) {
  if (profiles.isEmpty()) {
    return std::nullopt;
  }
  try {
    // The sketch's frame and face from the `sketch_surface` query, which
    // answers them alone: the `sketch` query built the whole sketch's
    // answer for them, on the window's thread as an edit's panel opened
    // (mitcad#5714: 0.18 s for a dense design's Extrude arrow). A sketch
    // on a plane has its frame there; one on a curved face has the face's
    // own frame there, so its carrier plane's frame, which the arrow takes
    // where the profiles cannot be laid on the face, is read from the
    // `sketch` query as before. A 3D sketch or one not evaluated is
    // refused by both; its loop out of its sketch plane has its own frame
    // (mitcad#7383).
    const QString uid = profiles.first().owner;
    const std::optional<CommandContext::SpatialLoop> loop = spatialLoopOf(profiles.first(), context);
    const QJsonObject surface = loop
                                    ? QJsonObject{{QStringLiteral("frame"), loop->frame}}
                                    : context
                                          .queryObject({{QStringLiteral("query"), QStringLiteral("sketch_surface")},
                                                        {QStringLiteral("sketch"), uid}})
                                          .value(QStringLiteral("surface"))
                                          .toObject();
    const QString kind = surface.value(QStringLiteral("kind")).toString();
    const bool onFace = !kind.isEmpty() && kind != QStringLiteral("plane");
    const auto carrierFrame = [&context, &uid] {
      return context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}})
          .value(QStringLiteral("frame"))
          .toObject();
    };
    QJsonObject frame = onFace ? QJsonObject() : surface.value(QStringLiteral("frame")).toObject();
    if (!onFace && frame.isEmpty()) {
      return std::nullopt;
    }
    // The frame is in the sketch's component's coordinates: into the
    // design through every occurrence on the path the profiles are seen
    // at (mitcad#958: a sketch in a turned occurrence pointed its arrow
    // along the component's normal).
    const QString path = profilesOccurrence(profiles, context);
    const QJsonArray occurrences =
        path.isEmpty() ? QJsonArray() : componentsOf(context).value(QStringLiteral("occurrences")).toArray();
    // A sketch on a cylindrical or conical face (mitcad#1908, GitHub
    // mitcad/Mitcad#362): the arrow starts on the face, where its profiles
    // are raised or sunk along the face's normals, not on the carrier
    // plane through the sketch's origin.
    if (onFace) {
      if (std::optional<std::pair<gp_Pnt, gp_Dir>> laid = profilesOnFace(profiles, context)) {
        if (const std::optional<gp_Trsf> world = occurrenceWorldIn(occurrences, path)) {
          laid->first.Transform(*world);
          laid->second.Transform(*world);
        }
        return laid;
      }
      frame = carrierFrame();
      if (frame.isEmpty()) {
        return std::nullopt;
      }
    }
    const auto center = centerOf(profiles, context);
    if (!center) {
      return std::nullopt;
    }
    const std::optional<gp_Dir> normal = sketchNormalInDesign(frame, occurrences, path);
    if (!normal) {
      return std::nullopt;
    }
    gp_Pnt at = *center;
    // A profile without its occurrence is shown unplaced by itemShape: its
    // middle in the component's coordinates too.
    if (profiles.first().occurrence.isEmpty()) {
      if (const std::optional<gp_Trsf> world = occurrenceWorldIn(occurrences, path)) {
        at.Transform(*world);
      }
    }
    return std::make_pair(at, *normal);
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

Manipulator arrow(const gp_Pnt& origin, const gp_Dir& direction, double base) {
  Manipulator handle;
  handle.kind = Manipulator::Kind::Arrow;
  handle.origin = origin;
  handle.direction = direction;
  handle.base = base;
  return handle;
}

double itemsScale(const Selection& items, const CommandContext& context) {
  // A few items are enough for a step; a long selection is not measured
  // whole on each refresh of the handles.
  constexpr int kMeasured = 16;
  double scale = 0.0;
  int measured = 0;
  for (const SelectionItem& item : items) {
    if (measured++ >= kMeasured) {
      break;
    }
    double size = 0.0;
    try {
      size = shapeScale(context.itemShape(item));
    } catch (const std::exception&) {
      continue; // not measurable now: the others decide
    }
    if (size > 0.0 && (scale <= 0.0 || size < scale)) {
      scale = size;
    }
  }
  return scale;
}

Manipulator ring(const gp_Pnt& origin, const gp_Dir& axis) {
  Manipulator handle;
  handle.kind = Manipulator::Kind::Ring;
  handle.origin = origin;
  handle.direction = axis;
  // Angle 0 along the model axis most across the ring's axis.
  gp_Vec reference = std::abs(axis.Z()) < 0.9 ? gp_Vec(0, 0, 1) : gp_Vec(1, 0, 0);
  reference = gp_Vec(axis).Crossed(reference).Crossed(gp_Vec(axis)).Reversed();
  handle.reference = gp_Dir(reference);
  return handle;
}

QString shortLength(double millimetres, const CommandContext& context) {
  return lengthText(std::round(millimetres * 10.0) / 10.0, context);
}

QString beltText(const QJsonObject& belt, const QString& profile, const CommandContext& context) {
  static const QHash<QString, QString> names{{QStringLiteral("gt2_2mm"), QStringLiteral("GT2")},
                                             {QStringLiteral("gt2_3mm"), QStringLiteral("GT2 3M")},
                                             {QStringLiteral("htd_3m"), QStringLiteral("HTD 3M")},
                                             {QStringLiteral("htd_5m"), QStringLiteral("HTD 5M")},
                                             {QStringLiteral("t5"), QStringLiteral("T5")},
                                             {QStringLiteral("xl"), QStringLiteral("XL")}};
  QString text = shortLength(belt.value(QStringLiteral("length")).toDouble(), context);
  const QString name = names.value(profile);
  if (!name.isEmpty()) {
    text = name + QLatin1Char(' ') + text;
  }
  if (belt.value(QStringLiteral("width")).isDouble()) {
    text += QObject::tr(", %1 wide").arg(shortLength(belt.value(QStringLiteral("width")).toDouble(), context));
  } else if (belt.value(QStringLiteral("teeth")).isDouble()) {
    text += QObject::tr(", %1 teeth").arg(number(belt.value(QStringLiteral("teeth")).toDouble()));
  }
  return text;
}

std::vector<gp_Pnt> beltPitchLine(const gp_Pnt& first, const gp_Dir& normal, double d1, const gp_Pnt& second,
                                  double d2) {
  if (!(d1 > 0.0) || !(d2 > 0.0)) {
    return {};
  }
  const gp_Vec axis(normal);
  gp_Vec apart(first, second);
  apart -= axis * apart.Dot(axis); // into the first pulley's plane
  const double distance = apart.Magnitude();
  const double r1 = d1 / 2.0;
  const double r2 = d2 / 2.0;
  if (distance <= std::abs(r1 - r2) + 1e-6) {
    return {};
  }
  const gp_Vec u = apart / distance;
  const gp_Vec v = axis.Crossed(u);
  const gp_Pnt c2 = first.Translated(apart);
  // Where the spans leave the circles: at +-t from the line of centres.
  const double t = std::acos(std::clamp((r1 - r2) / distance, -1.0, 1.0));
  const auto on = [&u, &v](const gp_Pnt& centre, double radius, double angle) {
    return centre.Translated(u * (radius * std::cos(angle)) + v * (radius * std::sin(angle)));
  };
  constexpr double kPi = 3.14159265358979323846;
  constexpr int kSteps = 48;
  std::vector<gp_Pnt> line;
  for (int i = 0; i <= kSteps; ++i) { // round the first, away from the second
    line.push_back(on(first, r1, t + (2.0 * kPi - 2.0 * t) * i / kSteps));
  }
  for (int i = 0; i <= kSteps; ++i) { // round the second, away from the first
    line.push_back(on(c2, r2, -t + 2.0 * t * i / kSteps));
  }
  line.push_back(line.front());
  return line;
}

QString beltFitText(const QString& fit) {
  if (fit == QStringLiteral("ok")) {
    return QObject::tr("fits");
  }
  if (fit == QStringLiteral("tensioner")) {
    return QObject::tr("needs a tensioner");
  }
  if (fit == QStringLiteral("short")) {
    return QObject::tr("belt too short");
  }
  return QString();
}

QString travelText(double millimetres, const CommandContext& context) {
  if (std::abs(millimetres) < 0.0005) {
    return lengthText(0.0, context);
  }
  const QString size = lengthText(std::abs(millimetres), context);
  return millimetres > 0.0 ? QObject::tr("%1 apart").arg(size) : QObject::tr("%1 closer").arg(size);
}

QString lengthText(double millimetres, const CommandContext& context) {
  const double value = millimetres / context.unitMillimetres();
  QString text = QString::number(value, 'f', 4);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  if (text == QStringLiteral("-0")) {
    text = QStringLiteral("0");
  }
  return text + QLatin1Char(' ') + context.lengthUnit();
}

// ---------------------------------------------------------------------------
// Splitting and trimming tools (Split Face, Split Body, Trim)

// A splitting tool: one plane, face or body, or sketch curves of one sketch;
// or one curve feature's curve (mitcad#5358: Trim and Split Face, the
// model's `{"feature"}`).
QJsonValue toolOf(const Selection& items, Built& error, const QString& input, const CommandContext& context) {
  if (std::any_of(items.begin(), items.end(), isFeatureCurve)) {
    if (items.size() != 1) {
      error = Built::failure(QObject::tr("Select one curve feature's curve by itself."), input);
      return QJsonValue();
    }
    return QJsonObject{{QStringLiteral("feature"), items.first().owner}};
  }
  if (items.first().kind == SelectKind::SketchCurve) {
    const QString sketch = oneSketch(items, error, input, context);
    for (const SelectionItem& item : items) {
      if (item.kind != SelectKind::SketchCurve) {
        error = Built::failure(QObject::tr("Select sketch curves, or one plane, face or body."), input);
      }
    }
    return QJsonObject{{QStringLiteral("sketch"), sketch},
                       {QStringLiteral("curves"), names(items, SelectKind::SketchCurve)}};
  }
  if (items.size() != 1) {
    error = Built::failure(QObject::tr("Select one plane, face or body, or sketch curves of one sketch."), input);
    return QJsonValue();
  }
  return items.first().reference();
}

std::optional<Selection> toolItems(const QJsonValue& tool, const CommandContext& context) {
  const QJsonObject o = tool.toObject();
  // A curve feature's curve (mitcad#5358), as the view and the Browser
  // pick it.
  if (o.contains(QStringLiteral("feature")) && !o.contains(QStringLiteral("type"))) {
    return Selection{featureCurveItem(str(o, "feature"))};
  }
  if (o.contains(QStringLiteral("sketch"))) {
    if (o.contains(QStringLiteral("curve"))) {
      return Selection{itemOf(tool, context)};
    }
    return pathItems(tool, context);
  }
  const SelectionItem item = itemOf(tool, context);
  if (!item.isValid()) {
    return std::nullopt;
  }
  return Selection{item};
}

// A tool of sketch curves can be swept along a direction (an along
// vector); without one, along the sketch's normal.
QVector<InputDef> directionInputs() {
  const auto shown = [](const CommandState& s) {
    const Selection& tool = s.items(QStringLiteral("tool"));
    return !tool.isEmpty() && tool.first().kind == SelectKind::SketchCurve;
  };
  const auto vector = [shown](const CommandState& s) {
    return shown(s) && s.choice(QStringLiteral("split_type")) == QStringLiteral("vector");
  };
  return {
      choiceInput(QStringLiteral("split_type"), QObject::tr("Split Type"),
                  {{QStringLiteral("normal"), QStringLiteral("Along Sketch Normal")},
                   {QStringLiteral("vector"), QStringLiteral("Along Vector")}},
                  QStringLiteral("normal"))
          .withTooltip(QObject::tr("How the sketch curves cut: swept along their sketch's normal or along a vector"))
          .withVisible(shown),
      valueInput(QStringLiteral("dx"), QObject::tr("Direction X"), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(QObject::tr("The sweep vector's X value; only the vector's direction counts, not its length"))
          .withVisible(vector),
      valueInput(QStringLiteral("dy"), QObject::tr("Direction Y"), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(QObject::tr("The sweep vector's Y value; only the vector's direction counts, not its length"))
          .withVisible(vector),
      valueInput(QStringLiteral("dz"), QObject::tr("Direction Z"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The sweep vector's Z value; only the vector's direction counts, not its length"))
          .withVisible(vector),
  };
}

// The tool, its plane's offset, extension and direction into a definition.
bool addTool(QJsonObject& def, const CommandState& state, Built& error, const CommandContext& context) {
  const Selection& tool = state.items(QStringLiteral("tool"));
  const QJsonValue ref = toolOf(tool, error, QStringLiteral("tool"), context);
  if (!error.error.isEmpty()) {
    return false;
  }
  def.insert(QStringLiteral("tool"), ref);
  if (tool.first().kind == SelectKind::Plane && nonZero(state, QStringLiteral("offset"))) {
    def.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
  }
  if (tool.first().kind == SelectKind::SketchCurve && state.choice(QStringLiteral("split_type")) == QStringLiteral("vector")) {
    const double x = state.value(QStringLiteral("dx"));
    const double y = state.value(QStringLiteral("dy"));
    const double z = state.value(QStringLiteral("dz"));
    if (std::hypot(x, y, z) < 1e-12) {
      error = Built::failure(QObject::tr("The direction is zero."), QStringLiteral("dz"));
      return false;
    }
    def.insert(QStringLiteral("direction"), QJsonArray{x, y, z});
  }
  if (!state.checked(QStringLiteral("extend"))) {
    def.insert(QStringLiteral("extend"), false);
  }
  return true;
}

void loadTool(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  if (const auto items = toolItems(feature.value(QStringLiteral("tool")), context)) {
    state.setItems(QStringLiteral("tool"), *items);
  }
  loadValue(state, QStringLiteral("offset"), feature.value(QStringLiteral("offset")), feature, context);
  const QJsonArray direction = feature.value(QStringLiteral("direction")).toArray();
  if (direction.size() == 3) {
    state.setChoice(QStringLiteral("split_type"), QStringLiteral("vector"));
    state.setText(QStringLiteral("dx"), number(direction[0].toDouble()));
    state.setText(QStringLiteral("dy"), number(direction[1].toDouble()));
    state.setText(QStringLiteral("dz"), number(direction[2].toDouble()));
  }
  state.setChecked(QStringLiteral("extend"), feature.value(QStringLiteral("extend")).toBool(true));
}

bool toolEditable(const QJsonObject& feature, const CommandContext& context) {
  return toolItems(feature.value(QStringLiteral("tool")), context).has_value();
}

InputDef toolInput(const QString& label, bool curveFeatures) {
  SelectFilter kinds = SelectKind::Plane | SelectKind::Face | SelectKind::Body | SelectKind::SketchCurve;
  if (!curveFeatures) {
    return selectionInput(QStringLiteral("tool"), label.isEmpty() ? QObject::tr("Splitting Tool") : label, kinds, 1, 0)
        .withoutMeshes()
        .withTooltip(QObject::tr("A plane, a face, a body, or sketch curves of one sketch"));
  }
  // Trim and Split Face (mitcad#5358): also a curve feature's curve on the
  // surface, clicked in the view or on its Browser row, which cuts where it
  // lies.
  kinds |= SelectKind::Feature;
  return selectionInput(QStringLiteral("tool"), label.isEmpty() ? QObject::tr("Splitting Tool") : label, kinds, 1, 0)
      .withoutMeshes()
      .withTooltip(QObject::tr("A plane, a face, a body, sketch curves of one sketch, or a curve feature's curve on "
                               "the surface"))
      .withAccepts([](const SelectionItem& item) { return item.kind != SelectKind::Feature || isFeatureCurve(item); })
      .withRefusedHint([](const SelectionItem& item, const CommandState&) {
        return item.kind == SelectKind::Feature && !isFeatureCurve(item)
                   ? QObject::tr("This feature makes no curve: pick a curve feature's curve, a plane, a face, a "
                                 "body or sketch curves.")
                   : QString();
      });
}

InputDef toolOffsetInput() {
  return valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
      .withTooltip(QObject::tr("Moves a plane tool along its normal"))
      .withVisible([](const CommandState& s) {
        const Selection& tool = s.items(QStringLiteral("tool"));
        return !tool.isEmpty() && tool.first().kind == SelectKind::Plane;
      });
}

// ---------------------------------------------------------------------------
// Paths along 3D sketches in every path input (mitcad#1527, mitcad#1550)

QString spatialOwner(const Selection& items, const CommandContext& context) {
  if (items.isEmpty()) {
    return QString();
  }
  for (const SelectionItem& item : items) {
    if (item.kind != SelectKind::SketchCurve || item.owner != items.first().owner) {
      return QString();
    }
  }
  return isSpatialSketch(items.first().owner, context) ? items.first().owner : QString();
}

bool wholeSketchPick(const SelectionItem& item) {
  return item.kind == SelectKind::Sketch || (item.kind == SelectKind::Feature && !isFeatureCurve(item));
}

QString spatialPathRefusal(const SelectionItem& item, const CommandContext& context) {
  const QJsonObject sketch = spatialSketchOf(item.owner, context);
  const QString name = sketch.value(QStringLiteral("name")).toString(item.owner);
  if (item.kind == SelectKind::SketchCurve && !sketch.isEmpty()) {
    const QString why = notAPiece(spatialCurve(sketch, item.name));
    return why.isEmpty() ? QString() : QObject::tr("This curve of %1 %2.").arg(name, why);
  }
  if (wholeSketchPick(item)) {
    if (sketch.isEmpty()) {
      return item.kind == SelectKind::Sketch ? QObject::tr("Pick the curves of the sketch in the view.") : QString();
    }
    QString why;
    wholeRoute(sketch, &why);
    return why.isEmpty() ? QString() : QObject::tr("%1.").arg(why);
  }
  return QString();
}

QStringList itemNames(const Selection& items) {
  QStringList names;
  for (const SelectionItem& item : items) {
    names << item.name;
  }
  return names;
}

void takeWholeRoute(const SelectionItem& item, CommandState& state, const CommandContext& context,
                    const QString& id) {
  if (!wholeSketchPick(item)) {
    return;
  }
  const QJsonObject sketch = spatialSketchOf(item.owner, context);
  const QStringList curves = wholeRoute(sketch);
  if (curves.isEmpty()) {
    return;
  }
  Selection items;
  for (const QString& curve : curves) {
    items.append({SelectKind::SketchCurve, item.owner, curve,
                  spatialCurve(sketch, curve).value(QStringLiteral("type")).toString()});
  }
  state.setItems(id, items);
  state.setObject(id + QStringLiteral("_direction"), QJsonObject());
  qDebug().noquote() << QStringLiteral("Path %1: %2 taken whole: %3")
                            .arg(id, sketch.value(QStringLiteral("name")).toString(item.owner),
                                 curves.join(QStringLiteral(", ")));
}

QString spatialRouteListing(const Selection& items, bool chain, bool reversed, const CommandContext& context,
                            const QString& id, QString* words) {
  // A whole 3D sketch picked: its route.
  if (items.size() == 1 && wholeSketchPick(items.first())) {
    const QJsonObject sketch = spatialSketchOf(items.first().owner, context);
    const QStringList route = wholeRoute(sketch);
    if (!route.isEmpty()) {
      Selection curves;
      for (const QString& curve : route) {
        curves.append({SelectKind::SketchCurve, items.first().owner, curve, QString()});
      }
      return spatialRouteListing(curves, false, reversed, context, id, words);
    }
  }
  const QString sketch = spatialOwner(items, context);
  if (sketch.isEmpty()) {
    return QString();
  }
  const QJsonObject path{{QStringLiteral("curves"), QJsonArray::fromStringList(itemNames(items))},
                         {QStringLiteral("chain"), chain},
                         {QStringLiteral("reversed"), reversed}};
  try {
    const QJsonObject answer = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("sketch3d")}, {QStringLiteral("uid"), sketch}, {QStringLiteral("path"), path}});
    QString why;
    const QJsonObject route = answer.value(QStringLiteral("route")).toObject();
    const QString text = routeText(route, &why);
    if (words != nullptr) {
      // For the panel (mitcad#1741), and logged once by the listing.
      *words = routeWords(route, context.featureName(sketch) == sketch ? QString() : context.featureName(sketch));
      return text;
    }
    if (!why.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Path %1 of %2 is not one path: %3").arg(id, sketch, logname::text(why));
    }
    return text;
  } catch (const std::exception&) {
    return QString();
  }
}

Selection spatialRouteAdded(const Selection& items, bool chain, const CommandContext& context) {
  if (!chain) {
    return Selection();
  }
  const QString sketch = spatialOwner(items, context);
  if (sketch.isEmpty()) {
    return Selection();
  }
  const QStringList picked = itemNames(items);
  const QJsonObject path{{QStringLiteral("curves"), QJsonArray::fromStringList(picked)},
                         {QStringLiteral("chain"), true}};
  Selection added;
  try {
    const QJsonObject answer = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("sketch3d")}, {QStringLiteral("uid"), sketch}, {QStringLiteral("path"), path}});
    const QJsonObject route = answer.value(QStringLiteral("route")).toObject();
    if (!route.value(QStringLiteral("error")).toString().isEmpty()) {
      return Selection();
    }
    for (const QJsonValue& curve : route.value(QStringLiteral("curves")).toArray()) {
      const QString name = curve.toString();
      if (!name.isEmpty() && !picked.contains(name)) {
        added.append({SelectKind::SketchCurve, sketch, name, QString(), items.first().occurrence});
      }
    }
  } catch (const std::exception&) {
    return Selection();
  }
  return added;
}

void keepPathDirection(const QJsonValue& path, CommandState& state, const QString& id) {
  if (const auto parts = spatialPathParts(path)) {
    state.setObject(id + QStringLiteral("_direction"), keptDirection(*parts));
  }
}

bool keptPathReversed(const CommandState& state, const QString& id) {
  return reversedBy(state.object(id + QStringLiteral("_direction")), itemNames(state.items(id)));
}

// ---------------------------------------------------------------------------
// Assembly cut scopes (mitcad#200; Revolve and Hole since mitcad#2160)

void initializeCutScope(CommandState& state, const CommandContext& model, bool ownerOnly) {
  const QJsonObject components = model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  QJsonValue component = state.object(QStringLiteral("cut_owner")).value(QStringLiteral("component"));
  if (component.isUndefined()) {
    component = components.value(QStringLiteral("active"));
  }
  // A new cut of a part in an assembly starts with its own component alone
  // (mitcad#4588): parts that overlap it, as parts modeled at the origin
  // do before they are assembled, start unchecked and can be checked. An
  // assembly's cut (its component places others), and one in a design of
  // one part, find their targets automatically.
  const QString owner = component.toString();
  const QJsonArray assemblies = assemblyComponents(components);
  const bool own = ownerOnly && !assemblies.isEmpty() && !assemblies.contains(QJsonValue(owner));
  QJsonObject targets{{QStringLiteral("type"), QStringLiteral("automatic")},
                      {QStringLiteral("excluded"), QJsonArray()},
                      {QStringLiteral("excluded_bodies"), QJsonArray()}};
  if (own) {
    // At the occurrence the cut is seen through; the profile's, when the
    // cut is built, takes its place (ownTargetAtContext).
    targets = {{QStringLiteral("type"), QStringLiteral("explicit")},
               {QStringLiteral("included"),
                QJsonArray{QJsonObject{{QStringLiteral("component"), component},
                                       {QStringLiteral("occurrence"), seenOccurrencePath(components, owner)}}}},
               {QStringLiteral("excluded_bodies"), QJsonArray()}};
  }
  state.setObject(QStringLiteral("cut_scope"),
                  {{QStringLiteral("context"), QJsonObject{{QStringLiteral("component"), component},
                                                            {QStringLiteral("occurrence"), QString()}}},
                   {QStringLiteral("targets"), targets}});
  state.setChecked(QStringLiteral("cut_context_from_profile"), true);
  const QJsonObject document = model.queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
  state.setObject(QStringLiteral("cut_view"),
                  cutTargetVisibility(components, model.queryArray(QStringLiteral("bodies")), document));
}

InputDef cutTargetsInput(std::function<bool(const CommandState&)> shown) {
  InputDef targets;
  targets.type = InputDef::Type::CutTargets;
  targets.id = QStringLiteral("cut_scope");
  targets.label = QObject::tr("Affected components");
  targets.visible = std::move(shown);
  targets.onChange = [](CommandState& state, const CommandContext&) {
    state.setChecked(QStringLiteral("cut_scope_chosen"), true);
  };
  return targets;
}

bool cutTargetsReported(QJsonObject& report, CommandState& state, bool cutting, const QString& command) {
  // An automatic Cut preview alone chooses no lasting targets for a
  // feature ultimately accepted as Join; deliberate choices do.
  QJsonObject view = state.object(QStringLiteral("cut_view"));
  QJsonObject scope = state.object(QStringLiteral("cut_scope"));
  if (view.isEmpty() || scope.isEmpty() || !cutting || !report.contains(QStringLiteral("cut_targets"))) {
    return false;
  }
  // A new cut of its own component alone (mitcad#4588) names it where the
  // preview's row has it, the profile's occurrence, so that the row's
  // check, and what the view hides of it, edit that entry.
  bool placed = false;
  const QJsonObject context = scope.value(QStringLiteral("context")).toObject();
  const QString owner = context.value(QStringLiteral("component")).toString();
  for (const QJsonValue& value :
       report.value(QStringLiteral("cut_targets")).toObject().value(QStringLiteral("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    if (row.value(QStringLiteral("component")).toString() != owner) {
      continue;
    }
    QJsonObject where = context;
    where.insert(QStringLiteral("occurrence"), row.value(QStringLiteral("occurrence")));
    QJsonObject moved = scope;
    moved.insert(QStringLiteral("context"), where);
    ownTargetAtContext(moved);
    moved.insert(QStringLiteral("context"), context);
    if (moved != scope) {
      scope = moved;
      placed = true;
      qDebug().noquote() << QStringLiteral("%1: own component at %2").arg(command, where.value(QStringLiteral("occurrence")).toString());
    }
    break;
  }
  const bool changed = excludeHiddenCutTargets(scope, view, report);
  state.setObject(QStringLiteral("cut_view"), view);
  if (placed) {
    state.setObject(QStringLiteral("cut_scope"), scope);
  }
  if (changed) {
    state.setObject(QStringLiteral("cut_scope"), scope);
    const QJsonObject targets = scope.value(QStringLiteral("targets")).toObject();
    qDebug().noquote() << QStringLiteral("%1: hidden targets start unchecked: excluded %2, excluded bodies %3")
                              .arg(command,
                                   QString::fromUtf8(QJsonDocument(targets.value(QStringLiteral("excluded")).toArray())
                                                         .toJson(QJsonDocument::Compact)),
                                   QString::fromUtf8(
                                       QJsonDocument(targets.value(QStringLiteral("excluded_bodies")).toArray())
                                           .toJson(QJsonDocument::Compact)));
  }
  return changed || placed;
}

void ownTargetAtContext(QJsonObject& scope) {
  const QJsonObject context = scope.value(QStringLiteral("context")).toObject();
  QJsonObject targets = scope.value(QStringLiteral("targets")).toObject();
  if (targets.value(QStringLiteral("type")).toString() != QStringLiteral("explicit")) {
    return;
  }
  const QJsonValue owner = context.value(QStringLiteral("component"));
  QJsonArray included;
  bool own = false;
  for (const QJsonValue& value : targets.value(QStringLiteral("included")).toArray()) {
    if (value.toObject().value(QStringLiteral("component")) != owner) {
      included.append(value);
    } else if (!own) {
      // The own component is cut in its definition, at the context only
      // (mitcad#769): it keeps its place in the list.
      included.append(context);
      own = true;
    }
  }
  targets.insert(QStringLiteral("included"), included);
  scope.insert(QStringLiteral("targets"), targets);
}

void loadCutScope(const QJsonObject& feature, CommandState& state, const CommandContext& context, bool cutting) {
  QJsonObject scope = feature.value(QStringLiteral("cut_scope")).toObject();
  // A context saved with the profile's occurrence beside the feature's
  // component, an occurrence that places another one (mitcad#5413), is
  // repaired, so that the feature cuts when it is or becomes a Cut.
  if (!scope.isEmpty()) {
    try {
      const QString before = QString::fromUtf8(
          QJsonDocument(scope.value(QStringLiteral("context")).toObject()).toJson(QJsonDocument::Compact));
      if (repairCutContext(scope, context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}}))) {
        qDebug().noquote() << QStringLiteral("cut scope: context %1 repaired to %2")
                                  .arg(before, QString::fromUtf8(QJsonDocument(scope.value(QStringLiteral("context"))
                                                                                   .toObject())
                                                                     .toJson(QJsonDocument::Compact)));
      }
    } catch (const std::exception&) {
    }
  }
  state.setObject(QStringLiteral("cut_scope"), scope);
  state.setObject(QStringLiteral("cut_view"), {});
  state.setChecked(QStringLiteral("cut_scope_chosen"),
                   !scope.isEmpty() && !scope.value(QStringLiteral("initialize_on_cut")).toBool());
  state.setChecked(QStringLiteral("cut_scope_legacy"),
                   scope.isEmpty() && (cutting || !state.items(QStringLiteral("objects")).isEmpty()));
  if (feature.contains(QStringLiteral("uid"))) {
    const QJsonObject stored = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}});
    state.setObject(QStringLiteral("cut_owner"),
                    {{QStringLiteral("component"), stored.value(QStringLiteral("component")).toString(QStringLiteral("C0"))}});
  }
}

// firstOccurrencePath, seenOccurrencePath, cutContextPath and
// repairCutContext: CutContext.cpp.

QJsonArray assemblyComponents(const QJsonObject& components) {
  QJsonArray found;
  const QJsonArray occurrences = components.value(QStringLiteral("occurrences")).toArray();
  if (!occurrences.isEmpty()) {
    found.append(QStringLiteral("C0"));
  }
  std::function<void(const QJsonArray&)> walk = [&found, &walk](const QJsonArray& level) {
    for (const QJsonValue& value : level) {
      const QJsonObject occurrence = value.toObject();
      const QJsonArray children = occurrence.value(QStringLiteral("children")).toArray();
      const QJsonValue component = occurrence.value(QStringLiteral("component"));
      if (!children.isEmpty() && !found.contains(component)) {
        found.append(component);
      }
      walk(children);
    }
  };
  walk(occurrences);
  return found;
}

// ---------------------------------------------------------------------------
// Two parts in components of their own (mitcad#2825)

namespace {

const QString kPartsComponent = QStringLiteral("component");

// An occurrence path's uids ("O1/O4"); none for the root's empty path.
QStringList pathSteps(const QString& path) {
  return path.isEmpty() ? QStringList() : path.split(QLatin1Char('/'));
}

// The path of `path` from the occurrence `prefix` places (both from the
// root); none when `path` is not inside it.
std::optional<QString> pathBelow(const QString& path, const QString& prefix) {
  if (prefix.isEmpty()) {
    return path;
  }
  if (path == prefix) {
    return QString();
  }
  if (path.startsWith(prefix + QLatin1Char('/'))) {
    return path.mid(prefix.size() + 1);
  }
  return std::nullopt;
}

} // namespace

PartsPlacement partsPlacement(const SelectionItem& first, const SelectionItem& second, const CommandState& state,
                              const CommandContext& context) {
  PartsPlacement placement;
  // The occurrence paths that place the component: an edit's every one,
  // a new feature's the one both picks share.
  QStringList prefixes;
  const QString kept = state.text(kPartsComponent);
  if (!kept.isEmpty()) {
    placement.component = kept;
    if (kept == QStringLiteral("C0")) {
      prefixes << QString();
    } else {
      eachOccurrence(context, [&kept, &prefixes](const QJsonObject& node, const QString& path) {
        if (str(node, "component") == kept) {
          prefixes << path;
        }
      });
    }
  } else {
    const QStringList a = pathSteps(first.occurrence);
    const QStringList b = pathSteps(second.occurrence);
    QStringList shared;
    for (int i = 0; i < a.size() && i < b.size() && a.at(i) == b.at(i); ++i) {
      shared << a.at(i);
    }
    const QString prefix = shared.join(QLatin1Char('/'));
    placement.component = occurrenceComponent(prefix, context);
    prefixes << prefix;
  }
  for (const QString& prefix : prefixes) {
    const auto firstPath = pathBelow(first.occurrence, prefix);
    const auto secondPath = pathBelow(second.occurrence, prefix);
    if (!placement.component.isEmpty() && firstPath && secondPath) {
      placement.first = *firstPath;
      placement.second = *secondPath;
      return placement;
    }
  }
  placement.component.clear();
  placement.error = kept.isEmpty() ? QObject::tr("Pick both parts again: one is no longer in the design.")
                                   : QObject::tr("Pick both parts inside the component the joint is in.");
  return placement;
}

InputDef partsComponentInput() {
  return textInput(kPartsComponent, kPartsComponent).withVisible([](const CommandState&) { return false; });
}

std::function<void(QJsonObject&, const CommandState&)> intoPartsComponent(
    const CommandContext& context, const QString& firstInput, const QString& secondInput,
    std::function<bool(const CommandState&)> applies) {
  return [&context, firstInput, secondInput, applies](QJsonObject& command, const CommandState& state) {
    if ((applies && !applies(state)) || state.items(firstInput).isEmpty() || state.items(secondInput).isEmpty()) {
      return;
    }
    const PartsPlacement placement =
        partsPlacement(state.items(firstInput).first(), state.items(secondInput).first(), state, context);
    if (placement.error.isEmpty()) {
      command.insert(QStringLiteral("component"), placement.component);
    }
  };
}

void loadPartsPlacement(const QJsonObject& feature, CommandState& state, const CommandContext& context,
                        const QString& firstInput, const char* firstPath, const QString& secondInput,
                        const char* secondPath) {
  if (!feature.contains(QStringLiteral("uid"))) {
    return;
  }
  QString component = QStringLiteral("C0");
  QString prefix;
  try {
    component = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
                    .value(QStringLiteral("component"))
                    .toString(QStringLiteral("C0"));
    prefix = seenOccurrencePath(componentsOf(context), component);
  } catch (const std::exception&) {
    // The root's then.
  }
  state.setText(kPartsComponent, component);
  // Each pick where the feature's component is seen, down its path.
  const auto place = [&](const QString& input, const char* key) {
    const QString path = str(feature, key);
    Selection items = state.items(input);
    for (SelectionItem& item : items) {
      item.occurrence = prefix.isEmpty() ? path : (path.isEmpty() ? prefix : prefix + QLatin1Char('/') + path);
    }
    state.setItems(input, items);
  };
  place(firstInput, firstPath);
  place(secondInput, secondPath);
}

bool negativeDistance(const QJsonObject& side, const CommandContext& context) {
  if (str(side, "type") != QStringLiteral("distance")) {
    return false;
  }
  const QJsonValue slot = side.value(QStringLiteral("distance"));
  if (slot.isDouble()) {
    return slot.toDouble() < 0.0;
  }
  const QString name = slot.toString();
  for (const QJsonValue& value : context.queryArray(QStringLiteral("parameters"))) {
    const QJsonObject parameter = value.toObject();
    if (parameter.value(QStringLiteral("name")).toString() == name) {
      return parameter.value(QStringLiteral("value")).toDouble() < 0.0;
    }
  }
  return false;
}

Choices savedPositionChoices(const CommandContext& context) {
  Choices saved;
  QJsonArray positions;
  try {
    positions = context.queryObject({{QStringLiteral("query"), QStringLiteral("assembly_positions")}})
                    .value(QStringLiteral("positions"))
                    .toArray();
  } catch (const std::exception&) {
    return saved;
  }
  for (const QJsonValue& value : positions) {
    const QJsonObject position = value.toObject();
    const QString id = QString::number(position.value(QStringLiteral("id")).toInt());
    saved.append({id, position.value(QStringLiteral("name")).toString()});
  }
  return saved;
}

// Measured picks read from the feature's component (mitcad#4787).

std::optional<OccurrenceFrom> occurrenceFrom(const QString& path, const QString& component,
                                             const CommandContext& context) {
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return OccurrenceFrom{QString(), path};
  }
  QHash<QString, QString> placed; // an occurrence's path from the root: its component
  eachOccurrence(context,
                 [&placed](const QJsonObject& node, const QString& at) { placed.insert(at, str(node, "component")); });
  const QStringList steps = path.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  for (qsizetype i = 1; i <= steps.size(); ++i) {
    const QString at = steps.mid(0, i).join(QLatin1Char('/'));
    if (placed.value(at) == component) {
      return OccurrenceFrom{at, steps.mid(i).join(QLatin1Char('/'))};
    }
  }
  return std::nullopt;
}

QString measuredPicksFrom(QJsonObject& definition, const QString& component, const CommandContext& context) {
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return QString(); // the root reads the paths as the view picks them
  }
  const QString value = str(definition, "value");
  const bool between = value == QStringLiteral("distance") || value == QStringLiteral("minimum_distance") ||
                       value == QStringLiteral("angle") || value == QStringLiteral("axis_distance") ||
                       value == QStringLiteral("maximum_distance") || // mitcad#5597
                       value == QStringLiteral("dx") || value == QStringLiteral("dy") ||
                       value == QStringLiteral("dz"); // mitcad#6005
  QJsonObject placed = definition;
  std::optional<QString> placement;
  for (const QString& key : {QStringLiteral("picks"), QStringLiteral("second")}) {
    if (!definition.contains(key)) {
      continue;
    }
    QJsonArray picks = definition.value(key).toArray();
    for (qsizetype i = 0; i < picks.size(); ++i) {
      QJsonObject pick = picks.at(i).toObject();
      const std::optional<OccurrenceFrom> from = occurrenceFrom(str(pick, "occurrence"), component, context);
      if (!from) {
        return QObject::tr("A pick lies outside the component that keeps the parameter. Pick only what that "
                           "component holds, or activate a component that holds every pick.");
      }
      if (between && placement && *placement != from->at) {
        return QObject::tr("The two picks lie in different placements of the component that keeps the "
                           "parameter. Pick both in one placement.");
      }
      placement = from->at;
      if (from->inside.isEmpty()) {
        pick.remove(QStringLiteral("occurrence"));
      } else {
        pick.insert(QStringLiteral("occurrence"), from->inside);
      }
      picks.replace(i, pick);
    }
    placed.insert(key, picks);
  }
  definition = placed;
  return QString();
}

// Body edges as Extrude's and Revolve's profiles (mitcad#3535, mitcad#5020),
// shared with Surface Extrude and Surface Revolve.

// Whether a pick is a body edge (mitcad#3535, mitcad#5020).
bool isEdgeItem(const SelectionItem& item) { return item.kind == SelectKind::Edge; }

// The edges of a thin extrusion's `thin.edges` (mitcad#3535) or of a
// profile of body edges (`profile_edges`, mitcad#5020) as items; none when
// it has none or one of them is not shown.
std::optional<Selection> wallEdgeItems(const QJsonValue& value, const CommandContext& context) {
  const QJsonObject edges = value.toObject();
  const QJsonArray names = edges.value(QStringLiteral("edges")).toArray();
  if (names.isEmpty()) {
    return std::nullopt;
  }
  Selection items;
  for (const QJsonValue& name : names) {
    const SelectionItem item =
        itemOf(QJsonObject{{QStringLiteral("body"), edges.value(QStringLiteral("body"))}, {QStringLiteral("edge"), name}},
               context);
    if (!item.isValid()) {
      return std::nullopt;
    }
    items.append(item);
  }
  return items;
}

// Whether `item`, an edge, joins what Profiles hold: nothing, or edges of
// its body picked at the same place.
bool edgeJoins(const SelectionItem& item, const Selection& held) {
  return std::all_of(held.begin(), held.end(), [&item](const SelectionItem& kept) {
    return kept.kind == SelectKind::Edge && kept.owner == item.owner &&
           (kept.occurrence.isEmpty() || item.occurrence.isEmpty() || kept.occurrence == item.occurrence);
  });
}

// The middle of body edges a thin extrusion follows and the way its walls
// go (mitcad#3535), or an extrusion of the areas or a surface they bound
// (mitcad#5020), as the model finds the edges' plane (`edges_plane` in
// core/model/src/features/extrude/thin_source.rs): the outward normal of
// the first planar face of the body whose plane holds every edge; else the
// plane the edges span, its normal away from the middle of the body's box.
// None when the edges or their body are not shown, or span no plane.
std::optional<std::pair<gp_Pnt, gp_Dir>> edgesBase(const Selection& items, const CommandContext& context) {
  Selection edges;
  for (const SelectionItem& item : items) {
    if (isEdgeItem(item)) {
      edges.append(item);
    }
  }
  const std::optional<gp_Pnt> center = centerOf(edges, context);
  if (edges.isEmpty() || !center) {
    return std::nullopt;
  }
  // Points along each edge, in the design (placed by its occurrence).
  std::vector<gp_Pnt> points;
  for (const SelectionItem& item : edges) {
    for (TopExp_Explorer found(context.itemShape(item), TopAbs_EDGE); found.More(); found.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(found.Current()));
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      for (int i = 0; i <= 8; ++i) {
        points.push_back(curve.Value(first + (last - first) * i / 8.0));
      }
    }
  }
  if (points.size() < 2) {
    return std::nullopt;
  }
  Bnd_Box box;
  for (const gp_Pnt& p : points) {
    box.Add(p);
  }
  const double tolerance = std::max(1e-5, 1e-6 * std::sqrt(box.SquareExtent()));
  const auto holds = [&points, tolerance](const gp_Pln& plane) {
    return std::all_of(points.begin(), points.end(),
                       [&plane, tolerance](const gp_Pnt& p) { return plane.Distance(p) <= tolerance; });
  };
  const SelectionItem bodyItem{SelectKind::Body, edges.first().owner, QString(), QString(),
                               edges.first().occurrence};
  const TopoDS_Shape body = context.itemShape(bodyItem);
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    const std::optional<gp_Pln> plane = geometry::face_plane(TopoDS::Face(faces.Current()));
    if (plane && holds(*plane)) {
      return std::make_pair(*center, plane->Axis().Direction());
    }
  }
  // The plane the edges span: the farthest point from the first, then the
  // one farthest from the line through both.
  const gp_Pnt& start = points.front();
  const gp_Pnt farthest = *std::max_element(points.begin(), points.end(), [&start](const gp_Pnt& a, const gp_Pnt& b) {
    return start.SquareDistance(a) < start.SquareDistance(b);
  });
  const gp_Vec along(start, farthest);
  gp_Vec widest;
  for (const gp_Pnt& p : points) {
    const gp_Vec across = along.Crossed(gp_Vec(start, p));
    if (across.SquareMagnitude() > widest.SquareMagnitude()) {
      widest = across;
    }
  }
  if (along.Magnitude() <= tolerance || widest.Magnitude() / along.Magnitude() <= tolerance) {
    return std::nullopt;
  }
  gp_Dir normal(widest);
  if (!holds(gp_Pln(start, normal))) {
    return std::nullopt;
  }
  Bnd_Box bounds;
  BRepBndLib::Add(body, bounds);
  if (!bounds.IsVoid()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    bounds.Get(x0, y0, z0, x1, y1, z1);
    const gp_Pnt middle((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
    if (gp_Vec(start, middle).Dot(gp_Vec(normal)) > 0.0) {
      normal.Reverse();
    }
  }
  return std::make_pair(*center, normal);
}

QString surfaceProfileEdges(const Selection& picked, QJsonObject& profileEdges) {
  Selection edges;
  for (const SelectionItem& item : picked) {
    if (isEdgeItem(item)) {
      edges.append(item);
    }
  }
  if (edges.isEmpty()) {
    return QString();
  }
  if (edges.size() != picked.size()) {
    return QObject::tr("Select body edges alone, without profiles or curves.");
  }
  QJsonArray names;
  for (const SelectionItem& edge : edges) {
    if (edge.owner != edges.first().owner) {
      return QObject::tr("Select edges of one body.");
    }
    names.append(edge.name);
  }
  profileEdges = {{QStringLiteral("body"), edges.first().owner}, {QStringLiteral("edges"), names}};
  return QString();
}

// ---------------------------------------------------------------------------
// A curve feature's curve in a solid's profiles (mitcad#5021)

QString solidCurveFeatureHint(const QString& surfaceCommand) {
  return QObject::tr("A curve feature's curve is no profile: a solid takes sketch profiles. Use %1 for a surface "
                     "of the curve, or draw the profile in a sketch.")
      .arg(surfaceCommand);
}

// ---------------------------------------------------------------------------
// Conditions of a panel's inputs that ask the model (mitcad#7558)

std::function<bool(const CommandState&)> askedWhenIdle(const CommandContext& context,
                                                       std::function<bool(const CommandState&)> condition) {
  return [&context, condition = std::move(condition), last = std::make_shared<bool>(false)](const CommandState& state) {
    if (!context.modelBusy()) {
      *last = condition(state);
    }
    return *last;
  };
}

} // namespace mitcad::cmd
