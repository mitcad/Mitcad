// SPDX-License-Identifier: MIT
// Aircraft Load (mitcad#8144, app/command-notes/simulate-aircraft-load.md): a
// strength study's load from an aircraft study, the air on its wings,
// tailplanes and fins, in the flight that study was solved in or in one of the
// load's own. The panel shows the flight's lift, drag and load factor before
// OK, and the view the load's arrows along the span. Nothing is copied: the
// solve takes the air's loads from the aircraft study, and calculates that one
// first where it is not current.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "AeroResults.hpp"
#include "FlowStudy.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"

#include <cmath>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace mitcad {
namespace {

// The stem of the names OK gives.
const QString kStem = QStringLiteral("Aircraft");
const QString kSource = QStringLiteral("aircraft_study");
const QString kFlight = QStringLiteral("flight");
const QString kOwn = QStringLiteral("own");
const QString kSpeed = QStringLiteral("speed");
const QString kAngle = QStringLiteral("angle");
// The state's object with the aircraft study's `simulation_results`.
const QString kResults = QStringLiteral("aircraft_results");

// The choices' labels, given in English to the panel, which translates them
// in the "Choice" context.
[[maybe_unused]] const char* const kFlightChoices[] = {QT_TRANSLATE_NOOP("Choice", "Solved Flight"),
                                                       QT_TRANSLATE_NOOP("Choice", "Own Flight")};

bool ownFlight(const CommandState& state) { return state.choice(kFlight) == kOwn; }

// Whether the aircraft study has results of the design as it is.
bool aircraftCurrent(const CommandState& state) {
  const QJsonObject results = state.object(kResults);
  return results.value(QStringLiteral("solved")).toBool() && results.value(QStringLiteral("current")).toBool();
}

// A field set as typing sets it, to a thousandth.
void putNumber(CommandState& state, const QString& id, double value) {
  const double rounded = std::round(value * 1000.0) / 1000.0;
  const QString text = QString::number(rounded == 0.0 ? 0.0 : rounded, 'g', 8);
  state.setText(id, text);
  state.setExpression(id, text);
  state.setValue(id, rounded);
}

// The load's own flight in the model's units; empty for the solved flight.
QJsonObject flightOf(const CommandState& state, const simulate::Units& units) {
  if (!ownFlight(state)) {
    return QJsonObject();
  }
  return QJsonObject{
      {kSpeed, simulate::toModel(state.value(kSpeed), simulate::flowUnit(QStringLiteral("m/s"), units))},
      {kAngle, state.value(kAngle)}};
}

} // namespace

