// SPDX-License-Identifier: MIT
// An aerodynamics study's results in the Simulate workspace (mitcad#6073,
// app/COMMANDS.md "The Simulate workspace: Aircraft"):
//
// - Results: the wing, the tail and the fin colored by how close each part
//   is to its stall, the center of gravity and the neutral point marked, the
//   lift along the span as lines over the wing when asked, and sliders for
//   the angle of attack, the sideslip, the speed and every control surface
//   that the picture and the numbers follow at once. The numbers, the
//   charts, the kept results and the design parameters are the flow
//   studies' shared panel (FlowStudyPanels.cpp).
// - Flight Modes: the aircraft's own motions about its steady flight, each
//   as a moving picture (view/FlightView.cpp).
//
// The set-up panels are in MainWindowSimulateAero.cpp, Test Flight in
// MainWindowSimulateFlight.cpp.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "AeroResults.hpp"
#include "ExperimentalNotice.hpp"
#include "FlightMath.hpp"
#include "FlowStudyPanels.hpp"
#include "KeptInUnit.hpp"
#include "SimulationUnits.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <utility>
#include <vector>

#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kResultsPanel = QStringLiteral("simulate.aerodynamics_results");
const QString kAircraft = QStringLiteral("aircraft");
// The panel's sliders for control surfaces; more than these stay as solved.
constexpr int kControlSliders = 6;
// A flight mode is drawn this often (ms).
constexpr int kModeStep = 25;

// The choices' labels, given in English to the panel, which translates them
// in the "Choice" context.
[[maybe_unused]] const char* const kAeroChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Lift left before the stall"), QT_TRANSLATE_NOOP("Choice", "Section lift coefficient"),
    QT_TRANSLATE_NOOP("Choice", "Lift per span"), QT_TRANSLATE_NOOP("Choice", "As the sliders give it"),
    QT_TRANSLATE_NOOP("Choice", "At the stall")};

QString controlKey(int index) { return QStringLiteral("control_%1").arg(index); }

// A slider's field set as typing sets it, to a thousandth.
void putNumber(CommandState& state, const QString& id, double value) {
  const double rounded = std::round(value * 1000.0) / 1000.0;
  const QString text = QString::number(rounded == 0.0 ? 0.0 : rounded, 'g', 8);
  state.setText(id, text);
  state.setExpression(id, text);
  state.setValue(id, rounded);
}

QStringList controlNames(const CommandState& state) {
  QStringList names = state.object(kAircraft)
                          .value(QStringLiteral("solved"))
                          .toObject()
                          .value(QStringLiteral("controls"))
                          .toObject()
                          .keys();
  while (names.size() > kControlSliders) {
    names.removeLast();
  }
  return names;
}

// The solved flight, with the control surfaces that have a slider.
simulate::AeroFlight solvedFlight(const CommandState& state) {
  simulate::AeroFlight flight =
      simulate::AeroFlight::of(state.object(kAircraft).value(QStringLiteral("solved")).toObject());
  const QStringList names = controlNames(state);
  flight.controls.erase(std::remove_if(flight.controls.begin(), flight.controls.end(),
                                       [&names](const std::pair<QString, double>& control) {
                                         return !names.contains(control.first);
                                       }),
                        flight.controls.end());
  return flight;
}

simulate::AeroFlight slidersFlight(const CommandState& state, const simulate::Units& units) {
  simulate::AeroFlight flight = solvedFlight(state);
  const auto read = [&state](const QString& id, double& value) {
    if (!state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id))) {
      value = state.value(id);
    }
  };
  const simulate::QuantityUnit speed = simulate::flowUnit(QStringLiteral("m/s"), units);
  double shown = simulate::toShown(flight.speed, speed);
  read(QStringLiteral("speed"), shown);
  flight.speed = simulate::toModel(shown, speed);
  read(QStringLiteral("angle"), flight.angle);
  read(QStringLiteral("sideslip"), flight.sideslip);
  for (std::size_t i = 0; i < flight.controls.size(); ++i) {
    read(controlKey(static_cast<int>(i)), flight.controls[i].second);
  }
  return flight;
}

