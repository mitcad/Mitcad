// SPDX-License-Identifier: MIT
// Topology studies in the Simulate workspace (mitcad#3281; app/COMMANDS.md "The
// Simulate workspace: topology studies"; core/model-api/src/reference/simulation.md
// "Topology studies"):
//
// - Topology Settings: the target (a share of the volume, a mass or the
//   lightest shape that holds a safety factor and a displacement,
//   mitcad#6645), the voxel size, the smallest member (the filter radius), the material kept
//   around supports and loads, kept faces and bodies, obstacles, symmetry
//   planes, extrusion, milling (from one side or both) and overhang in any
//   direction (mitcad#4810), the iterations, the minimum safety factor and
//   the shape's
//   threshold; its OK runs edit_simulation_study with the study's
//   `topology` part.
// - A solve's iterations shown as they go: the shape so far in the view,
//   the iteration and the compliance in the status line and the log;
//   Cancel Solve stops it and keeps the design reached.
// - Optimization History: the compliance and volume per iteration (of the
//   lightest shape the volume and highest stress, by round), how the
//   optimisation ended and the check of its shape.
// - Show Shape: the optimised shape in the view; Make Body: the shape made
//   a solid body of the design (make_simulation_topology_body).
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "ExperimentalNotice.hpp"
#include "LightestInputs.hpp"
#include "LightestResults.hpp"
#include "OptimizedShapeText.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"
#include "SolvingText.hpp"

#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

