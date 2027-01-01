// SPDX-License-Identifier: MIT
// Airflow studies in the Simulate workspace (mitcad#6076; app/COMMANDS.md
// "The Simulate workspace: External Flow"; core/model-api/src/reference/simulation.md
// "Simulation: airflow"), on the flow studies' shared base
// (FlowStudyPanels.hpp):
//
// - Incoming Flow: where the fluid goes to (along an axis, onto a picked face, along a
//   picked axis or edge, or Custom), its speed, the fluid, the ground and the
//   detail, with what a solve will take under it; its OK runs
//   edit_simulation_study with the study's `airflow` part. An arrow with the
//   speed shows the flow in the view, here and while the study is the tab's.
// - External Flow Results: the bodies by pressure with plain streamlines, or the
//   streamlines by the flow's speed with plain bodies, one legend; vortices, a
//   section through the flow, probes in it, dots moving with it; the lines'
//   thickness, opacity and arrowheads, and charts of the pressure around the
//   section and of the result along a picked path (mitcad#8145,
//   app/command-notes/simulate-airflow-curves.md).
// - A solve shows the flow as it develops, after a second or two and then
//   about every five seconds, its travel and time left in the status line;
//   Cancel Solve keeps what there is.
#include "../MainWindow.hpp"
#include "../OcctViewer.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "AirflowCurves.hpp"
#include "AirflowResults.hpp"
#include "FlowStudy.hpp"
#include "FlowStudyPanels.hpp"
#include "SimulationGlyphs.hpp"
#include "SimulationPreferences.hpp"
#include "SimulationResults.hpp"
#include "ColorBands.hpp"
#include "KeptInUnit.hpp"
#include "PickedProbes.hpp"
#include "SimulationUnits.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kAirflow = QStringLiteral("airflow");
// The Direction choices that are no axis of the design.
const QString kPicked = QStringLiteral("picked");
const QString kCustom = QStringLiteral("custom");
// The Detail choice of a study whose cells have a size of their own (set by
// a command or an agent): kept until another detail is chosen.
const QString kOwnCells = QStringLiteral("cells");

const QString kPressure = QStringLiteral("pressure");
const QString kAirSpeed = QStringLiteral("air_speed");
const QString kResultsPanel = QStringLiteral("simulate.airflow_results");

// The streamlines drawn unless the panel says otherwise, and the most of
// them while the flow develops (each picture is traced anew).
constexpr int kLines = 40;
constexpr int kLiveLines = 40;
// The least time between two looks for a new picture of a running solve (ms),
// before its first picture and after it, and how many times the last look's
// own time: the window stays quick.
constexpr qint64 kFirstLookAfter = 1000;
constexpr qint64 kLookAfter = 2000;
constexpr qint64 kLookShare = 10;
// How often it is asked whether the dots' next picture is due (ms).
constexpr int kDotTick = 10;

// The choices' labels, given in English to the panels, which translate them
// in the "Choice" context.
[[maybe_unused]] const char* const kAirflowChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "+X"),        QT_TRANSLATE_NOOP("Choice", "−X"),
    QT_TRANSLATE_NOOP("Choice", "+Y"),        QT_TRANSLATE_NOOP("Choice", "−Y"),
    QT_TRANSLATE_NOOP("Choice", "+Z"),        QT_TRANSLATE_NOOP("Choice", "−Z"),
    QT_TRANSLATE_NOOP("Choice", "Face or axis"), QT_TRANSLATE_NOOP("Choice", "Custom"),
    QT_TRANSLATE_NOOP("Choice", "Air"),       QT_TRANSLATE_NOOP("Choice", "Water"),
    QT_TRANSLATE_NOOP("Choice", "Quick"),     QT_TRANSLATE_NOOP("Choice", "Normal"),
    QT_TRANSLATE_NOOP("Choice", "Fine"),      QT_TRANSLATE_NOOP("Choice", "Own cell size"),
    QT_TRANSLATE_NOOP("Choice", "Pressure"),  QT_TRANSLATE_NOOP("Choice", "Flow speed"),
    QT_TRANSLATE_NOOP("Choice", "Automatic"), QT_TRANSLATE_NOOP("Choice", "Fixed"),
    QT_TRANSLATE_NOOP("Choice", "X"),         QT_TRANSLATE_NOOP("Choice", "Y"),
    QT_TRANSLATE_NOOP("Choice", "Z")};

QString airNumber(double value) { return QString::number(value, 'g', 12); }

double airValue(const CommandState& state, const QString& id, double fallback) {
  const double value = state.value(id);
  return std::isfinite(value) ? value : fallback;
}

bool isChoice(const CommandState& state, const char* id, const QString& choice) {
  return state.choice(QString::fromLatin1(id)) == choice;
}

bool isOwnFluid(const CommandState& state) { return isChoice(state, "fluid", kCustom); }
bool isAirSpeed(const CommandState& state) { return isChoice(state, "quantity", kAirSpeed); }

// The legend's unit of the flow's speed, or of its pressure.
simulate::QuantityUnit legendOf(bool speed, const simulate::Units& units) {
  return simulate::flowUnit(speed ? QStringLiteral("m/s") : QStringLiteral("Pa"), units, kAirflow);
}

// The probes of the Results panel: the study's kept ones unless Clear Probes
// is on, then those picked in the panel.
QJsonArray airProbes(const CommandState& state) {
  const QJsonObject probes = state.object(QStringLiteral("probes"));
  QJsonArray out =
      state.checked(QStringLiteral("clear_probes")) ? QJsonArray() : probes.value(QStringLiteral("kept")).toArray();
  for (const QJsonValue& picked : probes.value(QStringLiteral("picked")).toArray()) {
    out.append(picked);
  }
  return out;
}

// A new probe's name: P1, P2, … the first no kept or picked one has.
QString nextAirProbe(const QJsonObject& probes) {
  QStringList taken;
  for (const char* list : {"kept", "picked"}) {
    for (const QJsonValue& probe : probes.value(QLatin1String(list)).toArray()) {
      taken << str(probe.toObject(), "name");
    }
  }
  int n = 1;
  while (taken.contains(QStringLiteral("P%1").arg(n))) {
    ++n;
  }
  return QStringLiteral("P%1").arg(n);
}

} // namespace

void MainWindow::registerSimulateAirflowCommands() {
  simulate::FlowStudyKind kind;
  kind.kind = kAirflow;
  kind.resultsCommand = kResultsPanel;
  kind.settingsCommand = QStringLiteral("simulate.wind");
  kind.show = [this](const QString& study, const QJsonObject& display) { return showAirflow(study, display); };
  kind.solving = [this](const QString& study, const QJsonObject& progress) { return airflowSolving(study, progress); };
  kind.solved = [this](const QString& study, const QJsonObject& answer) { return airflowSolved(study, answer); };
  addFlowStudyKind(kind);
  m_registry->add(airflowWindCommand());
  m_registry->add(airflowResultsCommand());
}

// ---------------------------------------------------------------------------
// Incoming Flow

QJsonArray MainWindow::airflowPickedDirection(const SelectionItem& item, bool reversed) const {
  const QString text = item.name.isEmpty() ? item.owner : item.owner + QLatin1Char('/') + item.name;
  QJsonObject measured;
  try {
    measured = queryObject({{QStringLiteral("query"), QStringLiteral("measure")}, {QStringLiteral("a"), text}})
                   .value(QStringLiteral("a"))
                   .toObject();
  } catch (const std::exception&) {
    return QJsonArray();
  }
  // Onto a flat face, against its normal; else along the axis.
  const QJsonArray normal =
      measured.value(QStringLiteral("plane")).toObject().value(QStringLiteral("normal")).toArray();
  const bool face = normal.size() == 3;
  QJsonArray along = face ? normal : itemAxis(item).value(QStringLiteral("direction")).toArray();
  if (along.size() != 3) {
    return QJsonArray();
  }
  gp_Vec vector(along.at(0).toDouble(), along.at(1).toDouble(), along.at(2).toDouble());
  // A body of a component: as its occurrence turns it in the design.
  const auto placement = m_placements.constFind(item.occurrence);
  if (!item.occurrence.isEmpty() && placement != m_placements.constEnd()) {
    vector.Transform(placement.value());
  }
  if (face != reversed) {
    vector.Reverse();
  }
  // + 0.0 turns -0.0 into 0.0.
  return QJsonArray{vector.X() + 0.0, vector.Y() + 0.0, vector.Z() + 0.0};
}

