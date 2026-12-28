// SPDX-License-Identifier: MIT
// Test Flight in the Simulate workspace (mitcad#6077, app/COMMANDS.md "The
// Simulate workspace: Aircraft"): the aircraft of the shown aerodynamics
// study flown with the keyboard or a gamepad (platform/Gamepad.hpp) over a
// ground of lines, from a height, at a speed and in a wind. The flight is the
// model's (prepare_flight, core/flight); this file gives it the keys, the
// sticks and the time, and the view its camera (view/FlightView.cpp). It changes nothing of the design; how it
// starts is kept with the study (edit_simulation_study `flight`), an
// ordinary edit made only when the user changes a value of the panel.
//
// It starts paused at the balanced speed. It pauses when the 3D view loses
// the keyboard, and ends with its panel: Close, Escape, another tab of the
// ribbon, a command, or another design.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/Json.hpp"
#include "../platform/Gamepad.hpp"
#include "FlightDock.hpp"
#include "FlightMath.hpp"
#include "SimulationUnits.hpp"
#include "mcp/LogNames.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <optional>
#include <utility>

#include <QElapsedTimer>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

namespace mitcad {
namespace {

// A picture every this many milliseconds; a longer pause between two (the
// window dragged) is flown as at most a quarter of a second.
constexpr int kFrame = 16;
constexpr double kLongest = 0.25;

} // namespace

struct MainWindow::TestFlight {
  QString study;
  simulate::FlightAircraft aircraft;
  std::optional<rust::Box<ViewFlight>> flight;
  simulate::FlightControls controls;
  simulate::ChaseCamera chase;
  QTimer timer;
  QElapsedTimer clock;
  bool playing = false;
  bool over = false;
  bool stalled = false; // as last logged
  // Read also while the flight is paused, for the Start button.
  std::unique_ptr<Gamepad> gamepad;
  QTimer gamepadTimer;
  GamepadState pad; // as last read
};

CommandDef MainWindow::testFlightCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.test_flight");
  def.name = tr("Test Flight");
  def.icon = QStringLiteral("test-flight");
  def.tooltip = tr("Flies the study's aircraft with the keyboard or a gamepad in the 3D view");
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Model;
  def.keywords = {QStringLiteral("aerodynamics"), QStringLiteral("aircraft"), QStringLiteral("fly"),
                  QStringLiteral("simulator"),    QStringLiteral("pilot"),    QStringLiteral("wind"),
                  QStringLiteral("keyboard"),     QStringLiteral("gamepad")};
  def.run = [this] { openTestFlight(); };
  return def;
}

