// SPDX-License-Identifier: MIT
#include "SketchModel.hpp"

#include <algorithm>
#include <iterator>
#include <vector>

#include <OSD_Parallel.hxx>
#include <QJsonArray>
#include <QSet>

#include "../framework/ModelShapes.hpp"
#include "../framework/UserText.hpp"

namespace mitcad::sketch {
namespace {

// Fields that refer to entities, in the order constraints and dimensions
// list their entities.
const char* const kRefFields[] = {"point", "entity", "line", "curve", "arc",
                                  "ellipse", "a", "b", "axis", "circle",
                                  // A spline's tangent handle and what a
                                  // handle relation refers to (mitcad#3619).
                                  // A control polygon segment
                                  // (mitcad#4706), before what it relates to.
                                  "handle", "segment", "to"};

V2 v2(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

double number(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toDouble();
}

bool flag(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toBool();
}

QStringList refsOf(const QJsonObject& object) {
  QStringList refs;
  for (const char* field : kRefFields) {
    const QJsonValue value = object.value(QLatin1String(field));
    if (value.isString()) {
      const QString text = value.toString();
      // A tangent handle (`c4:p3:after`, mitcad#3619) names its spline and
      // its fit point.
      const QStringList handle = text.split(QLatin1Char(':'));
      if (handle.size() == 3 && (handle[2] == QStringLiteral("after") || handle[2] == QStringLiteral("before"))) {
        refs << handle[0] << handle[1];
      } else if (const QStringList span = handle.value(1).split(QLatin1Char('-'));
                 handle.size() == 2 && span.size() == 2) {
        // A control polygon segment (`c7:p3-p4`, mitcad#4706) names its
        // spline and its two control points.
        refs << handle[0] << span[0] << span[1];
      } else if (text.size() > 1 && (text.startsWith(QLatin1Char('p')) || text.startsWith(QLatin1Char('c')))) {
        refs << text;
      }
    }
  }
  return refs;
}

Curve2 curveOf(const QString& type, const QJsonObject& g) {
  Curve2 c;
  if (type == QStringLiteral("line")) {
    return Curve2::line(v2(g.value(QStringLiteral("start"))), v2(g.value(QStringLiteral("end"))));
  }
  if (type == QStringLiteral("circle")) {
    return Curve2::circle(v2(g.value(QStringLiteral("center"))), number(g, "radius"));
  }
  if (type == QStringLiteral("arc")) {
    return Curve2::arc(v2(g.value(QStringLiteral("center"))), number(g, "radius"),
                       number(g, "start_angle"), number(g, "end_angle"));
  }
  if (type == QStringLiteral("ellipse") || type == QStringLiteral("elliptical_arc")) {
    c.type = type == QStringLiteral("ellipse") ? Curve2::Type::Ellipse : Curve2::Type::EllipticalArc;
    c.center = v2(g.value(QStringLiteral("center")));
    c.radius = number(g, "major_radius");
    c.minor = number(g, "minor_radius");
    c.rotation = number(g, "rotation");
    c.start = number(g, "start_angle");
    c.end = number(g, "end_angle");
    return c;
  }
  // Splines: a NURBS with the full knot vector (clamped uniform when left
  // out), as the model gives it.
  c.type = Curve2::Type::Spline;
  c.degree = g.value(QStringLiteral("degree")).toInt(3);
  for (const QJsonValue& p : g.value(QStringLiteral("control")).toArray()) {
    c.control.push_back(v2(p));
  }
  for (const QJsonValue& w : g.value(QStringLiteral("weights")).toArray()) {
    c.weights.push_back(w.toDouble());
  }
  for (const QJsonValue& k : g.value(QStringLiteral("knots")).toArray()) {
    c.knots.push_back(k.toDouble());
  }
  const int n = static_cast<int>(c.control.size());
  if (c.degree < 1 || n < c.degree + 1) {
    c.degree = std::max(1, n - 1);
  }
  if (static_cast<int>(c.knots.size()) != n + c.degree + 1) {
    c.knots.assign(static_cast<std::size_t>(c.degree + 1), 0.0);
    const int inner = n - c.degree - 1;
    for (int i = 1; i <= inner; ++i) {
      c.knots.push_back(static_cast<double>(i) / (inner + 1));
    }
    c.knots.insert(c.knots.end(), static_cast<std::size_t>(c.degree + 1), 1.0);
  }
  return c;
}

// How many of the sketch's `entities` each task reads (mitcad#5495).
constexpr int kEntitiesPerRun = 1024;

// The points and curves read from a run of the sketch's `entities`
// (mitcad#5495), in their order.
struct EntitiesRead {
  std::vector<PointData> points;
  std::vector<CurveData> curves;
};

// One item of the sketch's `entities`: a point, a curve, or nothing (a
// curve without geometry). Reads only its own object, so that runs of the
// list are read on all cores.
void readEntity(const QJsonObject& e, EntitiesRead& into) {
  const QString type = e.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("point")) {
    PointData p;
    p.id = e.value(QStringLiteral("id")).toString();
    p.at = v2(e.value(QStringLiteral("at")));
    p.fixed = flag(e, "fixed");
    p.construction = flag(e, "construction");
    p.reference = flag(e, "reference");
    p.constrained = flag(e, "fully_constrained");
    // An inner control point of a spline that follows its original
    // pieces (mitcad#4153) is computed as a derived offset's is: not a
    // point to pick or drag.
    p.derived = flag(e, "derived") || flag(e, "fitted");
    p.axis = e.value(QStringLiteral("axis")).toString();
    into.points.push_back(std::move(p));
    return;
  }
  const QJsonObject geometry = e.value(QStringLiteral("geometry")).toObject();
  if (geometry.isEmpty()) {
    return;
  }
  CurveData c;
  c.id = e.value(QStringLiteral("id")).toString();
  c.type = type;
  c.curve = curveOf(type, geometry);
  c.start = e.value(QStringLiteral("start")).toString();
  c.end = e.value(QStringLiteral("end")).toString();
  c.center = e.value(QStringLiteral("center")).toString();
  for (const char* field : {"start", "end", "center", "major", "apex"}) {
    const QString id = e.value(QLatin1String(field)).toString();
    if (!id.isEmpty()) {
      c.points << id;
    }
  }
  // A conic (mitcad#2236) also lists its points as a spline's `control`
  // (start, apex, end), which it has above already.
  if (c.isConic()) {
    c.apex = e.value(QStringLiteral("apex")).toString();
    c.rho = e.value(QStringLiteral("rho")).toDouble(0.5);
    c.rhoExpression = e.value(QStringLiteral("rho_expression")).toString();
  } else {
    for (const char* field : {"control", "points"}) {
      for (const QJsonValue& id : e.value(QLatin1String(field)).toArray()) {
        c.points << id.toString();
      }
    }
  }
  c.closed = flag(e, "closed");
  if (c.isSpline() && !c.closed && c.start.isEmpty() && !c.points.isEmpty()) {
    c.start = c.points.first();
    c.end = c.points.last();
  }
  c.construction = flag(e, "construction");
  c.centerline = flag(e, "centerline");
  c.fixed = flag(e, "fixed");
  c.reference = flag(e, "reference");
  c.constrained = flag(e, "fully_constrained");
  c.axis = e.value(QStringLiteral("axis")).toString();
  // A fit point spline's tangent handles (mitcad#2627).
  for (const QJsonValue& handleValue : e.value(QStringLiteral("handles")).toArray()) {
    const QJsonObject h = handleValue.toObject();
    SplineHandle handle;
    handle.point = h.value(QStringLiteral("point")).toString();
    handle.at = v2(h.value(QStringLiteral("at")));
    if (h.contains(QStringLiteral("before"))) {
      handle.before = v2(h.value(QStringLiteral("before")));
    }
    if (h.contains(QStringLiteral("after"))) {
      handle.after = v2(h.value(QStringLiteral("after")));
    }
    handle.own = flag(h, "own");
    handle.drag = h.value(QStringLiteral("drag")).toString();
    c.handles.push_back(handle);
  }
  into.curves.push_back(std::move(c));
}

} // namespace

bool SketchModel::load(const QJsonObject& sketch) {
  uid = sketch.value(QStringLiteral("uid")).toString();
  name = sketch.value(QStringLiteral("name")).toString(uid);
  solved = flag(sketch, "solved");
  // What a person reads of it (mitcad#3159: a conflict's error carries the
  // agents' words after it).
  error = userText(sketch.value(QStringLiteral("error")).toString());
  // In plain words (mitcad#1612): `warnings` keeps the agents' texts.
  warnings = shownTexts(sketch, QStringLiteral("warnings"), QStringLiteral("warning_messages"));
  // What each warning is about (mitcad#264), one list per warning.
  warningEntities.clear();
  const QJsonArray about = sketch.value(QStringLiteral("warning_entities")).toArray();
  for (int i = 0; i < warnings.size(); ++i) {
    QStringList ids;
    for (const QJsonValue& id : about.at(i).toArray()) {
      ids << id.toString();
    }
    warningEntities.push_back(ids);
  }
  // The feature's own warnings and their acknowledgement (mitcad#3956).
  featureWarnings = std::clamp(sketch.value(QStringLiteral("feature_warnings")).toInt(), 0,
                               static_cast<int>(warnings.size()));
  warningsAcknowledged = featureWarnings > 0 && flag(sketch, "warnings_acknowledged");
  staleProjections = false;
  projectAgain = false;
  projections.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("projections")).toArray()) {
    const QJsonObject p = value.toObject();
    const bool stale = flag(p, "kept") || flag(p, "lost") ||
                       !p.value(QStringLiteral("unfollowed")).toArray().isEmpty() ||
                       !p.value(QStringLiteral("stale")).toArray().isEmpty();
    staleProjections = staleProjections || stale;
    // A lost one with edges that could have taken its place too: Project
    // Again asks which (mitcad#1794).
    const QJsonArray candidates = p.value(QStringLiteral("candidates")).toArray();
    projectAgain = projectAgain || (stale && (!flag(p, "lost") || !candidates.isEmpty()));
    ProjectionData projection;
    const QJsonValue source = p.value(QStringLiteral("source"));
    if (source.isObject() && source.toObject().contains(QStringLiteral("datum"))) {
      // A construction plane, axis or point (mitcad#3238): "F5/datum" or
      // "xy/datum", as the model's messages name it.
      projection.source = source.toObject().value(QStringLiteral("datum")).toString() + QStringLiteral("/datum");
    } else if (source.isObject() && source.toObject().contains(QStringLiteral("feature"))) {
      // An Intersection Curve's curve (mitcad#1405): "F5/curve".
      projection.source = source.toObject().value(QStringLiteral("feature")).toString() + QStringLiteral("/curve");
    } else if (source.isObject() && flag(source.toObject(), "whole_body")) {
      // A whole body's outline (mitcad#8213), as the model's messages name it.
      projection.source = QStringLiteral("the whole body");
      projection.topo = true;
    } else if (source.isObject()) {
      // Another sketch's curve or point (mitcad#904): "F5/c3", as the
      // model's messages name it; no body item matches it.
      const QJsonObject entity = source.toObject();
      const QString id = entity.contains(QStringLiteral("point")) ? entity.value(QStringLiteral("point")).toString()
                                                                  : entity.value(QStringLiteral("curve")).toString();
      projection.source = entity.value(QStringLiteral("sketch")).toString() + QLatin1Char('/') + id;
    } else {
      projection.source = source.toString();
      projection.topo = source.isString();
    }
    projection.body = p.value(QStringLiteral("body")).toString();
    projection.linked = p.value(QStringLiteral("link")).isObject();
    projection.occurrence =
        p.value(QStringLiteral("link")).toObject().value(QStringLiteral("source")).toString();
    // The saved Position it is seen in (mitcad#3395, mitcad#3705).
    const QJsonValue position = p.value(QStringLiteral("link")).toObject().value(QStringLiteral("position"));
    if (position.isDouble()) {
      projection.position = QString::number(position.toInt());
    }
    for (const QJsonValue& id : p.value(QStringLiteral("entities")).toArray()) {
      projection.entities << id.toString();
    }
    projection.stale = stale;
    projection.section = flag(p, "section");
    projection.automatic = flag(p, "automatic");
    for (const QJsonValue& id : p.value(QStringLiteral("boundaries")).toArray()) {
      projection.boundaries << id.toString();
    }
    const QJsonArray described = p.value(QStringLiteral("candidate_curves")).toArray();
    for (int i = 0; i < candidates.size(); ++i) {
      const QJsonObject curve = described.at(i).toObject();
      SuccessorData candidate;
      candidate.edge = candidates.at(i).toString();
      candidate.type = curve.value(QStringLiteral("type")).toString();
      candidate.length = curve.value(QStringLiteral("length")).toDouble();
      candidate.radius = curve.value(QStringLiteral("radius")).toDouble();
      candidate.body = projection.body;
      candidate.occurrence = projection.occurrence;
      projection.candidates.push_back(candidate);
    }
    projections.push_back(projection);
  }
  // Projections of an assembly linked to its file (mitcad#3496).
  assemblyLinked.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("assembly_projections")).toArray()) {
    for (const QJsonValue& id : value.toObject().value(QStringLiteral("entities")).toArray()) {
      assemblyLinked << id.toString();
    }
  }
  // Project results with Projection Link off, their sources remembered
  // (mitcad#3836).
  unlinkedProjected.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("unlinked_projections")).toArray()) {
    for (const QJsonValue& id : value.toObject().value(QStringLiteral("entities")).toArray()) {
      unlinkedProjected << id.toString();
    }
  }
  offsetPointAliases.clear();
  const QJsonObject aliases = sketch.value(QStringLiteral("offset_point_aliases")).toObject();
  for (auto it = aliases.constBegin(); it != aliases.constEnd(); ++it) {
    offsetPointAliases.insert(it.key(), it.value().toString());
  }
  dof = sketch.value(QStringLiteral("dof")).toInt();
  points.clear();
  curves.clear();
  // Made again at the next lookup (mitcad#4966): the lists may come back
  // as long, in the same storage, with other ids.
  m_pointIndex = IdIndex();
  m_curveIndex = IdIndex();
  constraints.clear();
  // Shared curve ends that can be separated (mitcad#5551).
  joints.clear();
  m_jointIndex = IdIndex();
  for (const QJsonValue& value : sketch.value(QStringLiteral("joints")).toArray()) {
    const QJsonObject j = value.toObject();
    JointData joint;
    joint.id = j.value(QStringLiteral("point")).toString();
    for (const QJsonValue& curve : j.value(QStringLiteral("curves")).toArray()) {
      joint.curves << curve.toString();
    }
    joints.push_back(joint);
  }
  // The profile curves' open ends (mitcad#5753), as the regions found them:
  // the sketch's last answer's, none from an earlier sketch or edit.
  openEnds.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("open_ends")).toArray()) {
    const QJsonObject e = value.toObject();
    OpenEndData end;
    end.curve = e.value(QStringLiteral("curve")).toString();
    end.at = v2(e.value(QStringLiteral("point")));
    openEnds.push_back(end);
  }
  // And those that touch a curve but are not attached (mitcad#7657).
  touchingEnds.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("touching_ends")).toArray()) {
    touchingEnds.push_back(v2(value.toObject().value(QStringLiteral("point"))));
  }
  dimensions.clear();
  texts.clear();
  conflicts.clear();
  unmetInactive.clear();
  notices = sketch.value(QStringLiteral("notices")).toArray();
  redundant.clear();
  for (const QJsonValue& id : sketch.value(QStringLiteral("redundant")).toArray()) {
    redundant << id.toString();
  }
  partlyRedundant.clear();
  const QJsonObject partly = sketch.value(QStringLiteral("partly_redundant")).toObject();
  for (auto it = partly.begin(); it != partly.end(); ++it) {
    partlyRedundant.insert(it.key(), it.value().toInt());
  }
  notParallel.clear();
  for (const QJsonValue& id : sketch.value(QStringLiteral("not_parallel")).toArray()) {
    notParallel << id.toString();
  }
  for (const QJsonValue& id : sketch.value(QStringLiteral("unmet_inactive")).toArray()) {
    unmetInactive << id.toString();
  }
  order.clear();
  for (const QJsonValue& id : sketch.value(QStringLiteral("order")).toArray()) {
    order << id.toString();
  }
  steps.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("steps")).toArray()) {
    const QJsonObject s = value.toObject();
    StepData step;
    step.id = s.value(QStringLiteral("id")).toString();
    step.kind = s.value(QStringLiteral("kind")).toString();
    for (const QJsonValue& id : s.value(QStringLiteral("items")).toArray()) {
      step.items << id.toString();
    }
    for (const QJsonValue& id : s.value(QStringLiteral("changed")).toArray()) {
      step.changed << id.toString();
    }
    if (!step.items.isEmpty()) {
      steps.push_back(step);
    }
  }
  const bool framed = sketchFrame(sketch, frame);
  // A sketch on a cylindrical or conical face (mitcad#1768): the face, in
  // the component's coordinates as the frame is.
  surface = SketchSurface::fromJson(sketch.value(QStringLiteral("surface")));

  // The points and curves read on all cores in runs of the list
  // (mitcad#5495: a dense drawing's 50 192 items, read one by one, were
  // most of sketch mode's load), then put in their order: each run reads
  // only the list, which nothing changes meanwhile, into lists of its own.
  const QJsonArray entities = sketch.value(QStringLiteral("entities")).toArray();
  const int entityCount = static_cast<int>(entities.size());
  const int runs = (entityCount + kEntitiesPerRun - 1) / kEntitiesPerRun;
  std::vector<EntitiesRead> read(static_cast<std::size_t>(runs));
  OSD_Parallel::For(
      0, runs,
      [&entities, &read, entityCount](int run) {
        EntitiesRead& into = read[static_cast<std::size_t>(run)];
        const int last = std::min(entityCount, (run + 1) * kEntitiesPerRun);
        for (int i = run * kEntitiesPerRun; i < last; ++i) {
          readEntity(entities.at(i).toObject(), into);
        }
      },
      runs < 2);
  std::size_t pointCount = 0;
  std::size_t curveCount = 0;
  for (const EntitiesRead& run : read) {
    pointCount += run.points.size();
    curveCount += run.curves.size();
  }
  points.reserve(pointCount);
  curves.reserve(curveCount);
  for (EntitiesRead& run : read) {
    std::move(run.points.begin(), run.points.end(), std::back_inserter(points));
    std::move(run.curves.begin(), run.curves.end(), std::back_inserter(curves));
  }
  read.clear();
  // A derived offset's spline (P4), and one that follows its original
  // pieces (mitcad#4153): only its ends are points to snap to and pick, its
  // other control points are the offset's or the conversion's.
  QSet<QString> ends;
  for (const CurveData& c : curves) {
    ends << c.start << c.end << c.center;
  }
  points.erase(std::remove_if(points.begin(), points.end(),
                              [&ends](const PointData& p) { return p.derived && !ends.contains(p.id); }),
               points.end());

  for (const QJsonValue& value : sketch.value(QStringLiteral("constraints")).toArray()) {
    const QJsonObject k = value.toObject();
    ConstraintData c;
    c.id = k.value(QStringLiteral("id")).toString();
    c.type = k.value(QStringLiteral("type")).toString();
    c.json = k;
    c.refs = refsOf(k);
    c.active = k.value(QStringLiteral("active")).toBool(true);
    c.inactiveReason = k.value(QStringLiteral("inactive_reason")).toString();
    if (c.type == QStringLiteral("equal_spacing")) {
      // Its anchors in their order; the direction line is not one.
      c.refs.clear();
      for (const QJsonValue& anchor : k.value(QStringLiteral("anchors")).toArray()) {
        c.refs << anchor.toString();
      }
    }
    constraints.push_back(c);
  }

  for (const QJsonValue& value : sketch.value(QStringLiteral("dimensions")).toArray()) {
    const QJsonObject k = value.toObject();
    DimensionData d;
    d.id = k.value(QStringLiteral("id")).toString();
    d.type = k.value(QStringLiteral("type")).toString();
    d.json = k;
    d.refs = refsOf(k);
    d.driven = flag(k, "driven");
    d.active = k.value(QStringLiteral("active")).toBool(true);
    d.inactiveReason = k.value(QStringLiteral("inactive_reason")).toString();
    // A driving dimension's parameter, a driven one's reference (mitcad#231).
    d.parameter = k.value(d.driven ? QStringLiteral("reference") : QStringLiteral("value")).toString();
    d.expression = k.value(QStringLiteral("expression")).toString();
    d.parameterLink = flag(k, "parameter_link");
    d.comment = k.value(QStringLiteral("comment")).toString();
    d.limited = k.value(QStringLiteral("limited")).toString();
    d.limitMessage = k.value(QStringLiteral("limit_message")).toString();
    // One label per offset distance (mitcad#3468).
    const QJsonObject offsetLabel = k.value(QStringLiteral("offset_label")).toObject();
    d.offsetLabel = offsetLabel.value(QStringLiteral("offset")).toString();
    d.offsetRank = offsetLabel.value(QStringLiteral("rank")).toInt();
    // Its own tolerance (mitcad#8219).
    d.toleranceText = k.value(QStringLiteral("tolerance_text")).toString();
    d.toleranceLimits = k.value(QStringLiteral("tolerance")).toObject().value(QStringLiteral("type")).toString() ==
                        QStringLiteral("limits");
    d.measured = number(k, "measured");
    if (k.value(QStringLiteral("text")).isArray()) {
      d.text = v2(k.value(QStringLiteral("text")));
    }
    dimensions.push_back(d);
  }

  for (const QJsonValue& value : sketch.value(QStringLiteral("texts")).toArray()) {
    const QJsonObject t = value.toObject();
    TextData text;
    text.id = t.value(QStringLiteral("id")).toString();
    text.text = t.value(QStringLiteral("text")).toString();
    text.at = v2(t.value(QStringLiteral("at")));
    text.height = number(t, "height");
    text.angle = number(t, "angle");
    text.font = t.value(QStringLiteral("font")).toString();
    text.bold = flag(t, "bold");
    text.italic = flag(t, "italic");
    text.align = t.value(QStringLiteral("align")).toString(QStringLiteral("left"));
    text.valign = t.value(QStringLiteral("valign")).toString(QStringLiteral("baseline"));
    text.spacing = number(t, "spacing");
    for (const QJsonValue& p : t.value(QStringLiteral("frame")).toArray()) {
      text.frame << p.toString();
    }
    const QJsonObject path = t.value(QStringLiteral("path")).toObject();
    text.path = path.value(QStringLiteral("curve")).toString();
    text.above = path.value(QStringLiteral("above")).toBool(true);
    text.pathValign = path.value(QStringLiteral("valign"))
                          .toString(text.above ? QStringLiteral("baseline") : QStringLiteral("top"));
    text.fit = flag(path, "fit");
    text.flipX = flag(t, "flip_x");
    text.flipY = flag(t, "flip_y");
    text.wrap = flag(t, "wrap");
    text.lines = t.value(QStringLiteral("lines")).toInt();
    text.outlined = !t.value(QStringLiteral("outline")).toArray().isEmpty();
    // The contours' curves carry no type: their fields tell it.
    for (const QJsonValue& contour : t.value(QStringLiteral("outline")).toArray()) {
      for (const QJsonValue& part : contour.toObject().value(QStringLiteral("curves")).toArray()) {
        const QJsonObject g = part.toObject();
        const QString kind = g.contains(QStringLiteral("control"))        ? QStringLiteral("spline")
                             : g.contains(QStringLiteral("major_radius")) ? (g.contains(QStringLiteral("start_angle"))
                                                                                 ? QStringLiteral("elliptical_arc")
                                                                                 : QStringLiteral("ellipse"))
                             : g.contains(QStringLiteral("start_angle")) ? QStringLiteral("arc")
                             : g.contains(QStringLiteral("radius"))      ? QStringLiteral("circle")
                                                                         : QStringLiteral("line");
        text.outline.push_back(curveOf(kind, g));
      }
    }
    text.fontFile = t.value(QStringLiteral("font_file")).toObject().value(QStringLiteral("path")).toString();
    const QJsonObject code = t.value(QStringLiteral("code")).toObject();
    text.code = !code.isEmpty();
    text.ecc = code.value(QStringLiteral("ecc")).toString(QStringLiteral("M"));
    const QJsonObject followed = t.value(QStringLiteral("value")).toObject();
    if (!followed.isEmpty()) {
      text.value = followed.value(QStringLiteral("own")).toBool()
                       ? followed.value(QStringLiteral("expression")).toString()
                       : followed.value(QStringLiteral("parameter")).toString();
    }
    // Its numbers that follow parameters (mitcad#4328), shown as the text
    // parameter is.
    const QJsonObject numbers = t.value(QStringLiteral("numbers")).toObject();
    const auto followedNumber = [&numbers](const char* field) {
      const QJsonObject n = numbers.value(QLatin1String(field)).toObject();
      if (n.isEmpty()) {
        return QString();
      }
      return n.value(QStringLiteral("own")).toBool() ? n.value(QStringLiteral("expression")).toString()
                                                     : n.value(QStringLiteral("parameter")).toString();
    };
    text.heightExpression = followedNumber("height");
    text.xExpression = followedNumber("x");
    text.yExpression = followedNumber("y");
    text.angleExpression = followedNumber("angle");
    text.spacingExpression = followedNumber("spacing");
    // Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
    // (mitcad#5708).
    text.lineSpacing = number(t, "line_spacing");
    text.widthScale = t.value(QStringLiteral("width_scale")).toDouble(100.0);
    text.frameMargin = number(t, "frame_margin");
    text.fitFrame = flag(t, "fit_frame");
    text.heightUsed = number(t, "height_used");
    text.lineSpacingExpression = followedNumber("line_spacing");
    text.widthScaleExpression = followedNumber("width_scale");
    text.frameMarginExpression = followedNumber("frame_margin");
    texts.push_back(text);
  }
  // The regions a text's contours bound, letters and counters (mitcad#1369).
  regionTexts.clear();
  convertibleRegions.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("regions")).toArray()) {
    const QJsonObject r = value.toObject();
    const QString text = r.value(QStringLiteral("text")).toString();
    if (!text.isEmpty()) {
      regionTexts.insert(r.value(QStringLiteral("key")).toString(), text);
    }
    // Convert to Unlinked Sketch Geometry takes it (mitcad#2051).
    if (r.value(QStringLiteral("projected")).toBool() || r.value(QStringLiteral("face_bounded")).toBool()) {
      convertibleRegions << r.value(QStringLiteral("key")).toString();
    }
  }

  patterns.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("patterns")).toArray()) {
    const QJsonObject k = value.toObject();
    PatternData p;
    p.id = k.value(QStringLiteral("id")).toString();
    p.type = k.value(QStringLiteral("type")).toString();
    const QJsonValue count = k.value(QStringLiteral("count"));
    if (count.isArray()) {
      p.count = count.toArray().at(0).toInt(1);
      p.count2 = count.toArray().at(1).toInt(1);
    } else {
      p.count = count.toInt(2);
    }
    // A circular pattern's radial rows and Symmetric (mitcad#2693), left
    // out at their defaults.
    if (p.type == QStringLiteral("circular")) {
      p.count2 = k.value(QStringLiteral("radial_count")).toInt(1);
      p.symmetric = k.value(QStringLiteral("symmetric")).toBool(false);
    }
    for (const QJsonValue& v : k.value(QStringLiteral("values")).toArray()) {
      p.values << v.toObject().value(QStringLiteral("expression")).toString();
    }
    for (const QJsonValue& e : k.value(QStringLiteral("entities")).toArray()) {
      p.entities << e.toString();
    }
    const auto directionOf = [&k](const char* key) -> std::optional<V2> {
      const QJsonArray v = k.value(QString::fromLatin1(key)).toArray();
      if (v.size() != 2) {
        return std::nullopt;
      }
      return V2{v.at(0).toDouble(), v.at(1).toDouble()};
    };
    p.direction = directionOf("direction").value_or(V2{1.0, 0.0});
    p.direction2 = directionOf("direction2");
    // The guide and the size increment (mitcad#3525).
    const QJsonObject guide = k.value(QStringLiteral("guide")).toObject();
    p.guideCurve = guide.value(QStringLiteral("curve")).toString();
    p.guidePoint = guide.value(QStringLiteral("point")).toString();
    p.sizeDimension = k.value(QStringLiteral("size_increment")).toObject().value(QStringLiteral("dimension")).toString();
    // The Distance Types and the Minimum Gaps (mitcad#3957): the gaps'
    // values follow the spacings and the size increment's step.
    const QJsonArray distanceTypes = k.value(QStringLiteral("distance_type")).toArray();
    if (distanceTypes.size() == 2) {
      p.distanceType1 = distanceTypes.at(0).toString(QStringLiteral("spacing"));
      p.distanceType2 = distanceTypes.at(1).toString(QStringLiteral("spacing"));
    }
    if (k.contains(QStringLiteral("gap"))) {
      const int at = p.sizeDimension.isEmpty() ? 2 : 3;
      p.gap1 = p.values.value(at);
      p.gap2 = p.values.value(at + 1);
    }
    for (const QJsonValue& c : k.value(QStringLiteral("copies")).toArray()) {
      const QJsonObject map = c.toObject().value(QStringLiteral("entities")).toObject();
      for (auto it = map.begin(); it != map.end(); ++it) {
        p.copies << it.value().toString();
      }
    }
    patterns.push_back(p);
  }

  // Instances of the design's sketch blocks (mitcad#2110).
  blocks.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("blocks")).toArray()) {
    const QJsonObject k = value.toObject();
    BlockInstanceData b;
    b.id = k.value(QStringLiteral("id")).toString();
    b.block = k.value(QStringLiteral("block")).toInt();
    b.name = k.value(QStringLiteral("name")).toString();
    b.base = k.value(QStringLiteral("base")).toString();
    b.direction = k.value(QStringLiteral("direction")).toString();
    for (const QJsonValue& e : k.value(QStringLiteral("entities")).toArray()) {
      b.entities << e.toString();
    }
    b.open = k.value(QStringLiteral("open")).toBool();
    b.temporary = k.value(QStringLiteral("temporary")).toBool();
    b.since = k.value(QStringLiteral("since")).toInt();
    for (const QJsonValue& e : k.value(QStringLiteral("beside")).toArray()) {
      b.beside << e.toString();
    }
    b.lost = k.value(QStringLiteral("lost")).toInt();
    blocks.push_back(b);
  }
  offsets.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("offsets")).toArray()) {
    const QJsonObject k = value.toObject();
    OffsetData o;
    o.id = k.value(QStringLiteral("id")).toString();
    for (const QJsonValue& c : k.value(QStringLiteral("curves")).toArray()) {
      o.curves << c.toString();
    }
    for (const QJsonValue& c : k.value(QStringLiteral("results")).toArray()) {
      o.made << c.toString();
    }
    for (const QJsonValue& c : k.value(QStringLiteral("corners")).toArray()) {
      o.made << c.toObject().value(QStringLiteral("arc")).toString();
    }
    o.expression = k.value(QStringLiteral("value")).toObject().value(QStringLiteral("expression")).toString();
    o.left = flag(k, "left");
    o.derived = flag(k, "derived");
    o.round = flag(k, "round");
    o.pair = k.value(QStringLiteral("pair")).toString();
    o.symmetric = flag(k, "symmetric");
    offsets.push_back(o);
  }
  addDerivedOffsetLabels(sketch);
  // Equation curves' formulas (mitcad#2237).
  equations.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("equations")).toArray()) {
    const QJsonObject q = value.toObject();
    EquationData e;
    e.curve = q.value(QStringLiteral("curve")).toString();
    e.mode = q.value(QStringLiteral("mode")).toString();
    e.x = q.value(QStringLiteral("x")).toString();
    e.y = q.value(QStringLiteral("y")).toString();
    e.r = q.value(QStringLiteral("r")).toString();
    e.start = q.value(QStringLiteral("start")).toString();
    e.end = q.value(QStringLiteral("end")).toString();
    e.tolerance = q.value(QStringLiteral("tolerance")).toDouble(0.01);
    e.pointCount = q.value(QStringLiteral("point_count")).toInt();
    e.variableUnit = q.value(QStringLiteral("variable_unit")).toString(QStringLiteral("none"));
    e.expressionUnits = q.value(QStringLiteral("expression_units")).toObject();
    equations.push_back(e);
  }
  // Linked Convert to Curve records (mitcad#4153): `"auto"` or a number for
  // the tolerance and Maximum Control Points.
  curveFits.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("curve_fits")).toArray()) {
    const QJsonObject k = value.toObject();
    CurveFitData f;
    f.id = k.value(QStringLiteral("id")).toString();
    for (const QJsonValue& s : k.value(QStringLiteral("sources")).toArray()) {
      f.sources << s.toObject().value(QStringLiteral("curve")).toString();
    }
    for (const QJsonValue& r : k.value(QStringLiteral("results")).toArray()) {
      f.splines << r.toObject().value(QStringLiteral("spline")).toString();
    }
    f.closed = flag(k, "closed");
    const QJsonObject settings = k.value(QStringLiteral("settings")).toObject();
    const QJsonValue tolerance = settings.value(QStringLiteral("tolerance"));
    f.autoTolerance = !tolerance.isDouble();
    f.tolerance = tolerance.toDouble();
    const QJsonValue most = settings.value(QStringLiteral("max_control_points"));
    f.maxControlPoints = most.isDouble() ? most.toInt() : 0;
    f.keepCorners = flag(settings, "keep_corners");
    f.cornerAngle = settings.value(QStringLiteral("corner_angle")).toDouble(30.0);
    f.start = settings.value(QStringLiteral("start")).toString(QStringLiteral("position"));
    f.end = settings.value(QStringLiteral("end")).toString(QStringLiteral("position"));
    f.outOfDate = k.value(QStringLiteral("state")).toString() == QStringLiteral("out_of_date");
    f.reason = k.value(QStringLiteral("reason_message")).toString();
    curveFits.push_back(f);
  }
  // Airfoils drawn from their values (mitcad#6184).
  airfoils.clear();
  for (const QJsonValue& value : sketch.value(QStringLiteral("airfoils")).toArray()) {
    const QJsonObject k = value.toObject();
    AirfoilData a;
    a.id = k.value(QStringLiteral("id")).toString();
    a.upper = k.value(QStringLiteral("upper")).toString();
    for (const char* member : {"upper", "lower", "trailing_edge", "chord", "leading_edge", "upper_end", "lower_end",
                               "chord_end", "pivot", "quarter_chord"}) {
      const QString id = k.value(QLatin1String(member)).toString(); // none: a sharp trailing edge
      if (!id.isEmpty() && !a.members.contains(id)) {
        a.members << id;
      }
    }
    // The points between the ends are the airfoil's too, as the model
    // counts them: a click on a surface often lands on one.
    for (const char* side : {"upper", "lower"}) {
      if (const CurveData* c = curve(k.value(QLatin1String(side)).toString()); c != nullptr) {
        for (const QString& point : c->points) {
          if (!a.members.contains(point)) {
            a.members << point;
          }
        }
      }
    }
    a.section = k.value(QStringLiteral("section")).toObject();
    airfoils.push_back(a);
  }

  for (const QJsonValue& set : sketch.value(QStringLiteral("conflicts")).toArray()) {
    QStringList ids;
    for (const QJsonValue& id : set.toArray()) {
      ids << id.toString();
    }
    conflicts.push_back(ids);
  }
  return framed;
}