void putFlight(CommandState& state, const simulate::AeroFlight& flight, const simulate::Units& units) {
  putNumber(state, QStringLiteral("speed"),
            simulate::toShown(flight.speed, simulate::flowUnit(QStringLiteral("m/s"), units)));
  putNumber(state, QStringLiteral("angle"), flight.angle);
  putNumber(state, QStringLiteral("sideslip"), flight.sideslip);
  const QStringList names = controlNames(state);
  for (int i = 0; i < names.size(); ++i) {
    const auto own = std::find_if(flight.controls.begin(), flight.controls.end(),
                                  [&](const std::pair<QString, double>& control) { return control.first == names[i]; });
    putNumber(state, controlKey(i), own == flight.controls.end() ? 0.0 : own->second);
  }
}

// Whether the sliders are shown: the results are of the design as it is and
// the picture is theirs.
bool slidersShown(const CommandState& state) {
  return !state.object(kAircraft).isEmpty() && state.choice(QStringLiteral("case")) != QLatin1String("stall");
}

QString pictureName(const QString& quantity) {
  return quantity == QLatin1String("section_lift")    ? MainWindow::tr("Section Lift Coefficient")
         : quantity == QLatin1String("lift_per_span") ? MainWindow::tr("Lift per Span")
                                                      : MainWindow::tr("Lift Left Before the Stall");
}

} // namespace

// ---------------------------------------------------------------------------
// The picture

void MainWindow::showAircraftScene(const simulate::FlowScene& scene) {
  if (scene.empty()) {
    m_viewer->showFlowScene(m_simulationShown); // the results' own, or none
    return;
  }
  simulate::ResultsMesh only;
  only.study = simulationStudy();
  only.scene = scene;
  m_viewer->showFlowScene(only);
}

void MainWindow::dropAircraftPicture() {
  m_aeroPicture = AeroPicture();
  m_aeroForces = AeroForces();
}

const MainWindow::AeroForces& MainWindow::aircraftForces(const QString& study, const QJsonObject& flight) {
  QJsonObject request = flight;
  request.insert(QStringLiteral("query"), QStringLiteral("simulation_air_forces"));
  request.insert(QStringLiteral("study"), study);
  if (request == m_aeroForces.request) {
    return m_aeroForces;
  }
  AeroForces forces;
  forces.request = request;
  try {
    forces.answer = queryObject(request);
  } catch (const std::exception& e) {
    forces.why = errorText(e);
    qInfo().noquote() << QStringLiteral("Aircraft forces of %1 refused: %2").arg(study, logname::text(modelText(e)));
  }
  m_aeroForces = std::move(forces);
  return m_aeroForces;
}