QJsonObject MainWindow::airflowWindOf(const CommandState& state, QString* why, QString* input) const {
  const auto refuse = [why, input](const QString& text, const char* id) {
    *why = text;
    *input = QString::fromLatin1(id);
    return QJsonObject();
  };
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  QJsonObject wind;
  const QString direction = state.choice(QStringLiteral("direction"));
  QJsonArray vector;
  if (direction == kPicked) {
    const Selection& picked = state.items(QStringLiteral("along"));
    vector = picked.isEmpty() ? QJsonArray()
                              : airflowPickedDirection(picked.first(), state.checked(QStringLiteral("reverse")));
    if (!simulate::windUnit(vector)) {
      return refuse(tr("The picked geometry has no direction: pick a flat or a cylindrical face, a straight or a "
                       "circular edge, or an axis."),
                    "along");
    }
  } else if (direction == kCustom) {
    vector = QJsonArray{airValue(state, QStringLiteral("dx"), 0.0), airValue(state, QStringLiteral("dy"), 0.0),
                        airValue(state, QStringLiteral("dz"), 0.0)};
    if (!simulate::windUnit(vector)) {
      return refuse(tr("The flow needs a direction: give at least one component."), "dx");
    }
  } else {
    vector = simulate::windVector(direction);
  }
  wind.insert(QStringLiteral("direction"), vector);
  const double speed = simulate::toModel(airValue(state, QStringLiteral("speed"), 0.0),
                                         simulate::flowUnit(QStringLiteral("m/s"), units, kAirflow));
  if (!(speed > 0.0)) {
    return refuse(tr("The speed must be above 0."), "speed");
  }
  wind.insert(QStringLiteral("speed"), speed);
  const QString fluid = state.choice(QStringLiteral("fluid"));
  if (fluid == kCustom) {
    const double density = airValue(state, QStringLiteral("density"), 0.0);
    const double viscosity = airValue(state, QStringLiteral("viscosity"), 0.0);
    if (!(density > 0.0)) {
      return refuse(tr("The density must be above 0."), "density");
    }
    if (!(viscosity > 0.0)) {
      return refuse(tr("The viscosity must be above 0."), "viscosity");
    }
    wind.insert(QStringLiteral("fluid"),
                QJsonObject{{QStringLiteral("density"), density}, {QStringLiteral("viscosity"), viscosity}});
  } else {
    wind.insert(QStringLiteral("fluid"), fluid);
    wind.insert(QStringLiteral("temperature"),
                simulate::toModel(airValue(state, QStringLiteral("temperature"),
                                           simulate::toShown(15.0, units.temperature)),
                                  units.temperature));
    if (fluid == QStringLiteral("air")) {
      wind.insert(QStringLiteral("height"),
                  simulate::toModel(airValue(state, QStringLiteral("height"), 0.0),
                                    simulate::flowUnit(QStringLiteral("m"), units, kAirflow)));
    }
  }
  if (state.checked(QStringLiteral("ground"))) {
    const double gap = airValue(state, QStringLiteral("gap"), 0.0);
    if (!(gap > 0.0)) {
      return refuse(tr("The gap to the ground must be above 0."), "gap");
    }
    wind.insert(QStringLiteral("ground"), gap);
  }
  const QString detail = state.choice(QStringLiteral("detail"));
  if (detail == kOwnCells) {
    const QJsonValue size =
        state.object(QStringLiteral("study")).value(kAirflow).toObject().value(QStringLiteral("cell_size"));
    wind.insert(QStringLiteral("cell_size"), size);
  } else {
    wind.insert(QStringLiteral("detail"), detail);
  }
  return wind;
}