std::vector<SuccessorData> SketchModel::successors() const {
  std::vector<SuccessorData> out;
  for (const ProjectionData& projection : projections) {
    out.insert(out.end(), projection.candidates.begin(), projection.candidates.end());
  }
  return out;
}

std::vector<std::pair<QString, QString>> SketchModel::projectedSketches() const {
  std::vector<std::pair<QString, QString>> out;
  for (const ProjectionData& projection : projections) {
    // Another sketch's curve is "F5/c3" (load); "F5/curve" is an
    // Intersection Curve's, "F5/datum" a datum's, a point "F5/p4".
    const QStringList parts = projection.source.split(QLatin1Char('/'));
    if (parts.size() != 2 || !parts[0].startsWith(QLatin1Char('F')) || parts[1].size() < 2 ||
        !parts[1].startsWith(QLatin1Char('c'))) {
      continue;
    }
    bool number = false;
    parts[1].mid(1).toInt(&number);
    if (!number) {
      continue;
    }
    const std::pair<QString, QString> entry{parts[0], projection.occurrence};
    if (std::find(out.begin(), out.end(), entry) == out.end()) {
      out.push_back(entry);
    }
  }
  return out;
}

const TextData* SketchModel::text(const QString& id) const {
  for (const TextData& t : texts) {
    if (t.id == id) {
      return &t;
    }
  }
  return nullptr;
}