QString MainWindow::showAerodynamicsResults(const QString& study, const QJsonObject& display) {
  if (!m_session || m_session->def().id != kResultsPanel) {
    dropAircraftPicture(); // the panel drops them itself when they change
  }
  const simulate::Units units = simulate::unitsFor(lengthUnit());
  QString quantity = str(display, "quantity");
  if (quantity.isEmpty()) {
    quantity = QStringLiteral("stall_margin");
  }
  const bool stall = str(display, "case") == QLatin1String("stall");
  const QString key = QStringList{study, quantity, stall ? QStringLiteral("stall") : QStringLiteral("flight")}.join(
      QLatin1Char('\n'));
  if (m_aeroPicture.key != key) {
    AeroPicture picture;
    // First: this reads results kept in the cache folder into the session,
    // where simulation_field, which takes no folder, finds them.
    picture.results = flowQuery("simulation_results", study, {{QStringLiteral("cache"), simulationCacheFolder()}});
    try {
      const QJsonObject field = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_field")},
                                             {QStringLiteral("study"), study},
                                             {QStringLiteral("quantity"), quantity},
                                             {QStringLiteral("load_case"), stall ? QStringLiteral("stall")
                                                                                 : QStringLiteral("flight")}});
      picture.mesh = simulate::ResultsMesh::of(field);
      picture.along = field.value(QStringLiteral("along")).toArray();
      picture.current = field.value(QStringLiteral("current")).toBool();
    } catch (const std::exception& e) {
      return errorText(e);
    }
    if (picture.mesh.triangles.empty()) {
      return tr("%1 has no results yet: solve it first.").arg(study);
    }
    picture.key = key;
    m_aeroPicture = std::move(picture);
  }
  simulate::ResultsMesh mesh = m_aeroPicture.mesh;
  const QJsonObject solved = m_aeroPicture.results.value(stall ? QStringLiteral("at_stall") : QStringLiteral("flight"))
                                 .toObject();
  QJsonArray strips = solved.value(QStringLiteral("strips")).toArray();
  double speed = solved.value(QStringLiteral("speed")).toDouble();
  double angle = solved.value(QStringLiteral("angle")).toDouble();
  const QJsonObject flight = display.value(QStringLiteral("flight")).toObject();
  if (!stall && !flight.isEmpty() && m_aeroPicture.current) {
    // The same points in the sliders' flight: only the strips change.
    const AeroForces& forces = aircraftForces(study, flight);
    if (!forces.why.isEmpty()) {
      return forces.why;
    }
    strips = forces.answer.value(QStringLiteral("strips")).toArray();
    const std::vector<float> values =
        simulate::valuesAlong(m_aeroPicture.along, strips, simulate::stripKey(mesh.quantity));
    if (values.empty() || values.size() != mesh.values.size()) {
      return tr("The colors of this flight do not belong to the picture: solve the study again.");
    }
    mesh.values = values;
    const auto ends = std::minmax_element(values.begin(), values.end());
    mesh.min = static_cast<double>(*ends.first);
    mesh.max = static_cast<double>(*ends.second);
    speed = flight.value(QStringLiteral("speed")).toDouble();
    angle = flight.value(QStringLiteral("angle")).toDouble();
  }
  simulate::showStallInPercent(mesh);
  if (mesh.unit == QLatin1String("N/m")) {
    const simulate::QuantityUnit unit = simulate::flowUnit(mesh.unit, units);
    for (float& value : mesh.values) {
      value = static_cast<float>(simulate::toShown(static_cast<double>(value), unit));
    }
    mesh.min = simulate::toShown(mesh.min, unit);
    mesh.max = simulate::toShown(mesh.max, unit);
    mesh.unit = unit.name;
  }
  mesh.rigid = true;
  mesh.colorScale = simulate::colorScaleOf(str(display, "colors"));
  mesh.current = m_aeroPicture.current;
  mesh.title = stall ? tr("%1, at the Stall").arg(pictureName(mesh.quantity)) : pictureName(mesh.quantity);
  mesh.scene = simulate::FlowScene();
  mesh.scene.legend << simulate::aeroFlightLegend(speed, angle, units);
  if (display.value(QStringLiteral("marks")).toBool(true)) {
    simulate::addAeroMarks(mesh.scene, m_aeroPicture.results);
  }
  if (display.value(QStringLiteral("band")).toBool()) {
    simulate::addLiftBand(mesh.scene, strips, m_aeroPicture.results.value(QStringLiteral("axes")).toObject());
    mesh.scene.legend << tr("Lines over the wing: lift per span");
  }
  m_simulationCurrent = m_aeroPicture.current;
  setSimulationShown(mesh);
  return QString();
}

// ---------------------------------------------------------------------------
// Results

