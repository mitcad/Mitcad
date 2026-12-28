// SPDX-License-Identifier: MIT
// The conditions a part has round it in the Simulate workspace (mitcad#6151,
// app/COMMANDS.md "The Simulate workspace: elastic supports, point masses,
// liquids and areas"): Elastic Support (faces resting on something that
// gives), Point Mass (a motor or a battery that is not modeled, carried by
// the faces it is fastened to), and the rows Force and Pressure take for a
// part of a face and for a liquid (SimulationConditions.hpp).
#include "../MainWindow.hpp"
#include "../commands/CommandSupport.hpp"
#include "../commands/OriginPoint.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "KeptInUnit.hpp"
#include "SimulationConditions.hpp"
#include "SimulationUnits.hpp"

#include <array>
#include <cmath>
#include <limits>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kConditionChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Uniform"),          QT_TRANSLATE_NOOP("Choice", "Liquid"),
    QT_TRANSLATE_NOOP("Choice", "Face or Plane"),    QT_TRANSLATE_NOOP("Choice", "Height"),
    QT_TRANSLATE_NOOP("Choice", "All Faces Together"), QT_TRANSLATE_NOOP("Choice", "Per Area"),
    QT_TRANSLATE_NOOP("Choice", "Along the Normal"), QT_TRANSLATE_NOOP("Choice", "In Every Direction")};

const QString kWhere = QStringLiteral("where");
const QString kArea = QStringLiteral("area");
const QString kOutlined = QStringLiteral("area_outlined");
const QString kClearArea = QStringLiteral("clear_area");
const QString kDistribution = QStringLiteral("distribution");
const QString kLiquid = QStringLiteral("liquid");
const QString kUniform = QStringLiteral("uniform");
const QString kPressure = QStringLiteral("pressure");
const QString kDensity = QStringLiteral("density");
const QString kLevel = QStringLiteral("level");
const QString kSurface = QStringLiteral("surface");
const QString kHeight = QStringLiteral("height");
const QString kStiffness = QStringLiteral("stiffness");
const QString kOver = QStringLiteral("over");
const QString kPerArea = QStringLiteral("per_area");
const QString kAlong = QStringLiteral("along");
const QString kEdited = QStringLiteral("edited");
const QString kName = QStringLiteral("name");
// The starts of a new pressure (MPa) and stiffness (N/mm, or N/mm³ per area).
const QString kPressureStart = QStringLiteral("1");
const QString kStiffnessStart = QStringLiteral("1000");
// The stems of the names OK gives.
const QString kElasticStem = QStringLiteral("Elastic");
const QString kMassStem = QStringLiteral("Mass");

constexpr std::array<const char*, 3> kAxes = {"x", "y", "z"};

QString plain(double value) { return QString::number(value, 'g', 12); }

double valueOf(const CommandState& state, const QString& id, double fallback) {
  const double value = state.value(id);
  return std::isfinite(value) ? value : fallback;
}

// Whether the load edited has an outline in place of a sketch's profiles, and
// none are picked instead (mitcad#6653).
bool hasOutline(const CommandState& state) {
  return !state.object(kOutlined).isEmpty() && state.items(kArea).isEmpty();
}

bool isLiquid(const CommandState& state) { return state.choice(kDistribution) == kLiquid; }

// The faces' names, and back as picks on the study's first body.
QJsonArray faceNames(const Selection& items) {
  QJsonArray faces;
  for (const SelectionItem& item : items) {
    faces.append(item.name);
  }
  return faces;
}

Selection facesOf(const QJsonObject& item) {
  Selection faces;
  for (const QJsonValue& name : item.value(QStringLiteral("faces")).toArray()) {
    faces.append(SelectionItem{SelectKind::Face, str(item, "body"), name.toString(), QString()});
  }
  return faces;
}

} // namespace

// ---------------------------------------------------------------------------
// Force's and Pressure's rows