const PatternData* SketchModel::patternOf(const QString& entity) const {
  for (const PatternData& p : patterns) {
    if (p.entities.contains(entity) || p.copies.contains(entity)) {
      return &p;
    }
  }
  return nullptr;
}

const BlockInstanceData* SketchModel::instanceOf(const QString& entity) const {
  for (const BlockInstanceData& b : blocks) {
    if (b.entities.contains(entity)) {
      return &b;
    }
  }
  return nullptr;
}

const OffsetData* SketchModel::offsetOf(const QString& curve) const {
  for (const OffsetData& o : offsets) {
    if (o.made.contains(curve)) {
      return &o;
    }
  }
  return nullptr;
}

const OffsetData* SketchModel::otherSideOf(const OffsetData& offset) const {
  if (offset.pair.isEmpty()) {
    return nullptr;
  }
  for (const OffsetData& o : offsets) {
    if (o.id == offset.pair && o.pair == offset.id) {
      return &o;
    }
  }
  return nullptr;
}

bool SketchModel::automaticCurve(const QString& curve) const {
  return std::any_of(projections.cbegin(), projections.cend(), [&curve](const ProjectionData& p) {
    return p.automatic && p.entities.contains(curve);
  });
}

bool SketchModel::profileBoundary(const QString& curve) const {
  return std::any_of(projections.cbegin(), projections.cend(), [&curve](const ProjectionData& p) {
    return p.automatic && p.boundaries.contains(curve);
  });
}

