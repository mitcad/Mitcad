// SPDX-License-Identifier: MIT
// Curve Through Points (mitcad#4130, GitHub mitcad/Mitcad#1353; app/COMMANDS.md
// "Curve Through Points"): a curve feature through points picked in order,
// without a sketch, in the Solid tab's Create group, Curves submenu, after
// Composite Curve. Type Spline (one smooth spline through every point, each
// end Free, Perpendicular or Tangent to a picked plane or face) or Straight
// (a straight segment between each point and the next, a Corner Radii row
// for each inner point, 0 a sharp corner).
//
// Points keeps the picks in their order: construction points, sketch
// points and vertices. The Corner Radii rows follow the inner points: when
// Points changes, each inner point keeps the radius its row had, a new one
// starts at 0. The model's preview reports the curve's length, start,
// direction and end (`curve_through_points`): the panel's result line and
// the view's Start, Direction and End markers.
#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {
namespace {

const QString kThroughForm = QStringLiteral("form");
const QString kThroughPoints = QStringLiteral("points");
const QString kThroughStart = QStringLiteral("start");
const QString kThroughStartSupport = QStringLiteral("start_support");
const QString kThroughEnd = QStringLiteral("end");
const QString kThroughEndSupport = QStringLiteral("end_support");
const QString kThroughRadii = QStringLiteral("radii");
const QString kThroughRadius = QStringLiteral("radius");
// The inner points the Corner Radii rows belong to, in their order
// ({"keys": [...]}), so that a row's radius stays with its point when
// Points changes.
const QString kThroughRowPoints = QStringLiteral("radii_points");
// The curve of the last preview (the report's `curve_through_points`).
const QString kThroughRun = QStringLiteral("through_run");

const QString kSpline = QStringLiteral("spline");
const QString kStraight = QStringLiteral("straight");
const QString kFree = QStringLiteral("free");
const QString kPerpendicular = QStringLiteral("perpendicular");
const QString kTangent = QStringLiteral("tangent");
const QString kNoRadius = QStringLiteral("0 mm");

// The choices' labels, for the catalogues (their lists are made before the
// language is installed).
[[maybe_unused]] const char* const kThroughChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Spline"), QT_TRANSLATE_NOOP("Choice", "Straight"),
    QT_TRANSLATE_NOOP("Choice", "Free"), QT_TRANSLATE_NOOP("Choice", "Perpendicular"),
    QT_TRANSLATE_NOOP("Choice", "Tangent")};

constexpr SelectFilter kThroughPointKinds = SelectKind::Point | SelectKind::SketchPoint | SelectKind::Vertex;
constexpr SelectFilter kThroughSupportKinds = SelectKind::Plane | SelectKind::Face;

bool isSpline(const CommandState& state) { return state.whole().choice(kThroughForm) != kStraight; }
bool isStraight(const CommandState& state) { return !isSpline(state); }

// What tells a pick from the others: its kind, owner and name.
QString pointKey(const SelectionItem& item) {
  return QStringLiteral("%1|%2|%3").arg(static_cast<unsigned>(item.kind)).arg(item.owner, item.name);
}

QString radiusKey(int row) { return CommandState::rowKey(kThroughRadii, row, kThroughRadius); }

// The Corner Radii rows made to follow the inner points of Points: a row
// per inner point in order, each with the radius its point had.
void followInnerPoints(CommandState& state) {
  const Selection& items = state.items(kThroughPoints);
  const QJsonArray before = state.object(kThroughRowPoints).value(QStringLiteral("keys")).toArray();
  QHash<QString, QString> radii;
  for (int row = 0; row < state.rows(kThroughRadii) && row < before.size(); ++row) {
    radii.insert(before.at(row).toString(), state.text(radiusKey(row)));
  }
  const int inner = std::max(0, static_cast<int>(items.size()) - 2);
  state.setRows(kThroughRadii, inner);
  QJsonArray keys;
  for (int row = 0; row < inner; ++row) {
    const QString key = pointKey(items.at(row + 1));
    keys.append(key);
    state.setText(radiusKey(row), radii.value(key, kNoRadius));
    // Evaluated again (CommandSession), as a value a pick changed.
    state.setValue(radiusKey(row), std::numeric_limits<double>::quiet_NaN());
  }
  state.setObject(kThroughRowPoints, QJsonObject{{QStringLiteral("keys"), keys}});
}

// An end's condition and support for the definition; nullopt for a free
// end; a failure when its support is missing.
std::optional<QJsonObject> endOf(const CommandState& state, const QString& choice, const QString& support) {
  const QString condition = state.choice(choice);
  if (condition.isEmpty() || condition == kFree) {
    return std::nullopt;
  }
  const Selection& items = state.items(support);
  if (items.isEmpty()) {
    return QJsonObject();
  }
  return QJsonObject{{QStringLiteral("condition"), condition},
                     {QStringLiteral("support"), items.first().reference()}};
}

