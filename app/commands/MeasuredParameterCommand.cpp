// SPDX-License-Identifier: MIT
// Measured Parameter (mitcad#4708, GitHub mitcad/Mitcad#1590; reference/parameters.md
// and app/COMMANDS.md, "Measured Parameter"): the panel Edit Feature opens
// on the feature Measure's Make Parameter… adds. It shows the picks as
// Measure takes them (Selection 1: one pick, or several edges or faces for
// a total; Selection 2 for a distance or an angle) and the Value kept, and
// lets them be changed; the parameter's name and its value are shown
// read-only under them (renamed in Edit Parameters, as any parameter).
#include "MeasuredParameterCommand.hpp"

#include <exception>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

#include "../framework/Json.hpp"
#include "../framework/Selection.hpp"
#include "CommandSupport.hpp"

namespace mitcad {
namespace {

const QString kPicks = QStringLiteral("a");
const QString kSecond = QStringLiteral("b");
const QString kValue = QStringLiteral("value");
const QString kNote = QStringLiteral("parameter_note");
// State texts, not inputs: the parameter's name, and its line in the note.
const QString kParameter = QStringLiteral("parameter");
const QString kParameterLine = QStringLiteral("parameter_line");
// The component whose timeline holds the edited feature (mitcad#4787),
// which reads the picks' occurrence paths from there; empty for a new one
// (the active component's).
const QString kOwner = QStringLiteral("owner");
// The distance whose points Δx, Δy and Δz follow (mitcad#6005: the
// definition's `along`, empty for the Distance), kept as loaded.
const QString kAlong = QStringLiteral("along");

// The choices' labels, for the catalogues (their lists are made before the
// language is installed).
[[maybe_unused]] const char* const kValueChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Length"),         QT_TRANSLATE_NOOP("Choice", "Total length"),
    QT_TRANSLATE_NOOP("Choice", "Area"),           QT_TRANSLATE_NOOP("Choice", "Total area"),
    QT_TRANSLATE_NOOP("Choice", "Volume"),         QT_TRANSLATE_NOOP("Choice", "Diameter"),
    QT_TRANSLATE_NOOP("Choice", "Radius"),         QT_TRANSLATE_NOOP("Choice", "Distance"),
    QT_TRANSLATE_NOOP("Choice", "Minimum distance"), QT_TRANSLATE_NOOP("Choice", "Angle"),
    // Measure's Axis and Maximum distances (mitcad#5597).
    QT_TRANSLATE_NOOP("Choice", "Axis distance"),    QT_TRANSLATE_NOOP("Choice", "Maximum distance"),
    // Several faces' boundary and a sheet's Flat Pattern (mitcad#5629).
    QT_TRANSLATE_NOOP("Choice", "Boundary length"),  QT_TRANSLATE_NOOP("Choice", "Outer boundary"),
    QT_TRANSLATE_NOOP("Choice", "Inner boundary"),   QT_TRANSLATE_NOOP("Choice", "Flat Pattern boundary"),
    QT_TRANSLATE_NOOP("Choice", "Flat Pattern outer"), QT_TRANSLATE_NOOP("Choice", "Flat Pattern inner"),
    // A point's X, Y and Z and a pair's Δx, Δy and Δz (mitcad#6005).
    QT_TRANSLATE_NOOP("Choice", "X coordinate"), QT_TRANSLATE_NOOP("Choice", "Y coordinate"),
    QT_TRANSLATE_NOOP("Choice", "Z coordinate"), QT_TRANSLATE_NOOP("Choice", "Δx"),
    QT_TRANSLATE_NOOP("Choice", "Δy"),           QT_TRANSLATE_NOOP("Choice", "Δz")};

constexpr SelectFilter kPickKinds = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Body |
                                    SelectKind::Plane | SelectKind::Axis | SelectKind::Point;

// Whether the value is one of a pair's Δx, Δy and Δz (mitcad#6005).
bool delta(const QString& value) {
  return value == QStringLiteral("dx") || value == QStringLiteral("dy") || value == QStringLiteral("dz");
}

// Whether the value is measured between Selection 1 and Selection 2.
bool between(const CommandState& state) {
  const QString value = state.choice(kValue);
  return value == QStringLiteral("distance") || value == QStringLiteral("minimum_distance") ||
         value == QStringLiteral("angle") || value == QStringLiteral("axis_distance") ||
         value == QStringLiteral("maximum_distance") || delta(value);
}

// A pick as the feature keeps it; none for what it does not measure.
std::optional<QJsonObject> pickOf(const SelectionItem& item) {
  if (item.kind == SelectKind::Plane && (isFixedPlane(item) || isMountFrame(item))) {
    return std::nullopt;
  }
  const QJsonValue geometry = item.reference();
  if (geometry.isNull() || geometry.isUndefined()) {
    return std::nullopt;
  }
  QJsonObject pick{{QStringLiteral("geometry"), geometry}};
  if (!item.occurrence.isEmpty()) {
    pick.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return pick;
}

// The picks of a definition back as items: their paths, from the feature's
// component, made paths from the root through `at`, where that component
// is seen (mitcad#4787; empty for the root).
Selection itemsOfPicks(const QJsonArray& picks, const QString& at, const CommandContext& context) {
  Selection items;
  for (const QJsonValue& value : picks) {
    const QJsonObject pick = value.toObject();
    SelectionItem item = cmd::itemOf(pick.value(QStringLiteral("geometry")), context);
    if (!item.isValid()) {
      continue;
    }
    const QString inside = pick.value(QStringLiteral("occurrence")).toString();
    item.occurrence = at.isEmpty() ? inside : inside.isEmpty() ? at : at + QLatin1Char('/') + inside;
    items.append(item);
  }
  return items;
}

} // namespace

CommandDef measuredParameterCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.measured_parameter");
  def.name = QObject::tr("Measured Parameter");
  def.icon = QStringLiteral("measure");
  def.tooltip = QObject::tr("A value measured in the design, kept in a read-only parameter later features use");
  def.keywords = {QStringLiteral("measure"), QStringLiteral("parameter"), QStringLiteral("reference")};
  def.featureType = QStringLiteral("measured_parameter");
  // Made by Make Parameter… in Measure's value rows; edited from the
  // timeline.
  def.hiddenInUi = true;
  def.inputs = {
      selectionInput(kPicks, QObject::tr("Selection 1"), kPickKinds, 1, 0)
          .withTooltip(QObject::tr("What is measured: one pick, or several edges or faces for a total")),
      selectionInput(kSecond, QObject::tr("Selection 2"), kPickKinds, 0, 1)
          .withTooltip(QObject::tr("What the distance or the angle is measured to"))
          .withVisible(between),
      choiceInput(kValue, QObject::tr("Value"),
                  {{QStringLiteral("length"), QStringLiteral("Length")},
                   {QStringLiteral("total_length"), QStringLiteral("Total length")},
                   {QStringLiteral("area"), QStringLiteral("Area")},
                   {QStringLiteral("total_area"), QStringLiteral("Total area")},
                   {QStringLiteral("volume"), QStringLiteral("Volume")},
                   {QStringLiteral("diameter"), QStringLiteral("Diameter")},
                   {QStringLiteral("radius"), QStringLiteral("Radius")},
                   {QStringLiteral("distance"), QStringLiteral("Distance")},
                   {QStringLiteral("minimum_distance"), QStringLiteral("Minimum distance")},
                   {QStringLiteral("angle"), QStringLiteral("Angle")},
                   {QStringLiteral("axis_distance"), QStringLiteral("Axis distance")},
                   {QStringLiteral("maximum_distance"), QStringLiteral("Maximum distance")},
                   {QStringLiteral("boundary_length"), QStringLiteral("Boundary length")},
                   {QStringLiteral("outer_boundary"), QStringLiteral("Outer boundary")},
                   {QStringLiteral("inner_boundary"), QStringLiteral("Inner boundary")},
                   {QStringLiteral("flat_total"), QStringLiteral("Flat Pattern boundary")},
                   {QStringLiteral("flat_outer"), QStringLiteral("Flat Pattern outer")},
                   {QStringLiteral("flat_inner"), QStringLiteral("Flat Pattern inner")},
                   {QStringLiteral("x"), QStringLiteral("X coordinate")},
                   {QStringLiteral("y"), QStringLiteral("Y coordinate")},
                   {QStringLiteral("z"), QStringLiteral("Z coordinate")},
                   {QStringLiteral("dx"), QStringLiteral("Δx")},
                   {QStringLiteral("dy"), QStringLiteral("Δy")},
                   {QStringLiteral("dz"), QStringLiteral("Δz")}},
                  QStringLiteral("total_length"))
          .withTooltip(QObject::tr("Which value of the picks the parameter keeps")),
      // The parameter: its name and value, read-only (renamed in Edit
      // Parameters).
      noteInput(
          kNote, [](const CommandState& state) { return InputNote{state.text(kParameterLine), {}, {}}; },
          [](int, const CommandState&, const CommandContext&) {}),
  };
  def.build = [](const CommandState& state, const CommandContext& context) {
    const Selection& first = state.items(kPicks);
    if (first.isEmpty()) {
      return Built::asking(QObject::tr("Pick what to measure"), kPicks);
    }
    const bool pair = between(state);
    const Selection& second = state.items(kSecond);
    if (pair && second.isEmpty()) {
      return Built::asking(QObject::tr("Pick what the distance or the angle is measured to"), kSecond);
    }
    QJsonArray picks;
    for (const SelectionItem& item : first) {
      const std::optional<QJsonObject> pick = pickOf(item);
      if (!pick) {
        return Built::failure(QObject::tr("Sketch curves, fixed planes and frames cannot be measured here"), kPicks);
      }
      picks.append(*pick);
    }
    const QString parameter = state.text(kParameter);
    if (parameter.isEmpty()) {
      return Built::failure(QObject::tr("Make a measured parameter from a value of Measure"), kPicks);
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("measured_parameter")},
                           {QStringLiteral("parameter"), parameter},
                           {QStringLiteral("value"), state.choice(kValue)},
                           {QStringLiteral("picks"), picks}};
    if (pair) {
      const std::optional<QJsonObject> pick = pickOf(second.first());
      if (!pick) {
        return Built::failure(QObject::tr("Sketch curves, fixed planes and frames cannot be measured here"),
                              kSecond);
      }
      definition.insert(QStringLiteral("second"), QJsonArray{*pick});
    }
    // Δx, Δy and Δz keep the distance they follow (mitcad#6005).
    if (delta(state.choice(kValue)) && !state.text(kAlong).isEmpty()) {
      definition.insert(QStringLiteral("along"), state.text(kAlong));
    }
    // The picks' paths from the feature's component, which reads them
    // (mitcad#4787); picks it cannot read are refused in words.
    const QString owner = state.text(kOwner);
    const QString refused =
        cmd::measuredPicksFrom(definition, owner.isEmpty() ? cmd::activeComponentUid(context) : owner, context);
    if (!refused.isEmpty()) {
      return Built::failure(refused, kPicks);
    }
    return Built::of(definition);
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString parameter = str(feature, "parameter");
    state.setText(kParameter, parameter);
    state.setChoice(kValue, str(feature, "value"));
    state.setText(kAlong, str(feature, "along"));
    // The feature's component, and where it is seen first: the stored
    // paths lead from there (mitcad#4787).
    QString owner = cmd::activeComponentUid(context);
    QString at;
    try {
      if (feature.contains(QStringLiteral("uid"))) {
        owner = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
                    .value(QStringLiteral("component"))
                    .toString(QStringLiteral("C0"));
      }
      at = cmd::firstOccurrencePath(cmd::componentsOf(context), owner);
    } catch (const std::exception&) {
      at.clear(); // the paths shown as stored
    }
    state.setText(kOwner, owner);
    state.setItems(kPicks, itemsOfPicks(feature.value(QStringLiteral("picks")).toArray(), at, context));
    state.setItems(kSecond, itemsOfPicks(feature.value(QStringLiteral("second")).toArray(), at, context));
    // Its value as Edit Parameters shows it.
    QString shown;
    for (const QJsonValue& value : context.query({{QStringLiteral("query"), QStringLiteral("parameters")}}).toArray()) {
      const QJsonObject found = value.toObject();
      if (found.value(QStringLiteral("name")).toString() == parameter) {
        shown = found.value(QStringLiteral("text")).toString();
        break;
      }
    }
    state.setText(kParameterLine,
                  shown.isEmpty() ? QObject::tr("Parameter %1, read-only").arg(parameter)
                                  : QObject::tr("Parameter %1 = %2, read-only").arg(parameter, shown));
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Measured parameter %1: %2 of %3 picks")
        .arg(state.text(kParameter), state.choice(kValue))
        .arg(state.items(kPicks).size() + state.items(kSecond).size());
  };
  return def;
}

} // namespace mitcad