CommandDef MainWindow::airflowWindCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.wind");
  def.name = tr("Incoming Flow");
  def.icon = QStringLiteral("simulate-wind");
  def.tooltip = tr("Sets the flow toward the bodies and how finely it is solved");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("airflow"), QStringLiteral("wind tunnel"),
                  QStringLiteral("air"),        QStringLiteral("speed"),   QStringLiteral("drag"),
                  QStringLiteral("fluid"),      QStringLiteral("water"),   QStringLiteral("cfd"),
                  QStringLiteral("wind"),       QStringLiteral("external flow")};
  const auto custom = [](const CommandState& state) { return isChoice(state, "direction", kCustom); };
  const auto picked = [](const CommandState& state) { return isChoice(state, "direction", kPicked); };
  const auto unitLabel = [this](const QString& text, const char* unit) {
    return [this, text, unit = QString::fromUtf8(unit)](const CommandState&) {
      return tr("%1 (%2)").arg(text, simulate::flowUnit(unit, simulate::unitsFor(lengthUnit()), kAirflow).name);
    };
  };
  // Its text as Repeat takes it to another design (mitcad#7325).
  const auto kept = [this](const char* unit) {
    return simulate::keptIn([this, unit = QString::fromUtf8(unit)](const CommandState&) {
      return simulate::flowUnit(unit, simulate::unitsFor(lengthUnit()), kAirflow);
    });
  };
  const auto component = [custom](const char* id, const QString& label, const QString& value) {
    return valueInput(QString::fromLatin1(id), label, ValueKind::Unitless, value)
        .withVisible(custom)
        .withTooltip(tr("A component of the direction; its length does not matter"));
  };
  def.inputs = {
      choiceInput(QStringLiteral("direction"), tr("Direction"),
                  {{QStringLiteral("x"), QStringLiteral("+X")},
                   {QStringLiteral("-x"), QStringLiteral("−X")},
                   {QStringLiteral("y"), QStringLiteral("+Y")},
                   {QStringLiteral("-y"), QStringLiteral("−Y")},
                   {QStringLiteral("z"), QStringLiteral("+Z")},
                   {QStringLiteral("-z"), QStringLiteral("−Z")},
                   {kPicked, QStringLiteral("Face or axis")},
                   {kCustom, QStringLiteral("Custom")}},
                  QStringLiteral("x"))
          .withTooltip(tr("Where the flow goes to; the arrow in the view shows it")),
      selectionInput(QStringLiteral("along"), tr("Along"), SelectKind::Face | SelectKind::Edge | SelectKind::Axis, 1, 1)
          .withVisible(picked)
          .withActiveWhenShown()
          .withTooltip(tr("A flat face the flow comes onto, or a round face, an edge or an axis it goes along")),
      flipInput(QStringLiteral("reverse"), tr("Reverse"))
          .withVisible(picked)
          .withTooltip(tr("The flow goes the other way")),
      component("dx", tr("Direction X"), QStringLiteral("1")),
      component("dy", tr("Direction Y"), QStringLiteral("0")),
      component("dz", tr("Direction Z"), QStringLiteral("0")),
      valueInput(QStringLiteral("speed"), tr("Speed (m/s)"), ValueKind::Unitless, QStringLiteral("10"))
          .withLabel(unitLabel(tr("Speed"), "m/s"))
          .withKept(kept("m/s"))
          .withTooltip(tr("How fast the fluid comes toward the bodies")),
      choiceInput(QStringLiteral("fluid"), tr("Fluid"),
                  {{QStringLiteral("air"), QStringLiteral("Air")},
                   {QStringLiteral("water"), QStringLiteral("Water")},
                   {kCustom, QStringLiteral("Custom")}},
                  QStringLiteral("air"))
          .withHeading(tr("Fluid"))
          .withTooltip(tr("What flows past the bodies: air, water, or a fluid by its density and viscosity")),
      valueInput(QStringLiteral("temperature"), tr("Temperature (°C)"), ValueKind::Unitless, QStringLiteral("15"))
          .withLabel(unitLabel(tr("Temperature"), "°C"))
          .withKept(kept("°C"))
          .withVisible([](const CommandState& state) { return !isOwnFluid(state); })
          .withTooltip(tr("The fluid's temperature where the bodies are, which sets its density and viscosity")),
      valueInput(QStringLiteral("height"), tr("Height above Sea (m)"), ValueKind::Unitless, QStringLiteral("0"))
          .withLabel(unitLabel(tr("Height above Sea"), "m"))
          .withKept(kept("m"))
          .withVisible([](const CommandState& state) { return isChoice(state, "fluid", QStringLiteral("air")); })
          .withTooltip(tr("The air is thinner higher up. Set the temperature too: it does not follow the height")),
      valueInput(QStringLiteral("density"), tr("Density (kg/m³)"), ValueKind::Unitless, QStringLiteral("1.2"))
          .withVisible(isOwnFluid)
          .withTooltip(tr("The fluid's mass per volume; water's is about 1000")),
      valueInput(QStringLiteral("viscosity"), tr("Viscosity (Pa·s)"), ValueKind::Unitless, QStringLiteral("0.000018"))
          .withVisible(isOwnFluid)
          .withTooltip(tr("The fluid's dynamic viscosity; water's is about 0.001")),
      checkInput(QStringLiteral("ground"), tr("Ground"))
          .withHeading(tr("Tunnel"))
          .withTooltip(tr("A ground under the bodies that moves with the flow, as a road under a car")),
      valueInput(QStringLiteral("gap"), tr("Gap"), ValueKind::Length, QStringLiteral("50 mm"))
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("ground")); })
          .withTooltip(tr("From the bodies' lowest point down to the ground")),
      choiceInput(QStringLiteral("detail"), tr("Detail"), {}, QStringLiteral("normal"))
          .withChoices([](const CommandState& state) {
            QVector<QPair<QString, QString>> choices = {
                {QStringLiteral("quick"), QCoreApplication::translate("Choice", "Quick")},
                {QStringLiteral("normal"), QCoreApplication::translate("Choice", "Normal")},
                {QStringLiteral("fine"), QCoreApplication::translate("Choice", "Fine")}};
            if (state.object(QStringLiteral("study")).value(kAirflow).toObject().contains(QStringLiteral("cell_size"))) {
              choices.append(qMakePair(kOwnCells, QCoreApplication::translate("Choice", "Own cell size")));
            }
            return choices;
          })
          .withRowNote([this](const CommandState&, const CommandContext&) { return m_airflowEstimate; })
          .withTooltip(tr("How many cells lie across the bodies; twice as many take sixteen times as long")),
  };
  // Along is hidden at the start: a selection made before does not fill it.
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("along")) {
      input.notPrimary = true;
    }
  }
  def.enabled = [this] { return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == kAirflow; };
  // The estimate under Detail is read by the preview, after the rows.
  def.autoTextsFollowInputs = true;
  def.init = [this](CommandState& state, const CommandContext&) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const QJsonObject wind = study.value(kAirflow).toObject();
    state.setObject(QStringLiteral("study"), study);
    m_airflowEstimate.clear();
    m_airflowWarning.clear();
    const QJsonArray direction = wind.value(QStringLiteral("direction")).toArray();
    const QString axis = simulate::windAxis(direction);
    if (!axis.isEmpty()) {
      state.setChoice(QStringLiteral("direction"), axis);
    } else if (direction.size() == 3) {
      state.setChoice(QStringLiteral("direction"), kCustom);
      const char* const parts[] = {"dx", "dy", "dz"};
      for (int k = 0; k < 3; ++k) {
        state.setText(QString::fromLatin1(parts[k]), airNumber(direction.at(k).toDouble()));
      }
    }
    state.setText(QStringLiteral("speed"),
                  airNumber(simulate::toShown(wind.value(QStringLiteral("speed")).toDouble(10.0),
                                              simulate::flowUnit(QStringLiteral("m/s"), units, kAirflow))));
    const QJsonValue fluid = wind.value(QStringLiteral("fluid"));
    if (fluid.isObject()) {
      state.setChoice(QStringLiteral("fluid"), kCustom);
      state.setText(QStringLiteral("density"), airNumber(fluid.toObject().value(QStringLiteral("density")).toDouble()));
      state.setText(QStringLiteral("viscosity"),
                    airNumber(fluid.toObject().value(QStringLiteral("viscosity")).toDouble()));
    } else {
      state.setChoice(QStringLiteral("fluid"), fluid.toString(QStringLiteral("air")));
    }
    state.setText(QStringLiteral("temperature"),
                  airNumber(simulate::toShown(wind.value(QStringLiteral("temperature")).toDouble(15.0),
                                              units.temperature)));
    state.setText(QStringLiteral("height"),
                  airNumber(simulate::toShown(wind.value(QStringLiteral("height")).toDouble(),
                                              simulate::flowUnit(QStringLiteral("m"), units, kAirflow))));
    const QJsonValue ground = wind.value(QStringLiteral("ground"));
    state.setChecked(QStringLiteral("ground"), ground.isDouble());
    if (ground.isDouble()) {
      state.setText(QStringLiteral("gap"), airNumber(ground.toDouble()) + QStringLiteral(" mm"));
    }
    state.setChoice(QStringLiteral("detail"), wind.contains(QStringLiteral("cell_size"))
                                                  ? kOwnCells
                                                  : wind.value(QStringLiteral("detail")).toString(QStringLiteral("normal")));
    qInfo().noquote() << QStringLiteral("Simulation wind panel: %1: %2")
                             .arg(str(study, "name"), QString::fromUtf8(compactJson(wind)));
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    QString why;
    QString input;
    const QJsonObject wind = airflowWindOf(state, &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), str(state.object(QStringLiteral("study")), "name")},
                                 {kAirflow, wind}});
  };
  def.acceptPreview = [this](const QJsonObject& built) {
    if (built.isEmpty()) {
      // The panel ended: the study's own flow in the view again, and its
      // results where the panel took them off.
      m_airflowEstimate.clear();
      m_airflowWarning.clear();
      followSimulationGlyphs();
      // Once the panel's own event is over: a value being typed keeps them off.
      TestSync::singleShot(0, this, [this] {
        const bool open = m_session && m_session->def().id == QStringLiteral("simulate.wind");
        if (m_airflowWindHidResults && !open) {
          m_airflowWindHidResults = false;
          m_simulationFollowed.clear();
          followSimulationResults();
        }
      });
      return QString();
    }
    const QString study = str(built, "study");
    const QJsonObject wind = built.value(kAirflow).toObject();
    // The arrow stands where the results' picture is: that goes meanwhile.
    if (!m_simulationShown.empty()) {
      m_airflowWindHidResults = true;
      clearSimulationShown();
    }
    drawSimulationGlyphs(airflowGlyphs(study, wind), false);
    // What a solve will take, and what its drag will be worth; what the
    // solver refuses is said, and the study may keep the flow all the same
    // (Check names it too).
    m_airflowEstimate.clear();
    m_airflowWarning.clear();
    try {
      const QJsonObject estimate =
          queryObject({{QStringLiteral("query"), QStringLiteral("simulation_airflow_estimate")},
                       {QStringLiteral("study"), study},
                       {QStringLiteral("gpu"), simulate::gpuAllowed()},
                       {kAirflow, wind}});
      m_airflowEstimate =
          simulate::airflowEstimateLines(estimate, simulate::unitsFor(lengthUnit())).join(QLatin1Char('\n'));
      m_airflowWarning = modelMessage(str(estimate, "warning"));
      qInfo().noquote() << QStringLiteral("Simulation wind estimate of %1: %2 cells of %3 mm, Reynolds number %4, %5")
                               .arg(study, QString::number(estimate.value(QStringLiteral("cells")).toDouble(), 'f', 0),
                                    QString::number(estimate.value(QStringLiteral("cell_size")).toDouble(), 'g', 4),
                                    QString::number(estimate.value(QStringLiteral("reynolds")).toDouble(), 'g', 4),
                                    estimate.value(QStringLiteral("checked")).toBool() ? QStringLiteral("checked")
                                                                                       : QStringLiteral("not checked"));
    } catch (const std::exception& e) {
      m_airflowWarning = errorText(e);
      qInfo().noquote() << QStringLiteral("Simulation wind estimate of %1 refused: %2")
                               .arg(study, logname::text(modelText(e)));
    }
    return QString();
  };
  def.acceptWarning = [this] { return m_airflowWarning; };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    QString why;
    QString input;
    const QJsonObject wind = airflowWindOf(state, &why, &input);
    const QString study = str(state.object(QStringLiteral("study")), "name");
    if (!why.isEmpty()) {
      showHint(why);
      return false;
    }
    if (!runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                                     {QStringLiteral("name"), study},
                                     {kAirflow, wind}})) {
      qInfo().noquote() << QStringLiteral("Simulation wind refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation wind of %1: %2").arg(study, QString::fromUtf8(compactJson(wind)));
    return true;
  };
  return def;
}

