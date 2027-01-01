// SPDX-License-Identifier: MIT
// Wind turbine studies in the Simulate workspace (mitcad#8139,
// app/command-notes/simulate-wind-turbine.md): Wind Turbine Operating Point
// (the wind, the rotation speed and the air; the blades as MitCad reads them
// off the bodies; the axis, the direction, the wind's side and the blades'
// start where the reading must be set right) and Wind Turbine Results (the
// blades colored along the radius). Both show the wind and the direction of
// rotation in the view. The rows are a propeller study's (RotorPanels.hpp);
// what every flow study shares is in FlowStudyPanels.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "FlowStudyPanels.hpp"
#include "RotorPanels.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <cstddef>
#include <initializer_list>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kWindTurbine = QStringLiteral("wind_turbine");
const QString kWindSpeed = QStringLiteral("wind_speed");
const QString kRotationSpeed = QStringLiteral("rotation_speed");
const QString kOtherSide = QStringLiteral("wind_from_other_side");
// The word of the log's lines.
const QString kLogged = QStringLiteral("Wind turbine");

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kWindTurbineChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Power along the Blade"), QT_TRANSLATE_NOOP("Choice", "Angle of Attack")};

// The direction of rotation in words, from the model's word.
QString rotationText(const QString& rotation) {
  return rotation == QLatin1String("clockwise")
             ? MainWindow::tr("Turns clockwise seen from behind, looking into the wind.")
             : MainWindow::tr("Turns counterclockwise seen from behind, looking into the wind.");
}

// The wind's arrow and the direction of rotation, with both speeds.
void addWindWithSpeeds(simulate::FlowScene& scene, const QJsonObject& rotor, const std::vector<simulate::FlowPoint3>& points,
                       double wind, double rotation, const simulate::Units& units) {
  simulate::addWind(scene, rotor, points,
                    MainWindow::tr("Wind %1").arg(simulate::flowText(kWindSpeed, wind, QStringLiteral("m/s"), units)),
                    simulate::flowText(kRotationSpeed, rotation, QStringLiteral("rpm"), units));
}

} // namespace

void MainWindow::registerSimulateWindTurbineCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kWindTurbine;
  kind.resultsCommand = QStringLiteral("simulate.wind_turbine_results");
  kind.settingsCommand = QStringLiteral("simulate.wind_turbine_point");
  kind.show = [this](const QString& study, const QJsonObject& display) {
    return showWindTurbineResults(study, display);
  };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto text = [&answer, &units](const char* key, const char* unit) {
      const QString name = QString::fromLatin1(key);
      return simulate::flowText(name, answer.value(name).toDouble(), QString::fromUtf8(unit), units, kWindTurbine);
    };
    const QString power = text("power", "W");
    const QString torque = text("torque", "N·m");
    qInfo().noquote() << QStringLiteral("Wind turbine solved: %1 power %2, torque %3, thrust %4")
                             .arg(study, power, torque, text("thrust", "N"));
    showStatus(tr("%1 solved: shaft power %2, torque %3.").arg(study, power, torque), NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);

  simulate::FlowResults results;
  results.kind = kWindTurbine;
  results.id = QStringLiteral("simulate.wind_turbine_results");
  results.name = tr("Wind Turbine Results");
  results.tooltip = tr("Shows the power the rotor takes from the wind, colors its blades and draws its curves");
  results.keywords = {QStringLiteral("wind turbine"), QStringLiteral("power"), QStringLiteral("torque"),
                      QStringLiteral("starting torque"), QStringLiteral("power coefficient"),
                      QStringLiteral("tip speed ratio")};
  results.inputs = {
      choiceInput(QStringLiteral("quantity"), tr("Colors"),
                  {{QStringLiteral("power_per_length"), QStringLiteral("Power along the Blade")},
                   {QStringLiteral("angle_of_attack"), QStringLiteral("Angle of Attack")}},
                  QStringLiteral("power_per_length"))
          .withTooltip(tr("What the blades are colored by along the radius")),
      simulationColorScaleInput()};
  results.fill = [this](CommandState& state, const QJsonObject&, bool opening) {
    const QString last =
        str(m_simulationDisplays.value(simulationStudy()).value(QStringLiteral("flow")).toObject(), "quantity");
    if (opening && !last.isEmpty()) {
      state.setChoice(QStringLiteral("quantity"), last);
    }
  };
  results.display = [](const CommandState& state) {
    return QJsonObject{{QStringLiteral("quantity"), state.choice(QStringLiteral("quantity"))}};
  };
  results.lines = [](const QJsonObject& answer, const simulate::Units&) {
    QStringList lines;
    if (answer.value(QStringLiteral("solved")).toBool()) {
      lines << rotationText(str(answer, "rotation"));
      for (const QJsonValue& note : answer.value(QStringLiteral("notes")).toArray()) {
        lines << modelMessage(note.toString());
      }
    }
    return lines;
  };
  m_registry->add(flowResultsCommand(results));
  m_registry->add(windTurbinePointCommand());
}