bool SketchModel::followsSource(const QString& id) const {
  return assemblyLinked.contains(id) ||
         std::any_of(projections.cbegin(), projections.cend(),
                     [&id](const ProjectionData& p) { return p.entities.contains(id); });
}

bool SketchModel::linkSwitchable(const QString& id) const {
  return std::any_of(projections.cbegin(), projections.cend(), [&id](const ProjectionData& p) {
    return !p.section && !p.automatic && p.position.isEmpty() && p.entities.contains(id);
  });
}

const EquationData* SketchModel::equationOf(const QString& curve) const {
  for (const EquationData& e : equations) {
    if (e.curve == curve) {
      return &e;
    }
  }
  return nullptr;
}

const AirfoilData* SketchModel::airfoilOf(const QString& entity) const {
  for (const AirfoilData& a : airfoils) {
    if (a.members.contains(entity)) {
      return &a;
    }
  }
  return nullptr;
}

const CurveFitData* SketchModel::curveFitOf(const QString& curve) const {
  for (const CurveFitData& f : curveFits) {
    if (f.splines.contains(curve)) {
      return &f;
    }
  }
  return nullptr;
}

const CurveFitData* SketchModel::outOfDateFit() const {
  for (const CurveFitData& f : curveFits) {
    if (f.outOfDate) {
      return &f;
    }
  }
  return nullptr;
}