simulate::GlyphSet MainWindow::airflowGlyphs(const QString& study, const QJsonObject& wind) const {
  simulate::GlyphSet set;
  set.study = study;
  // The box of the study's bodies as the view has them.
  const QJsonArray bodies = m_snapshot.simulationStudy(study).value(QStringLiteral("bodies")).toArray();
  Bnd_Box box;
  for (const BodyDisplay& body : modelBodies()) {
    const QString uid = QString::fromStdString(body.uid);
    const QString occurrence = QString::fromStdString(body.occurrence);
    const bool listed = std::any_of(bodies.begin(), bodies.end(), [&uid, &occurrence](const QJsonValue& value) {
      return str(value.toObject(), "body") == uid && str(value.toObject(), "occurrence") == occurrence;
    });
    if (listed && body.shape) {
      BRepBndLib::Add(body.shape->occt().Moved(body.placement), box);
    }
  }
  if (box.IsVoid()) {
    return set;
  }
  simulate::AirPoint low{};
  simulate::AirPoint high{};
  box.Get(low[0], low[1], low[2], high[0], high[1], high[2]);
  const std::optional<simulate::WindArrow> arrow =
      simulate::windArrow(wind.value(QStringLiteral("direction")).toArray(), low, high);
  if (!arrow) {
    return set;
  }
  const auto point = [](const simulate::AirPoint& p) {
    return simulate::Point3{static_cast<float>(p[0]), static_cast<float>(p[1]), static_cast<float>(p[2])};
  };
  simulate::StudyGlyph blowing;
  blowing.kind = simulate::StudyGlyph::Kind::Load;
  blowing.name = QStringLiteral("Wind");
  blowing.type = QStringLiteral("wind");
  blowing.caption = simulate::flowCaption(wind, simulate::unitsFor(lengthUnit()));
  simulate::StudyGlyph::Arrow drawn;
  drawn.at = point(arrow->tip);
  drawn.direction = point(arrow->direction);
  drawn.length = static_cast<float>(arrow->length);
  blowing.arrows.push_back(drawn);
  set.glyphs.push_back(blowing);
  // The ground as a grid under the bodies: the plane the gap leaves.
  const QJsonValue gap = wind.value(QStringLiteral("ground"));
  if (gap.isDouble()) {
    simulate::StudyGlyph ground;
    ground.kind = simulate::StudyGlyph::Kind::Member;
    ground.name = QStringLiteral("Ground");
    ground.type = QStringLiteral("ground");
    const double z = low[2] - gap.toDouble();
    const double half = 1.5 * arrow->length;
    const double x = 0.5 * (low[0] + high[0]);
    const double y = 0.5 * (low[1] + high[1]);
    const double reachX = 0.5 * (high[0] - low[0]) + half;
    const double reachY = 0.5 * (high[1] - low[1]) + half;
    constexpr int kSteps = 8;
    const auto line = [&ground, &point](const simulate::AirPoint& a, const simulate::AirPoint& b) {
      for (const simulate::Point3& end : {point(a), point(b)}) {
        ground.segments.insert(ground.segments.end(), end.begin(), end.end());
      }
    };
    for (int k = 0; k <= kSteps; ++k) {
      const double share = 2.0 * k / kSteps - 1.0;
      line({x + share * reachX, y - reachY, z}, {x + share * reachX, y + reachY, z});
      line({x - reachX, y + share * reachY, z}, {x + reachX, y + share * reachY, z});
    }
    set.glyphs.push_back(ground);
  }
  return set;
}

// ---------------------------------------------------------------------------
// Results