QString MainWindow::showWindTurbineResults(const QString& study, const QJsonObject& display) {
  simulate::ResultsMesh mesh;
  if (const QString why = readRotorField(study, display, kWindTurbine, mesh); !why.isEmpty()) {
    return why;
  }
  mesh.title = mesh.quantity == QLatin1String("angle_of_attack") ? tr("Angle of attack") : tr("Power along the blade");
  std::vector<simulate::FlowPoint3> points;
  points.reserve(mesh.points.size() / 3);
  for (std::size_t i = 0; i + 2 < mesh.points.size(); i += 3) {
    points.push_back({static_cast<double>(mesh.points[i]), static_cast<double>(mesh.points[i + 1]),
                      static_cast<double>(mesh.points[i + 2])});
  }
  const QJsonObject results = flowQuery("simulation_results", study);
  addWindWithSpeeds(mesh.scene, results, points, results.value(kWindSpeed).toDouble(),
                    results.value(kRotationSpeed).toDouble(), simulate::unitsFor(lengthUnit()));
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Operating Point

CommandDef MainWindow::windTurbinePointCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.wind_turbine_point");
  def.name = tr("Wind Turbine Operating Point");
  def.icon = QStringLiteral("simulate-wind-turbine");
  def.tooltip = tr("Sets the wind and the rotor's rotation speed, and shows its blades as read");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("wind turbine"), QStringLiteral("wind speed"),
                  QStringLiteral("rpm"), QStringLiteral("rotation speed"), QStringLiteral("blade"),
                  QStringLiteral("rotor")};
  const simulate::RotorUnits units = [this] { return simulate::unitsFor(lengthUnit()); };
  // The blades and the wind's side as the panel has them set right, which the
  // study takes with OK.
  const auto readSet = [this, units](CommandState& state) {
    QJsonObject set = simulate::rotorPoint(state, kWindSpeed, units());
    // The speeds and the air do not matter for the blades, and one half typed
    // is no reason not to show them.
    for (const char* key : {"wind_speed", "rotation_speed", "height", "temperature"}) {
      set.remove(QLatin1String(key));
    }
    if (state.checked(kOtherSide)) {
      set.insert(kOtherSide, true);
    }
    if (const QJsonObject axis = rotorAxis(state); !axis.isEmpty()) {
      set.insert(QStringLiteral("axis"), axis);
    }
    readRotorBlades(state, kLogged, {{kWindTurbine, set}});
  };
  const auto readAgain = [readSet](CommandState& state, const CommandContext&) { readSet(state); };
  def.inputs = {simulate::rotorValueInput(kWindSpeed, tr("Wind Speed"), QStringLiteral("m/s"), QStringLiteral("0"), units)
                    .withStepMinimum(0.0)
                    .withKeyboardFirst()
                    .withTooltip(tr("How fast the wind blows, steady and straight along the axis")),
                simulate::rotationSpeedInput(tr("How fast the rotor turns"))};
  for (const InputDef& input : simulate::rotorAirInputs(units)) {
    def.inputs.push_back(input);
  }
  def.inputs.push_back(simulate::rotorBladesNote(
      units, [](const QJsonObject& blades) { return rotationText(str(blades, "rotation")); }));
  def.inputs.push_back(simulate::rotorSectionInput(units));
  def.inputs.push_back(simulate::axisFromInput().withHeading(tr("Set right")).withOnChange(readAgain));
  def.inputs.push_back(simulate::axisPickInput().withOnChange(readAgain));
  def.inputs.push_back(simulate::rotorReverseInput().withOnChange(readAgain));
  def.inputs.push_back(checkInput(kOtherSide, tr("Wind from the Other Side"))
                           .withOnChange(readAgain)
                           .withTooltip(tr("Turns the wind round. Normally it comes from the side where it gives more power")));
  def.inputs.push_back(simulate::rotorBladeStartInput(units).withOnCommit(readAgain));

  def.init = [this, units](CommandState& state, const CommandContext&) {
    const QJsonObject point = m_snapshot.simulationStudy(simulationStudy()).value(kWindTurbine).toObject();
    simulate::putRotorPoint(state, point, kWindSpeed, units());
    state.setChecked(kOtherSide, point.value(kOtherSide).toBool());
    readRotorBlades(state, kLogged);
  };
  def.modelChanged = readAgain;
  def.build = [units](const CommandState& state, const CommandContext&) -> Built {
    if (!(state.value(kWindSpeed) > 0.0)) {
      return Built::failure(tr("Set how fast the wind blows."), kWindSpeed);
    }
    if (!(state.value(kRotationSpeed) > 0.0)) {
      return Built::failure(tr("Set how fast the rotor turns."), kRotationSpeed);
    }
    if (simulate::axisMissing(state)) {
      return Built::asking(tr("Pick the axis the rotor turns about."), QStringLiteral("axis"));
    }
    QJsonObject shown = simulate::rotorPoint(state, kWindSpeed, units());
    shown.insert(QStringLiteral("section"), state.choice(QStringLiteral("section")));
    shown.insert(QStringLiteral("rotor"), simulate::rotorBlades(state));
    return Built::of(shown);
  };
  // The wind and the direction of rotation, and the chosen section where it
  // lies on the first blade.
  def.acceptPreview = [this, units](const QJsonObject& asked) {
    const QJsonObject rotor = asked.value(QStringLiteral("rotor")).toObject();
    const QJsonArray stations = rotor.value(QStringLiteral("stations")).toArray();
    simulate::ResultsMesh mesh;
    if (!stations.isEmpty()) {
      std::vector<simulate::FlowPoint3> points;
      for (const QJsonValue& station : stations) {
        for (const QJsonValue& at : station.toObject().value(QStringLiteral("section")).toArray()) {
          points.push_back(simulate::flowPoint(at));
        }
      }
      mesh.study = simulationStudy();
      mesh.quantity = QStringLiteral("section");
      mesh.rigid = true;
      mesh.scene.title = tr("Wind and rotation");
      mesh.scene.legend = {rotationText(str(rotor, "rotation"))};
      addWindWithSpeeds(mesh.scene, rotor, points, asked.value(kWindSpeed).toDouble(),
                        asked.value(kRotationSpeed).toDouble(), units());
      if (const QString section = str(asked, "section"); !section.isEmpty()) {
        simulate::addRotorSection(mesh, stations.at(section.toInt()).toObject(), units());
      }
    }
    showFlowSetting(mesh);
    return QString();
  };
  def.accept = [this, units](const CommandState& state, const CommandContext&) {
    QJsonObject point = simulate::rotorPoint(state, kWindSpeed, units());
    if (state.checked(kOtherSide)) {
      point.insert(kOtherSide, true);
    }
    return acceptRotorPoint(state, kLogged, kWindTurbine, point);
  };
  return def;
}

} // namespace mitcad