CommandDef MainWindow::aerodynamicsResultsCommand() {
  simulate::FlowResults results;
  results.kind = QStringLiteral("aerodynamics");
  results.id = kResultsPanel;
  results.name = tr("Aircraft Results");
  results.tooltip = tr("Shows how close the wing is to stalling, the balance and the performance");
  results.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"),  QStringLiteral("lift"),
                      QStringLiteral("drag"),         QStringLiteral("stall"),     QStringLiteral("glide"),
                      QStringLiteral("stability"),    QStringLiteral("neutral point"),
                      QStringLiteral("center of gravity")};
  const auto number = [](const QString& id, const QString& label, double least, double most, const QString& tip) {
    return valueInput(id, label, ValueKind::Unitless, QStringLiteral("0"))
        .withSlider(least, most, 1)
        .withoutMakeDefault()
        .withVisible(slidersShown)
        .withTooltip(tip);
  };
  results.inputs = {
      choiceInput(QStringLiteral("quantity"), tr("Colors"),
                  {{QStringLiteral("stall_margin"), QStringLiteral("Lift left before the stall")},
                   {QStringLiteral("section_lift"), QStringLiteral("Section lift coefficient")},
                   {QStringLiteral("lift_per_span"), QStringLiteral("Lift per span")}},
                  QStringLiteral("stall_margin"))
          .withTooltip(tr("What the wing, the tail and the fin are colored by")),
      simulationColorScaleInput(), // mitcad#6725
      checkInput(QStringLiteral("band"), tr("Lift Band"))
          .withTooltip(tr("Draws the lift along the span as lines standing on the wing")),
      checkInput(QStringLiteral("marks"), tr("Balance Points"), true)
          .withTooltip(tr("Marks the center of gravity and the neutral point")),
      choiceInput(QStringLiteral("case"), tr("Flight"),
                  {{QStringLiteral("flight"), QStringLiteral("As the sliders give it")},
                   {QStringLiteral("stall"), QStringLiteral("At the stall")}},
                  QStringLiteral("flight"))
          .withTooltip(tr("The flight shown: the sliders', or the slowest one, where the wing stalls first")),
      number(QStringLiteral("angle"), tr("Angle of Attack (°)"), -10.0, 20.0,
             tr("The angle between the wing's direction and the air, nose up positive")),
      number(QStringLiteral("sideslip"), tr("Sideslip (°)"), -15.0, 15.0, tr("The air from the right is positive")),
      number(QStringLiteral("speed"), tr("Speed (m/s)"), 2.0, 60.0, tr("The speed through the air"))
          .withLabel([this](const CommandState&) {
            return tr("Speed (%1)")
                .arg(simulate::flowUnit(QStringLiteral("m/s"), simulate::unitsFor(lengthUnit())).name);
          })
          .withKept(simulate::keptIn([this](const CommandState&) {
            return simulate::flowUnit(QStringLiteral("m/s"), simulate::unitsFor(lengthUnit()));
          })),
  };
  for (int i = 0; i < kControlSliders; ++i) {
    results.inputs.push_back(
        number(controlKey(i), tr("Control Surface %1 (°)").arg(i + 1), -25.0, 25.0,
               tr("Trailing edge down, rolling to the right and nose to the right are positive"))
            .withLabel([i](const CommandState& state) {
              return QStringLiteral("%1 (°)").arg(controlNames(state).value(i));
            })
            .withVisible([i](const CommandState& state) {
              return slidersShown(state) && i < controlNames(state).size();
            }));
  }
  results.inputs.push_back(
      noteInput(
          QStringLiteral("flight_note"),
          [this](const CommandState& state) {
            InputNote note;
            const simulate::Units units = simulate::unitsFor(lengthUnit());
            const simulate::AeroFlight flight = slidersFlight(state, units);
            const bool own = !flight.same(solvedFlight(state));
            const AeroForces& forces = aircraftForces(simulationStudy(), own ? flight.json() : QJsonObject());
            if (own) {
              note.actions = {tr("Solved Flight")};
            }
            if (!forces.why.isEmpty()) {
              note.notice = forces.why;
              note.noticeLevel = NoticeLevel::Warning;
              return note;
            }
            note.text = simulate::aeroFlightLines(forces.answer, units).join(QLatin1Char('\n'));
            QStringList warnings;
            for (const QJsonValue& warning : forces.answer.value(QStringLiteral("warnings")).toArray()) {
              warnings << modelMessage(warning.toString());
            }
            note.notice = warnings.join(QLatin1Char('\n'));
            note.noticeLevel = NoticeLevel::Warning;
            return note;
          },
          nullptr)
          .withNoteEdit([this](int, CommandState& state, const CommandContext&) {
            putFlight(state, solvedFlight(state), simulate::unitsFor(lengthUnit()));
          })
          .withVisible(slidersShown));

  results.fill = [this](CommandState& state, const QJsonObject& answer, bool opening) {
    dropAircraftPicture();
    const QString study = simulationStudy();
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    // Sliders the user moved stay when the design is solved again; those
    // left at the solved flight follow the new one.
    const QStringList before = controlNames(state);
    const bool moved = !opening && !state.object(kAircraft).isEmpty() &&
                       !slidersFlight(state, units).same(solvedFlight(state));
    const simulate::AeroFlight chosen = slidersFlight(state, units);
    QJsonObject aircraft;
    if (answer.value(QStringLiteral("solved")).toBool() && answer.value(QStringLiteral("current")).toBool()) {
      const AeroForces& forces = aircraftForces(study, QJsonObject());
      if (forces.why.isEmpty()) {
        aircraft = {{QStringLiteral("solved"), forces.answer.value(QStringLiteral("solved"))},
                    {QStringLiteral("range"), forces.answer.value(QStringLiteral("range"))}};
      }
    }
    if (aircraft.isEmpty() && moved) {
      return; // out of date until the solve that follows: the sliders wait
    }
    state.setObject(kAircraft, aircraft);
    const QJsonObject shown =
        opening ? m_simulationDisplays.value(study).value(QStringLiteral("flow")).toObject() : QJsonObject();
    if (!shown.isEmpty()) {
      state.setChoice(QStringLiteral("quantity"), str(shown, "quantity"));
      state.setChoice(QStringLiteral("case"), str(shown, "case"));
      state.setChecked(QStringLiteral("band"), shown.value(QStringLiteral("band")).toBool());
      state.setChecked(QStringLiteral("marks"), shown.value(QStringLiteral("marks")).toBool(true));
    }
    if (aircraft.isEmpty()) {
      return;
    }
    const QJsonObject last = shown.value(QStringLiteral("flight")).toObject();
    putFlight(state,
              !last.isEmpty()                              ? simulate::AeroFlight::of(last)
              : moved && before == controlNames(state) ? chosen
                                                           : solvedFlight(state),
              units);
  };
  results.display = [this](const CommandState& state) {
    const QString quantity = state.choice(QStringLiteral("quantity"));
    QJsonObject display{{QStringLiteral("quantity"), quantity},
                        {QStringLiteral("case"), state.choice(QStringLiteral("case"))},
                        {QStringLiteral("band"), state.checked(QStringLiteral("band"))},
                        {QStringLiteral("marks"), state.checked(QStringLiteral("marks"))}};
    if (slidersShown(state)) {
      const simulate::AeroFlight flight = slidersFlight(state, simulate::unitsFor(lengthUnit()));
      if (!flight.same(solvedFlight(state))) {
        display.insert(QStringLiteral("flight"), flight.json());
      }
    }
    return display;
  };
  results.lines = [](const QJsonObject& answer, const simulate::Units& units) {
    return simulate::aeroWordLines(answer, units, [](const QString& text) { return modelMessage(text); });
  };
  return flowResultsCommand(results);
}