void MainWindow::openTestFlight() {
  const QString study = simulationStudy();
  if (!isAircraftStudy(study)) {
    return;
  }
  if (m_flightDock == nullptr) {
    m_flightDock = new FlightDock(this);
    addDockWidget(Qt::BottomDockWidgetArea, m_flightDock);
    FlightDock* dock = m_flightDock;
    connect(dock, &FlightDock::closed, this, [this] { endTestFlight(QStringLiteral("closed")); });
    connect(dock, &FlightDock::playToggled, this, [this] {
      if (m_testFlight) {
        playTestFlight(!m_testFlight->playing);
      }
    });
    connect(dock, &FlightDock::resetRequested, this, [this] {
      if (m_testFlight) {
        resetTestFlight(QStringLiteral("reset"));
        m_viewer->setFocus(Qt::OtherFocusReason);
      }
    });
    connect(dock, &FlightDock::viewChanged, this, [this] {
      qInfo().noquote() << QStringLiteral("Test flight view: %1")
                               .arg(m_flightDock->view() == FlightDock::View::Ground ? QStringLiteral("ground")
                                                                                     : QStringLiteral("chase"));
      if (m_testFlight) {
        showTestFlight(0.0);
      }
    });
    connect(dock, &FlightDock::keysChanged, this, [this] {
      if (m_testFlight) {
        m_testFlight->controls.release();
      }
    });
    connect(dock, &FlightDock::startChanged, this, [this] { putFlightStart(); });
    connect(m_viewer, &OcctViewer::flightKey, this, [this](int key, bool pressed) { testFlightKey(key, pressed); });
    connect(m_viewer, &OcctViewer::flightKeysLost, this, [this] {
      if (m_testFlight) {
        m_testFlight->controls.release();
        if (m_testFlight->playing) {
          playTestFlight(false);
        }
      }
    });
  }
  endTestFlight(QStringLiteral("started again"), true);
  QString why;
  simulate::FlightAircraft aircraft;
  if (!simulate::FlightAircraft::of(aircraftRead(study, &why), aircraft)) {
    showHint(why.isEmpty() ? tr("The aircraft's directions are not known.") : why);
    return;
  }
  m_testFlight = std::make_shared<TestFlight>();
  m_testFlight->study = study;
  m_testFlight->aircraft = aircraft;
  TestFlight* own = m_testFlight.get();
  own->timer.setInterval(kFrame);
  own->timer.setTimerType(Qt::PreciseTimer);
  connect(&own->timer, &QTimer::timeout, this, [this] {
    if (m_testFlight) {
      const double seconds = std::min(kLongest, static_cast<double>(m_testFlight->clock.restart()) / 1000.0);
      showTestFlight(seconds);
    }
  });
  fillFlightDock();
  m_flightDock->show();
  m_flightDock->raise();
  m_viewer->beginFlightView(aircraft.span, true, aircraft.images);
  m_viewer->setFocus(Qt::OtherFocusReason);
  resetTestFlight(QStringLiteral("ready"));
  m_flightDock->setGamepad(false, QString());
  const GamepadLibrary library = GamepadLibrary::load(gamepadLibraryName());
  if (!library.loaded) {
    qInfo().noquote() << QStringLiteral("Test flight without gamepads: %1").arg(logname::text(library.error));
    return;
  }
  own->gamepad = std::make_unique<Gamepad>(library);
  if (!own->gamepad->ready()) {
    qInfo().noquote() << QStringLiteral("Test flight without gamepads: SDL did not start");
    own->gamepad.reset();
    return;
  }
  connect(&own->gamepadTimer, &QTimer::timeout, this, [this] { readTestFlightGamepad(); });
  own->gamepadTimer.start(kFrame);
}

void MainWindow::readTestFlightGamepad() {
  if (!m_testFlight || !m_testFlight->gamepad || m_flightDock == nullptr) {
    return;
  }
  TestFlight& own = *m_testFlight;
  const GamepadState before = std::exchange(own.pad, own.gamepad->read());
  const GamepadState& pad = own.pad;
  if (pad.connected != before.connected || pad.name != before.name) {
    m_flightDock->setGamepad(pad.connected, pad.name);
    qInfo().noquote() << QStringLiteral("Test flight gamepad: %1")
                             .arg(pad.connected ? logname::text(pad.name) : QStringLiteral("none"));
  }
  // Another window's application may be the one it is held for.
  if (!pad.connected || !isActiveWindow()) {
    own.controls.steer({});
    return;
  }
  own.controls.steer(simulate::FlightSticks::of(pad.leftX, pad.leftY, pad.rightX, pad.rightY));
  if (pad.start && !before.start) {
    playTestFlight(!own.playing);
  }
}

void MainWindow::fillFlightDock() {
  if (!m_testFlight || m_flightDock == nullptr) {
    return;
  }
  const QJsonObject settings =
      m_snapshot.simulationStudy(m_testFlight->study).value(QStringLiteral("flight")).toObject();
  FlightDock::Start start;
  start.height = settings.value(QStringLiteral("height")).toDouble(start.height);
  start.speed = settings.value(QStringLiteral("speed")).toDouble(0.0);
  start.wind = settings.value(QStringLiteral("wind_speed")).toDouble(0.0);
  start.windFrom = settings.value(QStringLiteral("wind_direction")).toDouble(0.0);
  start.propeller = str(settings, "propeller");
  QStringList propellers;
  for (const QJsonValue& value : std::as_const(m_snapshot.simulationStudies)) {
    const QJsonObject study = value.toObject();
    if (str(study, "kind") == QLatin1String("propeller")) {
      propellers << str(study, "name");
    }
  }
  m_flightDock->setFlight(m_testFlight->study, start, propellers, simulate::unitsFor(lengthUnit()));
}