namespace simulate {

bool takesArea(const QString& type) { return type == QStringLiteral("force") || type == kPressure; }

QVector<InputDef> areaInputs() {
  return {
      selectionInput(kArea, MainWindow::tr("Area"), SelectKind::Profile, 0, 0)
          .withTooltip(MainWindow::tr("Profiles of a sketch on the face: the load acts inside them only; none: on the "
                                      "whole faces")),
      noteInput(QStringLiteral("area_note"),
                [](const CommandState&) {
                  InputNote note;
                  note.text = MainWindow::tr("The load acts inside the outline of a sketch that is no longer in the "
                                             "design. Pick profiles to replace it.");
                  return note;
                },
                nullptr)
          .withVisible(hasOutline),
      checkInput(kClearArea, MainWindow::tr("Clear Area"))
          .withTooltip(MainWindow::tr("Takes the outline off the load: it acts on the whole faces"))
          .withVisible(hasOutline),
  };
}

void loadArea(const QJsonObject& item, CommandState& state) {
  const QJsonObject area = item.value(kArea).toObject();
  Selection profiles;
  for (const QJsonValue& region : area.value(QStringLiteral("regions")).toArray()) {
    profiles.append(SelectionItem{SelectKind::Profile, str(area, "sketch"), region.toString(),
                                  QStringLiteral("plane"), str(area, "occurrence")});
  }
  state.setItems(kArea, profiles);
  state.setObject(kOutlined, area.contains(QStringLiteral("outline")) ? area : QJsonObject());
}

void putArea(const CommandState& state, QJsonObject& item) {
  const Selection& profiles = state.items(kArea);
  if (profiles.isEmpty()) {
    if (hasOutline(state) && !state.checked(kClearArea)) {
      item.insert(kArea, state.object(kOutlined));
    }
    return;
  }
  QJsonObject area{{QStringLiteral("sketch"), profiles.first().owner}, {QStringLiteral("regions"), faceNames(profiles)}};
  if (!profiles.first().occurrence.isEmpty()) {
    area.insert(QStringLiteral("occurrence"), profiles.first().occurrence);
  }
  item.insert(kArea, area);
}

QVector<InputDef> pressureInputs(const std::function<Units()>& units) {
  const auto surfacePicked = [](const CommandState& state) {
    return isLiquid(state) && state.choice(kLevel) == kSurface;
  };
  return {
      choiceInput(kDistribution, MainWindow::tr("Distribution"),
                  {{kUniform, QStringLiteral("Uniform")}, {kLiquid, QStringLiteral("Liquid")}}, kUniform)
          .withOnChange([units](CommandState& state, const CommandContext&) {
            // A liquid's surface has no pressure on it unless one is given.
            const bool liquid = isLiquid(state);
            const QString start = startText(kPressureStart, units().stress);
            if (state.text(kPressure) == (liquid ? start : QStringLiteral("0"))) {
              state.setText(kPressure, liquid ? QStringLiteral("0") : start);
              // Its value is read again from the new text.
              state.setValue(kPressure, std::numeric_limits<double>::quiet_NaN());
            }
          })
          .withTooltip(MainWindow::tr("Uniform: the same everywhere; Liquid: growing with the depth below its surface")),
      valueInput(kPressure, MainWindow::tr("Pressure (MPa)"), ValueKind::Unitless, kPressureStart)
          .withLabel([units](const CommandState& state) {
            return MainWindow::tr("%1 (%2)").arg(
                isLiquid(state) ? MainWindow::tr("Pressure on the Surface") : MainWindow::tr("Pressure"),
                units().stress.name);
          })
          .withDefaultInUnit(startsIn(&Units::stress))
          .withKept(keptIn(units, &Units::stress))
          .withTooltipFor([](const CommandState& state) {
            return isLiquid(state) ? MainWindow::tr("The gas pressure in a closed tank, on all the picked faces, "
                                                    "also above the liquid; 0: an open tank")
                                   : MainWindow::tr("Normal to the faces; positive pushes into the body");
          })
          .withTooltip(MainWindow::tr("Normal to the faces; positive pushes into the body")),
      valueInput(kDensity, MainWindow::tr("Density (g/cm³)"), ValueKind::Unitless, QString())
          .withLabel([units](const CommandState&) {
            return MainWindow::tr("%1 (%2)").arg(MainWindow::tr("Density"), units().density.name);
          })
          .withKept(keptIn(units, &Units::density))
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Water"); })
          .withVisible(isLiquid)
          .withTooltip(MainWindow::tr("The liquid's density; empty: water's")),
      choiceInput(kLevel, MainWindow::tr("Surface At"),
                  {{kSurface, QStringLiteral("Face or Plane")}, {kHeight, QStringLiteral("Height")}}, kSurface)
          .withVisible(isLiquid)
          .withTooltip(MainWindow::tr("How the liquid's surface is given: by a flat face or a plane, or by its height")),
      selectionInput(kSurface, MainWindow::tr("Liquid Surface"), cmd::kPlaneKinds, 0, 1)
          .withAccepts([](const SelectionItem& item) { return cmd::isPlanar(item); })
          .withVisible(surfacePicked)
          .withActiveWhenShown()
          .withTooltip(MainWindow::tr("A flat face or a plane the liquid's surface lies in, square to gravity")),
      valueInput(kHeight, MainWindow::tr("Height"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([](const CommandState& state) { return isLiquid(state) && state.choice(kLevel) == kHeight; })
          .withTooltip(MainWindow::tr("How high the liquid's surface is above the design's origin, against gravity")),
  };
}

void loadPressure(const QJsonObject& item, CommandState& state, const CommandContext& context, const Units& units) {
  state.setText(kPressure, plain(toShown(item.value(kPressure).toDouble(), units.stress)));
  const QJsonObject liquid = item.value(kLiquid).toObject();
  state.setChoice(kDistribution, liquid.isEmpty() ? kUniform : kLiquid);
  if (liquid.isEmpty()) {
    return;
  }
  const double density = liquid.value(kDensity).toDouble(1.0);
  // Water shows as the empty field.
  state.setText(kDensity, density == 1.0 ? QString() : plain(toShown(density, units.density)));
  if (liquid.contains(kHeight)) {
    state.setChoice(kLevel, kHeight);
    state.setText(kHeight, plain(liquid.value(kHeight).toDouble()) + QStringLiteral(" mm"));
    return;
  }
  state.setChoice(kLevel, kSurface);
  SelectionItem surface = cmd::itemOf(liquid.value(kSurface), context);
  if (surface.isValid()) {
    surface.occurrence = str(liquid, "occurrence");
    state.setItems(kSurface, {surface});
  }
}

void putPressure(const CommandState& state, QJsonObject& item, const Units& units) {
  item.insert(kPressure, toModel(valueOf(state, kPressure, 0.0), units.stress));
  if (!isLiquid(state)) {
    return;
  }
  QJsonObject liquid;
  const double density = state.value(kDensity);
  liquid.insert(kDensity, std::isfinite(density) ? toModel(density, units.density) : 1.0);
  if (state.choice(kLevel) == kHeight) {
    liquid.insert(kHeight, valueOf(state, kHeight, 0.0));
  } else if (!state.items(kSurface).isEmpty()) {
    const SelectionItem& surface = state.items(kSurface).first();
    liquid.insert(kSurface, surface.reference());
    if (!surface.occurrence.isEmpty()) {
      liquid.insert(QStringLiteral("occurrence"), surface.occurrence);
    }
  }
  item.insert(kLiquid, liquid);
}

Built areaBuilt(const QString& type, const CommandState& state) {
  const Selection& where = state.items(kWhere);
  const Selection& area = state.items(kArea);
  const bool outlined = hasOutline(state) && !state.checked(kClearArea);
  if (where.isEmpty() && area.isEmpty() && !outlined) {
    return Built::asking(type == kPressure
                             ? MainWindow::tr("Pick the faces the pressure acts on, or a sketch's profile on a face.")
                             : MainWindow::tr("Pick what the force acts on, or a sketch's profile on a face."),
                         kWhere);
  }
  for (const SelectionItem& profile : area) {
    if (profile.owner != area.first().owner || profile.occurrence != area.first().occurrence) {
      return Built::failure(MainWindow::tr("Pick the area's profiles from one sketch."), kArea);
    }
  }
  if (!area.isEmpty() || outlined) {
    for (const SelectionItem& item : where) {
      if (item.kind != SelectKind::Face) {
        return Built::failure(MainWindow::tr("An area lies on faces: pick no edges or vertices with it."), kWhere);
      }
    }
  }
  if (type == kPressure && isLiquid(state)) {
    const double density = state.value(kDensity);
    if (std::isfinite(density) && !(density > 0.0)) {
      return Built::failure(MainWindow::tr("The liquid's density must be positive."), kDensity);
    }
    if (state.choice(kLevel) == kSurface && state.items(kSurface).isEmpty()) {
      return Built::asking(MainWindow::tr("Pick the liquid's surface: a flat face or a plane."), kSurface);
    }
  }
  return Built::of(QJsonObject());
}

} // namespace simulate

// ---------------------------------------------------------------------------
// Elastic Support and Point Mass

void MainWindow::registerSimulateConditionCommands() {
  m_registry->add(elasticSupportCommand());
  m_registry->add(pointMassCommand());
}

CommandDef MainWindow::elasticSupportCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.elastic");
  def.name = tr("Elastic Support");
  def.icon = QStringLiteral("simulate-elastic");
  def.tooltip = tr("Rests faces on something that gives: rubber feet, soil, a soft mount");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("support"), QStringLiteral("spring"),
                  QStringLiteral("stiffness"), QStringLiteral("foundation"), QStringLiteral("rubber")};
  def.editedKind = QStringLiteral("simulation support");
  const auto unitOf = [](const simulate::Units& units, const CommandState& state) {
    return state.choice(kOver) == kPerArea ? units.stiffnessPerArea : units.stiffness;
  };
  // A stiffness still at its start starts per area too, and back: the same
  // number in the model's units, not in the design's (mitcad#7325).
  const auto followOver = [this, unitOf](CommandState& state) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const bool perArea = state.choice(kOver) == kPerArea;
    simulate::followStart(state, QStringLiteral("simulate.elastic"), kStiffness, kStiffnessStart,
                          perArea ? units.stiffness : units.stiffnessPerArea, unitOf(units, state));
  };
  def.inputs = {
      simulationNameInput(kElasticStem),
      selectionInput(kWhere, tr("Held"), SelectKind::Face, 1, 0)
          .withTooltip(tr("Faces of the study's bodies that rest on it")),
      choiceInput(kOver, tr("Stiffness Of"),
                  {{QStringLiteral("total"), QStringLiteral("All Faces Together")},
                   {kPerArea, QStringLiteral("Per Area")}},
                  QStringLiteral("total"))
          .withOnChange([followOver](CommandState& state, const CommandContext&) { followOver(state); })
          .withTooltip(tr("Whether the force per unit of length is for all faces together or for each unit of area")),
      valueInput(kStiffness, tr("Stiffness (N/mm)"), ValueKind::Unitless, kStiffnessStart)
          .withLabel([this, unitOf](const CommandState& state) {
            return tr("%1 (%2)").arg(tr("Stiffness"), unitOf(simulate::unitsFor(lengthUnit()), state).name);
          })
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::stiffness))
          .withKept(simulate::keptIn([this, unitOf](const CommandState& state) {
            return unitOf(simulate::unitsFor(lengthUnit()), state);
          }))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("How much force it takes to press it in")),
      choiceInput(kAlong, tr("Gives"),
                  {{QStringLiteral("normal"), QStringLiteral("Along the Normal")},
                   {QStringLiteral("all"), QStringLiteral("In Every Direction")}},
                  QStringLiteral("normal"))
          .withTooltip(tr("Along the Normal lets faces slide, half as stiff sideways in a hole; In Every Direction holds")),
  };
  // Per Area made the default: the built-in stiffness starts per area too.
  def.init = [followOver](CommandState& state, const CommandContext&) {
    if (state.choice(kOver) == kPerArea) {
      followOver(state);
    }
  };
  def.load = [this](const QJsonObject& item, CommandState& state, const CommandContext&) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const bool perArea = item.value(kPerArea).toBool();
    state.setObject(kEdited, item);
    state.setText(kName, str(item, "name"));
    state.setItems(kWhere, facesOf(item));
    state.setChoice(kOver, perArea ? kPerArea : QStringLiteral("total"));
    state.setText(kStiffness, plain(simulate::toShown(item.value(kStiffness).toDouble(),
                                                      perArea ? units.stiffnessPerArea : units.stiffness)));
    state.setChoice(kAlong, item.value(kAlong).toString(QStringLiteral("normal")));
  };
  const auto itemOf = [this, unitOf](const CommandState& state) {
    const simulate::QuantityUnit unit = unitOf(simulate::unitsFor(lengthUnit()), state);
    QJsonObject item{{QStringLiteral("type"), QStringLiteral("elastic")},
                     {QStringLiteral("faces"), faceNames(state.items(kWhere))},
                     {kStiffness, simulate::toModel(state.value(kStiffness), unit)},
                     {kAlong, state.choice(kAlong)}};
    if (state.choice(kOver) == kPerArea) {
      item.insert(kPerArea, true);
    }
    return item;
  };
  def.build = [this, itemOf](const CommandState& state, const CommandContext&) -> Built {
    if (!(state.value(kStiffness) > 0.0)) {
      return Built::failure(tr("Set a stiffness above 0."), kStiffness);
    }
    return Built::of(simulationItemDraft(state, true, kElasticStem, itemOf(state)));
  };
  // Drawn before OK (mitcad#6728).
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext&) {
    return acceptSimulationItem(state, simulationItemDraft(state, true, kElasticStem, itemOf(state)));
  };
  return def;
}

