// SPDX-License-Identifier: MIT
#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <vector>

#include <QCoreApplication>
#include <QObject>
#include <QString>

#include "../platform/SpaceMouseDevice.hpp"
#include "SpaceMouseButtons.hpp"
#include "SpaceMouseNavigation.hpp"

class QTimer;

namespace mitcad {

class SpaceMouseController;

// The process's one connection to the 3D mouse (mitcad#2297, GitHub
// mitcad/Mitcad#587): one platform backend, owned by the application and
// shared by every design's SpaceMouseController. Windows keeps one Raw
// Input target per device class and process, so a backend per design took
// the device from the designs opened before it, and the first one closed
// removed it for all of them; the 3DxWare driver, given a session per
// design for the same frame window, sent its events to the newest session
// only, and to none after that one closed (the reporter's log);
// spacenavd and IOKit HID gave every design's backend the same events,
// which moved the hidden designs' views too.
//
// The backend runs while at least one of its controllers has the 3D mouse
// on (each design's settings, as today): turned off in one design, or that
// design closed, it runs on for the others; it stops when the last one
// turns it off ("3D mouse: off") or closes. Motion and buttons go to the
// active design's controller only (`current`, activate()): the one the
// window manager made active last, and when that one closes the one active
// before it. A design left while the cap is held stops moving. The
// backend's `acceptsInput` and `nativeWindow` are the active design's, and
// when it changes (another design activated, the active one closed or put
// in another frame) the backend hears windowPlaced(): the Windows driver's
// session follows the active design's top-level window.
//
// Logs: "3D mouse: <backend> connected (<device>)", "3D mouse: none",
// "3D mouse: off" and "3D mouse: <backend> disconnected", once for the
// process, no longer once per design.
class SpaceMouseConnection {
  Q_DECLARE_TR_FUNCTIONS(mitcad::SpaceMouseController)

public:
  using Factory = std::function<std::unique_ptr<SpaceMouseBackend>()>;

  explicit SpaceMouseConnection(Factory factory);
  ~SpaceMouseConnection();
  SpaceMouseConnection(const SpaceMouseConnection&) = delete;
  SpaceMouseConnection& operator=(const SpaceMouseConnection&) = delete;

  // The application's connection: the one that lives now, or a new one
  // that makes its backend with `factory` (createSpaceMouseBackend). The
  // controllers hold it; it ends with the last of them.
  static std::shared_ptr<SpaceMouseConnection> shared(const Factory& factory);

  // Whether the backend runs, and its name.
  bool running() const { return m_backend != nullptr; }
  // The connected device's name as the backend gave it (empty: none).
  const QString& device() const { return m_device; }
  QString backendName() const;
  // The active design's controller, which gets the input (null: none).
  SpaceMouseController* current() const;
  // Input as the backend gives it, to the active design's controller only;
  // `device` false for a test's input (the test driver's `space-mouse`).
  void motion(const SpaceMouseAxes& axes, bool device = true);
  void button(int index, bool pressed);

private:
  friend class SpaceMouseController;
  void add(SpaceMouseController* client);
  void remove(SpaceMouseController* client);
  void activate(SpaceMouseController* client);
  // Whether `client`'s settings have the 3D mouse on (refresh()).
  void setWanted(SpaceMouseController* client, bool wanted);
  void windowPlaced();
  void start();
  void connected(const QString& device);
  void disconnected(const QString& device);
  // The active design changed: a held motion of the one left stops, and
  // the backend may follow the new one's window.
  void currentChanged(SpaceMouseController* previous);

