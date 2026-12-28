// SPDX-License-Identifier: MIT
// Test Flight's panel (mitcad#6077, app/COMMANDS.md "The Simulate workspace:
// Aircraft"): a dock under the 3D view, in the place of the milling
// player's. The first row is how a flight starts (height, speed, wind and
// the propeller), kept with the study, and under it the warning that simulation
// is experimental; the second Play or Pause, Reset, the
// view (Chase, Ground), the readouts and Close; the third says in words how
// a flight ended or what keeps the aircraft from balancing, and the keys.
// The main window flies (MainWindowSimulateFlight.cpp); the keys are the 3D
// view's (view/FlightView.cpp). Escape closes the panel too.
#pragma once

#include <QDockWidget>
#include <QString>
#include <QStringList>

#include "SimulationUnits.hpp"

class QCheckBox;
class QComboBox;
class QDoubleSpinBox;
class QLabel;
class QToolButton;

namespace mitcad {

class FlightDock : public QDockWidget {
  Q_OBJECT

public:
  // How a flight starts, in the model's units (m, m/s, degrees).
  struct Start {
    double height = 30.0;
    double speed = 0.0; // 0: the speed at which the aircraft balances
    double wind = 0.0;
    double windFrom = 0.0; // degrees clockwise from the start heading
    QString propeller;     // the propeller study; empty: a glider
  };
  enum class View { Chase, Ground };

  explicit FlightDock(QWidget* parent = nullptr);

  // A study's flight: its start, the propeller studies one can choose and
  // the units the panel shows.
  void setFlight(const QString& study, const Start& start, const QStringList& propellers,
                 const simulate::Units& units);
  Start start() const;
  // The view and the elevator's keys as this user left them last.
  View view() const;
  bool upArrowRaises() const;
  // Play or Pause; `over`: the flight has ended, only Reset goes on.
  void setPlaying(bool playing, bool over);
  void setReadout(double speed, double height, double angle, double stalled);
  // The throttle in percent; negative: none, for a glider.
  void setThrottle(double share);
  // The gamepad the flight can be flown with; its sticks are listed under the
  // keys while it is connected.
  void setGamepad(bool connected, const QString& name);
  // How the flight ended, or what is wrong; empty: only the keys.
  void setMessage(const QString& text);

signals:
  // A start value changed by the user.
  void startChanged();
  void playToggled();
  void resetRequested();
  void viewChanged();
  void keysChanged();
  // Closed by Close, its title's button or Escape.
  void closed();

protected:
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void closeEvent(QCloseEvent* event) override;

private:
  void showKeys();

  QDoubleSpinBox* m_height = nullptr;
  QDoubleSpinBox* m_speed = nullptr;
  QDoubleSpinBox* m_wind = nullptr;
  QComboBox* m_windFrom = nullptr;
  QComboBox* m_propeller = nullptr;
  QToolButton* m_play = nullptr;
  QToolButton* m_reset = nullptr;
  QToolButton* m_chase = nullptr;
  QToolButton* m_ground = nullptr;
  QCheckBox* m_reversed = nullptr;
  QLabel* m_speedNow = nullptr;
  QLabel* m_heightNow = nullptr;
  QLabel* m_angleNow = nullptr;
  QLabel* m_throttleNow = nullptr;
  QLabel* m_stalled = nullptr;
  QLabel* m_message = nullptr;
  QLabel* m_keys = nullptr;
  simulate::Units m_units;
  bool m_gamepad = false;
  QString m_gamepadName;
  QString m_loggedMessage;
};

} // namespace mitcad