CommandDef MainWindow::pointMassCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.point_mass");
  def.name = tr("Point Mass");
  def.icon = QStringLiteral("simulate-point-mass");
  def.tooltip = tr("The mass of a part that is not modeled, such as a motor, carried by faces");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"),  QStringLiteral("mass"),
                  QStringLiteral("weight"),     QStringLiteral("motor"), QStringLiteral("inertia")};
  def.editedKind = QStringLiteral("simulation load");
  const QString kPoint = QStringLiteral("point");
  const QString kMass = QStringLiteral("mass");
  const QString kInertia = QStringLiteral("inertia");
  const auto label = [this](const QString& text, simulate::QuantityUnit simulate::Units::* quantity) {
    return [this, text, quantity](const CommandState&) {
      return tr("%1 (%2)").arg(text, (simulate::unitsFor(lengthUnit()).*quantity).name);
    };
  };
  const auto kept = [this](simulate::QuantityUnit simulate::Units::* quantity) {
    return simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, quantity);
  };
  def.inputs = {
      simulationNameInput(kMassStem),
      selectionInput(kWhere, tr("Carried By"), SelectKind::Face, 1, 0)
          .withTooltip(tr("The faces of the study's bodies it is fastened to")),
      valueInput(kMass, tr("Mass (kg)"), ValueKind::Unitless, QStringLiteral("1"))
          .withLabel(label(tr("Mass"), &simulate::Units::mass))
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::mass))
          .withKept(kept(&simulate::Units::mass))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("It weighs under Gravity, pulls under Rotation and vibrates in a modal study")),
      selectionInput(kPoint, tr("Center"), cmd::kPointKinds, 0, 1)
          .withTooltip(tr("A vertex or a point where its center of mass is; none: the point typed below")),
  };
  for (const char* axis : kAxes) {
    const QString id = QString::fromLatin1(axis);
    def.inputs.push_back(valueInput(QStringLiteral("p") + id, tr("Point %1").arg(id.toUpper()), ValueKind::Length,
                                    QStringLiteral("0 mm"))
                             .withVisible([kPoint](const CommandState& state) { return state.items(kPoint).isEmpty(); })
                             .withTooltip(tr("Where its center of mass is")));
  }
  def.inputs.push_back(checkInput(kInertia, tr("Own Inertia"), false)
                           .withTooltip(tr("Counts its own resistance to turning about its center; off: all its mass "
                                           "is at the point")));
  for (const char* axis : kAxes) {
    const QString id = QString::fromLatin1(axis);
    def.inputs.push_back(valueInput(QStringLiteral("j") + id, tr("Inertia %1 (kg·mm²)").arg(id.toUpper()),
                                    ValueKind::Unitless, QStringLiteral("0"))
                             .withLabel(label(tr("Inertia %1").arg(id.toUpper()), &simulate::Units::inertia))
                             .withKept(kept(&simulate::Units::inertia))
                             .withStepMinimum(0.0)
                             .withVisible([kInertia](const CommandState& state) { return state.checked(kInertia); })
                             .withTooltip(tr("Its moment of inertia about %1 through its center").arg(id.toUpper())));
  }
  def.load = [this, kMass, kInertia](const QJsonObject& item, CommandState& state, const CommandContext&) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    state.setObject(kEdited, item);
    state.setText(kName, str(item, "name"));
    state.setItems(kWhere, facesOf(item));
    state.setText(kMass, plain(simulate::toShown(item.value(kMass).toDouble(), units.mass)));
    const QJsonArray point = item.value(QStringLiteral("point")).toArray();
    const QJsonArray inertia = item.value(kInertia).toArray();
    state.setChecked(kInertia, !inertia.isEmpty());
    for (int k = 0; k < 3; ++k) {
      const QString id = QString::fromLatin1(kAxes[static_cast<std::size_t>(k)]);
      state.setText(QStringLiteral("p") + id, plain(point.at(k).toDouble()) + QStringLiteral(" mm"));
      state.setText(QStringLiteral("j") + id, plain(simulate::toShown(inertia.at(k).toDouble(), units.inertia)));
    }
  };
  // The mass of the panel's inputs, without its name; empty while the picked
  // center has no place.
  const auto itemOf = [this, kPoint, kMass, kInertia](const CommandState& state, const CommandContext& context) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    QJsonArray point;
    if (const Selection& picked = state.items(kPoint); !picked.isEmpty()) {
      const auto place = cmd::originPointOf(picked.first(), context);
      if (!place) {
        return QJsonObject();
      }
      point = {place->X(), place->Y(), place->Z()};
    } else {
      for (const char* axis : kAxes) {
        point.append(valueOf(state, QStringLiteral("p") + QString::fromLatin1(axis), 0.0));
      }
    }
    QJsonObject item{{QStringLiteral("type"), QStringLiteral("point_mass")},
                     {QStringLiteral("faces"), faceNames(state.items(kWhere))},
                     {QStringLiteral("point"), point},
                     {kMass, simulate::toModel(state.value(kMass), units.mass)}};
    if (state.checked(kInertia)) {
      QJsonArray inertia;
      for (const char* axis : kAxes) {
        const QString id = QStringLiteral("j") + QString::fromLatin1(axis);
        inertia.append(simulate::toModel(valueOf(state, id, 0.0), units.inertia));
      }
      item.insert(kInertia, inertia);
    }
    // A coordinate system given by a command stays while the point is typed.
    const QJsonObject frame = state.object(kEdited).value(QStringLiteral("frame")).toObject();
    if (!frame.isEmpty() && state.items(kPoint).isEmpty()) {
      item.insert(QStringLiteral("frame"), frame);
    }
    return item;
  };
  def.build = [this, kPoint, kMass, kInertia, itemOf](const CommandState& state, const CommandContext& context) -> Built {
    if (!(state.value(kMass) > 0.0)) {
      return Built::failure(tr("Set a mass above 0."), kMass);
    }
    if (state.checked(kInertia)) {
      for (const char* axis : kAxes) {
        const QString id = QStringLiteral("j") + QString::fromLatin1(axis);
        if (valueOf(state, id, 0.0) < 0.0) {
          return Built::failure(tr("A moment of inertia is not negative."), id);
        }
      }
      // A picked center is in the design's axes, its moments of inertia are
      // not.
      if (!state.items(kPoint).isEmpty() && state.object(kEdited).value(QStringLiteral("frame")).isObject()) {
        return Built::failure(tr("Type the center instead of picking it: the moments of inertia are about the axes of a coordinate system."),
                              kPoint);
      }
    }
    // Drawn before OK (mitcad#6728); not while its center is nowhere.
    const QJsonObject item = itemOf(state, context);
    return Built::of(item.isEmpty() ? QJsonObject() : simulationItemDraft(state, false, kMassStem, item));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext& context) {
    const QJsonObject item = itemOf(state, context);
    if (item.isEmpty()) {
      showHint(tr("The picked point has no place in the design; pick another or type the point."));
      return false;
    }
    return acceptSimulationItem(state, simulationItemDraft(state, false, kMassStem, item));
  };
  return def;
}

} // namespace mitcad