  Factory m_factory;
  std::unique_ptr<SpaceMouseBackend> m_backend;
  // The controllers, the active design's first, then the ones active
  // before it, most recent first.
  std::vector<SpaceMouseController*> m_clients;
  // The controllers whose settings have the 3D mouse on.
  std::vector<SpaceMouseController*> m_wanting;
  bool m_loggedOff = false;
  QString m_device;
};

// The 3D mouse of the window (mitcad#951): runs the platform's backend
// (through the process's SpaceMouseConnection, mitcad#2297) while
// Preferences has the 3D mouse on, turns its axes into the camera's
// rates (SpaceMouseNavigation.hpp) and its buttons into commands. It knows
// the view and the window only through its hooks, so that the unit tests
// drive it with a backend of their own.
//
// Logs (app/COMMANDS.md, "Logs that UI tests read"): "3D mouse: <backend>
// connected (<device>)", "3D mouse: none", "3D mouse: off", "3D mouse:
// <backend> disconnected" (these four the connection's, once for the
// process), "3D mouse: button <n> runs <command>" (debug;
// "3D mouse: button <n> has no command"), "3D mouse axes: tx …, ty …, tz …,
// rx …, ry …, rz …; strongest <axis>: in Object mode the model …" (debug,
// when the cap comes to rest; mitcad#1720; "strongest <axis>, set to
// <motion>" for an axis set to another motion, mitcad#6563) and after it "3D mouse axes at
// once: up to <n> sent, <n> moved the view" (debug, mitcad#5095),
// "3D mouse: the device's axes came one at a time in 2 motions along
// several axes; its driver may keep only the axis moved most (its
// Dominant setting)" and "3D mouse: the device's axes came several at
// once again" (mitcad#5095), "3D mouse: rotation locked"
// and "3D mouse: rotation unlocked" (debug, Lock Rotation; " in the
// sketch" in a sketch), "3D mouse: button <n> runs <command> by default"
// (a device's known labeled keys; mitcad#1910, mitcad#2642), "3D mouse:
// button <n> waits for a tap or a hold" and "3D mouse: button <n> held
// runs <command>" (debug, a QuickView key; mitcad#2642), "3D mouse:
// button <n> shown in Preferences" (debug, a press that Preferences' 3D
// Mouse tab took: it runs nothing; mitcad#2678).
//
// QuickView keys (mitcad#2642, SpaceMouseButtons.hpp): a key of the
// connected device that sends one press for a tap and a hold, bound to a
// standard view, runs that view when tapped and the opposite one when
// held kSpaceMouseHoldMs; nothing runs at its press. A key waiting so is
// forgotten, running nothing, when the device goes, the 3D mouse is
// turned off, another design gets the input or the application goes to
// the background.
//
// Lock Rotation (mitcad#1910): outside a sketch it toggles the settings'
// Lock rotation (saved through the `change` hook, as Preferences saves
// it). In a sketch (a flat view) the rotation starts locked whatever the
// settings' Lock rotation says while their Lock rotation in sketches is on
// (the default), and as Lock rotation says while it is off (mitcad#4963);
// the toggle turns it around for that sketch only: the next sketch, or the
// same one entered again, starts as the settings say (sketchChanged).
// A drawing's sheet (the `planar` hook, mitcad#3132) takes the pan and the
// zoom only, which Lock Rotation never frees.
class SpaceMouseController : public QObject {
  Q_DECLARE_TR_FUNCTIONS(mitcad::SpaceMouseController)

public:
  struct Hooks {
    // The settings in use (the view's navigation).
    std::function<SpaceMouseSettings()> settings;
    // Whether the view is flat now (sketch mode): pan and zoom only.
    std::function<bool()> flat;
    // The camera's rates; zero rates stop the motion.
    std::function<void(const SpaceMouseRates&)> rates;
    // A button's command by its id.
    std::function<void(const QString& id)> runCommand;
    // Saves changed settings (Lock Rotation outside a sketch, a device's
    // default button) as Preferences saves them; `settings` follows.
    std::function<void(const SpaceMouseSettings&)> change;
    // Whether the rotation is locked now, after anything that may have
    // changed it (a toggle, a sketch begun or ended, new settings): Lock
    // Rotation's check mark follows.
    std::function<void(bool locked)> rotationLock;
    // Whether the associated window is active.
    std::function<bool()> acceptsInput;
    std::function<std::uintptr_t()> nativeWindow;
    // At every input, whether the cap is deflected past the dead zone on
    // any axis, switched off, locked or not (mitcad#1981: the view ignores
    // the wheel then, which the driver may emulate from the cap).
    std::function<void(bool deflected)> deflected;
    // A steady clock in milliseconds for the QuickView keys' tap and hold
    // (mitcad#2642); without it the process's steady clock. A unit test
    // gives its own and calls keysDue().
    std::function<std::int64_t()> now;
    // Whether the input moves a drawing's sheet now (mitcad#3132): pan and
    // zoom only, as in a sketch, which Lock Rotation never frees there;
    // `rates` then sends them to the sheet. Without it: never.
    std::function<bool()> planar;
  };
  using Factory = SpaceMouseConnection::Factory;

  // On the process's connection (the application's design windows,
  // SpaceMouseConnection::shared), or on one of its own made with
  // `factory` (a unit test's single controller).
  SpaceMouseController(Hooks hooks, std::shared_ptr<SpaceMouseConnection> connection, QObject* parent = nullptr);
  SpaceMouseController(Hooks hooks, Factory factory, QObject* parent = nullptr);
  ~SpaceMouseController() override;

  // Asks the connection for the backend when the settings have the 3D
  // mouse on (and gives it up when they have it off; the backend stops
  // when no design wants it); applies changed settings to the motion.
  void refresh();
  // The device's axes (the view's frame) or a test's; `device` false for a
  // test's input, which the application's activation does not stop. This
  // controller's own: the connection gives each its input
  // (SpaceMouseConnection::motion).
  void motion(const SpaceMouseAxes& axes, bool device = true);
  // A button (0 the first) went down or up: a press runs its command; a
  // QuickView key's waits for its release or its hold (mitcad#2642); a
  // press that Preferences' 3D Mouse tab takes (spaceMouseCaptureButton)
  // shows the button's row there and runs nothing (mitcad#2678).
  void button(int index, bool pressed);
  // The QuickView keys held long enough by now run their hold's view
  // (the hold timer's; a unit test calls it after moving its clock).
  void keysDue();
  // Whether a backend runs for this design, and its name.
  bool running() const { return m_wanted && m_connection->running(); }
  QString backendName() const;
  // The design became the active one (mitcad#2297): the 3D mouse's input
  // comes here from now on.
  void activate();
  SpaceMouseConnection& connection() const { return *m_connection; }
  // Lock Rotation (mitcad#1910): whether the rotation is locked in the view
  // as it is now, and the toggle, which returns the new state.
  bool rotationLocked() const;
  bool toggleRotationLock();
  // A sketch began or ended: the rotation in a sketch starts again as the
  // settings say (locked by default).
  void sketchChanged();
  // The design's window is shown in its frame (mitcad#2152): the backend
  // may now find the native window it found none of at start.
  void windowPlaced();
  // What the input moves changed (a drawing opened or closed, mitcad#3132):
  // the rates are given again, so that a cap held now stops the view left
  // and moves the one shown at once.
  void targetChanged();

