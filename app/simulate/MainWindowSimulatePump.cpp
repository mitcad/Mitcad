// SPDX-License-Identifier: MIT
// Pump studies in the Simulate workspace (mitcad#6075, app/COMMANDS.md "The
// Simulate workspace: pump studies"): Pump Operating Point (the rotation
// speed, the liquid, the wear ring's gap, the walls' roughness and, when it
// is known, the casing's throat area; the impeller as MitCad reads it off
// the bodies) and Pump Results (the best point, its curves, and in the view
// two arrows at one blade: how the liquid meets it at the inlet and leaves
// it at the outlet, each beside the blade's own direction). What every flow
// study shares is in FlowStudyPanels.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "FlowStudyPanels.hpp"
#include "SimulationResults.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kPump = QStringLiteral("pump");

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kPumpChoices[] = {QT_TRANSLATE_NOOP("Choice", "Water"),
                                                     QT_TRANSLATE_NOOP("Choice", "Other Liquid")};

QString plainNumber(double value) { return QString::number(value, 'g', 12); }

using Vector = simulate::FlowPoint3;

Vector vectorOf(const QJsonValue& value) {
  const QJsonArray at = value.toArray();
  return {at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble()};
}

double dot(const Vector& a, const Vector& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

// a · sa + b · sb.
Vector mix(const Vector& a, double sa, const Vector& b, double sb) {
  return {a[0] * sa + b[0] * sb, a[1] * sa + b[1] * sb, a[2] * sa + b[2] * sb};
}

// The unit vector; {0, 0, 0} for one without a length.
Vector unit(const Vector& a) {
  const double length = std::sqrt(dot(a, a));
  return length > 1e-12 ? mix(a, 1.0 / length, a, 0.0) : Vector{0.0, 0.0, 0.0};
}

// The blade's own direction at an edge, the way the liquid runs along it:
// `blade_angle` from the circumference in the plane of the circumference
// (the blade's speed, absolute less relative) and the liquid's way through
// the impeller across it.
Vector bladeWay(const QJsonObject& edge) {
  const Vector relative = vectorOf(edge.value(QStringLiteral("relative")));
  const Vector around = unit(mix(vectorOf(edge.value(QStringLiteral("absolute"))), 1.0, relative, -1.0));
  const double back = dot(relative, around);
  const Vector through = unit(mix(relative, 1.0, around, -back));
  const double angle = edge.value(QStringLiteral("blade_angle")).toDouble() * 3.14159265358979323846 / 180.0;
  return mix(around, back < 0.0 ? -std::cos(angle) : std::cos(angle), through, std::sin(angle));
}

QString suctionRotationText(const QString& rotation) {
  return rotation == QLatin1String("clockwise") ? MainWindow::tr("Turns clockwise seen from the suction side.")
         : rotation == QLatin1String("counterclockwise")
             ? MainWindow::tr("Turns counterclockwise seen from the suction side.")
             : MainWindow::tr("The blades stand too straight to tell which way it turns.");
}

} // namespace

