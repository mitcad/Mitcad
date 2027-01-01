// SPDX-License-Identifier: MIT
// Propeller studies in the Simulate workspace (mitcad#6074, app/COMMANDS.md
// "The Simulate workspace: propeller studies"): Propeller Operating Point
// (the rotation speed, the flight speed and the air; the blades as MitCad
// reads them off the bodies, a row of them shown on the blade; the axis, the
// direction and the blades' start where the reading must be set right),
// Propeller Results (the blades colored along the radius, an arrow for the
// thrust), and a strength study's two loads from a turning propeller,
// Rotation and Propeller Load. The rows it shares with the wind turbine
// studies are in RotorPanels.cpp, what every flow study shares in
// FlowStudyPanels.cpp.
#include "../MainWindow.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "AxisReference.hpp"
#include "FlowStudyPanels.hpp"
#include "RotorPanels.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

const QString kPropeller = QStringLiteral("propeller");
const QString kFlightSpeed = QStringLiteral("flight_speed");

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kPropellerChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Thrust along the Blade"), QT_TRANSLATE_NOOP("Choice", "Angle of Attack")};

QString plainNumber(double value) { return QString::number(value, 'g', 12); }

// The direction of rotation in words, from the model's word.
QString rotationText(const QString& rotation) {
  return rotation == QLatin1String("clockwise") ? MainWindow::tr("Turns clockwise seen from behind.")
                                                : MainWindow::tr("Turns counterclockwise seen from behind.");
}

} // namespace

void MainWindow::registerSimulatePropellerCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kPropeller;
  kind.resultsCommand = QStringLiteral("simulate.propeller_results");
  kind.settingsCommand = QStringLiteral("simulate.propeller_point");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showPropellerResults(study, display); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto text = [&answer, &units](const char* key, const char* unit) {
      const QString name = QString::fromLatin1(key);
      return simulate::flowText(name, answer.value(name).toDouble(), QString::fromUtf8(unit), units, kPropeller);
    };
    const QString thrust = text("thrust", "N");
    const QString power = text("power", "W");
    qInfo().noquote() << QStringLiteral("Propeller solved: %1 thrust %2, torque %3, power %4")
                             .arg(study, thrust, text("torque", "N·m"), power);
    showStatus(tr("%1 solved: thrust %2, shaft power %3.").arg(study, thrust, power), NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);

  simulate::FlowResults results;
  results.kind = kPropeller;
  results.id = QStringLiteral("simulate.propeller_results");
  results.name = tr("Propeller Results");
  results.tooltip = tr("Shows the propeller's thrust, torque and power, colors its blades and draws its curves");
  results.keywords = {QStringLiteral("propeller"), QStringLiteral("thrust"), QStringLiteral("torque"),
                      QStringLiteral("power"), QStringLiteral("efficiency")};
  results.inputs = {
      choiceInput(QStringLiteral("quantity"), tr("Colors"),
                  {{QStringLiteral("thrust_per_length"), QStringLiteral("Thrust along the Blade")},
                   {QStringLiteral("angle_of_attack"), QStringLiteral("Angle of Attack")}},
                  QStringLiteral("thrust_per_length"))
          .withTooltip(tr("What the blades are colored by along the radius")),
      simulationColorScaleInput()}; // mitcad#6725
  results.fill = [this](CommandState& state, const QJsonObject&, bool opening) {
    const QString last = str(
        m_simulationDisplays.value(simulationStudy()).value(QStringLiteral("flow")).toObject(), "quantity");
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
  m_registry->add(propellerPointCommand());
  m_registry->add(rotationLoadCommand());
  m_registry->add(propellerLoadCommand());
}

