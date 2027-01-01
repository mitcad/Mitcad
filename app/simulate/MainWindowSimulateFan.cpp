// SPDX-License-Identifier: MIT
// Fan studies in the Simulate workspace (mitcad#8138,
// app/command-notes/simulate-fan.md): Fan Operating Point (the rotation speed
// and the air; the fan as MitCad reads it off the bodies; the axis, the
// direction and the gap where the reading must be set right) and Fan Results
// (the best point, the curves over the flow and the standing thrust). Both
// show in the view where the air enters and which way the rotor turns. The
// rows are those of the other studies of a rotor (RotorPanels.hpp); what every
// flow study shares is in FlowStudyPanels.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "FlowStudyPanels.hpp"
#include "RotorPanels.hpp"
#include "SimulationResults.hpp"
#include "SimulationUnits.hpp"

#include <cmath>
#include <cstddef>
#include <exception>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kFan = QStringLiteral("fan");
const QString kRotationSpeed = QStringLiteral("rotation_speed");
const QString kHeight = QStringLiteral("height");
const QString kTemperature = QStringLiteral("temperature");
const QString kReverse = QStringLiteral("reverse");
const QString kGap = QStringLiteral("gap");
// The panel's state: the fan as last read, and why there is none.
const QString kFound = QStringLiteral("found_fan");
const QString kProblem = QStringLiteral("fan_problem");
// The word of the log's lines.
const QString kLogged = QStringLiteral("Fan");

QString plainNumber(double value) { return QString::number(value, 'g', 12); }

QString fanValue(const QJsonObject& from, const char* key, const char* unit, const simulate::Units& units) {
  const QString name = QString::fromLatin1(key);
  return simulate::flowText(name, from.value(name).toDouble(), QString::fromUtf8(unit), units, kFan);
}

bool isBlower(const QJsonObject& fan) { return str(fan, "fan_type") == QLatin1String("radial"); }

QString rotationText(const QJsonObject& fan) {
  return str(fan, "rotation") == QLatin1String("clockwise")
             ? MainWindow::tr("Turns clockwise seen from behind, looking to where the air comes from.")
             : MainWindow::tr("Turns counterclockwise seen from behind, looking to where the air comes from.");
}

// What the bodies were read as, in rows.
NoteTable fanTable(const QJsonObject& fan, const simulate::Units& units) {
  NoteTable table;
  const auto row = [&table](const QString& name, const QString& value) {
    NoteTable::Line line;
    line.name = name;
    line.cells = {value};
    table.lines.push_back(line);
  };
  const bool blower = isBlower(fan);
  row(MainWindow::tr("Type"), blower ? MainWindow::tr("Blower") : MainWindow::tr("Axial fan"));
  row(MainWindow::tr("Blades"), QString::number(fan.value(QStringLiteral("blades")).toInt()));
  row(MainWindow::tr("Diameter"), fanValue(fan, "diameter", "mm", units));
  row(blower ? MainWindow::tr("Gap at the inlet") : MainWindow::tr("Tip gap"), fanValue(fan, "gap", "mm", units));
  if (blower) {
    const QJsonObject wheel = fan.value(QStringLiteral("radial")).toObject();
    const QJsonObject outlet = wheel.value(QStringLiteral("outlet")).toObject();
    row(MainWindow::tr("Blade angle at the inlet"),
        fanValue(wheel.value(QStringLiteral("inlet")).toObject(), "angle", "°", units));
    row(MainWindow::tr("Blade angle at the outlet"), fanValue(outlet, "angle", "°", units));
    row(MainWindow::tr("Width at the outlet"), fanValue(outlet, "width", "mm", units));
    const QJsonObject spiral = wheel.value(QStringLiteral("spiral")).toObject();
    row(MainWindow::tr("Spiral's smallest section"),
        spiral.isEmpty() ? QStringLiteral("–") : fanValue(spiral, "throat_area", "mm²", units));
    return table;
  }
  const QJsonObject rotor = fan.value(QStringLiteral("axial")).toObject();
  const QJsonArray stations = rotor.value(QStringLiteral("stations")).toArray();
  row(MainWindow::tr("Blade angle at the hub"), fanValue(stations.first().toObject(), "angle", "°", units));
  row(MainWindow::tr("Blade angle at the tip"), fanValue(stations.last().toObject(), "angle", "°", units));
  row(MainWindow::tr("Outlet's free area"), fanValue(rotor, "outlet_area", "mm²", units));
  const QJsonObject vanes = rotor.value(QStringLiteral("vanes")).toObject();
  const int count = vanes.value(QStringLiteral("count")).toInt();
  row(MainWindow::tr("Vanes or struts"),
      count == 0 ? QStringLiteral("–")
      : vanes.value(QStringLiteral("behind")).toBool() ? MainWindow::tr("%1 behind the rotor").arg(count)
                                                       : MainWindow::tr("%1 before the rotor").arg(count));
  return table;
}

