// SPDX-License-Identifier: MIT
// Propeller (mitcad#7254; reference/solid-features.md "Propeller",
// app/command-notes/propeller.md): Solid › Create after Wing Structure. A
// hub and equal blades from one definition, placed by a pick as the primitives
// are (PlaceInputs.hpp). The blade's rows, its stations among them, are
// BladeInputs.hpp's, shared with the Fan (mitcad#8138).
#include <cmath>
#include <memory>
#include <optional>
#include <vector>

#include <QDebug>
#include <QJsonObject>

#include <gp_Trsf.hxx>

#include "AirfoilInputs.hpp"
#include "BladeInputs.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PlaceInputs.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kPropellerChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Clockwise"),      QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "Joined Solid"),   QT_TRANSLATE_NOOP("Choice", "Hub and Blades"),
    QT_TRANSLATE_NOOP("Choice", "Single Blade"),   QT_TRANSLATE_NOOP("Choice", "Propeller"),
    QT_TRANSLATE_NOOP("Choice", "Wind Turbine"),
};

namespace mitcad::cmd {
namespace {

// The definition's fields that are rows of the same name.
const QString kDiameter = QStringLiteral("diameter");
const QString kCount = QStringLiteral("count");
const QString kRotation = QStringLiteral("rotation");
const QString kUsedAs = QStringLiteral("used_as");
const QString kStartAngle = QStringLiteral("start_angle");
const QString kHubDiameter = QStringLiteral("hub_diameter");
const QString kHubLength = QStringLiteral("hub_length");
const QString kBoreDiameter = QStringLiteral("bore_diameter");
const QString kPitch = QStringLiteral("pitch");
const QString kStations = QStringLiteral("stations");
const QString kTip = QStringLiteral("tip");
const QString kTransition = QStringLiteral("transition");
const QString kBlendRadius = QStringLiteral("blend_radius");
const QString kOutput = QStringLiteral("output");
const QString kType = QStringLiteral("type");

// The other rows.
const QString kBore = QStringLiteral("bore");
const QString kTransitionLength = QStringLiteral("transition_length");
const QString kGrowth = QStringLiteral("growth_ratio");
const QString kBlend = QStringLiteral("blend");

const QString kClockwise = QStringLiteral("clockwise");
const QString kCounterclockwise = QStringLiteral("counterclockwise");
const QString kPropeller = QStringLiteral("propeller");
const QString kWindTurbine = QStringLiteral("wind_turbine");
const QString kJoined = QStringLiteral("joined");
const QString kSeparate = QStringLiteral("separate");
const QString kSingle = QStringLiteral("single_blade");

const QString kZeroDegrees = QStringLiteral("0 deg");

const Choices kOutputs = {{kJoined, QStringLiteral("Joined Solid")},
                          {kSeparate, QStringLiteral("Hub and Blades")},
                          {kSingle, QStringLiteral("Single Blade")}};

PlacePanel propellerPlace() {
  PlacePanel panel;
  panel.command = QObject::tr("Propeller");
  // Where the first blade points.
  panel.turns = [](const CommandState&) { return true; };
  return panel;
}

// ---- The definition ----

using HandleOf = std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)>;

HandleOf sizeHandle(const PlacePanel& place, bool along) {
  return [=](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
    const auto frame = placeFrame(state, model, place);
    if (!frame) {
      return std::nullopt;
    }
    Manipulator m = arrow(frame->origin, along ? frame->normal : frame->x);
    m.factor = 0.5;
    m.valueBox = true;
    m.boxAtTip = true;
    return m;
  };
}

Built buildPropeller(const CommandState& state, const CommandContext& model, const PlacePanel& place) {
  Built result;
  QJsonObject def{{kType, QStringLiteral("propeller")}};
  if (!addPlace(def, state, model, place, result)) {
    return result;
  }
  for (const QString& key : {kStartAngle, kDiameter, kCount, kHubDiameter, kHubLength}) {
    def.insert(key, state.expression(key));
  }
  if (state.choice(kRotation) == kCounterclockwise) {
    def.insert(kRotation, kCounterclockwise);
  }
  if (state.choice(kUsedAs) == kWindTurbine) {
    def.insert(kUsedAs, kWindTurbine);
  }
  const QString output = state.choice(kOutput);
  if (output != kSingle && state.checked(kBore)) {
    def.insert(kBoreDiameter, state.expression(kBoreDiameter));
  }
  if (!addBlades(def, state, result)) {
    return result;
  }
  if (state.checked(kTransition)) {
    def.insert(kTransition, QJsonObject{{QStringLiteral("length"), state.expression(kTransitionLength)},
                                        {kGrowth, state.expression(kGrowth)}});
  }
  if (output == kJoined && state.checked(kBlend)) {
    def.insert(kBlendRadius, state.expression(kBlendRadius));
  }
  if (output != kJoined) {
    def.insert(kOutput, output);
  }
  addOperation(def, state);
  result.def = def;
  return result;
}

// ---- Opening a propeller ----

void loadPropeller(const QJsonObject& feature, CommandState& state, const CommandContext& model,
                   const PlacePanel& place) {
  const QString uid = feature.value(QStringLiteral("uid")).toString();
  loadPlace(feature, state, model, place);
  for (const QString& key : {kStartAngle, kDiameter, kHubDiameter, kHubLength, kBoreDiameter, kBlendRadius}) {
    loadValue(state, key, feature.value(key), feature, model);
  }
  loadCount(state, kCount, feature.value(kCount), feature, model);
  state.setChoice(kRotation, feature.value(kRotation).toString(kClockwise));
  state.setChoice(kUsedAs, feature.value(kUsedAs).toString(kPropeller));
  state.setChecked(kBore, feature.contains(kBoreDiameter));
  state.setChecked(kBlend, feature.contains(kBlendRadius));
  loadBlades(feature, state, model);
  const QJsonObject transition = feature.value(kTransition).toObject();
  state.setChecked(kTransition, !transition.isEmpty());
  loadValue(state, kTransitionLength, transition.value(QStringLiteral("length")), feature, model);
  if (transition.contains(kGrowth)) {
    loadRatio(state, kGrowth, transition.value(kGrowth), uid, model);
  }
  state.setChoice(kOutput, feature.value(kOutput).toString(kJoined));
  loadOperation(feature, state);
}

// A new propeller's blade: a round shank, an ellipse on the way to the
// airfoil, the widest chord halfway out and a narrower one near the tip.
const std::vector<BladeStart>& firstStations() {
  static const std::vector<BladeStart> starts = {
      {QStringLiteral("circle"), QStringLiteral("22 mm"), QStringLiteral("14 mm"), {}, {}},
      {QStringLiteral("circle"), QStringLiteral("30 mm"), QStringLiteral("14 mm"), {}, {}},
      {QStringLiteral("ellipse"), QStringLiteral("28 %"), QStringLiteral("20 mm"), QStringLiteral("11 mm"), {}},
      {QStringLiteral("airfoil"), QStringLiteral("50 %"), QStringLiteral("34 mm"), {}, {}},
      {QStringLiteral("airfoil"), QStringLiteral("90 %"), QStringLiteral("18 mm"), {}, {}}};
  return starts;
}

// ---- The panel's rows ----

QVector<InputDef> hubInputs() {
  const auto joined = [](const CommandState& state) { return state.choice(kOutput) == kJoined; };
  const auto swelling = [](const CommandState& state) { return state.checked(kTransition); };
  return {
      choiceInput(kOutput, QObject::tr("Bodies"), kOutputs, kJoined)
          .withHeading(QObject::tr("Hub and blades"))
          .withTooltip(QObject::tr("One solid, the hub and each blade as bodies of their own, or one blade alone")),
      checkInput(kTransition, QObject::tr("Hub Transition"))
          .withTooltip(QObject::tr("The blade grows towards the hub")),
      valueInput(kTransitionLength, QObject::tr("Transition Length"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From the hub's surface along the blade"))
          .withVisible(swelling),
      valueInput(kGrowth, QObject::tr("Size at Hub"), ValueKind::Ratio, QStringLiteral("125 %"))
          .withStepMinimum(1.0)
          .withTooltip(QObject::tr("The section at the hub's surface, in percent of its size without the transition"))
          .withVisible(swelling),
      checkInput(kBlend, QObject::tr("Hub Blend"))
          .withTooltip(QObject::tr("Rounds the edges between the hub and the blades"))
          .withVisible(joined),
      valueInput(kBlendRadius, QObject::tr("Blend Radius"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Of the rounds between the hub and the blades"))
          .withVisible([joined](const CommandState& state) { return joined(state) && state.checked(kBlend); }),
  };
}

QVector<InputDef> sizeInputs(const PlacePanel& place) {
  const auto hub = [](const CommandState& state) { return state.choice(kOutput) != kSingle; };
  return {
      choiceInput(kUsedAs, QObject::tr("Type"),
                  {{kPropeller, QStringLiteral("Propeller")}, {kWindTurbine, QStringLiteral("Wind Turbine")}}, kPropeller)
          .withTooltip(QObject::tr("A propeller pulls along the shaft; a wind turbine is turned by wind from there, "
                                   "its camber reversed")),
      valueInput(kDiameter, QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("300 mm"))
          .withHeading(QObject::tr("Size"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The circle the blades sweep, their tips included"))
          .withManipulator(sizeHandle(place, false)),
      valueInput(kCount, QObject::tr("Blades"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(1.0)
          .withTooltip(QObject::tr("How many, equally spaced")),
      choiceInput(kRotation, QObject::tr("Rotation"),
                  {{kClockwise, QStringLiteral("Clockwise")}, {kCounterclockwise, QStringLiteral("Counterclockwise")}},
                  kClockwise)
          .withTooltip(QObject::tr("Seen from behind, looking the way it pulls or into the wind; the other one "
                                   "mirrors the blades")),
      valueInput(kStartAngle, QObject::tr("Start Angle"), ValueKind::Angle, kZeroDegrees)
          .withTooltip(QObject::tr("Turns the first blade about the shaft's axis")),
      valueInput(kHubDiameter, QObject::tr("Hub Diameter"), ValueKind::Length, QStringLiteral("40 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The blades start at the hub's surface")),
      valueInput(kHubLength, QObject::tr("Hub Length"), ValueKind::Length, QStringLiteral("32 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Along the shaft, half of it on either side of the plane of rotation"))
          .withManipulator(sizeHandle(place, true)),
      checkInput(kBore, QObject::tr("Shaft Bore"), true)
          .withTooltip(QObject::tr("A round hole through the hub along the shaft's axis"))
          .withVisible(hub),
      valueInput(kBoreDiameter, QObject::tr("Bore Diameter"), ValueKind::Length, QStringLiteral("8 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Smaller than the hub"))
          .withVisible([hub](const CommandState& state) { return hub(state) && state.checked(kBore); }),
  };
}

} // namespace

CommandDef propellerCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.propeller");
  def.name = QObject::tr("Propeller");
  def.icon = QStringLiteral("propeller");
  def.featureType = QStringLiteral("propeller");
  def.tooltip = QObject::tr("A hub and equal blades from sections along the radius");
  def.keywords = {QStringLiteral("blade"), QStringLiteral("rotor"),   QStringLiteral("airscrew"),
                  QStringLiteral("fan"),   QStringLiteral("airfoil"), QStringLiteral("pitch"),
                  QStringLiteral("hub"),   QStringLiteral("wind"),    QStringLiteral("turbine")};
  const PlacePanel place = propellerPlace();
  // Where the view shows the component the propeller is in: asked with each
  // definition, for the lines and the markers of its preview.
  const auto seen = std::make_shared<std::optional<gp_Trsf>>();

  def.inputs = placeInputs(place);
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.inputs += sizeInputs(place);
  def.inputs += bladeRows({QStringLiteral("Same as Propeller"), QStringLiteral("elliptical"), nullptr}, context);
  def.inputs += hubInputs();
  def.inputs += operationInputs();

  def.init = [place](CommandState& state, const CommandContext& model) {
    initPlace(state, model, place);
    startStations(state, firstStations(), 3);
  };

  def.build = [place, seen](const CommandState& state, const CommandContext& model) {
    try {
      *seen = placeSeenAt(state, model);
    } catch (const std::exception&) {
      seen->reset();
    }
    return buildPropeller(state, model, place);
  };

  // The blade the preview found, for the note and the view.
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    return takeBlade(report.value(QStringLiteral("propeller")).toObject(), state);
  };
  // The highlighted station is logged when it changes: the UI test reads it.
  const auto highlighted = std::make_shared<QString>();
  def.viewZones = [seen, highlighted](const CommandState& state, const CommandContext&) {
    std::vector<ViewZone> zones = bladeZones(state, *seen);
    const bool station = !zones.empty() && zones.back().role == ColorRole::Select;
    const QString shown = station ? zones.back().label : QStringLiteral("none");
    if (shown != *highlighted) {
      *highlighted = shown;
      qDebug().noquote() << QStringLiteral("Propeller station highlighted: %1").arg(shown);
    }
    return zones;
  };
  def.previewMarkersIn = [seen](const QJsonObject&, const CommandState& state) { return bladeMarkers(state, *seen, true); };
  def.note = [](const CommandState& state, const CommandContext&) {
    if (state.choice(kUsedAs) == kWindTurbine) {
      return state.choice(kRotation) == kCounterclockwise
                 ? QObject::tr("Seen from behind, looking into the wind, it turns counterclockwise.")
                 : QObject::tr("Seen from behind, looking into the wind, it turns clockwise.");
    }
    return state.choice(kRotation) == kCounterclockwise
               ? QObject::tr("Seen from behind, looking the way it pulls, it turns counterclockwise.")
               : QObject::tr("Seen from behind, looking the way it pulls, it turns clockwise.");
  };

  def.load = [place](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    loadPropeller(feature, state, model, place);
  };
  // A profile the panel has no rows for keeps the propeller out of it, as a
  // placement it cannot show does.
  def.canEdit = [&context](const QJsonObject& feature) {
    return placeShowable(feature, context) && bladesShowable(feature);
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1 (%2), %3 blades, diameter %4, %5, %6, tip %7, %8 stations, %9")
        .arg(state.choice(kUsedAs) == kWindTurbine ? QStringLiteral("wind turbine") : kPropeller)
        .arg(label(kOutputs, state.choice(kOutput)), number(state.value(kCount)), number(state.value(kDiameter)),
             state.choice(kRotation),
             bladeByAngles(state) ? QStringLiteral("blade angles")
                             : QStringLiteral("pitch %1").arg(number(state.value(kPitch))),
             state.choice(kTip), QString::number(state.rows(kStations)), airfoilProfileText(state, QString()));
  };
  return def;
}

} // namespace mitcad::cmd
