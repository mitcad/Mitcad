// SPDX-License-Identifier: MIT
// Thermal studies over time in the Simulate workspace (mitcad#6152;
// app/COMMANDS.md "The Simulate workspace: thermal studies over time";
// core/model-api/src/reference/simulation.md "Thermal studies over time"):
//
// - Thermal Settings: steady, or from a starting temperature (one for every
//   body, or a steady thermal study's result) to an end time, in steps the
//   solver chooses or of one length; its OK runs edit_simulation_study with
//   the study's `over_time`.
// - A thermal condition over time, in the conditions' panels
//   (MainWindowSimulateThermal.cpp): constant, on from one time to another,
//   or a table of time and factor, also from a CSV file.
// - Results: a time instead of the last one, Animate over Time on one color
//   range, the time each place takes to reach a temperature, the extremes
//   of the whole time (MainWindowSimulate.cpp shows them; what is of a time
//   is here).
// - Temperature over Time: the probes' temperatures as curves and as a
//   table.
// - A solve's end: its steps in the log, and how far a cancelled one came.
//
// The model keeps seconds; every time is shown in seconds, minutes or hours
// by how long the study is (simulate/ThermalTimes.hpp).
#include "../MainWindow.hpp"
#include "../OcctViewer.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "ExperimentalNotice.hpp"
#include "SimulationResults.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"
#include "SolvingText.hpp"
#include "ThermalTimes.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>
#include <utility>

#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

// The choices' labels, given in English to the panels, which translate
// them in the "Choice" context.
[[maybe_unused]] const char* const kTimeChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Steady"),   QT_TRANSLATE_NOOP("Choice", "Over Time"),
    QT_TRANSLATE_NOOP("Choice", "Seconds"),  QT_TRANSLATE_NOOP("Choice", "Minutes"),
    QT_TRANSLATE_NOOP("Choice", "Hours"),    QT_TRANSLATE_NOOP("Choice", "Constant"),
    QT_TRANSLATE_NOOP("Choice", "On for a Time"), QT_TRANSLATE_NOOP("Choice", "Table")};

// The curves a chart holds and still tells apart.
constexpr int kMostCurves = 6;
// The timer of the animation over time (ms).
constexpr int kTimePictureMs = 100;

const QString kUniform = QStringLiteral("uniform");
const QString kOverTime = QStringLiteral("over_time");

QJsonObject overTimeOf(const QJsonObject& study) {
  return str(study, "kind") == QStringLiteral("thermal") ? study.value(kOverTime).toObject() : QJsonObject();
}

QJsonObject overTimeOfResults(const QJsonObject& results) {
  return results.value(QStringLiteral("thermal")).toObject().value(kOverTime).toObject();
}

// A value input's text typed and a finite number.
bool typedValue(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

bool emptyValue(const CommandState& state, const QString& id) { return state.text(id).trimmed().isEmpty(); }

QString shownNumber(double value) { return QString::number(value, 'g', 12); }

} // namespace

void MainWindow::registerSimulateTransientCommands() {
  m_registry->add(simulationThermalSettingsCommand());
  m_registry->add(simulationTemperatureHistoryCommand());
}

// ---------------------------------------------------------------------------
// Thermal Settings