const ConstraintData* SketchModel::constraint(const QString& id) const {
  for (const ConstraintData& c : constraints) {
    if (c.id == id) {
      return &c;
    }
  }
  return nullptr;
}

const JointData* SketchModel::joint(const QString& point) const { return findById(joints, m_jointIndex, point); }

const DimensionData* SketchModel::dimension(const QString& id) const {
  for (const DimensionData& d : dimensions) {
    if (d.id == id) {
      return &d;
    }
  }
  return nullptr;
}

std::optional<V2> SketchModel::pointAt(const QString& id) const {
  if (const PointData* p = point(id)) {
    return p->at;
  }
  if (const CurveData* c = curve(midpointCurve(id))) {
    return c->curve.middle();
  }
  if (const auto h = handle(id)) {
    return h->tip;
  }
  return std::nullopt;
}

QString SketchModel::midpointId(const QString& curve) { return curve + QStringLiteral(":mid"); }

QString SketchModel::midpointCurve(const QString& id) const {
  static const QString suffix = QStringLiteral(":mid");
  if (!id.endsWith(suffix)) {
    return {};
  }
  const QString base = id.left(id.size() - suffix.size());
  const CurveData* c = curve(base);
  return c != nullptr && (c->isLine() || c->isArc()) ? base : QString();
}