CommandDef MainWindow::airflowResultsCommand() {
  simulate::FlowResults results;
  results.kind = kAirflow;
  results.id = kResultsPanel;
  results.name = tr("External Flow Results");
  results.tooltip = tr("Shows the pressure, the streamlines and the drag of the current external flow study");
  results.keywords = {QStringLiteral("simulation"), QStringLiteral("results"),    QStringLiteral("airflow"),
                      QStringLiteral("drag"),       QStringLiteral("lift"),       QStringLiteral("streamlines"),
                      QStringLiteral("vortices"),   QStringLiteral("pressure"),   QStringLiteral("wind tunnel"),
                      QStringLiteral("wind"),       QStringLiteral("external flow")};
  const auto lines = [](const CommandState& state) { return state.checked(QStringLiteral("streamlines")); };
  const auto vortices = [](const CommandState& state) { return state.checked(QStringLiteral("vortices")); };
  const auto section = [](const CommandState& state) { return state.checked(QStringLiteral("section")); };
  const auto fixed = [](const CommandState& state) { return isChoice(state, "range", QStringLiteral("fixed")); };
  const KeptText keptRange = simulate::keptIn([this](const CommandState& state) {
    return legendOf(isAirSpeed(state), simulate::unitsFor(lengthUnit()));
  });
  results.inputs = {
      choiceInput(QStringLiteral("quantity"), tr("Result"),
                  {{kPressure, QStringLiteral("Pressure")}, {kAirSpeed, QStringLiteral("Flow speed")}}, kPressure)
          .withOnChange([this](CommandState& state, const CommandContext&) {
            // From the other of the two: a made default range is of its own
            // size in each unit (mitcad#7325).
            const simulate::Units units = simulate::unitsFor(lengthUnit());
            simulate::followRange(state, kResultsPanel, legendOf(!isAirSpeed(state), units),
                                  legendOf(isAirSpeed(state), units));
          })
          .withTooltip(tr("Pressure colors the bodies; Flow speed colors the streamlines and the section")),
      checkInput(QStringLiteral("streamlines"), tr("Streamlines"), true)
          .withTooltip(tr("Draws the paths the fluid takes past the bodies")),
      valueInput(QStringLiteral("lines"), tr("Lines"), ValueKind::Unitless, QString::number(kLines))
          .withSlider(5.0, 200.0, 0)
          .withVisible(lines)
          .withTooltip(tr("How many streamlines start ahead of the bodies")),
      valueInput(QStringLiteral("thickness"), tr("Thickness"), ValueKind::Unitless, QStringLiteral("1.5"))
          .withSlider(0.5, 6.0, 1)
          .withVisible(lines)
          .withTooltip(tr("How wide the streamlines are drawn, in pixels")),
      valueInput(QStringLiteral("opacity"), tr("Opacity %"), ValueKind::Unitless, QStringLiteral("100"))
          .withSlider(5.0, 100.0, 0)
          .withVisible(lines)
          .withTooltip(tr("How far the streamlines cover what is behind them")),
      checkInput(QStringLiteral("arrows"), tr("Arrows"))
          .withVisible(lines)
          .withTooltip(tr("Draws arrowheads along the streamlines that point where the fluid goes")),
      checkInput(QStringLiteral("animate"), tr("Animate"))
          .withVisible(lines)
          .withTooltip(tr("Moves dots along the streamlines as fast as the fluid, slowed down alike")),
      checkInput(QStringLiteral("vortices"), tr("Vortices"))
          .withTooltip(tr("Draws surfaces around the places where the flow turns, at the solve's last moment")),
      valueInput(QStringLiteral("strength"), tr("Strength"), ValueKind::Unitless, QStringLiteral("1"))
          .withVisible(vortices)
          .withTooltip(tr("How strongly the flow turns at the surfaces; a lower value shows weaker vortices")),
      // The legend's range and bands, as the other studies' Results.
      choiceInput(QStringLiteral("range"), tr("Range"),
                  {{QStringLiteral("auto"), QStringLiteral("Automatic")},
                   {QStringLiteral("fixed"), QStringLiteral("Fixed")}},
                  QStringLiteral("auto"))
          .withTooltip(tr("The values the colors span: the results' lowest to highest, or fixed")),
      valueInput(QStringLiteral("range_min"), tr("Lowest"), ValueKind::Unitless, QStringLiteral("0"))
          .withVisible(fixed)
          .withKept(keptRange)
          .withTooltip(tr("The value of the scale's first color, in the legend's unit")),
      valueInput(QStringLiteral("range_max"), tr("Highest"), ValueKind::Unitless, QStringLiteral("100"))
          .withVisible(fixed)
          .withKept(keptRange)
          .withTooltip(tr("The value of the scale's last color, in the legend's unit")),
      valueInput(QStringLiteral("bands"), tr("Bands"), ValueKind::Unitless, QStringLiteral("0"))
          .withStepMinimum(0.0)
          .withTooltip(tr("Flat color bands; 0 for smooth colors")),
      simulationColorScaleInput(),
      checkInput(QStringLiteral("markers"), tr("Min and Max"), true)
          .withVisible([](const CommandState& state) { return !isAirSpeed(state); })
          .withTooltip(tr("Marks the places of the lowest and highest values with their values")),
      checkInput(QStringLiteral("section"), tr("Section"))
          .withTooltip(tr("Colors a plane through the flow beside the bodies")),
      choiceInput(QStringLiteral("section_axis"), tr("Across"),
                  {{QStringLiteral("x"), QStringLiteral("X")},
                   {QStringLiteral("y"), QStringLiteral("Y")},
                   {QStringLiteral("z"), QStringLiteral("Z")}},
                  QStringLiteral("y"))
          .withVisible(section)
          .withTooltip(tr("The axis the section plane stands square to")),
      valueInput(QStringLiteral("section_at"), tr("Position (%)"), ValueKind::Unitless, QStringLiteral("50"))
          .withSlider(0.0, 100.0, 0)
          .withVisible(section)
          .withTooltip(tr("Where the plane lies across the bodies along the axis")),
      // Probes in the flow: a click on a body puts one off its surface.
      selectionInput(QStringLiteral("probe"), tr("Probes"), SelectKind::Face, 0, 1)
          .withTooltip(tr("Click the bodies where the flow is to be read: each click adds a probe off the surface"))
          .withActiveWhenShown()
          .withOnPick([this](const SelectionItem& item, CommandState& state, const CommandContext&) {
            addAirflowProbe(item, state);
          })
          .withItemsText([](const Selection&, const CommandState& state, const CommandContext&) {
            return MainWindow::tr("%n probe(s)", nullptr, static_cast<int>(airProbes(state).size()));
          }),
      valueInput(QStringLiteral("probe_distance"), tr("Probe Distance"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("One cell"); })
          .withTooltip(tr("How far off the surface the next probe stands; empty: one cell of the flow")),
      checkInput(QStringLiteral("clear_probes"), tr("Clear Probes"))
          .withTooltip(tr("Takes the probes the study keeps off it"))
          .withVisible([](const CommandState& state) {
            return !state.object(QStringLiteral("probes")).value(QStringLiteral("kept")).toArray().isEmpty();
          }),
      noteInput(QStringLiteral("probe_values"),
                [](const CommandState& state) {
                  InputNote note;
                  const QJsonObject texts = state.object(QStringLiteral("probe_texts"));
                  QStringList shown;
                  for (const QJsonValue& probe : airProbes(state)) {
                    const QString text = texts.value(str(probe.toObject(), "name")).toString();
                    if (!text.isEmpty()) {
                      shown << text;
                    }
                  }
                  note.text = shown.join(QLatin1Char('\n'));
                  return note;
                },
                nullptr)
          .withVisible([](const CommandState& state) { return !airProbes(state).isEmpty(); }),
      simulate::pathInput(), // after the probes
  };
  // Drawn again with each picture of the view (autoTextsFollowInputs): they
  // read what showAirflow asked for.
  const auto chart = [](const char* id, std::function<InputNote(const CommandState&)> note) {
    InputDef input = noteInput(QString::fromLatin1(id), std::move(note), nullptr);
    input.withNoteEdit([](int, CommandState&, const CommandContext&) {}); // no button, only the drawing again
    input.autoFromModel = true;
    return input;
  };
  results.charts = {
      chart("section_curve",
            [this](const CommandState&) {
              return simulate::curveNote(simulate::airflowSectionCurve(m_airflowCurves.section), m_airflowCurves.section);
            })
          .withHeading(tr("Pressure around the section"))
          .withVisible(section),
      chart("path_curve",
            [this](const CommandState&) {
              return simulate::curveNote(
                  simulate::airflowPathCurve(m_airflowCurves.path, simulate::unitsFor(lengthUnit())),
                  m_airflowCurves.path);
            })
          .withHeading(tr("Along the path"))
          .withVisible([](const CommandState& state) { return !state.items(QStringLiteral("path")).isEmpty(); }),
  };
  results.fill = [this](CommandState& state, const QJsonObject& answer, bool opening) {
    fillAirflowResults(state, answer, opening);
  };
  results.display = [](const CommandState& state) {
    QJsonObject display{{QStringLiteral("quantity"), state.choice(QStringLiteral("quantity"))},
                        {QStringLiteral("markers"), state.checked(QStringLiteral("markers"))},
                        {QStringLiteral("probes"), airProbes(state)},
                        {QStringLiteral("thickness"), airValue(state, QStringLiteral("thickness"), 1.5)},
                        {QStringLiteral("opacity"), airValue(state, QStringLiteral("opacity"), 100.0)},
                        {QStringLiteral("arrows"), state.checked(QStringLiteral("arrows"))}};
    if (const QJsonArray path = simulate::pathItems(state.items(QStringLiteral("path"))); !path.isEmpty()) {
      display.insert(QStringLiteral("path"), path);
    }
    const bool drawn = state.checked(QStringLiteral("streamlines"));
    display.insert(QStringLiteral("lines"),
                   drawn ? std::clamp(static_cast<int>(std::lround(airValue(state, QStringLiteral("lines"), kLines))), 1,
                                      2000)
                         : 0);
    display.insert(QStringLiteral("animate"), drawn && state.checked(QStringLiteral("animate")));
    if (state.checked(QStringLiteral("vortices"))) {
      const double strength = airValue(state, QStringLiteral("strength"), 1.0);
      display.insert(QStringLiteral("strength"), strength > 0.0 ? strength : 1.0);
    }
    if (state.checked(QStringLiteral("section"))) {
      display.insert(
          QStringLiteral("section"),
          QJsonObject{{QStringLiteral("normal"), simulate::windVector(state.choice(QStringLiteral("section_axis")))},
                      {QStringLiteral("share"),
                       std::clamp(airValue(state, QStringLiteral("section_at"), 50.0), 0.0, 100.0) / 100.0}});
    }
    const double low = airValue(state, QStringLiteral("range_min"), 0.0);
    const double high = airValue(state, QStringLiteral("range_max"), 0.0);
    display.insert(QStringLiteral("view"),
                   QJsonObject{{QStringLiteral("fixed"),
                                isChoice(state, "range", QStringLiteral("fixed")) && high > low},
                               {QStringLiteral("min"), low},
                               {QStringLiteral("max"), high},
                               {QStringLiteral("bands"), simulate::bandsOf(state)}});
    return display;
  };
  results.lines = [](const QJsonObject& answer, const simulate::Units& units) {
    // How the solve ended, and while it runs its drag so far (the numbers
    // above are a finished solve's). That a drag is not checked and what
    // every such study leaves out are the shared warnings and limits.
    const QJsonObject airflow = answer.value(kAirflow).toObject();
    QStringList said;
    if (str(airflow, "ended") == QStringLiteral("running")) {
      said << MainWindow::tr("Drag so far: %1")
                  .arg(simulate::flowText(QStringLiteral("drag"), airflow.value(QStringLiteral("drag")).toDouble(),
                                          QStringLiteral("N"), units, kAirflow));
    }
    said << simulate::airflowEndText(airflow);
    return said;
  };
  CommandDef def = flowResultsCommand(results);
  def.autoTextsFollowInputs = true; // the charts
  // Vortices asked for and none drawn: a steady flow turns gently, so that
  // the usual strength can be more than any of its vortices has.
  def.acceptWarning = [this] {
    const std::shared_ptr<const simulate::AirflowPicture>& picture = m_simulationShown.airflow;
    return picture && picture->vortices.empty() &&
                   airflowDisplay(simulationStudy()).contains(QStringLiteral("strength"))
               ? tr("No vortex is this strong. Lower the Strength to see weaker ones.")
               : QString();
  };
  // OK also keeps the probes picked or cleared with the study: one undo step
  // that leaves the results current.
  def.accept = [this, shared = def.accept](const CommandState& state, const CommandContext& context) {
    const QJsonObject probes = state.object(QStringLiteral("probes"));
    const bool cleared = state.checked(QStringLiteral("clear_probes")) &&
                         !probes.value(QStringLiteral("kept")).toArray().isEmpty();
    if (cleared || !probes.value(QStringLiteral("picked")).toArray().isEmpty()) {
      const QString study = simulationStudy();
      const QJsonArray kept = airProbes(state);
      const simulate::ResultsMesh shown = m_simulationShown;
      if (!runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                                       {QStringLiteral("name"), study},
                                       {QStringLiteral("probes"), kept}})) {
        qInfo().noquote() << QStringLiteral("Simulation probes refused: %1").arg(logname::text(m_lastError));
        return false;
      }
      qInfo().noquote() << QStringLiteral("Simulation probes of %1: %2 kept").arg(study).arg(kept.size());
      // The design's refresh may have cleared the picture.
      if (m_simulationShown.empty()) {
        setSimulationShown(shown);
      }
    }
    return shared ? shared(state, context) : true;
  };
  return def;
}