  // Another program's six axes in place of the device's (live MCP's
  // ui_navigate, mitcad#3226): each -1 to 1 on the device's full scale and
  // in the view's frame, as motion() takes them, through the same mapping
  // (the speed, the Navigation mode, Lock horizon, the axes switched off
  // and reversed, the cross-talk filter or Dominant axis only, Lock
  // rotation and a sketch's locked rotation) to the same rates, and so to
  // the same motion of the view. Unlike the device's input it moves the
  // view while Preferences has the 3D mouse off (that switch is the
  // device's), compares its axes on the full scale (the device's learned
  // reach is left as it is), and leaves the wheel alone (the wheel guard is
  // for a driver that emulates the wheel from the cap). The motion goes on
  // only while the input comes: it stops when all axes are zero, when no
  // input came for kNavigateTimeoutMs, when the device moves (the device
  // takes over; its cap at rest does not stop it) and when the design stops
  // being the active one; it ends as a 3D mouse's motion ends. Logs (debug)
  // "Navigation input ended: <why>" (`all axes zero`, `no input for 100
  // ms`, `the camera was set`, ...).
  static constexpr int kNavigateTimeoutMs = 100;
  void navigate(const SpaceMouseAxes& axes);
  // Ends a motion navigate() runs, `why` in the log; nothing without one.
  void stopNavigating(const QString& why);
  // Whether navigate()'s input moves the view now (its motion runs until it
  // stops), and whether the rates last given move the view at all (the
  // settings may hold every axis given: a locked rotation, an axis switched
  // off, a deflection in the dead zone).
  bool navigating() const { return m_navigated; }
  bool moving() const { return m_moving; }

private:
  friend class SpaceMouseConnection;
  void apply();
  // A device is there (the connection logged it and showed it in
  // Preferences): its reach is learned afresh, and its rotation lock key
  // bound by default when its number is known.
  void connected(const QString& device);
  // The device went, or the connection stopped: no motion, its reach
  // forgotten.
  void deviceGone();
  // Whether the view is flat now (a sketch); outside one a sketch's freed
  // rotation is forgotten.
  bool inSketch();
  void reportRotationLock();
  // The QuickView keys (mitcad#2642): the clock, a key's view run, the hold
  // timer set for the next key due, and every waiting key forgotten.
  std::int64_t nowMs() const;
  void runKey(const SpaceMouseKeyGestures::Run& run);
  void scheduleKeys();
  void cancelKeys();

  Hooks m_hooks;
  std::shared_ptr<SpaceMouseConnection> m_connection;
  // The settings have the 3D mouse on (refresh()).
  bool m_wanted = false;
  SpaceMouseAxes m_axes{};
  SpaceMouseAxesLog m_axesLog;
  // The device's reach and the held dominant axis (mitcad#1720), afresh for
  // each device that connects.
  SpaceMouseMemory m_memory;
  bool m_fromDevice = false;
  // Lock Rotation toggled the rotation lock in the sketch being edited,
  // from the state the sketch started in (spaceMouseRotationLocked).
  bool m_sketchToggled = false;
  // The QuickView keys waiting for their release or hold, and the timer of
  // the next hold due (mitcad#2642).
  SpaceMouseKeyGestures m_keys;
  QTimer* m_keyTimer = nullptr;
  // navigate()'s input moves the view (mitcad#3226): its own mapping memory
  // (the full scale as its reach, the device's learned one untouched), the
  // timer that stops it when no input comes, and whether the rates last
  // given move the view.
  void input(const SpaceMouseAxes& axes, bool device, bool navigated);
  bool m_navigated = false;
  SpaceMouseMemory m_navigateMemory;
  QTimer* m_navigateTimer = nullptr;
  bool m_moving = false;
  // Whether the device's driver keeps only the axis moved most
  // (mitcad#5095), read from the device's own motions: every frame of the
  // motion being logged came from the device (not the test driver's or
  // another program's input), and the evidence of the motions so far,
  // afresh for each device that connects.
  bool m_motionFromDevice = true;
  SpaceMouseOneAxisEvidence m_oneAxis;
};

} // namespace mitcad