void MainWindow::registerSimulatePumpCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kPump;
  kind.resultsCommand = QStringLiteral("simulate.pump_results");
  kind.settingsCommand = QStringLiteral("simulate.pump_point");
  kind.show = [this](const QString& study, const QJsonObject&) { return showPumpResults(study); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const QJsonObject best = answer.value(QStringLiteral("best")).toObject();
    const auto text = [&best, &units](const char* key, const char* modelUnit) {
      const QString name = QString::fromLatin1(key);
      return simulate::flowText(name, best.value(name).toDouble(), QString::fromUtf8(modelUnit), units, kPump);
    };
    const QString flow = text("flow", "m³/h");
    const QString head = text("head", "m");
    const QString power = text("shaft_power", "W");
    qInfo().noquote() << QStringLiteral("Pump solved: %1 flow %2, head %3, power %4").arg(study, flow, head, power);
    showStatus(tr("%1 solved: best flow %2, head %3, shaft power %4.").arg(study, flow, head, power),
               NoticeLevel::Success);
    return true;
  };
  addFlowStudyKind(kind);

  simulate::FlowResults results;
  results.kind = kPump;
  results.id = QStringLiteral("simulate.pump_results");
  results.name = tr("Pump Results");
  results.tooltip = tr("Shows the pump's best flow, head, power and suction head, and draws its curves");
  results.keywords = {QStringLiteral("pump"), QStringLiteral("impeller"), QStringLiteral("head"),
                      QStringLiteral("flow"), QStringLiteral("NPSH"), QStringLiteral("efficiency")};
  results.lines = [](const QJsonObject& answer, const simulate::Units& units) {
    QStringList lines;
    if (!answer.value(QStringLiteral("solved")).toBool()) {
      return lines;
    }
    const QJsonObject casing = answer.value(QStringLiteral("casing")).toObject();
    const QString area = simulate::flowText(QStringLiteral("throat_area"),
                                            casing.value(QStringLiteral("throat_area")).toDouble(),
                                            QStringLiteral("mm²"), units, kPump);
    lines << (str(casing, "from") == QLatin1String("given")
                  ? tr("Casing: its throat area %1, as given.").arg(area)
                  : tr("Casing: one that suits the impeller, throat area %1.").arg(area));
    for (const QJsonValue& note :
         answer.value(QStringLiteral("impeller")).toObject().value(QStringLiteral("notes")).toArray()) {
      lines << modelMessage(note.toString());
    }
    return lines;
  };
  m_registry->add(flowResultsCommand(results));
  m_registry->add(pumpPointCommand());
}