// What the study showed last in the session: its Results panel's choices.
QJsonObject MainWindow::airflowDisplay(const QString& study) const {
  return m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject();
}

void MainWindow::fillAirflowResults(CommandState& state, const QJsonObject& answer, bool opening) {
  const QString study = simulationStudy();
  const QJsonArray kept = m_snapshot.simulationStudy(study).value(QStringLiteral("probes")).toArray();
  QJsonObject probes = state.object(QStringLiteral("probes"));
  if (opening) {
    probes.insert(QStringLiteral("picked"), QJsonArray());
  } else if (probes.value(QStringLiteral("kept")).toArray() != kept) {
    // The study keeps others now (this panel's OK, Undo): a picked one it
    // keeps is not listed twice, and none is cleared.
    QStringList names;
    for (const QJsonValue& probe : kept) {
      names << str(probe.toObject(), "name");
    }
    QJsonArray picked;
    for (const QJsonValue& probe : probes.value(QStringLiteral("picked")).toArray()) {
      if (!names.contains(str(probe.toObject(), "name"))) {
        picked.append(probe);
      }
    }
    probes.insert(QStringLiteral("picked"), picked);
    state.setChecked(QStringLiteral("clear_probes"), false);
  }
  probes.insert(QStringLiteral("kept"), kept);
  state.setObject(QStringLiteral("probes"), probes);
  // What the probes read now.
  QJsonObject texts;
  for (const char* list : {"kept", "picked"}) {
    for (const QJsonValue& value : probes.value(QLatin1String(list)).toArray()) {
      const QJsonObject probe = value.toObject();
      const QString name = str(probe, "name");
      texts.insert(name, airflowProbeText(study, name, probe.value(QStringLiteral("at")).toArray()));
    }
  }
  state.setObject(QStringLiteral("probe_texts"), texts);
  if (!opening) {
    return;
  }
  m_airflowCurves = AirflowCurveAnswers(); // until this study's picture asked for its own
  // What the study showed last in the session.
  const QJsonObject last = airflowDisplay(study);
  if (last.contains(QStringLiteral("quantity"))) {
    const bool speedBefore = isAirSpeed(state);
    state.setChoice(QStringLiteral("quantity"), str(last, "quantity"));
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    simulate::followRange(state, kResultsPanel, legendOf(speedBefore, units), legendOf(isAirSpeed(state), units));
    const int lines = last.value(QStringLiteral("lines")).toInt(kLines);
    state.setChecked(QStringLiteral("streamlines"), lines > 0);
    if (lines > 0) {
      state.setText(QStringLiteral("lines"), QString::number(lines));
    }
    state.setChecked(QStringLiteral("animate"), last.value(QStringLiteral("animate")).toBool());
    state.setText(QStringLiteral("thickness"), airNumber(last.value(QStringLiteral("thickness")).toDouble(1.5)));
    state.setText(QStringLiteral("opacity"), airNumber(last.value(QStringLiteral("opacity")).toDouble(100.0)));
    state.setChecked(QStringLiteral("arrows"), last.value(QStringLiteral("arrows")).toBool());
    state.setItems(QStringLiteral("path"), simulate::pathPicks(last.value(QStringLiteral("path")).toArray()));
    state.setChecked(QStringLiteral("markers"), last.value(QStringLiteral("markers")).toBool(true));
    state.setChecked(QStringLiteral("vortices"), last.contains(QStringLiteral("strength")));
    if (last.contains(QStringLiteral("strength"))) {
      state.setText(QStringLiteral("strength"), airNumber(last.value(QStringLiteral("strength")).toDouble(1.0)));
    }
    const QJsonObject section = last.value(QStringLiteral("section")).toObject();
    state.setChecked(QStringLiteral("section"), !section.isEmpty());
    if (!section.isEmpty()) {
      const QString axis = simulate::windAxis(section.value(QStringLiteral("normal")).toArray());
      state.setChoice(QStringLiteral("section_axis"), axis.isEmpty() ? QStringLiteral("y") : axis);
      state.setText(QStringLiteral("section_at"),
                    airNumber(100.0 * section.value(QStringLiteral("share")).toDouble(0.5)));
    }
    const QJsonObject view = last.value(QStringLiteral("view")).toObject();
    if (view.value(QStringLiteral("fixed")).toBool()) {
      state.setChoice(QStringLiteral("range"), QStringLiteral("fixed"));
      state.setText(QStringLiteral("range_min"), airNumber(view.value(QStringLiteral("min")).toDouble()));
      state.setText(QStringLiteral("range_max"), airNumber(view.value(QStringLiteral("max")).toDouble()));
    }
    state.setText(QStringLiteral("bands"), QString::number(view.value(QStringLiteral("bands")).toInt()));
  }
  qInfo().noquote() << simulate::airflowLog(study, answer.value(kAirflow).toObject());
}

QString MainWindow::airflowProbeText(const QString& study, const QString& name, const QJsonArray& at) const {
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  QJsonObject probe;
  try {
    probe = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                         {QStringLiteral("study"), study},
                         {QStringLiteral("at"), at}})
                .value(QStringLiteral("probe"))
                .toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation probe %1 not read: %2").arg(name, logname::text(modelText(e)));
  }
  return simulate::airProbeText(name, probe, simulate::flowUnit(QStringLiteral("m/s"), units, kAirflow),
                                simulate::flowUnit(QStringLiteral("Pa"), units, kAirflow));
}

void MainWindow::addAirflowProbe(const SelectionItem& item, CommandState& state) {
  const QJsonArray hit = simulationProbeAt(item);
  if (hit.size() != 3) {
    return;
  }
  const QString study = simulationStudy();
  // One cell off the surface unless the panel says how far: the nearest
  // place the flow has a value of its own.
  double distance = state.value(QStringLiteral("probe_distance"));
  if (state.text(QStringLiteral("probe_distance")).trimmed().isEmpty() || !(distance >= 0.0)) {
    distance = state.object(QStringLiteral("results"))
                   .value(kAirflow)
                   .toObject()
                   .value(QStringLiteral("cell_size"))
                   .toDouble();
  }
  const simulate::AirPoint surface{hit.at(0).toDouble(), hit.at(1).toDouble(), hit.at(2).toDouble()};
  const simulate::AirPoint off =
      m_simulationShown.study == study
          ? simulate::probeOffSurface(surface, distance, m_simulationShown.points, m_simulationShown.triangles,
                                      m_simulationShown.triangleCount() - m_simulationShown.cutTriangles)
          : surface;
  const QJsonArray at{off[0], off[1], off[2]};
  QJsonObject probes = state.object(QStringLiteral("probes"));
  const QString name = nextAirProbe(probes);
  QJsonArray picked = probes.value(QStringLiteral("picked")).toArray();
  picked.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("at"), at}});
  probes.insert(QStringLiteral("picked"), picked);
  state.setObject(QStringLiteral("probes"), probes);
  QJsonObject texts = state.object(QStringLiteral("probe_texts"));
  const QString text = airflowProbeText(study, name, at);
  texts.insert(name, text);
  state.setObject(QStringLiteral("probe_texts"), texts);
  qInfo().noquote() << QStringLiteral("Simulation air probe picked: %1").arg(simulate::loggedText(text));
}