void loadEnd(const QJsonObject& feature, const QString& key, const QString& support, CommandState& state,
             const CommandContext& context) {
  const QJsonObject end = feature.value(key).toObject();
  if (end.isEmpty()) {
    state.setChoice(key, kFree);
    state.setItems(support, {});
    return;
  }
  state.setChoice(key, str(end, "condition"));
  state.setItems(support, {itemOf(end.value(QStringLiteral("support")), context)});
}

std::optional<gp_Pnt> runPoint(const QJsonValue& value) {
  const QJsonArray p = value.toArray();
  if (p.size() != 3) {
    return std::nullopt;
  }
  return gp_Pnt(p[0].toDouble(), p[1].toDouble(), p[2].toDouble());
}

} // namespace

CommandDef curveThroughPointsCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.curve_through_points");
  def.name = QObject::tr("Curve Through Points");
  def.icon = QStringLiteral("curve-through-points");
  def.tooltip = QObject::tr("A spline or a straight path with corner radii through points picked in order");
  def.keywords = {QStringLiteral("spline"), QStringLiteral("points"), QStringLiteral("polyline"),
                  QStringLiteral("route"),  QStringLiteral("pipe"),   QStringLiteral("cable"),
                  QStringLiteral("rail"),   QStringLiteral("3d curve")};
  def.featureType = QStringLiteral("curve_through_points");
  const Choices ends = {{kFree, QStringLiteral("Free")},
                        {kPerpendicular, QStringLiteral("Perpendicular")},
                        {kTangent, QStringLiteral("Tangent")}};
  def.inputs = {
      choiceInput(kThroughForm, QObject::tr("Type"),
                  {{kSpline, QStringLiteral("Spline")}, {kStraight, QStringLiteral("Straight")}}, kSpline)
          .withTooltip(QObject::tr("Spline: smooth through every point; Straight: straight between them, corners "
                                   "rounded")),
      selectionInput(kThroughPoints, QObject::tr("Points"), kThroughPointKinds, 2, 0)
          .withTooltip(QObject::tr("Construction points, sketch points and vertices, in the order the curve runs "
                                   "through them"))
          .withOrdered()
          .withOnChange([](CommandState& state, const CommandContext&) { followInnerPoints(state); }),
      choiceInput(kThroughStart, QObject::tr("Start"), ends, kFree)
          .withTooltip(QObject::tr("How the spline leaves its first point: free, or perpendicular or tangent to a "
                                   "plane or face"))
          .withVisible(isSpline),
      selectionInput(kThroughStartSupport, QObject::tr("Start Support"), kThroughSupportKinds, 0, 1)
          .withTooltip(QObject::tr("The plane or face the start is perpendicular or tangent to"))
          .withVisible([](const CommandState& state) { return isSpline(state) && state.choice(kThroughStart) != kFree; }),
      choiceInput(kThroughEnd, QObject::tr("End"), ends, kFree)
          .withTooltip(QObject::tr("How the spline reaches its last point: free, or perpendicular or tangent to a "
                                   "plane or face"))
          .withVisible(isSpline),
      selectionInput(kThroughEndSupport, QObject::tr("End Support"), kThroughSupportKinds, 0, 1)
          .withTooltip(QObject::tr("The plane or face the end is perpendicular or tangent to"))
          .withVisible([](const CommandState& state) { return isSpline(state) && state.choice(kThroughEnd) != kFree; }),
      listInput(kThroughRadii, QObject::tr("Corner Radii"),
                {valueInput(kThroughRadius, QObject::tr("Radius"), ValueKind::Length, kNoRadius)
                     .withTooltip(QObject::tr("The arc rounding this corner; 0 leaves it sharp"))},
                QObject::tr("Add Corner"), QObject::tr("Corner %1"), 0)
          .withTooltip(QObject::tr("A row for each inner point, in order: corner 1 is at the second point"))
          .asGrid()
          .withVisible(isStraight),
  };

  def.build = [](const CommandState& state, const CommandContext&) {
    const Selection& items = state.items(kThroughPoints);
    if (items.size() < 2) {
      return Built::failure(QObject::tr("Pick two points or more, in the order the curve runs through them."),
                            kThroughPoints);
    }
    const bool straight = isStraight(state);
    QJsonArray points;
    for (int i = 0; i < items.size(); ++i) {
      QJsonObject point{{QStringLiteral("at"), items.at(i).reference()}};
      const int row = i - 1;
      const bool inner = i > 0 && i + 1 < items.size();
      if (straight && inner && row < state.rows(kThroughRadii)) {
        const QString key = radiusKey(row);
        const QString expression = state.expression(key);
        if (!expression.isEmpty() && !std::isfinite(state.value(key))) {
          return Built::failure(QObject::tr("The radius at point %1 is not a length.").arg(i + 1), key);
        }
        // 0 or empty: a sharp corner, no radius.
        if (nonZero(state, key)) {
          point.insert(kThroughRadius, expression);
        }
      }
      points.append(point);
    }
    QJsonObject feature{{QStringLiteral("type"), QStringLiteral("curve_through_points")},
                        {QStringLiteral("points"), points}};
    if (straight) {
      feature.insert(kThroughForm, kStraight);
      return Built::of(feature);
    }
    for (const auto& [choice, support] : {std::pair{kThroughStart, kThroughStartSupport},
                                          std::pair{kThroughEnd, kThroughEndSupport}}) {
      const std::optional<QJsonObject> end = endOf(state, choice, support);
      if (end && end->isEmpty()) {
        return Built::failure(choice == kThroughStart
                                  ? QObject::tr("Pick the plane or face the start is perpendicular or tangent to.")
                                  : QObject::tr("Pick the plane or face the end is perpendicular or tangent to."),
                              support);
      }
      if (end) {
        feature.insert(choice, *end);
      }
    }
    return Built::of(feature);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const bool straight = str(feature, "form") == kStraight;
    state.setChoice(kThroughForm, straight ? kStraight : kSpline);
    const QJsonArray points = feature.value(kThroughPoints).toArray();
    Selection items;
    for (const QJsonValue& value : points) {
      const SelectionItem item = itemOf(value.toObject().value(QStringLiteral("at")), context);
      if (item.isValid()) {
        items.append(item);
      }
    }
    state.setItems(kThroughPoints, items);
    const int inner = std::max(0, static_cast<int>(points.size()) - 2);
    state.setRows(kThroughRadii, inner);
    QJsonArray keys;
    for (int row = 0; row < inner; ++row) {
      state.setText(radiusKey(row), kNoRadius);
      loadValue(state, radiusKey(row), points.at(row + 1).toObject().value(kThroughRadius), feature, context);
      keys.append(row + 1 < items.size() ? pointKey(items.at(row + 1)) : QString());
    }
    state.setObject(kThroughRowPoints, QJsonObject{{QStringLiteral("keys"), keys}});
    loadEnd(feature, kThroughStart, kThroughStartSupport, state, context);
    loadEnd(feature, kThroughEnd, kThroughEndSupport, state, context);
  };

  // Every point and support shown, so that an edit keeps them all, in
  // their order.
  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonArray points = feature.value(kThroughPoints).toArray();
    const bool shown = std::all_of(points.begin(), points.end(), [&context](const QJsonValue& value) {
      return itemOf(value.toObject().value(QStringLiteral("at")), context).isValid();
    });
    const auto supportShown = [&feature, &context](const QString& key) {
      const QJsonObject end = feature.value(key).toObject();
      return end.isEmpty() || itemOf(end.value(QStringLiteral("support")), context).isValid();
    };
    return shown && supportShown(kThroughStart) && supportShown(kThroughEnd);
  };

  // The curve the preview made, for the result line and the markers.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    const QJsonObject run = report.value(QStringLiteral("curve_through_points")).toObject();
    if (run == state.object(kThroughRun)) {
      return false;
    }
    state.setObject(kThroughRun, run);
    return true;
  };

  // The result line after a preview: the length in the document's unit.
  def.note = [](const CommandState& state, const CommandContext& model) {
    const QJsonObject run = state.object(kThroughRun);
    if (run.isEmpty()) {
      return QString();
    }
    return QObject::tr("Length %1").arg(lengthText(run.value(QStringLiteral("length")).toDouble(), model));
  };

  // Where the curve starts, which way it leaves, and where it ends.
  def.previewMarkersIn = [](const QJsonObject& report, const CommandState&) {
    std::vector<PreviewMarker> markers;
    const QJsonObject run = report.value(QStringLiteral("curve_through_points")).toObject();
    const std::optional<gp_Pnt> start = runPoint(run.value(QStringLiteral("start")));
    if (!start) {
      return markers;
    }
    markers.push_back({QObject::tr("Start"), *start});
    const QJsonArray along = run.value(QStringLiteral("direction")).toArray();
    const gp_Vec direction = along.size() == 3
                                 ? gp_Vec(along[0].toDouble(), along[1].toDouble(), along[2].toDouble())
                                 : gp_Vec();
    if (direction.Magnitude() > 1e-9) {
      PreviewMarker arrow{QObject::tr("Direction"), *start};
      arrow.direction = gp_Dir(direction);
      arrow.captioned = true;
      markers.push_back(arrow);
    }
    if (const std::optional<gp_Pnt> end = runPoint(run.value(QStringLiteral("end")))) {
      markers.push_back({QObject::tr("End"), *end});
    }
    return markers;
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added curve through %1 point(s), %2")
        .arg(state.items(kThroughPoints).size())
        .arg(isStraight(state) ? kStraight : kSpline);
  };
  return def;
}

} // namespace mitcad::cmd