QString MainWindow::showPumpResults(const QString& study) {
  const QJsonObject results =
      flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
  if (!results.value(QStringLiteral("solved")).toBool()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  const QJsonObject inlet = results.value(QStringLiteral("inlet")).toObject();
  const QJsonObject outlet = results.value(QStringLiteral("outlet")).toObject();
  const auto speed = [](const QJsonObject& edge) { return edge.value(QStringLiteral("relative_speed")).toDouble(); };
  const double most = std::max(speed(inlet), speed(outlet));
  const double extent = results.value(QStringLiteral("impeller"))
                            .toObject()
                            .value(QStringLiteral("outlet"))
                            .toObject()
                            .value(QStringLiteral("diameter"))
                            .toDouble();
  const auto angle = [&units](const QJsonObject& edge, const char* key) {
    const QString name = QString::fromLatin1(key);
    return simulate::flowText(name, edge.value(name).toDouble(), QStringLiteral("°"), units);
  };
  simulate::ResultsMesh mesh;
  mesh.study = study;
  mesh.quantity = QStringLiteral("blade_flow");
  mesh.rigid = true;
  mesh.current = results.value(QStringLiteral("current")).toBool();
  mesh.scene.title = tr("Liquid relative to a blade");
  // At the inlet the arrow ends on the blade's edge, at the outlet it starts
  // there; the blade's own direction lies dashed beside each.
  const auto add = [&](const QJsonObject& edge, bool arrives, const QString& caption, const QString& row) {
    const double length = simulate::arrowLength(speed(edge), most, extent);
    if (!(length > 0.0)) {
      return;
    }
    const Vector at = vectorOf(edge.value(QStringLiteral("at")));
    const Vector way = unit(vectorOf(edge.value(QStringLiteral("relative"))));
    const Vector beyond = mix(at, 1.0, way, arrives ? -length : length);
    simulate::FlowArrow flow;
    flow.from = arrives ? beyond : at;
    flow.to = arrives ? at : beyond;
    flow.caption = caption;
    flow.captionAtTail = arrives; // its head is on the blade
    mesh.scene.arrows.push_back(flow);
    simulate::FlowArrow blade;
    blade.from = at;
    blade.to = mix(at, 1.0, bladeWay(edge), arrives ? -length : length);
    blade.reference = true;
    mesh.scene.arrows.push_back(blade);
    mesh.scene.legend << row;
  };
  const auto speedText = [&](const QJsonObject& edge) {
    return simulate::flowText(QStringLiteral("relative_speed"), speed(edge), QStringLiteral("m/s"), units);
  };
  add(inlet, true, tr("Inlet %1").arg(angle(inlet, "relative_angle")),
      tr("Inlet: %1 at %2, the blade at %3")
          .arg(speedText(inlet), angle(inlet, "relative_angle"), angle(inlet, "blade_angle")));
  add(outlet, false, tr("Outlet %1").arg(angle(outlet, "relative_angle")),
      tr("Outlet: %1 at %2, the blade at %3")
          .arg(speedText(outlet), angle(outlet, "relative_angle"), angle(outlet, "blade_angle")));
  if (mesh.empty()) {
    return tr("%1's results say nothing of the liquid at the blades.").arg(study);
  }
  mesh.scene.legend << tr("Dashed: the blade's own direction");
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Operating Point

CommandDef MainWindow::pumpPointCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.pump_point");
  def.name = tr("Pump Operating Point");
  def.icon = QStringLiteral("simulate-pump");
  def.tooltip = tr("Sets the impeller's speed and liquid, and shows the impeller as it is read");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("pump"), QStringLiteral("impeller"),
                  QStringLiteral("rpm"), QStringLiteral("rotation speed"), QStringLiteral("liquid"),
                  QStringLiteral("viscosity"), QStringLiteral("casing")};
  const auto unitLabel = [this](const QString& text, const QString& modelUnit) {
    return [this, text, modelUnit](const CommandState&) {
      return tr("%1 (%2)").arg(text, simulate::flowUnit(modelUnit, simulate::unitsFor(lengthUnit())).name);
    };
  };
  // Its text as Repeat takes it to another design (mitcad#7325).
  const auto kept = [this](const QString& unit) {
    return simulate::keptIn(
        [this, unit](const CommandState&) { return simulate::flowUnit(unit, simulate::unitsFor(lengthUnit())); });
  };
  const auto water = [](const CommandState& state) {
    return state.choice(QStringLiteral("liquid")) != QLatin1String("other");
  };
  const auto other = [water](const CommandState& state) { return !water(state); };
  def.inputs = {
      valueInput(QStringLiteral("rotation_speed"), tr("Rotation Speed (rpm)"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withKeyboardFirst()
          .withTooltip(tr("How fast the impeller turns")),
      choiceInput(QStringLiteral("liquid"), tr("Liquid"),
                  {{QStringLiteral("water"), QStringLiteral("Water")},
                   {QStringLiteral("other"), QStringLiteral("Other Liquid")}},
                  QStringLiteral("water"))
          .withTooltip(tr("Water at a temperature, or a liquid by its density and viscosity")),
      valueInput(QStringLiteral("temperature"), tr("Temperature (°C)"), ValueKind::Unitless, QStringLiteral("20"))
          .withVisible(water)
          .withLabel(unitLabel(tr("Temperature"), QStringLiteral("°C")))
          .withKept(kept(QStringLiteral("°C")))
          .withTooltip(tr("The water's temperature")),
      valueInput(QStringLiteral("density"), tr("Density (g/cm³)"), ValueKind::Unitless, QStringLiteral("0.88"))
          .withVisible(other)
          .withStepMinimum(0.0, true)
          .withTooltip(tr("The liquid's density")),
      valueInput(QStringLiteral("viscosity"), tr("Viscosity (mm²/s)"), ValueKind::Unitless, QStringLiteral("10"))
          .withVisible(other)
          .withStepMinimum(0.0, true)
          .withTooltip(tr("The liquid's kinematic viscosity, at most 255\u00a0mm²/s")),
      valueInput(QStringLiteral("ring_gap"), tr("Ring Gap"), ValueKind::Length, QStringLiteral("0.25 mm"))
          .withExactDefault()
          .withHeading(tr("Pump"))
          .withTooltip(tr("The gap of the wear ring at the suction opening, where liquid leaks back")),
      valueInput(QStringLiteral("roughness"), tr("Roughness"), ValueKind::Length, QStringLiteral("0.05 mm"))
          .withExactDefault()
          .withTooltip(tr("The walls' equivalent sand roughness: smooth 0.05\u00a0mm, painted casting 0.1\u00a0mm, raw cast iron 0.25\u00a0mm")),
      valueInput(QStringLiteral("throat_area"), tr("Throat Area (mm²)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return tr("suits the impeller"); })
          .withLabel(unitLabel(tr("Throat Area"), QStringLiteral("mm²")))
          .withKept(kept(QStringLiteral("mm²")))
          .withTooltip(tr("The casing's smallest section, where its volute ends; empty: a casing that suits the impeller")),
      noteInput(QStringLiteral("impeller"),
                [this](const CommandState& state) {
                  InputNote note;
                  const QJsonObject found = state.object(QStringLiteral("impeller"));
                  if (found.isEmpty()) {
                    note.notice = str(state.object(QStringLiteral("impeller_problem")), "text");
                    note.noticeLevel = NoticeLevel::Error;
                    return note;
                  }
                  const simulate::Units units = simulate::unitsFor(lengthUnit());
                  const QJsonObject inlet = found.value(QStringLiteral("inlet")).toObject();
                  const QJsonObject outlet = found.value(QStringLiteral("outlet")).toObject();
                  const auto text = [&units](const QJsonObject& of, const char* key, const char* modelUnit) {
                    const QString name = QString::fromLatin1(key);
                    return simulate::flowText(name, of.value(name).toDouble(), QString::fromUtf8(modelUnit), units);
                  };
                  const auto row = [&note](const QString& name, const QString& atInlet, const QString& atOutlet) {
                    NoteTable::Line line;
                    line.name = name;
                    line.cells = {atInlet, atOutlet};
                    note.table.lines.push_back(line);
                  };
                  note.table.columns = {tr("Inlet"), tr("Outlet")};
                  row(tr("Diameter"), text(inlet, "diameter", "mm"), text(outlet, "diameter", "mm"));
                  row(tr("Width"), text(inlet, "width", "mm"), text(outlet, "width", "mm"));
                  row(tr("Blade angle"), text(inlet, "angle", "°"), text(outlet, "angle", "°"));
                  row(tr("Blade thickness"), text(inlet, "thickness", "mm"), text(outlet, "thickness", "mm"));
                  const QString blades = tr("%n blade(s)", nullptr, found.value(QStringLiteral("blades")).toInt());
                  note.text = (str(found, "shroud") == QLatin1String("closed")
                                   ? tr("%1, with a shroud. Suction opening %2, wear ring %3.")
                                   : tr("%1, without a shroud. Suction opening %2, wear ring %3."))
                                  .arg(blades, text(found, "eye_diameter", "mm"), text(found, "ring_diameter", "mm")) +
                              QLatin1Char('\n') + suctionRotationText(str(found, "rotation"));
                  QStringList notes;
                  for (const QJsonValue& value : found.value(QStringLiteral("notes")).toArray()) {
                    notes << modelMessage(value.toString());
                  }
                  note.notice = notes.join(QLatin1Char('\n'));
                  note.noticeLevel = NoticeLevel::Warning;
                  return note;
                },
                nullptr)
          .withHeading(tr("Impeller as read")),
      simulate::axisFromInput().withHeading(tr("Set right")),
      simulate::axisPickInput(),
  };
  // The impeller as the study's bodies give it now.
  const auto readImpeller = [this](CommandState& state) {
    const QString study = simulationStudy();
    QJsonObject found;
    QJsonObject problem;
    try {
      found = queryObject(
                  {{QStringLiteral("query"), QStringLiteral("simulation_impeller")}, {QStringLiteral("study"), study}})
                  .value(QStringLiteral("impeller"))
                  .toObject();
    } catch (const std::exception& e) {
      problem.insert(QStringLiteral("text"), errorText(e));
    }
    state.setObject(QStringLiteral("impeller"), found);
    state.setObject(QStringLiteral("impeller_problem"), problem);
    qInfo().noquote() << (found.isEmpty()
                              ? QStringLiteral("Pump impeller of %1 not read: %2").arg(study, logname::text(str(problem, "text")))
                              : QStringLiteral("Pump impeller of %1: %2 blades, %3, %4 shroud")
                                    .arg(study)
                                    .arg(found.value(QStringLiteral("blades")).toInt())
                                    .arg(str(found, "rotation"), str(found, "shroud")));
  };
  def.init = [this, readImpeller](CommandState& state, const CommandContext&) {
    const QJsonObject point = m_snapshot.simulationStudy(simulationStudy()).value(kPump).toObject();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto shown = [&units](double value, const QString& modelUnit) {
      return plainNumber(simulate::toShown(value, simulate::flowUnit(modelUnit, units)));
    };
    state.setText(QStringLiteral("rotation_speed"),
                  plainNumber(point.value(QStringLiteral("rotation_speed")).toDouble()));
    const QJsonObject liquid = point.value(QStringLiteral("liquid")).toObject();
    const bool otherLiquid = str(liquid, "type") == QLatin1String("other");
    state.setChoice(QStringLiteral("liquid"), otherLiquid ? QStringLiteral("other") : QStringLiteral("water"));
    if (otherLiquid) {
      state.setText(QStringLiteral("density"), plainNumber(liquid.value(QStringLiteral("density")).toDouble()));
      state.setText(QStringLiteral("viscosity"), plainNumber(liquid.value(QStringLiteral("viscosity")).toDouble()));
    }
    state.setText(QStringLiteral("temperature"),
                  shown(liquid.value(QStringLiteral("temperature")).toDouble(20.0), QStringLiteral("°C")));
    state.setText(QStringLiteral("ring_gap"),
                  plainNumber(point.value(QStringLiteral("ring_gap")).toDouble(0.25)) + QStringLiteral(" mm"));
    state.setText(QStringLiteral("roughness"),
                  plainNumber(point.value(QStringLiteral("roughness")).toDouble(0.05)) + QStringLiteral(" mm"));
    if (point.value(QStringLiteral("throat_area")).isDouble()) {
      state.setText(QStringLiteral("throat_area"),
                    shown(point.value(QStringLiteral("throat_area")).toDouble(), QStringLiteral("mm²")));
    }
    simulate::putAxis(state, point.value(QStringLiteral("axis")).toObject());
    readImpeller(state);
  };
  def.modelChanged = [readImpeller](CommandState& state, const CommandContext&) { readImpeller(state); };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (!(state.value(QStringLiteral("rotation_speed")) > 0.0)) {
      return Built::failure(tr("Set how fast the impeller turns."), QStringLiteral("rotation_speed"));
    }
    if (simulate::axisMissing(state)) {
      return Built::asking(tr("Pick the axis the impeller turns about."), QStringLiteral("axis"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, water](const CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const auto model = [&state, &units](const char* key, const QString& modelUnit) {
      return simulate::toModel(state.value(QString::fromLatin1(key)), simulate::flowUnit(modelUnit, units));
    };
    const QJsonObject liquid =
        water(state) ? QJsonObject{{QStringLiteral("type"), QStringLiteral("water")},
                                   {QStringLiteral("temperature"), model("temperature", QStringLiteral("°C"))}}
                     : QJsonObject{{QStringLiteral("type"), QStringLiteral("other")},
                                   {QStringLiteral("density"), state.value(QStringLiteral("density"))},
                                   {QStringLiteral("viscosity"), state.value(QStringLiteral("viscosity"))}};
    QJsonObject point{{QStringLiteral("rotation_speed"), state.value(QStringLiteral("rotation_speed"))},
                      {QStringLiteral("liquid"), liquid},
                      {QStringLiteral("ring_gap"), state.value(QStringLiteral("ring_gap"))},
                      {QStringLiteral("roughness"), state.value(QStringLiteral("roughness"))}};
    if (std::isfinite(state.value(QStringLiteral("throat_area")))) {
      point.insert(QStringLiteral("throat_area"), model("throat_area", QStringLiteral("mm²")));
    }
    if (simulate::axisPicked(state)) {
      const Selection& items = state.items(QStringLiteral("axis"));
      const QJsonObject axis = items.isEmpty() ? state.object(QStringLiteral("kept_axis")) : itemAxis(items.first());
      if (axis.isEmpty()) {
        showHint(tr("Pick a cylindrical face, an axis or a circular edge for the axis."));
        return false;
      }
      point.insert(QStringLiteral("axis"), axis);
    }
    if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                          {QStringLiteral("name"), study},
                          {kPump, point}})) {
      qInfo().noquote() << QStringLiteral("Pump operating point refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Pump operating point of %1: %2")
                             .arg(study, QString::fromUtf8(compactJson(point)));
    // An impeller that cannot be read with what was set right is said at once.
    try {
      static_cast<void>(queryObject(
          {{QStringLiteral("query"), QStringLiteral("simulation_impeller")}, {QStringLiteral("study"), study}}));
      solveFlowStudyAgain(study);
    } catch (const std::exception& e) {
      showStatus(errorText(e), NoticeLevel::Error);
    }
    return true;
  };
  return def;
}

} // namespace mitcad