QString MainWindow::showPropellerResults(const QString& study, const QJsonObject& display) {
  simulate::ResultsMesh mesh;
  if (const QString why = readRotorField(study, display, kPropeller, mesh); !why.isEmpty()) {
    return why;
  }
  mesh.title = mesh.quantity == QLatin1String("angle_of_attack") ? tr("Angle of attack")
                                                                 : tr("Thrust along the blade");
  // The thrust: an arrow along the axis from the front of the bodies, the
  // way it pulls (backward where the propeller brakes).
  const QJsonObject results = flowQuery("simulation_results", study);
  const double thrust = results.value(QStringLiteral("thrust")).toDouble();
  const double length =
      simulate::arrowLength(thrust, std::abs(thrust), results.value(QStringLiteral("diameter")).toDouble());
  if (length > 0.0) {
    const simulate::FlowPoint3 origin =
        simulate::flowPoint(results.value(QStringLiteral("axis")).toObject().value(QStringLiteral("origin")));
    simulate::FlowPoint3 way = simulate::flowPoint(results.value(QStringLiteral("thrust_direction")));
    if (thrust < 0.0) {
      way = {-way[0], -way[1], -way[2]};
    }
    double front = -std::numeric_limits<double>::infinity();
    for (std::size_t i = 0; i + 2 < mesh.points.size(); i += 3) {
      const simulate::FlowPoint3 at = {static_cast<double>(mesh.points[i]) - origin[0],
                                       static_cast<double>(mesh.points[i + 1]) - origin[1],
                                       static_cast<double>(mesh.points[i + 2]) - origin[2]};
      front = std::max(front, simulate::along(at, way));
    }
    if (std::isfinite(front)) {
      simulate::FlowArrow arrow;
      arrow.from = simulate::moved(origin, way, front);
      arrow.to = simulate::moved(origin, way, front + length);
      arrow.caption = tr("Thrust %1").arg(
          simulate::flowText(QStringLiteral("thrust"), thrust, QStringLiteral("N"), simulate::unitsFor(lengthUnit()),
                             kPropeller));
      mesh.scene.arrows.push_back(arrow);
    }
  }
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Operating Point

CommandDef MainWindow::propellerPointCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.propeller_point");
  def.name = tr("Propeller Operating Point");
  def.icon = QStringLiteral("simulate-propeller");
  def.tooltip = tr("Sets the propeller's rotation and flight speeds, and shows its blades as read");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("propeller"), QStringLiteral("rpm"),
                  QStringLiteral("rotation speed"), QStringLiteral("flight speed"), QStringLiteral("blade"),
                  QStringLiteral("pitch")};
  const simulate::RotorUnits units = [this] { return simulate::unitsFor(lengthUnit()); };
  def.inputs = {simulate::rotationSpeedInput(tr("How fast the propeller turns")).withKeyboardFirst(),
                simulate::rotorValueInput(kFlightSpeed, tr("Flight Speed"), QStringLiteral("m/s"), QStringLiteral("0"), units)
                    .withStepMinimum(0.0)
                    .withTooltip(tr("The speed along the axis; 0: standing still"))};
  for (const InputDef& input : simulate::rotorAirInputs(units)) {
    def.inputs.push_back(input);
  }
  def.inputs.push_back(simulate::rotorBladesNote(
      units, [](const QJsonObject& blades) { return rotationText(str(blades, "rotation")); }));
  def.inputs.push_back(simulate::rotorSectionInput(units));
  def.inputs.push_back(simulate::axisFromInput().withHeading(tr("Set right")));
  def.inputs.push_back(simulate::axisPickInput());
  def.inputs.push_back(simulate::rotorReverseInput());
  def.inputs.push_back(simulate::rotorBladeStartInput(units));
  def.init = [this, units](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    simulate::putRotorPoint(state, study.value(kPropeller).toObject(), kFlightSpeed, units());
    readRotorBlades(state, QStringLiteral("Propeller"));
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    readRotorBlades(state, QStringLiteral("Propeller"));
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (!(state.value(QStringLiteral("rotation_speed")) > 0.0)) {
      return Built::failure(tr("Set how fast the propeller turns."), QStringLiteral("rotation_speed"));
    }
    if (simulate::axisMissing(state)) {
      return Built::asking(tr("Pick the axis the propeller turns about."), QStringLiteral("axis"));
    }
    return Built::of(QJsonObject{{QStringLiteral("section"), state.choice(QStringLiteral("section"))},
                                 {QStringLiteral("stations"), simulate::rotorBlades(state).value(QStringLiteral("stations"))}});
  };
  // The chosen section where it lies on the first blade.
  def.acceptPreview = [this, units](const QJsonObject& asked) {
    const QString section = str(asked, "section");
    simulate::ResultsMesh mesh;
    if (!section.isEmpty()) {
      mesh.study = simulationStudy();
      mesh.quantity = QStringLiteral("section");
      mesh.rigid = true;
      simulate::addRotorSection(
          mesh, asked.value(QStringLiteral("stations")).toArray().at(section.toInt()).toObject(), units());
    }
    showFlowSetting(mesh);
    return QString();
  };
  def.accept = [this, units](const CommandState& state, const CommandContext&) {
    return acceptRotorPoint(state, QStringLiteral("Propeller"), kPropeller,
                            simulate::rotorPoint(state, kFlightSpeed, units()));
  };
  return def;
}

// ---------------------------------------------------------------------------
// A strength study's loads from a turning propeller

namespace {

// The stems of the names OK gives.
const QString kRotationStem = QStringLiteral("Rotation");
const QString kPropellerStem = QStringLiteral("Propeller");

} // namespace