MainWindow::AirflowCurveAnswers MainWindow::airflowCurveAnswers(const QString& study,
                                                                const QJsonObject& display) const {
  const QString moment =
      display.value(QStringLiteral("live")).toBool() ? QStringLiteral("last") : QStringLiteral("mean");
  const auto asked = [this, &study, &moment](const char* name, QJsonObject query) {
    query.insert(QStringLiteral("query"), QString::fromLatin1(name));
    query.insert(QStringLiteral("study"), study);
    query.insert(QStringLiteral("moment"), moment);
    try {
      return queryObject(query);
    } catch (const std::exception& e) {
      qInfo().noquote() << QStringLiteral("Simulation curve %1 refused: %2")
                               .arg(QString::fromLatin1(name), logname::text(modelText(e)));
      return QJsonObject{{QStringLiteral("refused"), errorText(e)}};
    }
  };
  AirflowCurveAnswers answers;
  if (const QJsonValue section = display.value(QStringLiteral("section")); section.isObject()) {
    answers.section = asked("simulation_section_curve", {{QStringLiteral("section"), section}});
  }
  if (const QJsonArray path = display.value(QStringLiteral("path")).toArray(); !path.isEmpty()) {
    answers.path = asked("simulation_path_curve",
                         {{QStringLiteral("path"), path},
                          {QStringLiteral("quantity"),
                           str(display, "quantity") == kAirSpeed ? kAirSpeed : kPressure}});
  }
  return answers;
}

QString MainWindow::showAirflow(const QString& study, const QJsonObject& display) {
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  const bool speeds = str(display, "quantity") == kAirSpeed;
  const bool live = display.value(QStringLiteral("live")).toBool();
  const QString moment = live ? QStringLiteral("last") : QStringLiteral("mean");
  const int count = display.contains(QStringLiteral("lines")) ? display.value(QStringLiteral("lines")).toInt() : kLines;
  QJsonObject answer;
  QJsonObject lines;
  QJsonObject vortices;
  try {
    QJsonObject field{{QStringLiteral("query"), QStringLiteral("simulation_field")},
                      {QStringLiteral("study"), study},
                      {QStringLiteral("quantity"), speeds ? kAirSpeed : kPressure},
                      {QStringLiteral("moment"), moment},
                      {QStringLiteral("probes"),
                       display.contains(QStringLiteral("probes"))
                           ? display.value(QStringLiteral("probes")).toArray()
                           : m_snapshot.simulationStudy(study).value(QStringLiteral("probes")).toArray()}};
    if (display.contains(QStringLiteral("section"))) {
      field.insert(QStringLiteral("section"), display.value(QStringLiteral("section")));
    }
    answer = queryObject(field);
    if (count > 0) {
      lines = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_flow_lines")},
                           {QStringLiteral("study"), study},
                           {QStringLiteral("count"), live ? std::min(count, kLiveLines) : count},
                           {QStringLiteral("moment"), moment}});
    }
    if (display.contains(QStringLiteral("strength"))) {
      vortices = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_vortices")},
                              {QStringLiteral("study"), study},
                              {QStringLiteral("strength"), display.value(QStringLiteral("strength"))}});
    }
  } catch (const std::exception& e) {
    return errorText(e);
  }
  simulate::ResultsMesh mesh = simulate::ResultsMesh::of(answer);
  if (mesh.empty()) {
    return tr("%1 has no results yet: solve it first.").arg(study);
  }
  auto picture = std::make_shared<simulate::AirflowPicture>();
  picture->lines = simulate::airflowLines(lines);
  picture->vortices = simulate::airflowVortices(vortices);
  picture->colored = speeds;
  picture->animate = display.value(QStringLiteral("animate")).toBool() && !picture->lines.empty();
  picture->dotStep = simulate::airflowDotStep(picture->lines);
  const simulate::QuantityUnit unit = simulate::flowUnit(mesh.unit, units, kAirflow);
  // The bodies' vertices, before a section's.
  int bodies = mesh.vertices();
  for (std::size_t i = mesh.triangles.size() - static_cast<std::size_t>(mesh.cutTriangles) * 3;
       i < mesh.triangles.size(); ++i) {
    bodies = std::min(bodies, mesh.triangles[i]);
  }
  if (speeds) {
    // The colors go to the lines, the vortices and a section, and the bodies
    // are plain; with none of them the bodies keep the colors.
    std::vector<float> beside(mesh.values.begin() + bodies, mesh.values.end());
    beside.insert(beside.end(), picture->vortices.values.begin(), picture->vortices.values.end());
    if (const std::optional<simulate::AirflowRange> range = simulate::airflowSpeeds(picture->lines, beside)) {
      mesh.plainVertices = bodies;
      mesh.min = range->low;
      mesh.max = range->high;
    }
    // The lowest and highest places are the surface's, not the lines'.
    mesh.markers.clear();
  }
  // The flow it was solved with: the study's, while the results are of it. The
  // glyphs' arrow is hidden while results are shown.
  if (mesh.current) {
    const QJsonObject wind = m_snapshot.simulationStudy(study).value(kAirflow).toObject();
    simulate::AirPoint low{};
    simulate::AirPoint high{};
    for (std::size_t i = 0; i + 2 < mesh.points.size(); i += 3) {
      if (i >= 3 * static_cast<std::size_t>(bodies)) {
        break; // a section's points
      }
      for (std::size_t axis = 0; axis < 3; ++axis) {
        const double at = static_cast<double>(mesh.points[i + axis]);
        low[axis] = i == 0 ? at : std::min(low[axis], at);
        high[axis] = i == 0 ? at : std::max(high[axis], at);
      }
    }
    if (const std::optional<simulate::WindArrow> arrow =
            simulate::windArrow(wind.value(QStringLiteral("direction")).toArray(), low, high)) {
      simulate::FlowArrow drawn;
      drawn.to = arrow->tip;
      for (std::size_t axis = 0; axis < 3; ++axis) {
        drawn.from[axis] = arrow->tip[axis] - arrow->direction[axis] * arrow->length;
      }
      drawn.caption = simulate::flowCaption(wind, units);
      drawn.captionAtTail = true;
      mesh.scene.arrows.push_back(drawn);
    }
  }
  // In the design's units.
  for (float& value : mesh.values) {
    value = static_cast<float>(simulate::toShown(static_cast<double>(value), unit));
  }
  for (float& value : picture->vortices.values) {
    value = static_cast<float>(simulate::toShown(static_cast<double>(value), unit));
  }
  for (simulate::ResultsProbe& probe : mesh.probes) {
    probe.value = simulate::toShown(probe.value, unit);
  }
  mesh.min = simulate::toShown(mesh.min, unit);
  mesh.max = simulate::toShown(mesh.max, unit);
  mesh.unit = unit.name;
  mesh.scene.lines = simulate::airflowSceneLines(picture->lines, speeds ? &unit : nullptr);
  mesh.scene.look = simulate::airflowLineLook(display);
  m_airflowCurves = airflowCurveAnswers(study, display);
  simulate::markPath(mesh.scene, m_airflowCurves.path);
  mesh.airflow = std::move(picture);
  mesh.rigid = true;
  mesh.showMarkers = display.value(QStringLiteral("markers")).toBool(true);
  const QJsonObject view = display.value(QStringLiteral("view")).toObject();
  mesh.fixedRange = view.value(QStringLiteral("fixed")).toBool();
  mesh.rangeMin = view.value(QStringLiteral("min")).toDouble();
  mesh.rangeMax = view.value(QStringLiteral("max")).toDouble();
  mesh.bands = view.value(QStringLiteral("bands")).toInt();
  mesh.colorScale = simulate::colorScaleOf(str(display, "colors")); // mitcad#6725
  const QString name = speeds ? tr("Flow speed") : tr("Pressure over the still fluid's");
  mesh.title = live ? tr("%1, the flow so far").arg(name) : name;
  m_simulationCurrent = mesh.current;
  setSimulationShown(mesh);
  return QString();
}