// The air's way in and the direction of rotation, just before the fan, where
// its housing hides neither.
void addAir(simulate::FlowScene& scene, const QJsonObject& fan, const QString& air, const QString& rotation) {
  const simulate::FlowPoint3 way = simulate::flowPoint(fan.value(QStringLiteral("air_direction")));
  const simulate::FlowPoint3 entry = simulate::flowPoint(fan.value(QStringLiteral("entry")));
  const double diameter = fan.value(QStringLiteral("diameter")).toDouble();
  // Square to the axis: the design's axis it leans to least, less its part
  // along it.
  simulate::FlowPoint3 out{};
  const std::size_t least = std::abs(way[0]) <= std::abs(way[1]) && std::abs(way[0]) <= std::abs(way[2]) ? 0
                            : std::abs(way[1]) <= std::abs(way[2])                                        ? 1
                                                                                                          : 2;
  out[least] = 1.0;
  out = simulate::moved(out, way, -simulate::along(out, way));
  const double size = std::sqrt(simulate::along(out, out));
  if (!(size > 0.0)) {
    return;
  }
  const simulate::FlowPoint3 before = simulate::moved(entry, way, -0.02 * diameter);
  const QJsonObject rotor{{QStringLiteral("wind_direction"), fan.value(QStringLiteral("air_direction"))},
                          {QStringLiteral("axis"), QJsonObject{{QStringLiteral("origin"), fan.value(QStringLiteral("entry"))}}},
                          {QStringLiteral("diameter"), diameter},
                          {QStringLiteral("rotation"), fan.value(QStringLiteral("rotation"))}};
  simulate::addWind(scene, rotor, {simulate::moved(before, out, 0.5 * diameter / size)}, air, rotation);
}

QString speedText(double rotation, const simulate::Units& units) {
  return simulate::flowText(kRotationSpeed, rotation, QStringLiteral("rpm"), units);
}

} // namespace

void MainWindow::registerSimulateFanCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kFan;
  kind.resultsCommand = QStringLiteral("simulate.fan_results");
  kind.settingsCommand = QStringLiteral("simulate.fan_point");
  kind.show = [this](const QString& study, const QJsonObject&) { return showFanResults(study); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const QJsonObject best = answer.value(QStringLiteral("best")).toObject();
    const QString flow = fanValue(best, "flow", "m³/h", units);
    const QString pressure = fanValue(best, "pressure", "Pa", units);
    const QString power = fanValue(best, "shaft_power", "W", units);
    qInfo().noquote() << QStringLiteral("Fan solved: %1 flow %2, pressure %3, power %4").arg(study, flow, pressure, power);
    showStatus(tr("%1 solved: best flow %2, pressure %3, shaft power %4.").arg(study, flow, pressure, power),
               NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);

  simulate::FlowResults results;
  results.kind = kFan;
  results.id = QStringLiteral("simulate.fan_results");
  results.name = tr("Fan Results");
  results.tooltip = tr("Shows the fan's best flow, pressure, power and thrust, and draws its curves");
  results.keywords = {QStringLiteral("fan"),      QStringLiteral("blower"), QStringLiteral("ducted fan"),
                      QStringLiteral("pressure"), QStringLiteral("flow"),   QStringLiteral("efficiency"),
                      QStringLiteral("thrust")};
  results.lines = [](const QJsonObject& answer, const simulate::Units&) {
    QStringList lines;
    if (answer.value(QStringLiteral("solved")).toBool()) {
      const QJsonObject fan = answer.value(kFan).toObject();
      lines << rotationText(fan);
      for (const QJsonValue& note : fan.value(QStringLiteral("notes")).toArray()) {
        lines << modelMessage(note.toString());
      }
    }
    return lines;
  };
  m_registry->add(flowResultsCommand(results));
  m_registry->add(fanPointCommand());
}