CommandDef MainWindow::simulationThermalSettingsCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.thermal_settings");
  def.name = tr("Thermal Settings");
  def.icon = QStringLiteral("settings");
  def.tooltip = tr("Sets whether the thermal study is steady or changes over time");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("thermal"), QStringLiteral("transient"),
                  QStringLiteral("time"), QStringLiteral("warming up"), QStringLiteral("cooling down"),
                  QStringLiteral("starting temperature"), QStringLiteral("time step"), QStringLiteral("steady")};
  const auto timed = [](const CommandState& state) { return state.choice(QStringLiteral("run")) == kOverTime; };
  const auto uniform = [timed](const CommandState& state) {
    return timed(state) && state.choice(QStringLiteral("from")) == kUniform;
  };
  const auto timeLabel = [](const QString& text) {
    return [text](const CommandState& state) {
      return tr("%1 (%2)").arg(text, simulate::timeUnit(state.choice(QStringLiteral("unit"))).name);
    };
  };
  def.inputs = {
      choiceInput(QStringLiteral("run"), tr("Temperatures"),
                  {{QStringLiteral("steady"), QStringLiteral("Steady")}, {kOverTime, QStringLiteral("Over Time")}},
                  QStringLiteral("steady"))
          .withTooltip(tr("Steady: once nothing changes any more. Over Time: from a starting temperature on")),
      choiceInput(QStringLiteral("unit"), tr("Time Unit"),
                  {{QStringLiteral("s"), QStringLiteral("Seconds")},
                   {QStringLiteral("min"), QStringLiteral("Minutes")},
                   {QStringLiteral("h"), QStringLiteral("Hours")}},
                  QStringLiteral("min"))
          .withVisible(timed)
          .withTooltip(tr("The unit of the times below")),
      valueInput(QStringLiteral("end"), tr("End Time (min)"), ValueKind::Unitless, QStringLiteral("10"))
          .withLabel(timeLabel(tr("End Time")))
          .withVisible(timed)
          .withTooltip(tr("How long the study goes on")),
      valueInput(QStringLiteral("step"), tr("Time Step (min)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Automatic"); })
          .withLabel(timeLabel(tr("Time Step")))
          .withVisible(timed)
          .withTooltip(tr("Empty: short while the temperatures change quickly, longer later")),
      choiceInput(QStringLiteral("from"), tr("Starts From"), {}, kUniform)
          .withChoices([this](const CommandState& state) {
            QVector<QPair<QString, QString>> choices = {{kUniform, QStringLiteral("One temperature")}};
            const QString self = str(state.object(QStringLiteral("study")), "name");
            for (const QJsonValue& value : std::as_const(m_snapshot.simulationStudies)) {
              const QJsonObject study = value.toObject();
              // A steady thermal study only: one over time has no one result.
              if (str(study, "kind") == QStringLiteral("thermal") && str(study, "name") != self &&
                  overTimeOf(study).isEmpty()) {
                choices.append(qMakePair(str(study, "name"), str(study, "name")));
              }
            }
            return choices;
          })
          .withVisible(timed)
          .withTooltip(tr("One temperature for every body, or a steady thermal study's result")),
      valueInput(QStringLiteral("start"), tr("Starting Temperature (°C)"), ValueKind::Unitless, QStringLiteral("20"))
          .withLabel([this](const CommandState&) {
            return tr("Starting Temperature (%1)").arg(simulate::unitsFor(lengthUnit()).temperature.name);
          })
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::temperature))
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); },
                                     &simulate::Units::temperature))
          .withVisible(uniform)
          .withTooltip(tr("The temperature of every body at the start")),
  };
  def.enabled = [this] {
    return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == QStringLiteral("thermal");
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    const simulate::QuantityUnit temperature = simulate::unitsFor(lengthUnit()).temperature;
    state.setObject(QStringLiteral("study"), study);
    const QJsonObject over = overTimeOf(study);
    if (!over.isEmpty()) {
      const double end = over.value(QStringLiteral("end")).toDouble();
      const simulate::QuantityUnit unit = simulate::timeUnitFor(end);
      state.setChoice(QStringLiteral("run"), kOverTime);
      state.setChoice(QStringLiteral("unit"), unit.name);
      state.setText(QStringLiteral("end"), simulate::timeNumber(end, unit));
      if (over.value(QStringLiteral("step")).isDouble()) {
        state.setText(QStringLiteral("step"),
                      simulate::timeNumber(over.value(QStringLiteral("step")).toDouble(), unit));
      }
      const QString from = str(over, "start_study");
      state.setChoice(QStringLiteral("from"), from.isEmpty() ? kUniform : from);
    }
    state.setText(QStringLiteral("start"),
                  shownNumber(simulate::toShown(over.value(QStringLiteral("start")).toDouble(20.0), temperature)));
    qInfo().noquote() << QStringLiteral("Simulation thermal settings panel: %1, %2")
                             .arg(str(study, "name"),
                                  over.isEmpty() ? QStringLiteral("steady") : QStringLiteral("over time"));
  };
  def.build = [timed, uniform](const CommandState& state, const CommandContext&) -> Built {
    if (!timed(state)) {
      return Built::of(QJsonObject());
    }
    if (!typedValue(state, QStringLiteral("end")) || state.value(QStringLiteral("end")) <= 0.0) {
      return Built::failure(tr("Type how long the study goes on: a time above 0."), QStringLiteral("end"));
    }
    if (!emptyValue(state, QStringLiteral("step")) &&
        !(typedValue(state, QStringLiteral("step")) && state.value(QStringLiteral("step")) > 0.0 &&
          state.value(QStringLiteral("step")) <= state.value(QStringLiteral("end")))) {
      return Built::failure(tr("The time step must be above 0 and at most the end time. Empty: automatic."),
                            QStringLiteral("step"));
    }
    if (uniform(state) && !typedValue(state, QStringLiteral("start"))) {
      return Built::failure(tr("Type the temperature the bodies start from."), QStringLiteral("start"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this, timed, uniform](const CommandState& state, const CommandContext&) {
    const QString name = str(state.object(QStringLiteral("study")), "name");
    QJsonValue value(false);
    if (timed(state)) {
      const simulate::QuantityUnit unit = simulate::timeUnit(state.choice(QStringLiteral("unit")));
      QJsonObject over{
          {QStringLiteral("end"), simulate::toModel(state.value(QStringLiteral("end")), unit)}};
      if (typedValue(state, QStringLiteral("step"))) {
        over.insert(QStringLiteral("step"), simulate::toModel(state.value(QStringLiteral("step")), unit));
      }
      if (uniform(state)) {
        over.insert(QStringLiteral("start"), simulate::toModel(state.value(QStringLiteral("start")),
                                                               simulate::unitsFor(lengthUnit()).temperature));
      } else {
        over.insert(QStringLiteral("start_study"), state.choice(QStringLiteral("from")));
      }
      value = over;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                              {QStringLiteral("name"), name},
                              {kOverTime, value}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation thermal settings refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    qInfo().noquote() << QStringLiteral("Simulation thermal settings of %1: %2")
                             .arg(name, value.isObject() ? QString::fromUtf8(compactJson(value.toObject()))
                                                         : QStringLiteral("steady"));
    return true;
  };
  return def;
}

// ---------------------------------------------------------------------------
// A thermal condition over time (the conditions' panels)

simulate::QuantityUnit MainWindow::simulationTimeUnit(const QString& study) const {
  return simulate::timeUnitFor(
      overTimeOf(m_snapshot.simulationStudy(study)).value(QStringLiteral("end")).toDouble());
}

void MainWindow::addConditionTimeInputs(CommandDef& def, const QString& type) {
  // The study the panel's condition is in: the edited one's, else the
  // current one.
  const auto studyOf = [this](const CommandState& state) {
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    return edited.isEmpty() ? simulationStudy() : str(edited, "study");
  };
  const auto timed = [this, studyOf](const CommandState& state) {
    return !overTimeOf(m_snapshot.simulationStudy(studyOf(state))).isEmpty();
  };
  const auto when = [timed](const char* choice) {
    return [timed, choice](const CommandState& state) {
      return timed(state) && state.choice(QStringLiteral("time")) == QLatin1String(choice);
    };
  };
  const auto label = [this, studyOf](const QString& text) {
    return [this, studyOf, text](const CommandState& state) {
      return tr("%1 (%2)").arg(text, simulationTimeUnit(studyOf(state)).name);
    };
  };
  const bool fixed = type == QStringLiteral("temperature");
  const QString command = def.id;
  def.inputs.push_back(
      choiceInput(QStringLiteral("time"), tr("Over Time"),
                  {{QStringLiteral("constant"), QStringLiteral("Constant")},
                   {QStringLiteral("switched"), QStringLiteral("On for a Time")},
                   {QStringLiteral("table"), QStringLiteral("Table")}},
                  QStringLiteral("constant"))
          .withVisible(timed)
          .withTooltip(tr("The same the whole time, on from one time to another, or by a table of times")));
  def.inputs.push_back(valueInput(QStringLiteral("time_on"), tr("On From (min)"), ValueKind::Unitless,
                                  QStringLiteral("0"))
                           .withLabel(label(tr("On From")))
                           .withVisible(when("switched"))
                           .withTooltip(tr("The time it starts")));
  def.inputs.push_back(
      valueInput(QStringLiteral("time_off"), tr("Off At (min)"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Stays on"); })
          .withLabel(label(tr("Off At")))
          .withVisible(when("switched"))
          .withTooltip(fixed ? tr("The time the places are let go; empty: held to the end")
                             : tr("The time it stops; empty: on to the end")));
  def.inputs.push_back(
      textInput(QStringLiteral("time_table"), tr("Times and Factors (min)"))
          .withLabel(label(tr("Times and Factors")))
          .withPlaceholder(QStringLiteral("0 0; 10 1"))
          .withVisible(when("table"))
          .withTooltip(fixed ? tr("Times and factors in pairs, separated by semicolons: 0 the starting temperature, 1 "
                                  "the typed one")
                             : tr("Pairs of a time and a factor of the typed value separated by semicolons")));
  def.inputs.push_back(
      noteInput(
          QStringLiteral("time_file"),
          [](const CommandState&) { return InputNote{QString(), {MainWindow::tr("Import CSV…")}, {}}; },
          [this, studyOf, command](int, const CommandState& state, const CommandContext&) {
            importConditionTimes(command, studyOf(state));
          })
          .withVisible(when("table"))
          .withFieldColumn());
}

void MainWindow::importConditionTimes(const QString& command, const QString& study) {
  const QString path = dialogOpenFileName(this, tr("Import Times and Factors"), dialogFolder(DialogGroup::Import),
                                          tr("CSV files (*.csv *.txt);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  const QString name = QFileInfo(path).fileName();
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    showStatus(tr("Could not read %1: %2").arg(name, file.errorString()), NoticeLevel::Error);
    return;
  }
  const simulate::QuantityUnit unit = simulationTimeUnit(study);
  const simulate::TimeTable table = simulate::timeTableOfCsv(QString::fromUtf8(file.readAll()), unit);
  if (!table.problem.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Simulation times not imported: %1").arg(logname::text(table.problem));
    showStatus(simulate::timesNotImported(name, table.problem, unit), NoticeLevel::Error);
    return;
  }
  if (!chooseInCommand(command, QStringLiteral("time_table"), simulate::timeTableText(table.rows, unit))) {
    qInfo().noquote() << QStringLiteral("Simulation times: the file chosen was not taken");
    return;
  }
  qInfo().noquote() << QStringLiteral("Simulation times imported: %1 row(s)").arg(table.rows.size());
}

void MainWindow::loadConditionTimes(const QJsonObject& item, CommandState& state) const {
  const QJsonArray rows = item.value(QStringLiteral("time_table")).toArray();
  if (rows.isEmpty()) {
    return;
  }
  const simulate::QuantityUnit unit = simulationTimeUnit(str(item, "study"));
  if (const std::optional<simulate::TimeSwitch> times = simulate::switchOf(rows)) {
    state.setChoice(QStringLiteral("time"), QStringLiteral("switched"));
    state.setText(QStringLiteral("time_on"), simulate::timeNumber(times->on, unit));
    if (times->off) {
      state.setText(QStringLiteral("time_off"), simulate::timeNumber(*times->off, unit));
    }
    return;
  }
  state.setChoice(QStringLiteral("time"), QStringLiteral("table"));
  state.setText(QStringLiteral("time_table"), simulate::timeTableText(rows, unit));
}

Built MainWindow::conditionTimes(const CommandState& state) const {
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  const QString study = edited.isEmpty() ? simulationStudy() : str(edited, "study");
  const QString key = QStringLiteral("time_table");
  const auto table = [&key](const QJsonArray& rows) { return Built::of(QJsonObject{{key, rows}}); };
  if (overTimeOf(m_snapshot.simulationStudy(study)).isEmpty()) {
    // A steady study shows no times: what the condition has stays.
    const QJsonArray kept = edited.value(key).toArray();
    return kept.isEmpty() ? Built::of(QJsonObject()) : table(kept);
  }
  const simulate::QuantityUnit unit = simulationTimeUnit(study);
  const QString choice = state.choice(QStringLiteral("time"));
  if (choice == QStringLiteral("table")) {
    const simulate::TimeTable typed = simulate::timeTableOf(state.text(key), unit);
    return typed.problem.isEmpty() ? table(typed.rows) : Built::failure(typed.problem, key);
  }
  if (choice != QStringLiteral("switched")) {
    return Built::of(QJsonObject());
  }
  simulate::TimeSwitch times;
  const double on = state.value(QStringLiteral("time_on"));
  if (!typedValue(state, QStringLiteral("time_on")) || on < 0.0) {
    return Built::failure(tr("Type the time it starts: 0 or more."), QStringLiteral("time_on"));
  }
  times.on = simulate::toModel(on, unit);
  if (!emptyValue(state, QStringLiteral("time_off"))) {
    const double off = state.value(QStringLiteral("time_off"));
    if (!std::isfinite(off) || off <= on) {
      return Built::failure(tr("The time it stops must be after the time it starts. Empty: on to the end."),
                            QStringLiteral("time_off"));
    }
    times.off = simulate::toModel(off, unit);
  }
  const QJsonArray rows = simulate::switchRows(times);
  // On from the start to the end: constant.
  return rows.size() < 2 ? Built::of(QJsonObject()) : table(rows);
}

// ---------------------------------------------------------------------------
// Results at a time

void MainWindow::nameSimulationTime(simulate::ResultsMesh& mesh, const QJsonObject& field) const {
  if (!field.value(QStringLiteral("time")).isDouble() && !field.value(QStringLiteral("reach")).isDouble()) {
    return;
  }
  const simulate::QuantityUnit unit = simulate::timeUnitFor(field.value(QStringLiteral("end")).toDouble());
  if (mesh.quantity != simulate::kTimeToReach) {
    mesh.title = tr("%1 at %2").arg(mesh.title,
                                    simulate::timeText(field.value(QStringLiteral("time")).toDouble(), unit));
    return;
  }
  const simulate::QuantityUnit temperature = simulate::unitsFor(lengthUnit()).temperature;
  simulate::showTimesIn(mesh, unit);
  mesh.title = tr("Time to reach %1")
                   .arg(simulate::legendValue(
                       simulate::toShown(field.value(QStringLiteral("reach")).toDouble(), temperature),
                       temperature.name));
  if (field.value(QStringLiteral("not_reached")).toInt() > 0) {
    // Those places have the last time, the highest color.
    mesh.note = tr("the highest color: not reached");
  }
}

void MainWindow::animateSimulationTimes(const QJsonObject& field) {
  if (m_simulationTimeTimer != nullptr) {
    m_simulationTimeTimer->stop();
  }
  if (!m_simulationTimeField.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Simulation time animation: stopped");
  }
  m_simulationTimeField = QJsonObject();
  m_simulationTimePictures.clear();
  if (field.isEmpty() || m_simulationShown.empty()) {
    return;
  }
  QJsonObject over;
  try {
    over = overTimeOfResults(query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                    {QStringLiteral("study"), str(field, "study")}})
                                 .toObject());
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation time animation not started: %1")
                                .arg(logname::text(modelText(e)));
    return;
  }
  m_simulationTimeLast = simulate::lastTime(over);
  if (!(m_simulationTimeLast > 0.0)) {
    return;
  }
  // One range for every picture: the temperatures of the whole time, or
  // the user's own.
  const simulate::QuantityUnit temperature = simulate::unitsFor(lengthUnit()).temperature;
  const auto extreme = [&over, &temperature](const char* key) {
    return simulate::toShown(
        over.value(QLatin1String(key)).toObject().value(QStringLiteral("value")).toDouble(), temperature);
  };
  const bool own = m_simulationShown.fixedRange;
  m_simulationTimeLow = own ? m_simulationShown.rangeMin : extreme("lowest");
  m_simulationTimeHigh = own ? m_simulationShown.rangeMax : extreme("highest");
  m_simulationTimeField = field;
  m_simulationTimeField.remove(QStringLiteral("path")); // the shown picture's scene has it (mitcad#8145)
  m_simulationTimeField.insert(QStringLiteral("query"), QStringLiteral("simulation_field"));
  m_simulationTimeTick = 0;
  if (m_simulationTimeTimer == nullptr) {
    m_simulationTimeTimer = new QTimer(this);
    m_simulationTimeTimer->setInterval(kTimePictureMs);
    connect(m_simulationTimeTimer, &QTimer::timeout, this, [this] { showSimulationTimePicture(); });
  }
  qInfo().noquote() << QStringLiteral("Simulation time animation: %1, %2 pictures to %3 s, %4 to %5")
                           .arg(str(field, "study"))
                           .arg(simulate::kTimePictures)
                           .arg(QString::number(m_simulationTimeLast, 'g', 6),
                                simulate::loggedText(simulate::legendValue(m_simulationTimeLow, temperature.name)),
                                simulate::loggedText(simulate::legendValue(m_simulationTimeHigh, temperature.name)));
  m_simulationTimeTimer->start();
}

void MainWindow::showSimulationTimePicture() {
  if (m_simulationTimeField.isEmpty()) {
    m_simulationTimeTimer->stop();
    return;
  }
  const auto picture = static_cast<std::size_t>(simulate::timePictureAt(m_simulationTimeTick));
  if (picture >= m_simulationTimePictures.size()) {
    // Each picture is asked for as it first comes, so that the panel stays
    // live on a large mesh; not while a job has the model.
    if (modelBusy()) {
      return;
    }
    QJsonObject request = m_simulationTimeField;
    request.insert(QStringLiteral("time"),
                   simulate::timeOfPicture(static_cast<int>(picture), m_simulationTimeLast));
    simulate::ResultsMesh mesh;
    QString why;
    try {
      const QJsonObject answer = query(request).toObject();
      mesh = simulate::ResultsMesh::of(answer);
      simulate::showInUnits(mesh, simulate::unitsFor(lengthUnit()));
      mesh.title = tr("Temperature");
      nameSimulationTime(mesh, answer);
      mesh.quantityTitle = mesh.title;
    } catch (const std::exception& e) {
      why = modelText(e);
    }
    if (mesh.empty()) {
      // The results are gone, or the study is.
      qInfo().noquote() << QStringLiteral("Simulation time animation: ended, %1")
                               .arg(why.isEmpty() ? QStringLiteral("no results") : logname::text(why));
      m_simulationTimeTimer->stop();
      m_simulationTimeField = QJsonObject();
      m_simulationTimePictures.clear();
      return;
    }
    mesh.current = m_simulationShown.current;
    mesh.scene = m_simulationShown.scene; // the path: the bodies stay where they are
    mesh.showMarkers = m_simulationMarkers;
    mesh.bands = m_simulationShown.bands;
    mesh.colorScale = m_simulationShown.colorScale;
    mesh.verticalBar = m_simulationShown.verticalBar;
    mesh.fixedRange = true;
    mesh.rangeMin = m_simulationTimeLow;
    mesh.rangeMax = m_simulationTimeHigh;
    m_simulationTimePictures.push_back(std::move(mesh));
    if (static_cast<int>(m_simulationTimePictures.size()) == simulate::kTimePictures) {
      qInfo().noquote() << QStringLiteral("Simulation time animation: %1 shown to its end")
                               .arg(str(m_simulationTimeField, "study"));
    }
  }
  m_viewer->noteModelMoves();
  m_viewer->setSimulationResults(m_simulationTimePictures.at(picture));
  ++m_simulationTimeTick;
}

void MainWindow::forgetSimulationTime(const QString& study, const QJsonObject& result) {
  const auto shown = m_simulationDisplays.find(study);
  if (shown == m_simulationDisplays.end() || str(m_snapshot.simulationStudy(study), "kind") != QStringLiteral("thermal")) {
    return;
  }
  const QJsonObject over = overTimeOfResults(result);
  if (shown->value(QStringLiteral("time")).toDouble() > simulate::lastTime(over) || over.isEmpty()) {
    shown->remove(QStringLiteral("time"));
  }
  if (over.isEmpty() && str(*shown, "quantity") == simulate::kTimeToReach) {
    shown->insert(QStringLiteral("quantity"), QStringLiteral("temperature"));
    shown->remove(QStringLiteral("reach"));
  }
}

// ---------------------------------------------------------------------------
// A solve over time

QString MainWindow::simulationTimeProgress(const QString& study, const QString& stage, double fraction) const {
  const double end = overTimeOf(m_snapshot.simulationStudy(study)).value(QStringLiteral("end")).toDouble();
  if (!(end > 0.0) || stage != QStringLiteral("solve")) {
    return QString();
  }
  const simulate::QuantityUnit unit = simulate::timeUnitFor(end);
  return simulate::timeSolvingText(study, simulate::timeText(std::clamp(fraction, 0.0, 1.0) * end, unit),
                                   simulate::timeText(end, unit));
}

bool MainWindow::reportOverTimeSolve(const QString& study, const QJsonObject& result) {
  const QJsonObject over = overTimeOfResults(result);
  if (over.isEmpty()) {
    return false;
  }
  qInfo().noquote() << simulate::overTimeLog(study, over);
  const double end = over.value(QStringLiteral("end")).toDouble();
  const simulate::QuantityUnit unit = simulate::timeUnitFor(end);
  const QString last = simulate::timeText(simulate::lastTime(over), unit);
  if (over.value(QStringLiteral("completed")).toBool(true)) {
    showStatus(tr("%1 solved: Results shows any time from 0 to %2.").arg(study, last), NoticeLevel::Success);
  } else {
    showStatus(tr("Solving %1 was canceled at %2 of %3: Results shows the time solved.")
                   .arg(study, last, simulate::timeText(end, unit)),
               NoticeLevel::Information);
  }
  return true;
}

bool MainWindow::simulationTimeUnfinished(const QString& study) {
  if (overTimeOf(m_snapshot.simulationStudy(study)).isEmpty()) {
    return false;
  }
  QJsonObject over;
  try {
    over = overTimeOfResults(query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                                    {QStringLiteral("study"), study}})
                                 .toObject());
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Simulation results not read: %1").arg(logname::text(modelText(e)));
  }
  return !over.isEmpty() && !over.value(QStringLiteral("completed")).toBool(true);
}

// ---------------------------------------------------------------------------
// Temperature over Time

CommandDef MainWindow::simulationTemperatureHistoryCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.temperature_history");
  def.name = tr("Temperature over Time");
  def.icon = QStringLiteral("equation-curve");
  def.tooltip = tr("Draws and lists how the current thermal study's probes warm up and cool down");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("thermal"), QStringLiteral("transient"),
                  QStringLiteral("temperature"), QStringLiteral("time"), QStringLiteral("curve"),
                  QStringLiteral("chart"), QStringLiteral("probe"), QStringLiteral("history")};
  def.closeOnly = true;
  const auto overOf = [](const CommandState& state) {
    return overTimeOfResults(state.object(QStringLiteral("results")));
  };
  def.inputs = {
      noteInput(QStringLiteral("curves"),
                [this, overOf](const CommandState& state) {
                  InputNote note;
                  const QJsonObject over = overOf(state);
                  if (over.isEmpty()) {
                    return note; // the panel's message says why
                  }
                  note.chart = simulate::probeCurves(over, simulate::unitsFor(lengthUnit()).temperature, kMostCurves);
                  const qsizetype probes = over.value(QStringLiteral("probes")).toArray().size();
                  if (probes == 0) {
                    note.text = tr("No probes yet: add them in Results by clicking the bodies.");
                  } else if (note.chart.isEmpty()) {
                    note.text = tr("The probes are outside the study's bodies.");
                  } else if (probes > kMostCurves) {
                    note.text = tr("The chart shows the first %1 probes, the table every one.").arg(kMostCurves);
                  }
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("values"),
                [this, overOf](const CommandState& state) {
                  InputNote note;
                  note.table = simulate::probeTable(overOf(state), simulate::unitsFor(lengthUnit()).temperature);
                  return note;
                },
                nullptr),
      noteInput(QStringLiteral("extremes"),
                [this, overOf](const CommandState& state) {
                  InputNote note;
                  note.text = simulate::overTimeLines(overOf(state), simulate::unitsFor(lengthUnit()).temperature)
                                  .join(QLatin1Char('\n'));
                  return note;
                },
                nullptr),
      simulate::experimentalNote(QStringLiteral("results")),
  };
  def.enabled = [this] {
    return str(m_snapshot.simulationStudy(simulationStudy()), "kind") == QStringLiteral("thermal");
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    QJsonObject results;
    try {
      results = query({{QStringLiteral("query"), QStringLiteral("simulation_results")},
                       {QStringLiteral("study"), simulationStudy()}})
                    .toObject();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation results not read: %1").arg(logname::text(modelText(e)));
    }
    state.setObject(QStringLiteral("results"), results);
    const simulate::QuantityUnit temperature = simulate::unitsFor(lengthUnit()).temperature;
    qInfo().noquote() << QStringLiteral("Simulation temperature over time panel: %1, %2")
                             .arg(simulationStudy(),
                                  chartLog(simulate::probeCurves(overTimeOfResults(results), temperature, kMostCurves)));
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    const QJsonObject results = state.object(QStringLiteral("results"));
    if (!results.value(QStringLiteral("solved")).toBool()) {
      return Built::failure(tr("%1 has no results yet: solve it first.").arg(simulationStudy()));
    }
    if (overTimeOfResults(results).isEmpty()) {
      return Built::failure(
          tr("%1 is steady: choose Over Time in Thermal Settings and solve it again.").arg(simulationStudy()));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

} // namespace mitcad