namespace mitcad {
namespace {

// The choices' labels, given in English to the panels, which translate
// them in the "Choice" context.
[[maybe_unused]] const char* const kTopologyChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Volume fraction"), QT_TRANSLATE_NOOP("Choice", "Mass"),
    QT_TRANSLATE_NOOP("Choice", "None"),            QT_TRANSLATE_NOOP("Choice", "Along X"),
    QT_TRANSLATE_NOOP("Choice", "Along Y"),         QT_TRANSLATE_NOOP("Choice", "Along Z"),
    QT_TRANSLATE_NOOP("Choice", "+X"),              QT_TRANSLATE_NOOP("Choice", "−X"),
    QT_TRANSLATE_NOOP("Choice", "+Y"),              QT_TRANSLATE_NOOP("Choice", "−Y"),
    QT_TRANSLATE_NOOP("Choice", "+Z"),              QT_TRANSLATE_NOOP("Choice", "−Z"),
    QT_TRANSLATE_NOOP("Choice", "Custom")};

const QString kNone = QStringLiteral("none");
// A direction given by its components (mitcad#4810).
const QString kCustom = QStringLiteral("custom");

constexpr double kPi = 3.14159265358979323846;

bool isTopology(const QJsonObject& study) { return str(study, "kind") == QStringLiteral("topology"); }

QString topologyNumber(double value) { return QString::number(value, 'g', 12); }

// A value input's text typed and a finite number.
bool typedValue(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

QVector<QPair<QString, QString>> axisChoices() {
  return {{kNone, QStringLiteral("None")},
          {QStringLiteral("x"), QStringLiteral("Along X")},
          {QStringLiteral("y"), QStringLiteral("Along Y")},
          {QStringLiteral("z"), QStringLiteral("Along Z")},
          {kCustom, QStringLiteral("Custom")}};
}

QVector<QPair<QString, QString>> directionChoices(bool none) {
  QVector<QPair<QString, QString>> choices;
  if (none) {
    choices.append(qMakePair(kNone, QStringLiteral("None")));
  }
  choices.append({{QStringLiteral("x"), QStringLiteral("+X")},
                  {QStringLiteral("-x"), QStringLiteral("−X")},
                  {QStringLiteral("y"), QStringLiteral("+Y")},
                  {QStringLiteral("-y"), QStringLiteral("−Y")},
                  {QStringLiteral("z"), QStringLiteral("+Z")},
                  {QStringLiteral("-z"), QStringLiteral("−Z")},
                  {kCustom, QStringLiteral("Custom")}});
  return choices;
}

// The three components of a custom direction (`<id>_dx`, `_dy`, `_dz`)
// with their labels, shown while `shown` holds.
QVector<InputDef> componentInputs(const QString& id, const QStringList& labels,
                                  const std::function<bool(const CommandState&)>& shown) {
  QVector<InputDef> inputs;
  const char* const suffixes[] = {"_dx", "_dy", "_dz"};
  const QString defaults[] = {QStringLiteral("0"), QStringLiteral("0"), QStringLiteral("1")};
  for (int i = 0; i < 3; ++i) {
    inputs.append(valueInput(id + QString::fromLatin1(suffixes[i]), labels.value(i), ValueKind::Unitless, defaults[i])
                      .withVisible(shown)
                      .withTooltip(MainWindow::tr("A component of the direction; its length does not matter")));
  }
  return inputs;
}

// A direction of the settings into the panel: a name chosen as it is, a
// vector as Custom with its components.
void setDirection(CommandState& state, const QString& id, const QJsonValue& value) {
  if (value.isArray()) {
    const QJsonArray v = value.toArray();
    state.setChoice(id, kCustom);
    const char* const suffixes[] = {"_dx", "_dy", "_dz"};
    for (int i = 0; i < 3 && i < v.size(); ++i) {
      state.setText(id + QString::fromLatin1(suffixes[i]), topologyNumber(v.at(i).toDouble()));
    }
    return;
  }
  const QString name = value.toString();
  state.setChoice(id, name.isEmpty() ? kNone : name);
}

// The panel's direction for the settings: a name, or the components of a
// Custom one as a vector.
QJsonValue directionOf(const CommandState& state, const QString& id) {
  const QString chosen = state.choice(id);
  if (chosen != kCustom) {
    return chosen;
  }
  return QJsonArray{state.value(id + QStringLiteral("_dx")), state.value(id + QStringLiteral("_dy")),
                    state.value(id + QStringLiteral("_dz"))};
}

// A body of the settings (its uid, or `{"body", "occurrence"}`) as a pick.
SelectionItem placedBody(const QJsonValue& value) {
  if (value.isObject()) {
    const QJsonObject placed = value.toObject();
    return SelectionItem{SelectKind::Body, str(placed, "body"), QString(), QString(), str(placed, "occurrence")};
  }
  return SelectionItem{SelectKind::Body, value.toString(), QString(), QString()};
}

// A picked body for the settings: in the placement it was picked in.
QJsonValue placedValue(const SelectionItem& item) {
  if (item.occurrence.isEmpty()) {
    return item.owner;
  }
  return QJsonObject{{QStringLiteral("body"), item.owner}, {QStringLiteral("occurrence"), item.occurrence}};
}

const char* const kAxes[] = {"x", "y", "z"};

// The numbers of the texts below, each kept on one line with its unit: a
// compliance, a stress in the design's unit and a percentage.
QString complianceText(double value) {
  return simulate::withUnit(QString::number(value, 'g', 4), QStringLiteral("N·mm"));
}

QString stressText(double value, const simulate::QuantityUnit& unit) {
  return simulate::withUnit(QString::number(simulate::toShown(value, unit), 'g', 4), unit.name);
}

QString percentText(double percent) {
  return simulate::withUnit(QString::number(percent, 'f', 1), QStringLiteral("%"));
}

// "converged after 87 iterations", in words for the log and the message
// band.
QString topologyEnd(const QJsonObject& topology) {
  const int iterations = topology.value(QStringLiteral("iterations")).toInt();
  const QString status = str(topology, "status");
  if (status == QStringLiteral("converged")) {
    return MainWindow::tr("converged after %n iteration(s)", nullptr, iterations);
  }
  if (status == QStringLiteral("stopped")) {
    return MainWindow::tr("stopped after %n iteration(s)", nullptr, iterations);
  }
  return MainWindow::tr("ended at its %n iteration(s)", nullptr, iterations);
}

QString sayModelMessage(const QString& text) { return modelMessage(text); }

// The search for the lightest shape (mitcad#6645); empty with another target.
QJsonObject lightestOf(const QJsonObject& topology) {
  return topology.value(QStringLiteral("lightest")).toObject();
}

double shareOf(const QJsonObject& topology) { return topology.value(QStringLiteral("volume_fraction")).toDouble(); }

// What the model says of a design whose iterations ended before it settled
// (mitcad#6645), as a sentence; empty otherwise.
QString notSettledLine(const QJsonObject& topology) {
  QStringList lines;
  for (const QJsonValue& note : topology.value(QStringLiteral("notes")).toArray()) {
    QString text = modelMessage(note.toString());
    if (!text.isEmpty()) {
      text.replace(0, 1, text.at(0).toUpper());
      lines << text + QLatin1Char('.');
    }
  }
  return lines.join(QLatin1Char(' '));
}

// The history of a search for the lightest shape (mitcad#6645), by round: its
// iterations ("12: volume 35.2 %, highest stress 118 MPa"), then what the
// check of its body found.
QStringList lightestHistoryLines(const QJsonObject& topology, const simulate::Units& units) {
  QStringList lines;
  const QJsonObject lightest = lightestOf(topology);
  const QJsonArray rounds = lightest.value(QStringLiteral("rounds")).toArray();
  const auto ended = [&](int round) {
    if (round >= 1 && round <= rounds.size()) {
      lines << simulate::lightestRoundLine(lightest, rounds.at(round - 1).toObject(), units);
    }
  };
  int index = 0;
  int shown = 0;
  for (const QJsonValue& value : topology.value(QStringLiteral("history")).toArray()) {
    const QJsonObject step = value.toObject();
    const int round = step.value(QStringLiteral("round")).toInt();
    if (round != shown) {
      ended(shown);
      shown = round;
    }
    ++index;
    //: %1 the iteration, %2 a percentage with its sign ("35.2 %"), %3 a stress with its unit ("118 MPa").
    lines << MainWindow::tr("%1: volume %2, highest stress %3")
                 .arg(QString::number(index),
                      simulate::withUnit(
                          simulate::localNumber(100.0 * step.value(QStringLiteral("volume_fraction")).toDouble(), 1),
                          QStringLiteral("%")),
                      simulate::withUnit(
                          QString::number(simulate::toShown(step.value(QStringLiteral("stress")).toDouble(), units.stress),
                                          'g', 4),
                          units.stress.name));
  }
  ended(shown);
  return lines;
}

// The history's lines: "12: compliance 1.23e+03 N·mm, volume 35.2 %"; with
// a stress limit (a minimum safety factor, mitcad#4810) also the design's
// largest stress in the design's unit: ", stress 118 MPa of 125 MPa".
QStringList historyLines(const QJsonObject& topology, const simulate::QuantityUnit& stress) {
  QStringList lines;
  int index = 0;
  const QJsonValue limit = topology.value(QStringLiteral("stress_limit"));
  for (const QJsonValue& value : topology.value(QStringLiteral("history")).toArray()) {
    const QJsonObject step = value.toObject();
    ++index;
    const QString compliance = complianceText(step.value(QStringLiteral("compliance")).toDouble());
    const QString volume = percentText(100.0 * step.value(QStringLiteral("volume_fraction")).toDouble());
    lines << (limit.isDouble()
                  ? simulate::topologyStressHistoryLine(
                        index, compliance, volume, stressText(step.value(QStringLiteral("stress")).toDouble(), stress),
                        stressText(limit.toDouble(), stress))
                  : simulate::topologyHistoryLine(index, compliance, volume));
  }
  return lines;
}

// The check of the shape in words.
QString checkLine(const QJsonObject& topology) {
  const QJsonObject check = topology.value(QStringLiteral("check")).toObject();
  if (check.isEmpty()) {
    return MainWindow::tr("The shape was not checked");
  }
  if (check.contains(QStringLiteral("error"))) {
    return MainWindow::tr("The shape could not be checked: %1").arg(str(check, "error"));
  }
  //: %1 the compliance with its unit ("1310 N·mm"), %2 how far it is from the voxels', with its percent sign ("6.2 %").
  return MainWindow::tr("Checked as a body: compliance %1, %2 from the voxels'")
      .arg(complianceText(check.value(QStringLiteral("compliance")).toDouble()),
           percentText(100.0 * check.value(QStringLiteral("difference")).toDouble()));
}

// How far the voxels' volume is from the bodies' when that is more than
// 2 %; empty otherwise. A thin side that is not a whole number of voxels is
// thicker or thinner on them, and so is the shape.
QString designSpaceLine(const QJsonObject& topology) {
  const QJsonObject space = topology.value(QStringLiteral("design_space")).toObject();
  const double volume = space.value(QStringLiteral("volume")).toDouble();
  if (volume <= 0.0) {
    return {};
  }
  const double percent = 100.0 * (space.value(QStringLiteral("voxel_volume")).toDouble() / volume - 1.0);
  if (std::abs(percent) <= 2.0) {
    return {};
  }
  return (percent > 0.0
              //: %1 how much more, with its percent sign ("8.3 %").
              ? MainWindow::tr("The voxels hold %1 more than the bodies, so the shape comes out too stiff. "
                               "Choose a Voxel Size that divides the thinnest side evenly.")
              //: %1 how much less, with its percent sign ("8.3 %").
              : MainWindow::tr("The voxels hold %1 less than the bodies, so the shape comes out too weak. "
                               "Choose a Voxel Size that divides the thinnest side evenly, or a finer mesh."))
      .arg(percentText(std::abs(percent)));
}

// What the voxels change of the bodies and of the constraints, a sentence
// each, with every target (mitcad#6634); empty when nothing is told.
QStringList voxelWarnings(const QJsonObject& topology, const simulate::Units& units) {
  QStringList lines = simulate::topologyVoxelLines(topology, units);
  const QString space = designSpaceLine(topology);
  if (!space.isEmpty()) {
    lines.prepend(space);
  }
  return lines;
}

} // namespace

void MainWindow::registerSimulateTopologyCommands() {
  m_registry->add(simulationTopologyCommand());
  m_registry->add(simulationTopologyHistoryCommand());
  CommandDef shape;
  shape.id = QStringLiteral("simulate.topology_shape");
  shape.name = tr("Show Shape");
  shape.icon = QStringLiteral("eye");
  shape.tooltip = tr("Shows the current topology optimization's shape");
  shape.kind = CommandDef::Kind::Action;
  shape.mode = CommandDef::Mode::Model;
  shape.keywords = {QStringLiteral("simulation"), QStringLiteral("topology"), QStringLiteral("optimization"),
                    QStringLiteral("shape"), QStringLiteral("density")};
  shape.enabled = [this] { return isTopology(m_snapshot.simulationStudy(simulationStudy())); };
  shape.run = [this] {
    const QString study = simulationStudy();
    QJsonObject answer;
    try {
      answer = query({{QStringLiteral("query"), QStringLiteral("simulation_topology_shape")},
                      {QStringLiteral("study"), study}})
                   .toObject();
    } catch (const std::exception& e) {
      showStatus(errorText(e), NoticeLevel::Error);
      return;
    }
    if (!answer.value(QStringLiteral("solved")).toBool()) {
      showHint(tr("%1 has no results yet: solve it first.").arg(study));
      return;
    }
    // Shown as the study's display: its eye on, and the session's switch
    // (mitcad#5924).
    m_simulationDisplays.remove(study);
    m_simulationResultsOn = true;
    showTopologyShape(study, answer, 0);
  };
  m_registry->add(shape);
  CommandDef body;
  body.id = QStringLiteral("simulate.topology_body");
  body.name = tr("Make Body");
  body.icon = QStringLiteral("convert-mesh");
  body.tooltip = tr("Makes the optimized shape a solid body of the design");
  body.kind = CommandDef::Kind::Action;
  body.mode = CommandDef::Mode::Model;
  body.keywords = {QStringLiteral("simulation"), QStringLiteral("topology"), QStringLiteral("optimization"),
                   QStringLiteral("body"), QStringLiteral("convert"), QStringLiteral("mesh")};
  body.enabled = [this] { return isTopology(m_snapshot.simulationStudy(simulationStudy())); };
  body.run = [this] {
    const QString study = simulationStudy();
    QJsonObject result;
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("make_simulation_topology_body")},
                              {QStringLiteral("name"), study}};
    if (!runModelCommand(command, &result)) {
      qInfo().noquote() << QStringLiteral("Simulation topology body refused: %1").arg(logname::text(m_lastError));
      return;
    }
    qInfo().noquote() << QStringLiteral("Simulation topology body of %1: %2, %3 triangles")
                             .arg(study, str(result, "body_name"))
                             .arg(result.value(QStringLiteral("triangles")).toInt());
    showStatus(tr("%1's shape is the body %2.").arg(study, str(result, "body_name")), NoticeLevel::Success);
  };
  m_registry->add(body);
}