QString MainWindow::showFanResults(const QString& study) {
  const QJsonObject results =
      flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
  if (!results.value(QStringLiteral("solved")).toBool()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  simulate::ResultsMesh mesh;
  mesh.study = study;
  mesh.quantity = QStringLiteral("air");
  mesh.rigid = true;
  mesh.current = results.value(QStringLiteral("current")).toBool();
  const QJsonObject fan = results.value(kFan).toObject();
  const QString flow = fanValue(results.value(QStringLiteral("best")).toObject(), "flow", "m³/h", units);
  mesh.scene.title = tr("Air at the best flow");
  mesh.scene.legend = {rotationText(fan)};
  addAir(mesh.scene, fan, tr("Air %1").arg(flow), speedText(results.value(kRotationSpeed).toDouble(), units));
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Operating Point

void MainWindow::readFan(CommandState& state, const QJsonObject& set) {
  const QString study = simulationStudy();
  QJsonObject request = set;
  request.insert(QStringLiteral("query"), QStringLiteral("simulation_fan"));
  request.insert(QStringLiteral("study"), study);
  QJsonObject found;
  QJsonObject problem;
  try {
    found = queryObject(request).value(kFan).toObject();
  } catch (const std::exception& e) {
    problem.insert(QStringLiteral("text"), errorText(e));
  }
  state.setObject(kFound, found);
  state.setObject(kProblem, problem);
  qInfo().noquote() << (found.isEmpty()
                            ? QStringLiteral("Fan of %1 not read: %2").arg(study, logname::text(str(problem, "text")))
                            : QStringLiteral("Fan of %1: %2, %3 blades, %4")
                                  .arg(study, str(found, "fan_type"))
                                  .arg(found.value(QStringLiteral("blades")).toInt())
                                  .arg(str(found, "rotation")));
}

CommandDef MainWindow::fanPointCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.fan_point");
  def.name = tr("Fan Operating Point");
  def.icon = QStringLiteral("simulate-fan");
  def.tooltip = tr("Sets the fan's rotation speed and the air, and shows the fan as it is read");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("fan"),        QStringLiteral("blower"),
                  QStringLiteral("ducted fan"), QStringLiteral("rpm"),        QStringLiteral("rotation speed"),
                  QStringLiteral("tip gap"),    QStringLiteral("ventilator")};
  const simulate::RotorUnits units = [this] { return simulate::unitsFor(lengthUnit()); };
  // What is set right about the reading, as the panel has it.
  const auto setRight = [](const CommandState& state) {
    QJsonObject set;
    if (state.checked(kReverse)) {
      set.insert(kReverse, true);
    }
    if (std::isfinite(state.value(kGap))) {
      set.insert(kGap, state.value(kGap));
    }
    return set;
  };
  const auto readAgain = [this, setRight](CommandState& state, const CommandContext&) {
    QJsonObject set = setRight(state);
    if (const QJsonObject axis = rotorAxis(state); !axis.isEmpty()) {
      set.insert(QStringLiteral("axis"), axis);
    }
    readFan(state, {{kFan, set}});
  };
  def.inputs = {simulate::rotationSpeedInput(tr("How fast the rotor turns")).withKeyboardFirst()};
  for (const InputDef& input : simulate::rotorAirInputs(units)) {
    def.inputs.push_back(input);
  }
  def.inputs.push_back(noteInput(
                           kFan,
                           [units](const CommandState& state) {
                             InputNote note;
                             const QJsonObject found = state.object(kFound);
                             if (found.isEmpty()) {
                               note.notice = str(state.object(kProblem), "text");
                               note.noticeLevel = NoticeLevel::Error;
                               return note;
                             }
                             note.table = fanTable(found, units());
                             note.text = rotationText(found);
                             QStringList notes;
                             for (const QJsonValue& value : found.value(QStringLiteral("notes")).toArray()) {
                               notes << modelMessage(value.toString());
                             }
                             note.notice = notes.join(QLatin1Char('\n'));
                             note.noticeLevel = NoticeLevel::Warning;
                             return note;
                           },
                           nullptr)
                           .withHeading(tr("Fan as read")));
  def.inputs.push_back(simulate::axisFromInput().withHeading(tr("Set right")).withOnChange(readAgain));
  def.inputs.push_back(simulate::axisPickInput().withOnChange(readAgain));
  def.inputs.push_back(simulate::rotorReverseInput().withOnChange(readAgain));
  def.inputs.push_back(
      valueInput(kGap, tr("Gap"), ValueKind::Length, QString())
          .withAuto([units](const CommandState& state, const CommandContext&) {
            const QJsonObject found = state.object(kFound);
            return found.isEmpty() ? QString() : fanValue(found, "gap", "mm", units());
          })
          .withOnCommit(readAgain)
          .withTooltip(tr("Around an axial rotor's tips, or at the inlet of a blower's wheel; empty: read off the housing")));

  def.init = [this, units](CommandState& state, const CommandContext&) {
    const QJsonObject point = m_snapshot.simulationStudy(simulationStudy()).value(kFan).toObject();
    const auto put = [&](const QString& id, double start, const QString& unit) {
      state.setText(id, plainNumber(simulate::toShown(point.value(id).toDouble(start), simulate::flowUnit(unit, units()))));
    };
    state.setText(kRotationSpeed, plainNumber(point.value(kRotationSpeed).toDouble()));
    put(kHeight, 0.0, QStringLiteral("m"));
    put(kTemperature, 15.0, QStringLiteral("°C"));
    state.setChecked(kReverse, point.value(kReverse).toBool());
    if (const QJsonValue gap = point.value(kGap); gap.isDouble()) {
      state.setText(kGap, plainNumber(gap.toDouble()) + QStringLiteral(" mm"));
    }
    simulate::putAxis(state, point.value(QStringLiteral("axis")).toObject());
    readFan(state);
  };
  def.modelChanged = readAgain;
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (!(state.value(kRotationSpeed) > 0.0)) {
      return Built::failure(tr("Set how fast the rotor turns."), kRotationSpeed);
    }
    if (simulate::axisMissing(state)) {
      return Built::asking(tr("Pick the axis the rotor turns about."), QStringLiteral("axis"));
    }
    return Built::of(QJsonObject{{kRotationSpeed, state.value(kRotationSpeed)}, {kFan, state.object(kFound)}});
  };
  def.acceptPreview = [this, units](const QJsonObject& asked) {
    simulate::ResultsMesh mesh;
    if (const QJsonObject fan = asked.value(kFan).toObject(); !fan.isEmpty()) {
      mesh.study = simulationStudy();
      mesh.quantity = QStringLiteral("air");
      mesh.rigid = true;
      mesh.scene.title = tr("Air and rotation");
      mesh.scene.legend = {rotationText(fan)};
      addAir(mesh.scene, fan, tr("Air"), speedText(asked.value(kRotationSpeed).toDouble(), units()));
    }
    showFlowSetting(mesh);
    return QString();
  };
  def.accept = [this, units, setRight](const CommandState& state, const CommandContext&) {
    const auto model = [&](const QString& id, double start, const QString& unit) {
      const double value = state.value(id);
      return std::isfinite(value) ? simulate::toModel(value, simulate::flowUnit(unit, units())) : start;
    };
    QJsonObject point = setRight(state);
    point.insert(kRotationSpeed, state.value(kRotationSpeed));
    point.insert(kHeight, model(kHeight, 0.0, QStringLiteral("m")));
    point.insert(kTemperature, model(kTemperature, 15.0, QStringLiteral("°C")));
    return acceptRotorPoint(state, kLogged, kFan, point, QStringLiteral("simulation_fan"));
  };
  return def;
}

} // namespace mitcad