// ---------------------------------------------------------------------------
// Flight Modes

CommandDef MainWindow::flightModesCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.flight_modes");
  def.name = tr("Flight Modes");
  def.icon = QStringLiteral("flight-modes");
  def.tooltip = tr("Shows how the aircraft swings by itself after a gust, as a moving picture");
  def.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"), QStringLiteral("stability"),
                  QStringLiteral("phugoid"),      QStringLiteral("dutch roll"), QStringLiteral("spiral"),
                  QStringLiteral("short period"), QStringLiteral("animation"),  QStringLiteral("oscillation")};
  def.closeOnly = true;
  const auto modes = [](const CommandState& state) {
    return state.object(QStringLiteral("modes")).value(QStringLiteral("modes")).toArray();
  };
  const auto chosen = [modes](const CommandState& state) {
    return modes(state).at(state.choice(QStringLiteral("motion")).toInt()).toObject();
  };
  const auto any = [modes](const CommandState& state) { return !modes(state).isEmpty(); };
  def.inputs = {
      choiceInput(QStringLiteral("motion"), tr("Motion"), {}, QStringLiteral("0"))
          .withChoices([modes](const CommandState& state) {
            QVector<QPair<QString, QString>> choices;
            const QJsonArray list = modes(state);
            for (qsizetype i = 0; i < list.size(); ++i) {
              const QString kind = str(list.at(i).toObject(), "kind");
              choices.append(qMakePair(QString::number(i),
                                       kind == QLatin1String("fast_pitching")   ? tr("Fast pitching")
                                       : kind == QLatin1String("slow_pitching") ? tr("Slow pitching")
                                       : kind == QLatin1String("side_swing")    ? tr("Side swing")
                                       : kind == QLatin1String("roll")          ? tr("Roll")
                                       : kind == QLatin1String("spiral")        ? tr("Spiral")
                                                                                : kind));
            }
            return choices;
          })
          .withVisible(any)
          .withTooltip(tr("One of the aircraft's own motions about its steady flight")),
      valueInput(QStringLiteral("size"), tr("Size (°)"), ValueKind::Unitless, QStringLiteral("10"))
          .withSlider(2.0, 30.0, 0)
          .withVisible(any)
          .withTooltip(tr("The largest turning shown: how it swings does not depend on it")),
      noteInput(
          QStringLiteral("motion_note"),
          [this, chosen](const CommandState& state) {
            InputNote note;
            const QString why = str(state.object(QStringLiteral("modes")), "why");
            if (!why.isEmpty()) {
              note.notice = why;
              note.noticeLevel = NoticeLevel::Warning;
              return note;
            }
            const QJsonObject mode = chosen(state);
            QStringList lines{modelMessage(str(mode, "text"))};
            const simulate::FlightMotion motion(mode, state.value(QStringLiteral("size")), m_flightModeSpan);
            const QString rate = simulate::motionRateText(motion.rate());
            if (!rate.isEmpty()) {
              lines << rate;
            }
            note.text = lines.join(QLatin1Char('\n'));
            if (mode.value(QStringLiteral("time_to_double")).isDouble()) {
              note.notice = str(mode, "kind") == QLatin1String("spiral")
                                ? tr("It grows slowly: the pilot corrects it without noticing.")
                                : tr("It grows by itself: move the center of gravity forward.");
              note.noticeLevel = str(mode, "kind") == QLatin1String("spiral") ? NoticeLevel::Information
                                                                              : NoticeLevel::Warning;
            }
            return note;
          },
          nullptr),
      noteInput(
          QStringLiteral("limits"),
          [](const CommandState& state) {
            InputNote note;
            QStringList lines;
            for (const QJsonValue& line : state.object(QStringLiteral("modes")).value(QStringLiteral("notes")).toArray()) {
              lines << modelMessage(line.toString());
            }
            note.text = lines.join(QLatin1Char('\n'));
            return note;
          },
          nullptr)
          .withHeading(tr("What this estimate leaves out"))
          .withVisible([](const CommandState& state) {
            return !state.object(QStringLiteral("modes")).value(QStringLiteral("notes")).toArray().isEmpty();
          }),
      simulate::experimentalNote(QStringLiteral("modes")),
  };
  def.init = [this](CommandState& state, const CommandContext&) {
    const QString study = simulationStudy();
    QJsonObject answer;
    try {
      answer = queryObject({{QStringLiteral("query"), QStringLiteral("simulation_flight_modes")},
                            {QStringLiteral("study"), study}});
    } catch (const std::exception& e) {
      answer = {{QStringLiteral("why"), errorText(e)}};
      qInfo().noquote() << QStringLiteral("Flight modes of %1 refused: %2").arg(study, logname::text(modelText(e)));
    }
    // Read once for the panel: the picture asks for it at every change.
    m_flightModeSpan = simulate::FlightAircraft::of(aircraftRead(study), m_flightModeAircraft)
                           ? m_flightModeAircraft.span
                           : 0.0;
    state.setObject(QStringLiteral("modes"), answer);
    state.setChoice(QStringLiteral("motion"), QStringLiteral("0"));
    qInfo().noquote() << QStringLiteral("Flight modes panel: %1, %2 motion(s)")
                             .arg(study)
                             .arg(answer.value(QStringLiteral("modes")).toArray().size());
  };
  def.build = [this, chosen](const CommandState& state, const CommandContext&) -> Built {
    const QJsonObject mode = chosen(state);
    if (mode.isEmpty()) {
      return Built::of(QJsonObject());
    }
    return Built::of(QJsonObject{{QStringLiteral("study"), simulationStudy()},
                                 {QStringLiteral("mode"), mode},
                                 {QStringLiteral("size"), state.value(QStringLiteral("size"))}});
  };
  def.acceptPreview = [this](const QJsonObject& built) {
    return playFlightMode(str(built, "study"), built.value(QStringLiteral("mode")).toObject(),
                          built.value(QStringLiteral("size")).toDouble());
  };
  def.accept = [](const CommandState&, const CommandContext&) { return true; };
  return def;
}