CommandDef MainWindow::rotationLoadCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.rotation");
  def.name = tr("Rotation");
  def.icon = QStringLiteral("simulate-rotation");
  def.tooltip = tr("The centrifugal force of the study's bodies turning about an axis");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"), QStringLiteral("centrifugal"),
                  QStringLiteral("rpm"), QStringLiteral("spin")};
  def.editedKind = QStringLiteral("simulation load");
  def.inputs = {
      simulationNameInput(kRotationStem),
      selectionInput(QStringLiteral("axis"), tr("Axis"), SelectKind::Face | SelectKind::Axis | SelectKind::Edge, 0, 1)
          .withActiveWhenShown()
          .withTooltip(tr("What the bodies turn about and the load follows: a cylindrical face, an axis or a circular edge")),
      valueInput(QStringLiteral("speed"), tr("Speed (rpm)"), ValueKind::Unitless, QStringLiteral("1000"))
          .withStepMinimum(0.0, true)
          .withTooltip(tr("How fast the bodies turn; the materials need their density")),
      simulationLoadCaseInput(),
  };
  def.load = [](const QJsonObject& item, CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("edited"), item);
    const QJsonObject follows = item.value(QStringLiteral("axis_reference")).toObject();
    simulate::loadAxis(item, cmd::itemOf(follows.value(QStringLiteral("reference")), context), state);
    state.setText(QStringLiteral("name"), str(item, "name"));
    state.setText(QStringLiteral("speed"), plainNumber(item.value(QStringLiteral("speed")).toDouble()));
  };
  // The rotation of the panel's inputs, without its name; empty while the
  // pick gives no axis.
  const auto itemOf = [this](const CommandState& state) {
    QJsonObject load{{QStringLiteral("type"), QStringLiteral("rotation")},
                     {QStringLiteral("speed"), state.value(QStringLiteral("speed"))}};
    return putSimulationAxis(state, load) ? load : QJsonObject();
  };
  def.build = [this, itemOf](const CommandState& state, const CommandContext&) -> Built {
    if (state.items(QStringLiteral("axis")).isEmpty() && state.object(QStringLiteral("kept_axis")).isEmpty()) {
      return Built::asking(tr("Pick the axis the bodies turn about."), QStringLiteral("axis"));
    }
    if (!(state.value(QStringLiteral("speed")) > 0.0)) {
      return Built::failure(tr("Set how fast the bodies turn."), QStringLiteral("speed"));
    }
    // Drawn before OK (mitcad#6728).
    const QJsonObject load = itemOf(state);
    return Built::of(load.isEmpty() ? QJsonObject() : simulationItemDraft(state, false, kRotationStem, load));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext&) {
    const QJsonObject load = itemOf(state);
    if (load.isEmpty()) {
      showHint(tr("Pick a cylindrical face, an axis or a circular edge for the axis."));
      return false;
    }
    return acceptSimulationItem(state, simulationItemDraft(state, false, kRotationStem, load));
  };
  return def;
}

CommandDef MainWindow::propellerLoadCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.propeller_load");
  def.name = tr("Propeller Load");
  def.icon = QStringLiteral("simulate-propeller");
  def.tooltip = tr("What the air does to a propeller's blades at a propeller study's operating point");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"), QStringLiteral("propeller"),
                  QStringLiteral("thrust"), QStringLiteral("blade"), QStringLiteral("air")};
  def.editedKind = QStringLiteral("simulation load");
  const auto studies = [this] {
    QStringList names;
    for (const QJsonValue& value : m_snapshot.simulationStudies) {
      if (str(value.toObject(), "kind") == kPropeller) {
        names << str(value.toObject(), "name");
      }
    }
    return names;
  };
  def.inputs = {
      simulationNameInput(kPropellerStem),
      choiceInput(QStringLiteral("propeller_study"), tr("Propeller Study"), {}, QString())
          .withChoices([studies](const CommandState&) {
            Choices choices;
            for (const QString& name : studies()) {
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withTooltip(tr("The propeller study whose blade loads act on the bodies the two studies share")),
      simulationLoadCaseInput(),
  };
  def.init = [studies](CommandState& state, const CommandContext&) {
    const QStringList names = studies();
    state.setChoice(QStringLiteral("propeller_study"), names.isEmpty() ? QString() : names.last());
  };
  def.load = [](const QJsonObject& item, CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("edited"), item);
    state.setText(QStringLiteral("name"), str(item, "name"));
    state.setChoice(QStringLiteral("propeller_study"), str(item, "propeller_study"));
  };
  const auto itemOf = [](const CommandState& state) {
    return QJsonObject{{QStringLiteral("type"), kPropeller},
                       {QStringLiteral("study"), state.choice(QStringLiteral("propeller_study"))}};
  };
  def.build = [this, itemOf](const CommandState& state, const CommandContext&) -> Built {
    if (state.choice(QStringLiteral("propeller_study")).isEmpty()) {
      return Built::failure(tr("Make a propeller study of the same bodies first, on the Propeller tab."),
                            QStringLiteral("propeller_study"));
    }
    // Drawn before OK (mitcad#6728).
    return Built::of(simulationItemDraft(state, false, kPropellerStem, itemOf(state)));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext&) {
    return acceptSimulationItem(state, simulationItemDraft(state, false, kPropellerStem, itemOf(state)));
  };
  return def;
}

} // namespace mitcad