void MainWindow::followAirflowDots() {
  const bool moving = m_simulationShown.airflow && m_simulationShown.airflow->animate &&
                      m_simulationShown.airflow->dotStep > 0.0;
  if (!moving) {
    if (m_airflowDotTimer != nullptr) {
      m_airflowDotTimer->stop();
    }
    return;
  }
  if (m_airflowDotTimer == nullptr) {
    m_airflowDotTimer = new QTimer(this);
    m_airflowDotTimer->setInterval(kDotTick);
    // Shown: the frame with the dots is on the window.
    connect(m_viewer, &QOpenGLWidget::frameSwapped, this, [this] {
      if (m_airflowDotWaiting) {
        m_airflowDotWaiting = false;
        m_airflowDotDrawn = m_airflowDotShown.elapsed();
      }
    });
    connect(m_airflowDotTimer, &QTimer::timeout, this, [this] {
      const std::shared_ptr<const simulate::AirflowPicture>& picture = m_simulationShown.airflow;
      if (!picture || !picture->animate) {
        m_airflowDotTimer->stop();
        return;
      }
      // Not before the last picture was shown and stayed a while: a frame that
      // takes long to draw leaves the window time for the user's input
      // (mitcad#6867). A hidden window shows none, and its dots stand.
      if (m_airflowDotWaiting || (m_airflowDotShown.isValid() &&
                                  m_airflowDotShown.elapsed() < simulate::airflowDotPause(m_airflowDotDrawn))) {
        return;
      }
      const qint64 since = m_airflowDotShown.isValid() ? m_airflowDotShown.elapsed() : 0;
      m_airflowDotShown.start();
      m_airflowDotPhase = std::fmod(m_airflowDotPhase + simulate::airflowDotAdvance(since), 1.0);
      const std::vector<float> dots = simulate::airflowDots(picture->lines, picture->dotStep, m_airflowDotPhase);
      m_airflowDotWaiting = !dots.empty();
      m_viewer->setAirflowDots(dots);
    });
  }
  // A new picture took the dots away: they come back at once.
  m_airflowDotShown.invalidate();
  m_airflowDotWaiting = false;
  if (!m_airflowDotTimer->isActive()) {
    m_airflowDotTimer->start();
  }
}

// ---------------------------------------------------------------------------
// The flow while it is solved, and its end

void MainWindow::beginAirflowSolve(const QString& study) {
  if (str(m_snapshot.simulationStudy(study), "kind") != kAirflow) {
    return;
  }
  // The flow is shown as it develops, so the results' switch goes on (Hide
  // Results turns it off again, for this solve too). As the solve starts,
  // not with its first progress: results from the cache end before any
  // (mitcad#6554).
  m_airflowSolve = AirflowSolve();
  m_airflowSolve.study = study;
  m_airflowSolve.looked.start();
  if (!m_simulationResultsOn) {
    m_simulationResultsOn = true;
    qInfo().noquote() << QStringLiteral("Simulation results switch: on by the airflow's Solve");
  }
}

bool MainWindow::airflowSolving(const QString& study, const QJsonObject& progress) {
  const QJsonObject airflow = progress.value(kAirflow).toObject();
  const QString text = simulate::airflowSolvingText(study, airflow, simulate::unitsFor(lengthUnit()));
  if (text.isEmpty()) {
    return false;
  }
  // With Cancel beside it, or "Canceling …" once clicked (mitcad#6426).
  showSimulationProgress(text, SimulationWork::Solve);
  // Not over a panel, whose preview owns the view (the results' own follows
  // the flow), nor over another study's results.
  const bool panel = m_session && m_session->def().id == kResultsPanel;
  if ((m_session && !panel) || !m_simulationResultsOn || study != simulationStudy() ||
      m_airflowSolve.looked.elapsed() < std::max(m_airflowSolve.travel < 0.0 ? kFirstLookAfter : kLookAfter,
                                                 kLookShare * m_airflowSolve.cost)) {
    return true;
  }
  m_airflowSolve.looked.restart();
  try {
    const QJsonObject sofar = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                           {QStringLiteral("study"), study}})
                                  .value(kAirflow)
                                  .toObject();
    const double travel = sofar.value(QStringLiteral("travel")).toDouble();
    if (str(sofar, "ended") != QStringLiteral("running") || !(travel > m_airflowSolve.travel)) {
      m_airflowSolve.cost = m_airflowSolve.looked.restart();
      return true; // no new picture yet
    }
    if (panel) {
      // Its preview draws the flow so far, its numbers beside it.
      m_airflowSolve.travel = travel;
      refreshFlowPanel();
      m_airflowSolve.cost = m_airflowSolve.looked.restart();
      return true;
    }
    QJsonObject display = airflowDisplay(study);
    display.insert(QStringLiteral("live"), true);
    const QString why = showAirflow(study, display);
    if (!why.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Simulation airflow so far of %1 not shown: %2")
                               .arg(study, logname::text(why));
      return true;
    }
    const bool first = m_airflowSolve.travel < 0.0;
    m_airflowSolve.travel = travel;
    qInfo().noquote() << QStringLiteral("Simulation airflow so far of %1: travel %2")
                             .arg(study, QString::number(travel, 'f', 1));
    if (first) {
      // The flow so far can be looked at: Results works from now on.
      m_simulationSolvedKnown.clear();
      updateActions();
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation airflow so far not read: %1").arg(logname::text(modelText(e)));
  }
  m_airflowSolve.cost = m_airflowSolve.looked.restart();
  return true;
}

void MainWindow::checkAirflow(const QString& study) {
  QJsonObject estimate;
  try {
    estimate = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_airflow_estimate")},
                            {QStringLiteral("study"), study},
                            {QStringLiteral("gpu"), simulate::gpuAllowed()}});
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("Simulation check %1: %2").arg(study, logname::text(modelText(e)));
    showStatus(tr("%1 is not ready to solve: %2").arg(study, errorText(e)), NoticeLevel::Warning);
    return;
  }
  const QString warning = str(estimate, "warning");
  QStringList notes;
  if (!warning.isEmpty()) {
    notes << warning;
  }
  for (const QJsonValue& limit : estimate.value(QStringLiteral("limits")).toArray()) {
    notes << limit.toString();
  }
  qInfo().noquote() << QStringLiteral("Simulation check %1: ready").arg(study);
  qInfo().noquote() << QStringLiteral("Simulation check notes %1: %2").arg(study, notes.join(QStringLiteral("; ")));
  showStatus(tr("%1 is ready to solve. %2").arg(study, modelMessages(notes).join(QLatin1Char(' '))),
             warning.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning);
}

void MainWindow::endAirflowSolve(const QString& study) {
  if (m_airflowSolve.study != study) {
    return;
  }
  const bool drawn = m_airflowSolve.travel >= 0.0;
  m_airflowSolve = AirflowSolve();
  // The solve gave nothing: the flow so far goes, and what the study had
  // before comes back.
  if (drawn && !m_simulationShown.empty() && m_simulationShown.study == study) {
    m_simulationFollowed.clear();
    clearSimulationShown();
    followSimulationResults();
  }
  refreshFlowPanel(); // the open results panel reads those too
}

bool MainWindow::airflowSolved(const QString& study, const QJsonObject& answer) {
  m_airflowSolve = AirflowSolve();
  const QJsonObject airflow = answer.value(kAirflow).toObject();
  if (airflow.isEmpty()) {
    return false;
  }
  qInfo().noquote() << simulate::airflowLog(study, airflow);
  const QString drag = simulate::flowText(QStringLiteral("drag"), airflow.value(QStringLiteral("drag")).toDouble(),
                                          QStringLiteral("N"), simulate::unitsFor(lengthUnit()), kAirflow);
  QString said = tr("%1: the drag is %2.").arg(study, drag);
  const bool settled = airflow.value(QStringLiteral("settled")).toBool();
  if (!settled) {
    said += QLatin1Char(' ') + simulate::airflowEndText(airflow);
  }
  const QString warning = str(airflow, "warning");
  if (!warning.isEmpty()) {
    said += QLatin1Char(' ') + modelMessage(warning);
  }
  // Stopped by Cancel Solve: as asked, not a fault.
  const bool stopped = str(airflow, "ended") == QStringLiteral("stopped");
  showStatus(said, !warning.isEmpty() || (!settled && !stopped) ? NoticeLevel::Warning
                   : stopped                                    ? NoticeLevel::Information
                                                                : NoticeLevel::Success);
  return true;
}

} // namespace mitcad