QString MainWindow::playFlightMode(const QString& study, const QJsonObject& mode, double size) {
  if (mode.isEmpty()) {
    if (m_flightModeTimer != nullptr && m_flightModeTimer->isActive()) {
      m_flightModeTimer->stop();
      m_viewer->endFlightView();
      qInfo().noquote() << QStringLiteral("Flight mode: stopped");
    }
    return QString();
  }
  if (!(m_flightModeSpan > 0.0)) {
    return tr("The aircraft's directions are not known.");
  }
  const simulate::FlightMotion motion(mode, size, m_flightModeSpan);
  if (motion.empty()) {
    return tr("This motion has no picture.");
  }
  m_flightMotion = motion;
  if (m_flightModeTimer == nullptr) {
    m_flightModeTimer = new QTimer(this);
    m_flightModeTimer->setInterval(kModeStep);
    connect(m_flightModeTimer, &QTimer::timeout, this, [this] {
      showFlightPose(m_flightMotion.at(static_cast<double>(m_flightModeClock.elapsed()) / 1000.0));
    });
  }
  if (!m_flightModeTimer->isActive()) {
    m_viewer->beginFlightView(m_flightModeSpan, false, m_flightModeAircraft.images);
    showFlightPose(simulate::FlightPose()); // the steady flight, which the camera belongs to
  }
  m_flightModeClock.start();
  m_flightModeTimer->start();
  qInfo().noquote() << QStringLiteral("Flight mode: %1 of %2, %3 s, rate %4, turning %5")
                           .arg(str(mode, "kind"), study)
                           .arg(motion.clip(), 0, 'f', 1)
                           .arg(motion.rate(), 0, 'g', 3)
                           .arg(motion.turning(), 0, 'f', 1);
  return QString();
}