QString SketchModel::handleId(const QString& curve, const QString& point, bool after) {
  return QStringLiteral("%1:%2:%3").arg(curve, point, after ? QStringLiteral("after") : QStringLiteral("before"));
}

std::optional<SketchModel::HandlePick> SketchModel::handle(const QString& id) const {
  const QStringList parts = id.split(QLatin1Char(':'));
  if (parts.size() != 3 || (parts[2] != QStringLiteral("after") && parts[2] != QStringLiteral("before"))) {
    return std::nullopt;
  }
  const CurveData* c = curve(parts[0]);
  if (c == nullptr || c->type != QStringLiteral("fitted_spline") || equationOf(c->id) != nullptr) {
    return std::nullopt;
  }
  const bool after = parts[2] == QStringLiteral("after");
  for (const SplineHandle& h : c->handles) {
    if (h.point != parts[1]) {
      continue;
    }
    const std::optional<V2>& tip = after ? h.after : h.before;
    if (!tip) {
      return std::nullopt;
    }
    return HandlePick{c->id, h.point, after, h.at, *tip};
  }
  return std::nullopt;
}

QStringList SketchModel::curvesAt(const QString& point, bool centers) const {
  QStringList found;
  for (const CurveData& c : curves) {
    if (c.start == point || c.end == point || (centers && c.center == point)) {
      found << c.id;
    }
  }
  return found;
}