CommandDef MainWindow::aircraftLoadCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.aircraft_load");
  def.name = tr("Aircraft Load");
  def.icon = QStringLiteral("simulate-aircraft-load");
  def.tooltip = tr("What the air does to a wing, tailplane or fin in the flight of an aircraft study");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("load"), QStringLiteral("aircraft"),
                  QStringLiteral("wing"),       QStringLiteral("lift"), QStringLiteral("spar"),
                  QStringLiteral("air")};
  def.editedKind = QStringLiteral("simulation load");
  const auto studies = [this] {
    QStringList names;
    for (const QJsonValue& value : m_snapshot.simulationStudies) {
      if (str(value.toObject(), "kind") == QLatin1String("aerodynamics")) {
        names << str(value.toObject(), "name");
      }
    }
    return names;
  };
  const auto units = [this] { return simulate::unitsFor(lengthUnit()); };
  // The aircraft study's results, read from the results folder when the
  // session has none, so that the flight's numbers and the arrows are known.
  const auto read = [this](CommandState& state) {
    const QString source = state.choice(kSource);
    dropAircraftPicture(); // the forces of an earlier solve
    state.setObject(kResults, source.isEmpty()
                                  ? QJsonObject()
                                  : flowQuery("simulation_results", source,
                                              {{QStringLiteral("cache"), simulationCacheFolder()}}));
  };
  // An own flight starts at the solved one.
  const auto startAtSolved = [this, units](CommandState& state) {
    if (aircraftCurrent(state)) {
      const simulate::AeroFlight solved = simulate::AeroFlight::of(
          aircraftForces(state.choice(kSource), QJsonObject()).answer.value(QStringLiteral("solved")).toObject());
      if (solved.speed > 0.0) {
        putNumber(state, kSpeed, simulate::toShown(solved.speed, simulate::flowUnit(QStringLiteral("m/s"), units())));
        putNumber(state, kAngle, solved.angle);
      }
    }
  };
  def.inputs = {
      simulationNameInput(kStem),
      choiceInput(kSource, tr("Aircraft Study"), {}, QString())
          .withChoices([studies](const CommandState&) {
            QVector<QPair<QString, QString>> choices;
            for (const QString& name : studies()) {
              choices.append(qMakePair(name, name));
            }
            return choices;
          })
          .withOnChange([read, startAtSolved](CommandState& state, const CommandContext&) {
            read(state);
            if (!ownFlight(state)) {
              startAtSolved(state);
            }
          })
          .withTooltip(tr("The aircraft study whose air acts on the wings, tailplanes and fins the two studies share")),
      choiceInput(kFlight, tr("Flight"),
                  {{QStringLiteral("solved"), QStringLiteral("Solved Flight")}, {kOwn, QStringLiteral("Own Flight")}},
                  QStringLiteral("solved"))
          .withTooltip(tr("The flight the aircraft study was solved in, or a speed and an angle of this load alone")),
      valueInput(kSpeed, tr("Speed (m/s)"), ValueKind::Unitless, QStringLiteral("15"))
          .withLabel([units](const CommandState&) {
            return tr("Speed (%1)").arg(simulate::flowUnit(QStringLiteral("m/s"), units()).name);
          })
          .withKept(simulate::keptIn(
              [units](const CommandState&) { return simulate::flowUnit(QStringLiteral("m/s"), units()); }))
          .withStepMinimum(0.0, true)
          .withoutMakeDefault()
          .withVisible(ownFlight)
          .withTooltip(tr("The speed through the air")),
      valueInput(kAngle, tr("Angle of Attack (°)"), ValueKind::Unitless, QStringLiteral("0"))
          .withoutMakeDefault()
          .withVisible(ownFlight)
          .withTooltip(tr("The angle between the wing's direction and the air, nose up positive")),
      noteInput(
          QStringLiteral("flight_note"),
          [this, units](const CommandState& state) {
            InputNote note;
            const QString source = state.choice(kSource);
            if (source.isEmpty()) {
              return note;
            }
            if (!aircraftCurrent(state)) {
              const bool solving = m_simulationSolve && m_simulationSolveStudy == source;
              note.text = solving ? tr("%1 is being solved: the flight's lift and drag follow.").arg(source)
                                  : tr("%1 is not solved for the design as it is: Solve shows the flight's lift and "
                                       "drag. Solving this study solves it first too.")
                                        .arg(source);
              if (!solving) {
                note.actions = {tr("Solve")};
              }
              return note;
            }
            const AeroForces& forces = aircraftForces(source, flightOf(state, units()));
            if (!forces.why.isEmpty()) {
              return note; // said by the panel's own message
            }
            // The lift and the drag, and the lift in weights: what turns the
            // whole aircraft is no load of this study.
            const bool weighed = forces.answer.value(QStringLiteral("load_factor")).isDouble();
            note.text = simulate::aeroFlightLines(forces.answer, units()).mid(0, weighed ? 2 : 1).join(QLatin1Char('\n'));
            QStringList warnings;
            for (const QJsonValue& warning : forces.answer.value(QStringLiteral("warnings")).toArray()) {
              warnings << modelMessage(warning.toString());
            }
            note.notice = warnings.join(QLatin1Char('\n'));
            note.noticeLevel = NoticeLevel::Warning;
            return note;
          },
          [this](int, const CommandState& state, const CommandContext&) {
            solveSimulationInBackground(state.choice(kSource));
            refreshFlowPanel();
          })
          .withTooltip(tr("The whole aircraft's lift and drag in this flight, and the lift in weights")),
      simulationLoadCaseInput(),
  };
  def.init = [studies, read, startAtSolved](CommandState& state, const CommandContext&) {
    const QStringList names = studies();
    state.setChoice(kSource, names.isEmpty() ? QString() : names.last());
    read(state);
    startAtSolved(state);
  };
  def.modelChanged = [read](CommandState& state, const CommandContext&) { read(state); };
  def.load = [read, startAtSolved, units](const QJsonObject& item, CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("edited"), item);
    state.setText(QStringLiteral("name"), str(item, "name"));
    state.setChoice(kSource, str(item, "aircraft_study"));
    read(state);
    startAtSolved(state);
    // One of the two alone, as a script may give it: the other is the solved
    // flight's.
    const QJsonValue speed = item.value(kSpeed);
    const QJsonValue angle = item.value(kAngle);
    state.setChoice(kFlight, speed.isDouble() || angle.isDouble() ? kOwn : QStringLiteral("solved"));
    if (speed.isDouble()) {
      putNumber(state, kSpeed,
                simulate::toShown(speed.toDouble(), simulate::flowUnit(QStringLiteral("m/s"), units())));
    }
    if (angle.isDouble()) {
      putNumber(state, kAngle, angle.toDouble());
    }
  };
  const auto itemOf = [units](const CommandState& state) {
    QJsonObject load = flightOf(state, units());
    load.insert(QStringLiteral("type"), QStringLiteral("aircraft"));
    load.insert(QStringLiteral("study"), state.choice(kSource));
    return load;
  };
  def.build = [this, itemOf, units](const CommandState& state, const CommandContext&) -> Built {
    if (state.choice(kSource).isEmpty()) {
      return Built::failure(tr("Make an aircraft study of the same bodies first, on the Aircraft tab."), kSource);
    }
    if (ownFlight(state) && !(state.value(kSpeed) > 0.0)) {
      return Built::failure(tr("Set the speed of the flight."), kSpeed);
    }
    if (ownFlight(state) && !std::isfinite(state.value(kAngle))) {
      return Built::failure(tr("Set the angle of attack of the flight."), kAngle);
    }
    // A flight the method does not hold for, in the aircraft study's words.
    if (aircraftCurrent(state)) {
      const AeroForces& forces = aircraftForces(state.choice(kSource), flightOf(state, units()));
      if (!forces.why.isEmpty()) {
        return Built::failure(forces.why, ownFlight(state) ? kAngle : kSource);
      }
    }
    return Built::of(simulationItemDraft(state, false, kStem, itemOf(state)));
  };
  def.acceptPreview = [this](const QJsonObject& draft) { return previewSimulationItem(draft); };
  def.accept = [this, itemOf](const CommandState& state, const CommandContext&) {
    return acceptSimulationItem(state, simulationItemDraft(state, false, kStem, itemOf(state)));
  };
  return def;
}

} // namespace mitcad