void MainWindow::putFlightStart() {
  if (!m_testFlight || m_flightDock == nullptr) {
    return;
  }
  const FlightDock::Start start = m_flightDock->start();
  QJsonObject settings = m_snapshot.simulationStudy(m_testFlight->study).value(QStringLiteral("flight")).toObject();
  settings.insert(QStringLiteral("height"), start.height);
  settings.insert(QStringLiteral("wind_speed"), start.wind);
  settings.insert(QStringLiteral("wind_direction"), start.windFrom);
  settings.remove(QStringLiteral("speed"));
  if (start.speed > 0.0) {
    settings.insert(QStringLiteral("speed"), start.speed);
  }
  settings.remove(QStringLiteral("propeller"));
  if (!start.propeller.isEmpty()) {
    settings.insert(QStringLiteral("propeller"), start.propeller);
  }
  playTestFlight(false);
  const std::shared_ptr<TestFlight> flight = m_testFlight;
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
                        {QStringLiteral("name"), flight->study},
                        {QStringLiteral("flight"), settings}})) {
    qInfo().noquote() << QStringLiteral("Test flight start refused: %1").arg(logname::text(m_lastError));
    if (m_testFlight == flight) {
      m_flightDock->setMessage(m_lastError);
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Test flight start of %1: %2")
                           .arg(flight->study, QString::fromUtf8(compactJson(settings)));
  if (m_testFlight == flight) {
    resetTestFlight(QStringLiteral("ready"));
  }
}

void MainWindow::resetTestFlight(const QString& what) {
  if (!m_testFlight || m_flightDock == nullptr) {
    return;
  }
  TestFlight& own = *m_testFlight;
  playTestFlight(false);
  own.over = false;
  own.stalled = false;
  own.flight.reset();
  // Prepared from the study again: its values may have changed since.
  try {
    own.flight.emplace(idleDocument().prepare_flight(rustStr(own.study.toUtf8())));
  } catch (const std::exception& e) {
    own.over = true;
    qInfo().noquote() << QStringLiteral("Test flight of %1 refused: %2").arg(own.study, logname::text(modelText(e)));
    m_flightDock->setPlaying(false, true);
    m_flightDock->setMessage(errorText(e));
    m_flightDock->setThrottle(-1.0);
    return;
  }
  const ViewFlight& flight = **own.flight;
  own.controls.reset(flight.start_throttle());
  m_flightDock->setThrottle(flight.has_propeller() ? own.controls.throttle : -1.0);
  m_flightDock->setPlaying(false, false);
  const rust::String balance = flight.no_balance(); // why there is no balanced speed; empty: there is one
  m_flightDock->setMessage(
      userText(QString::fromUtf8(balance.data(), static_cast<qsizetype>(balance.size()))));
  const FlightFrame frame = flight.now();
  own.chase.reset(simulate::FlightPose::ofFrame({frame.position[0], frame.position[1], frame.position[2]},
                                                {frame.attitude[0], frame.attitude[1], frame.attitude[2],
                                                 frame.attitude[3]}),
                  own.aircraft.span);
  qInfo().noquote() << QStringLiteral("Test flight %1: %2, height %3 m, speed %4 m/s")
                           .arg(what, own.study)
                           .arg(frame.height, 0, 'f', 1)
                           .arg(frame.speed, 0, 'f', 1);
  showTestFlight(0.0);
}

void MainWindow::playTestFlight(bool on) {
  if (!m_testFlight || m_flightDock == nullptr) {
    return;
  }
  TestFlight& own = *m_testFlight;
  if (on && (own.over || !own.flight)) {
    return; // Reset first
  }
  if (on == own.playing) {
    return;
  }
  own.playing = on;
  (*own.flight)->set_paused(!on);
  m_flightDock->setPlaying(on, own.over);
  if (on) {
    m_viewer->setFocus(Qt::OtherFocusReason); // the keys are the view's
    own.clock.start();
    own.timer.start();
  } else {
    own.timer.stop();
  }
  qInfo().noquote() << (on ? QStringLiteral("Test flight playing") : QStringLiteral("Test flight paused"));
}

void MainWindow::showTestFlight(double seconds) {
  if (!m_testFlight || !m_testFlight->flight || m_flightDock == nullptr) {
    return;
  }
  TestFlight& own = *m_testFlight;
  ViewFlight& flight = **own.flight;
  const bool flies = own.playing && seconds > 0.0;
  if (flies) {
    own.controls.advance(seconds);
  }
  const FlightFrame frame = flies ? flight.advance(seconds, own.controls.elevator, own.controls.ailerons,
                                                   own.controls.rudder, own.controls.throttle)
                                  : flight.now();
  const simulate::FlightPose pose = simulate::FlightPose::ofFrame(
      {frame.position[0], frame.position[1], frame.position[2]},
      {frame.attitude[0], frame.attitude[1], frame.attitude[2], frame.attitude[3]});
  const simulate::FlightCamera camera = m_flightDock->view() == FlightDock::View::Ground
                                            ? simulate::pilotCamera(pose, own.aircraft.span)
                                            : own.chase.follow(pose, flies ? seconds : 0.0);
  m_viewer->showFlight(simulate::GroundPlace::of(own.aircraft, pose), pose, &camera);
  m_flightDock->setReadout(frame.speed, frame.height, frame.angle_of_attack, frame.stalled);
  if (flight.has_propeller()) {
    m_flightDock->setThrottle(own.controls.throttle);
  }
  const bool stalled = !simulate::flightStallText(frame.stalled).isEmpty();
  if (stalled != own.stalled) {
    own.stalled = stalled;
    qInfo().noquote() << (stalled ? QStringLiteral("Test flight stalled") : QStringLiteral("Test flight not stalled"));
  }
  if (frame.over && !own.over) {
    own.over = true;
    playTestFlight(false);
    m_flightDock->setPlaying(false, true);
    m_flightDock->setMessage(simulate::flightEndText(frame.ground_speed, simulate::unitsFor(lengthUnit())));
    qInfo().noquote() << (frame.ground_speed < 0.0
                              ? QStringLiteral("Test flight ended after %1 s: too fast to compute")
                                    .arg(frame.time, 0, 'f', 1)
                              : QStringLiteral("Test flight ended after %1 s: ground at %2 m/s")
                                    .arg(frame.time, 0, 'f', 1)
                                    .arg(frame.ground_speed, 0, 'f', 1));
  }
}

void MainWindow::testFlightKey(int key, bool pressed) {
  if (!m_testFlight || m_flightDock == nullptr) {
    return;
  }
  using simulate::FlightKey;
  std::optional<FlightKey> control;
  switch (key) {
  case Qt::Key_Escape:
    if (pressed) {
      m_flightDock->close(); // closed() ends the flight
    }
    return;
  case Qt::Key_Space:
    if (pressed) {
      playTestFlight(!m_testFlight->playing);
    }
    return;
  case Qt::Key_Down:
  case Qt::Key_Up:
    control = simulate::elevatorKey(key == Qt::Key_Down, m_flightDock->upArrowRaises());
    break;
  case Qt::Key_Left:
    control = FlightKey::RollLeft;
    break;
  case Qt::Key_Right:
    control = FlightKey::RollRight;
    break;
  case Qt::Key_A:
    control = FlightKey::YawLeft;
    break;
  case Qt::Key_D:
    control = FlightKey::YawRight;
    break;
  case Qt::Key_W:
    control = FlightKey::ThrottleUp;
    break;
  case Qt::Key_S:
    control = FlightKey::ThrottleDown;
    break;
  default:
    return;
  }
  m_testFlight->controls.hold(*control, pressed);
}

void MainWindow::endTestFlight(const QString& why, bool keepDock) {
  if (!m_testFlight) {
    return;
  }
  m_testFlight->timer.stop();
  m_testFlight->gamepadTimer.stop();
  const QString study = m_testFlight->study;
  m_testFlight.reset(); // first: closing the dock asks for the end again
  m_viewer->endFlightView();
  if (!keepDock && m_flightDock != nullptr) {
    m_flightDock->hide();
    // A page that hid it does not show it again.
    const QString name = m_flightDock->objectName();
    for (QStringList* hidden :
         {&m_startHiddenDocks, &m_renderHiddenDocks, &m_drawingHiddenDocks, &m_pageHiddenDocks, &m_coveredDocks}) {
      hidden->removeAll(name);
    }
  }
  qInfo().noquote() << QStringLiteral("Test flight ended: %1 (%2)").arg(study, why);
}

} // namespace mitcad