std::optional<V2> SketchModel::anchorAt(const QString& id) const {
  if (const PointData* p = point(id)) {
    return p->at;
  }
  if (const CurveData* c = curve(id)) {
    if (c->isLine()) {
      return (c->curve.a + c->curve.b) / 2.0;
    }
    if (c->isCircular()) {
      return c->curve.center;
    }
  }
  return std::nullopt;
}

const ConstraintData* SketchModel::equalSpacingOf(const QString& entity) const {
  for (const ConstraintData& c : constraints) {
    if (c.type == QStringLiteral("equal_spacing") && c.refs.contains(entity)) {
      return &c;
    }
  }
  return nullptr;
}

const DimensionData* SketchModel::spacingDimension(const QString& constraint) const {
  for (const DimensionData& d : dimensions) {
    if (d.type == QStringLiteral("spacing") &&
        d.json.value(QStringLiteral("constraint")).toString() == constraint) {
      return &d;
    }
  }
  return nullptr;
}

V2 toSketch(const geometry::Frame& frame, const gp_Pnt& point) {
  const gp_XYZ d = point.XYZ() - frame.origin.XYZ();
  return {d.Dot(frame.x_axis.XYZ()), d.Dot(frame.y_axis.XYZ())};
}

gp_Pnt toModel(const geometry::Frame& frame, const V2& point) {
  return frame.point(gp_Pnt2d(point.x, point.y));
}

gp_Pnt SketchModel::place(const V2& p) const { return surface ? surface->point(p) : toModel(frame, p); }

gp_Dir SketchModel::normalAt(const V2& p) const { return surface ? surface->outward(p) : frame.normal(); }

Curve2 curveFromJson(const QString& type, const QJsonObject& geometry) {
  return curveOf(type, geometry);
}

} // namespace mitcad::sketch