// ---------------------------------------------------------------------------
// Topology Settings

CommandDef MainWindow::simulationTopologyCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.topology_settings");
  def.name = tr("Topology Settings");
  def.icon = QStringLiteral("settings");
  def.tooltip = tr("Sets the target, kept regions and constraints of a topology optimization");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("topology"), QStringLiteral("optimization"),
                  QStringLiteral("generative"), QStringLiteral("lightweight"), QStringLiteral("volume fraction"),
                  QStringLiteral("symmetry"), QStringLiteral("overhang"), QStringLiteral("milling"),
                  QStringLiteral("lightest")};
  const auto lightest = [](const CommandState& state) {
    return state.choice(QStringLiteral("target")) == simulate::lightestTarget();
  };
  const auto byVolume = [](const CommandState& state) {
    return state.choice(QStringLiteral("target")) == QStringLiteral("volume");
  };
  const auto byMass = [](const CommandState& state) {
    return state.choice(QStringLiteral("target")) == QStringLiteral("mass");
  };
  const auto overhang = [](const CommandState& state) { return state.checked(QStringLiteral("overhang")); };
  def.inputs = {
      choiceInput(QStringLiteral("target"), tr("Target"),
                  {{QStringLiteral("volume"), QStringLiteral("Volume fraction")},
                   {QStringLiteral("mass"), QStringLiteral("Mass")},
                   simulate::lightestChoice()},
                  QStringLiteral("volume"))
          .withTooltip(tr("Stiffest at a share of the volume or a mass, or the lightest that carries the loads")),
  };
  // Lightest's two rows stand right under it (mitcad#6645).
  def.inputs << simulate::lightestInputs(lightest);
  def.inputs << QVector<InputDef>{
      valueInput(QStringLiteral("volume_fraction"), tr("Volume (%)"), ValueKind::Unitless, QStringLiteral("30"))
          .withVisible(byVolume)
          .withTooltip(tr("The share of the design space the result keeps, kept regions included")),
      valueInput(QStringLiteral("mass"), tr("Mass (kg)"), ValueKind::Unitless, QStringLiteral("1"))
          .withVisible(byMass)
          .withTooltip(tr("The result's mass, from the material's density")),
      valueInput(QStringLiteral("voxel_size"), tr("Voxel Size"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("auto"); })
          .withTooltip(tr("The side of the optimization's voxels; empty: about 60 000 in the design space")),
      valueInput(QStringLiteral("filter_radius"), tr("Smallest Member"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("auto"); })
          .withTooltip(tr("Members come out about this thick or thicker, a few thinner; empty: 1.5 voxels")),
      valueInput(QStringLiteral("keep_offset"), tr("Keep Around Loads"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("auto"); })
          .withTooltip(tr("Material kept beyond the voxels at faces with supports and loads; empty: 0")),
      selectionInput(QStringLiteral("keep_faces"), tr("Keep Faces"), SelectKind::Face, 0, 0)
          .withHeading(tr("Regions"))
          .withTooltip(tr("More faces whose material is kept")),
      selectionInput(QStringLiteral("keep_bodies"), tr("Keep Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(tr("Bodies of the study kept whole")),
      selectionInput(QStringLiteral("obstacles"), tr("Obstacles"), SelectKind::Body, 0, 0)
          .withTooltip(tr("Other bodies of the design whose space stays empty")),
      checkInput(QStringLiteral("symmetry_x"), tr("Symmetric across X"))
          .withHeading(tr("Manufacturing"))
          .withTooltip(tr("Mirror-symmetric about a plane across X")),
      valueInput(QStringLiteral("symmetry_x_at"), tr("Plane X"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("symmetry_x")); })
          .withTooltip(tr("Where the symmetry plane crosses X")),
      checkInput(QStringLiteral("symmetry_y"), tr("Symmetric across Y"))
          .withTooltip(tr("Mirror-symmetric about a plane across Y")),
      valueInput(QStringLiteral("symmetry_y_at"), tr("Plane Y"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("symmetry_y")); })
          .withTooltip(tr("Where the symmetry plane crosses Y")),
      checkInput(QStringLiteral("symmetry_z"), tr("Symmetric across Z"))
          .withTooltip(tr("Mirror-symmetric about a plane across Z")),
      valueInput(QStringLiteral("symmetry_z_at"), tr("Plane Z"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("symmetry_z")); })
          .withTooltip(tr("Where the symmetry plane crosses Z")),
      choiceInput(QStringLiteral("extrusion"), tr("Extrusion"), axisChoices(), kNone)
          .withTooltip(tr("The result stays the same along this direction")),
  };
  // Directions other than along an axis by their components (mitcad#4810).
  const auto custom = [](const QString& id) {
    return [id](const CommandState& state) { return state.choice(id) == kCustom; };
  };
  def.inputs << componentInputs(QStringLiteral("extrusion"),
                                {tr("Extrusion X"), tr("Extrusion Y"), tr("Extrusion Z")},
                                custom(QStringLiteral("extrusion")));
  def.inputs << choiceInput(QStringLiteral("milling"), tr("Milling"), directionChoices(true), kNone)
                    .withTooltip(tr("The direction the tool moves in: every hollow opens towards it"));
  def.inputs << componentInputs(QStringLiteral("milling"), {tr("Milling X"), tr("Milling Y"), tr("Milling Z")},
                                custom(QStringLiteral("milling")));
  def.inputs << checkInput(QStringLiteral("two_sided_milling"), tr("Two-Sided Milling"))
                    .withVisible([](const CommandState& state) {
                      const QString milling = state.choice(QStringLiteral("milling"));
                      return !milling.isEmpty() && milling != kNone;
                    })
                    .withTooltip(tr("The tool also comes from the opposite side: every hollow opens to one side"));
  def.inputs << checkInput(QStringLiteral("overhang"), tr("3D Printing"))
                    .withTooltip(tr("No overhang flatter than the angle from the build plate"));
  def.inputs << choiceInput(QStringLiteral("build"), tr("Build Direction"), directionChoices(false),
                            QStringLiteral("z"))
                    .withVisible(overhang)
                    .withTooltip(tr("The direction the layers are built in"));
  def.inputs << componentInputs(QStringLiteral("build"), {tr("Build X"), tr("Build Y"), tr("Build Z")},
                                [overhang, custom](const CommandState& state) {
                                  return overhang(state) && custom(QStringLiteral("build"))(state);
                                });
  def.inputs << valueInput(QStringLiteral("angle"), tr("Overhang Angle"), ValueKind::Angle, QStringLiteral("45 deg"))
                    .withVisible(overhang)
                    .withTooltip(tr("Least angle from the build plate; along X, Y or Z, over 45° gives only vertical walls"));
  def.inputs << valueInput(QStringLiteral("max_iterations"), tr("Iterations"), ValueKind::Unitless, QString())
                    .withHeading(tr("Optimization"))
                    .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("200"); })
                    .withTooltip(tr("The most design iterations"));
  def.inputs << valueInput(QStringLiteral("min_safety_factor"), tr("Minimum Safety Factor"), ValueKind::Unitless,
                           QString())
                    .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("none"); })
                    .withVisible([lightest](const CommandState& state) { return !lightest(state); })
                    .withTooltip(tr("Stresses held under the yield strength over it; empty: not limited"));
  def.inputs << valueInput(QStringLiteral("threshold"), tr("Shape Threshold"), ValueKind::Unitless,
                           QStringLiteral("0.5"))
                    .withTooltip(tr("The density, 0 to 1, at which the shape's surface lies"));
  def.inputs << checkInput(QStringLiteral("verify"), tr("Check the Shape"), true)
                    .withEnabled([lightest](const CommandState& state) { return !lightest(state); })
                    .withTooltip(tr("Solves the optimized shape as a body afterwards; Lightest always does"));
  // Lightest always checks its shape (mitcad#6645): the row shows it on and
  // cannot be turned off.
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("target")) {
      input.withOnChange([lightest](CommandState& state, const CommandContext&) {
        if (lightest(state)) {
          state.setChecked(QStringLiteral("verify"), true);
        }
      });
    }
  }
  def.enabled = [this] { return isTopology(m_snapshot.simulationStudy(simulationStudy())); };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    state.setObject(QStringLiteral("study"), study);
    const QJsonObject topology = study.value(QStringLiteral("topology")).toObject();
    if (topology.contains(QStringLiteral("mass"))) {
      state.setChoice(QStringLiteral("target"), QStringLiteral("mass"));
      state.setText(QStringLiteral("mass"), topologyNumber(topology.value(QStringLiteral("mass")).toDouble()));
    }
    if (topology.contains(QStringLiteral("volume_fraction"))) {
      state.setText(QStringLiteral("volume_fraction"),
                    topologyNumber(100.0 * topology.value(QStringLiteral("volume_fraction")).toDouble()));
    }
    for (const char* key : {"voxel_size", "filter_radius", "keep_offset"}) {
      const QString id = QString::fromLatin1(key);
      if (topology.contains(id)) {
        state.setText(id, topologyNumber(topology.value(id).toDouble()) + QStringLiteral(" mm"));
      }
    }
    for (const QJsonValue& value : topology.value(QStringLiteral("symmetry")).toArray()) {
      const QJsonObject plane = value.toObject();
      const QString axis = str(plane, "axis");
      state.setChecked(QStringLiteral("symmetry_") + axis, true);
      state.setText(QStringLiteral("symmetry_") + axis + QStringLiteral("_at"),
                    topologyNumber(plane.value(QStringLiteral("at")).toDouble()) + QStringLiteral(" mm"));
    }
    // Directions by name or, as Custom, by their components (mitcad#4810).
    setDirection(state, QStringLiteral("extrusion"), topology.value(QStringLiteral("extrusion")));
    setDirection(state, QStringLiteral("milling"), topology.value(QStringLiteral("milling")));
    state.setChecked(QStringLiteral("two_sided_milling"),
                     topology.value(QStringLiteral("two_sided_milling")).toBool(false));
    const QJsonObject printed = topology.value(QStringLiteral("overhang")).toObject();
    if (!printed.isEmpty()) {
      state.setChecked(QStringLiteral("overhang"), true);
      setDirection(state, QStringLiteral("build"), printed.value(QStringLiteral("build")));
      state.setText(QStringLiteral("angle"),
                    topologyNumber(printed.value(QStringLiteral("angle")).toDouble(45.0)) + QStringLiteral(" deg"));
    }
    if (topology.contains(QStringLiteral("max_iterations"))) {
      state.setText(QStringLiteral("max_iterations"),
                    topologyNumber(topology.value(QStringLiteral("max_iterations")).toDouble()));
    }
    if (simulate::isLightest(topology)) {
      state.setChoice(QStringLiteral("target"), simulate::lightestTarget());
      simulate::readLightest(state, topology);
    } else if (topology.contains(QStringLiteral("min_safety_factor"))) {
      state.setText(QStringLiteral("min_safety_factor"),
                    topologyNumber(topology.value(QStringLiteral("min_safety_factor")).toDouble()));
    }
    if (topology.contains(QStringLiteral("threshold"))) {
      state.setText(QStringLiteral("threshold"),
                    topologyNumber(topology.value(QStringLiteral("threshold")).toDouble()));
    }
    state.setChecked(QStringLiteral("verify"), topology.value(QStringLiteral("verify")).toBool(true));
    const QJsonArray bodies = study.value(QStringLiteral("bodies")).toArray();
    const QString first = bodies.isEmpty() ? QString() : str(bodies.first().toObject(), "body");
    Selection faces;
    for (const QJsonValue& name : topology.value(QStringLiteral("keep_faces")).toArray()) {
      faces.append(SelectionItem{SelectKind::Face, first, name.toString(), QString()});
    }
    state.setItems(QStringLiteral("keep_faces"), faces);
    // Each in the placement it was picked in (mitcad#4810).
    for (const char* key : {"keep_bodies", "obstacles"}) {
      Selection picked;
      for (const QJsonValue& body : topology.value(QLatin1String(key)).toArray()) {
        picked.append(placedBody(body));
      }
      state.setItems(QString::fromLatin1(key), picked);
    }
    qInfo().noquote() << QStringLiteral("Simulation topology settings panel: %1").arg(str(study, "name"));
  };
  def.build = [lightest](const CommandState& state, const CommandContext&) -> Built {
    return lightest(state) ? simulate::checkLightest(state) : Built::of(QJsonObject());
  };
  def.accept = [this, lightest](const CommandState& state, const CommandContext&) {
    const QJsonObject study = state.object(QStringLiteral("study"));
    const QString name = str(study, "name");
    // Values the panel does not show (the tolerance, smoothing) stay as
    // they are.
    QJsonObject topology = study.value(QStringLiteral("topology")).toObject();
    topology.remove(QStringLiteral("target"));
    topology.remove(QStringLiteral("max_displacement"));
    if (lightest(state)) {
      topology.remove(QStringLiteral("mass"));
      topology.remove(QStringLiteral("volume_fraction"));
    } else if (state.choice(QStringLiteral("target")) == QStringLiteral("mass")) {
      topology.insert(QStringLiteral("mass"), state.value(QStringLiteral("mass")));
    } else {
      topology.remove(QStringLiteral("mass"));
      topology.insert(QStringLiteral("volume_fraction"), state.value(QStringLiteral("volume_fraction")) / 100.0);
    }
    for (const char* key : {"voxel_size", "filter_radius", "keep_offset", "max_iterations", "min_safety_factor"}) {
      const QString id = QString::fromLatin1(key);
      if (!typedValue(state, id)) {
        topology.remove(id);
      } else if (id == QStringLiteral("max_iterations")) {
        topology.insert(id, static_cast<qint64>(std::llround(state.value(id))));
      } else {
        topology.insert(id, state.value(id));
      }
    }
    if (lightest(state)) {
      simulate::writeLightest(state, topology);
    }
    QJsonArray faces;
    for (const SelectionItem& item : state.items(QStringLiteral("keep_faces"))) {
      if (!faces.contains(item.name)) {
        faces.append(item.name);
      }
    }
    topology.insert(QStringLiteral("keep_faces"), faces);
    for (const char* key : {"keep_bodies", "obstacles"}) {
      QJsonArray bodies;
      for (const SelectionItem& item : state.items(QString::fromLatin1(key))) {
        const QJsonValue body = placedValue(item);
        if (!bodies.contains(body)) {
          bodies.append(body);
        }
      }
      topology.insert(QString::fromLatin1(key), bodies);
    }
    QJsonArray symmetry;
    for (const char* axis : kAxes) {
      const QString id = QStringLiteral("symmetry_") + QString::fromLatin1(axis);
      if (state.checked(id)) {
        symmetry.append(QJsonObject{{QStringLiteral("axis"), QString::fromLatin1(axis)},
                                    {QStringLiteral("at"), state.value(id + QStringLiteral("_at"))}});
      }
    }
    topology.insert(QStringLiteral("symmetry"), symmetry);
    for (const char* key : {"extrusion", "milling"}) {
      const QString id = QString::fromLatin1(key);
      const QString chosen = state.choice(id);
      if (chosen.isEmpty() || chosen == kNone) {
        topology.remove(id);
      } else {
        topology.insert(id, directionOf(state, id));
      }
    }
    const QString milling = state.choice(QStringLiteral("milling"));
    if (state.checked(QStringLiteral("two_sided_milling")) && !milling.isEmpty() && milling != kNone) {
      topology.insert(QStringLiteral("two_sided_milling"), true);
    } else {
      topology.remove(QStringLiteral("two_sided_milling"));
    }
    if (state.checked(QStringLiteral("overhang"))) {
      // The angle input is in radians.
      topology.insert(QStringLiteral("overhang"),
                      QJsonObject{{QStringLiteral("build"), directionOf(state, QStringLiteral("build"))},
                                  {QStringLiteral("angle"), state.value(QStringLiteral("angle")) * 180.0 / kPi}});
    } else {
      topology.remove(QStringLiteral("overhang"));
    }
    if (typedValue(state, QStringLiteral("threshold"))) {
      topology.insert(QStringLiteral("threshold"), state.value(QStringLiteral("threshold")));
    }
    if (state.checked(QStringLiteral("verify")) || lightest(state)) {
      topology.remove(QStringLiteral("verify"));
    } else {
      topology.insert(QStringLiteral("verify"), false);
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("topology"), topology}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation topology settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote()
        << QStringLiteral("Simulation topology settings of %1: %2").arg(name, QString::fromUtf8(compactJson(topology)));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Optimization History

CommandDef MainWindow::simulationTopologyHistoryCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.topology_history");
  def.name = tr("Optimization History");
  def.icon = QStringLiteral("version-history");
  def.tooltip = tr("Lists each design iteration's compliance and volume");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("topology"), QStringLiteral("optimization"),
                  QStringLiteral("history"), QStringLiteral("compliance"), QStringLiteral("objective")};
  const auto topologyOf = [](const CommandState& state) {
    return state.object(QStringLiteral("results")).value(QStringLiteral("topology")).toObject();
  };
  def.inputs = {
      noteInput(QStringLiteral("summary"),
                [this, topologyOf](const CommandState& state) {
                  InputNote note;
                  const QJsonObject topology = topologyOf(state);
                  const QJsonObject lightest = lightestOf(topology);
                  if (!lightest.isEmpty()) {
                    // The lightest shape (mitcad#6645): its numbers beside the
                    // wanted ones and how the search ended.
                    note.text = simulate::lightestLines(lightest, shareOf(topology), simulate::unitsFor(lengthUnit()))
                                    .join(QLatin1Char('\n'));
                    note.notice = simulate::lightestSentences(lightest, true, sayModelMessage).join(QLatin1Char('\n'));
                    note.noticeLevel =
                        simulate::lightestWarns(lightest) ? NoticeLevel::Warning : NoticeLevel::Information;
                    note.places = simulate::bucklingPlaces(lightest);
                    const QStringList warnings = voxelWarnings(topology, simulate::unitsFor(lengthUnit()));
                    if (!warnings.isEmpty()) {
                      // Under the end's sentences: the warning box is of the
                      // whole notice.
                      if (!note.notice.isEmpty()) {
                        note.notice += QLatin1Char('\n');
                      }
                      note.notice += warnings.join(QLatin1Char('\n'));
                      note.noticeLevel = NoticeLevel::Warning;
                    }
                    return note;
                  }
                  if (!topology.isEmpty()) {
                    //: %1 how it ended, %2 the volume with its percent sign ("35.2 %"), %3 the check of the shape.
                    note.text = MainWindow::tr("The optimization %1; volume %2 of the design space.\n%3")
                                    .arg(topologyEnd(topology),
                                         percentText(100.0 *
                                                     topology.value(QStringLiteral("volume_fraction")).toDouble()),
                                         checkLine(topology));
                    for (const QString& line : voxelWarnings(topology, simulate::unitsFor(lengthUnit()))) {
                      note.text += QLatin1Char('\n') + line;
                      note.noticeLevel = NoticeLevel::Warning;
                    }
                    note.notice = notSettledLine(topology);
                    if (!note.notice.isEmpty()) {
                      note.noticeLevel = NoticeLevel::Warning;
                    }
                  }
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("history"),
                [this, topologyOf](const CommandState& state) {
                  InputNote note;
                  const simulate::Units units = simulate::unitsFor(lengthUnit());
                  const QJsonObject topology = topologyOf(state);
                  const QStringList lines = lightestOf(topology).isEmpty() ? historyLines(topology, units.stress)
                                                                           : lightestHistoryLines(topology, units);
                  note.text = lines.isEmpty() ? MainWindow::tr("No design iteration solved.")
                                              : lines.join(QLatin1Char('\n'));
                  return note;
                },
                nullptr),
      simulate::experimentalNote(QStringLiteral("results")),
  };
  def.enabled = [this] { return isTopology(m_snapshot.simulationStudy(simulationStudy())); };
  def.init = [this](CommandState& state, const CommandContext&) {
    QJsonObject results;
    try {
      results = query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                       {QStringLiteral("study"), simulationStudy()}})
                    .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation results not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    state.setObject(QStringLiteral("results"), results);
    const QJsonObject topology = results.value(QStringLiteral("topology")).toObject();
    qInfo().noquote() << QStringLiteral("Simulation topology history panel: %1, %2 iteration(s)")
                             .arg(simulationStudy())
                             .arg(topology.value(QStringLiteral("history")).toArray().size());
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    const QJsonObject results = state.object(QStringLiteral("results"));
    if (!results.value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    if (!results.value(QStringLiteral("topology")).isObject()) {
      return Built::failure(tr("%1 is not a topology optimization.").arg(simulationStudy()));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

// ---------------------------------------------------------------------------
// The shape in the view, the solve's iterations and its end

void MainWindow::showTopologyShape(const QString& study, const QJsonObject& shape, int iteration) {
  const QJsonArray points = shape.value(QStringLiteral("points")).toArray();
  const QJsonArray triangles = shape.value(QStringLiteral("triangles")).toArray();
  simulate::ResultsMesh mesh;
  if (points.size() % 3 != 0 || triangles.size() % 3 != 0) {
    return;
  }
  const qsizetype vertices = points.size() / 3;
  mesh.points.reserve(static_cast<std::size_t>(points.size()));
  for (const QJsonValue& coordinate : points) {
    mesh.points.push_back(static_cast<float>(coordinate.toDouble()));
  }
  for (const QJsonValue& index : triangles) {
    const int k = index.toInt(-1);
    if (k < 0 || k >= vertices) {
      return;
    }
    mesh.triangles.push_back(k);
  }
  // One color: the shape, not a field over it.
  mesh.oneColor = true;
  mesh.values.assign(static_cast<std::size_t>(vertices), 0.5F);
  mesh.min = 0.0;
  mesh.max = 1.0;
  mesh.study = study;
  // The iteration in the log's words.
  const QString reached = iteration > 0 ? QStringLiteral("iteration %1").arg(iteration) : QString();
  mesh.loadCase = reached;
  mesh.quantity = QStringLiteral("shape");
  mesh.current = shape.value(QStringLiteral("current")).toBool(true);
  mesh.title = simulate::topologyShapeTitle(iteration);
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  qInfo().noquote() << QStringLiteral("Simulation topology shape of %1: %2 triangles%3")
                           .arg(study)
                           .arg(mesh.triangleCount())
                           .arg(reached.isEmpty() ? QString() : QStringLiteral(", ") + reached);
}

QString MainWindow::topologyProgressText(const QString& study, const QJsonObject& topology) const {
  // The lightest shape's rounds (mitcad#6645).
  const QJsonObject lightest = topology.value(QStringLiteral("lightest")).toObject();
  if (!lightest.isEmpty()) {
    return simulate::lightestSolvingText(study, lightest, topology.value(QStringLiteral("iteration")).toInt(),
                                         simulate::unitsFor(lengthUnit()));
  }
  const QJsonArray compliance = topology.value(QStringLiteral("compliance")).toArray();
  if (compliance.isEmpty()) {
    return tr("Solving %1…").arg(study);
  }
  return simulate::topologySolvingText(
      study, topology.value(QStringLiteral("iteration")).toInt(), complianceText(compliance.last().toDouble()),
      percentText(100.0 * topology.value(QStringLiteral("volume_fraction")).toDouble()));
}

bool MainWindow::reportTopologySolve(const QString& study, const QJsonObject& result) {
  const QJsonObject topology = result.value(QStringLiteral("topology")).toObject();
  if (topology.isEmpty()) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Simulation topology of %1: %2, %3 iteration(s), volume %4 %, check %5")
                           .arg(study, str(topology, "status"))
                           .arg(topology.value(QStringLiteral("iterations")).toInt())
                           .arg(100.0 * topology.value(QStringLiteral("volume_fraction")).toDouble(), 0, 'f', 1)
                           .arg(topology.value(QStringLiteral("check")).toObject().contains(QStringLiteral("compliance"))
                                    ? QStringLiteral("solved")
                                    : QStringLiteral("none"));
  // The end shape only while results are on and the study is the current
  // one (mitcad#5924).
  if (m_simulationResultsOn && study == simulationStudy()) {
    try {
      const QJsonObject shape = query({{QStringLiteral("query"), QStringLiteral("simulation_topology_shape")},
                                       {QStringLiteral("study"), study}})
                                    .toObject();
      if (shape.value(QStringLiteral("solved")).toBool()) {
        showTopologyShape(study, shape, 0);
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation topology shape not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  const QStringList warnings = voxelWarnings(topology, simulate::unitsFor(lengthUnit()));
  // The lightest shape (mitcad#6645): how the search ended and its numbers.
  const QJsonObject lightest = lightestOf(topology);
  if (!lightest.isEmpty()) {
    reportLightest(study, lightest, shareOf(topology), warnings);
    return true;
  }
  QString said = tr("%1: the optimization %2. %3. Make Body turns the shape into a body.")
                     .arg(study, topologyEnd(topology), checkLine(topology));
  for (const QString& line : warnings) {
    said += QLatin1Char(' ') + line;
  }
  // Not a success either when the iterations ended before the design settled
  // (mitcad#6645).
  const QString notSettled = notSettledLine(topology);
  if (!notSettled.isEmpty()) {
    said += QLatin1Char(' ') + notSettled;
  }
  showStatus(said, !warnings.isEmpty() || !notSettled.isEmpty()           ? NoticeLevel::Warning
                   : str(topology, "status") == QStringLiteral("stopped") ? NoticeLevel::Information
                                                                          : NoticeLevel::Success);
  return true;
}

} // namespace mitcad