void MainWindow::showFlightPose(const simulate::FlightPose& pose) {
  // The ground is there to see the motion against: one span below.
  simulate::FlightPose over = pose;
  over.position[2] += m_flightModeAircraft.span / 1000.0;
  m_viewer->showFlight(simulate::GroundPlace::of(m_flightModeAircraft, over), over, nullptr);
}

// ---------------------------------------------------------------------------
// The kind

void MainWindow::registerSimulateAerodynamicsCommands() {
  m_registry->add(aircraftSurfacesCommand());
  m_registry->add(aircraftControlsCommand());
  m_registry->add(aircraftBalanceCommand());
  m_registry->add(aircraftConditionsCommand());
  m_registry->add(aerodynamicsResultsCommand());
  m_registry->add(flightModesCommand());
  m_registry->add(testFlightCommand());
  m_registry->add(aircraftLoadCommand());
  simulate::FlowStudyKind kind;
  kind.kind = QStringLiteral("aerodynamics");
  kind.resultsCommand = kResultsPanel;
  kind.settingsCommand = QStringLiteral("simulate.aircraft_surfaces");
  kind.show = [this](const QString& study, const QJsonObject& display) {
    return showAerodynamicsResults(study, display);
  };
  kind.solved = [this](const QString&, const QJsonObject&) {
    dropAircraftPicture(); // of the results before; the shared line says the end
    return false;
  };
  addFlowStudyKind(kind);
}

} // namespace mitcad
