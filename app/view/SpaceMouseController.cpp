// SPDX-License-Identifier: MIT
#include "SpaceMouseController.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <utility>

#include <QDebug>
#include <QGuiApplication>
#include <QTimer>

namespace mitcad {

namespace {
void setStatus(const QString& text) {
  spaceMouseStatus().text = text;
}
} // namespace

// ---------------------------------------------------------------------------
// The process's connection (mitcad#2297)

SpaceMouseConnection::SpaceMouseConnection(Factory factory) : m_factory(std::move(factory)) {}

SpaceMouseConnection::~SpaceMouseConnection() = default;

std::shared_ptr<SpaceMouseConnection> SpaceMouseConnection::shared(const Factory& factory) {
  static std::weak_ptr<SpaceMouseConnection> live;
  if (auto connection = live.lock()) {
    return connection;
  }
  auto connection = std::make_shared<SpaceMouseConnection>(factory);
  live = connection;
  return connection;
}

QString SpaceMouseConnection::backendName() const {
  return m_backend ? m_backend->name() : QString();
}

SpaceMouseController* SpaceMouseConnection::current() const {
  return m_clients.empty() ? nullptr : m_clients.front();
}

void SpaceMouseConnection::motion(const SpaceMouseAxes& axes, bool device) {
  if (SpaceMouseController* client = current()) {
    client->motion(axes, device);
  }
}

void SpaceMouseConnection::button(int index, bool pressed) {
  if (SpaceMouseController* client = current()) {
    client->button(index, pressed);
  }
}

void SpaceMouseConnection::add(SpaceMouseController* client) {
  // The first design is the active one; a later one when the window
  // manager activates it (activate()).
  m_clients.push_back(client);
}

void SpaceMouseConnection::remove(SpaceMouseController* client) {
  const bool wasCurrent = current() == client;
  m_clients.erase(std::remove(m_clients.begin(), m_clients.end(), client), m_clients.end());
  m_wanting.erase(std::remove(m_wanting.begin(), m_wanting.end(), client), m_wanting.end());
  if (m_wanting.empty()) {
    // The last design that had the 3D mouse on closed: the device goes
    // with it, as a design's own backend went with its window before.
    m_backend.reset();
    m_device.clear();
    spaceMouseStatus().device.clear();
    return;
  }
  if (wasCurrent && m_backend) {
    // The design active before it gets the input now; the driver follows
    // its window.
    m_backend->windowPlaced();
  }
}

void SpaceMouseConnection::activate(SpaceMouseController* client) {
  const auto found = std::find(m_clients.begin(), m_clients.end(), client);
  if (found == m_clients.end() || found == m_clients.begin()) {
    return;
  }
  SpaceMouseController* previous = m_clients.front();
  std::rotate(m_clients.begin(), found, found + 1);
  currentChanged(previous);
}

void SpaceMouseConnection::currentChanged(SpaceMouseController* previous) {
  // A cap held while the design changes moves the one left no further,
  // and a QuickView key held then runs no view there (mitcad#2642).
  // Another program's navigation of the one left ends too (mitcad#3226).
  if (previous != nullptr) {
    previous->stopNavigating(QStringLiteral("another design became active"));
  }
  if (previous != nullptr && previous->m_axes != SpaceMouseAxes{}) {
    previous->motion(SpaceMouseAxes{}, previous->m_fromDevice);
  }
  if (previous != nullptr) {
    previous->cancelKeys();
  }
  if (m_backend) {
    m_backend->windowPlaced();
  }
}

void SpaceMouseConnection::windowPlaced() {
  // A connection the backend makes now comes through its `connection`
  // hook, as a device that comes later does.
  if (m_backend) {
    m_backend->windowPlaced();
  }
}

void SpaceMouseConnection::setWanted(SpaceMouseController* client, bool wanted) {
  const auto found = std::find(m_wanting.begin(), m_wanting.end(), client);
  if (wanted && found == m_wanting.end()) {
    m_wanting.push_back(client);
  } else if (!wanted && found != m_wanting.end()) {
    m_wanting.erase(found);
  }
  if (m_wanting.empty()) {
    if (m_backend || !m_loggedOff) {
      m_backend.reset();
      m_loggedOff = true;
      m_device.clear();
      spaceMouseStatus().device.clear();
      for (SpaceMouseController* each : m_clients) {
        each->m_axes = {};
        each->m_memory = SpaceMouseMemory();
        each->cancelKeys();
      }
      qInfo().noquote() << QStringLiteral("3D mouse: off");
      setStatus(tr("Off"));
    }
    return;
  }
  m_loggedOff = false;
  if (!m_backend && m_factory) {
    start();
  }
}

void SpaceMouseConnection::start() {
  m_backend = m_factory();
  if (!m_backend) {
    qInfo().noquote() << QStringLiteral("3D mouse: none");
    setStatus(tr("No 3D mouse found"));
    return;
  }
  // The active design's: its window's activation and its native window.
  m_backend->acceptsInput = [this] {
    const SpaceMouseController* client = current();
    return client != nullptr && (!client->m_hooks.acceptsInput || client->m_hooks.acceptsInput());
  };
  m_backend->nativeWindow = [this] {
    const SpaceMouseController* client = current();
    return client != nullptr && client->m_hooks.nativeWindow ? client->m_hooks.nativeWindow() : std::uintptr_t{0};
  };
  m_backend->motion = [this](const SpaceMouseAxes& axes) { motion(axes, true); };
  m_backend->button = [this](int index, bool pressed) { button(index, pressed); };
  m_backend->connection = [this](bool present, const QString& device) {
    if (present) {
      connected(device);
    } else {
      disconnected(device);
    }
  };
  QString device;
  if (m_backend->start(device)) {
    connected(device);
  } else {
    qInfo().noquote() << QStringLiteral("3D mouse: none");
    const auto status = m_backend->unavailableStatus();
    setStatus(status.isEmpty() ? tr("No 3D mouse found") : status);
  }
}

void SpaceMouseConnection::connected(const QString& device) {
  qInfo().noquote() << QStringLiteral("3D mouse: %1 connected (%2)").arg(backendName(), device);
  setStatus(tr("Connected: %1").arg(device));
  m_device = device;
  spaceMouseStatus().device = device;
  // A copy: a design's settings change (its default button) may bring
  // its refresh along.
  const std::vector<SpaceMouseController*> wanting = m_wanting;
  for (SpaceMouseController* client : wanting) {
    client->connected(device);
  }
}

void SpaceMouseConnection::disconnected(const QString&) {
  qInfo().noquote() << QStringLiteral("3D mouse: %1 disconnected").arg(backendName());
  setStatus(tr("No 3D mouse found"));
  m_device.clear();
  spaceMouseStatus().device.clear();
  const std::vector<SpaceMouseController*> clients = m_clients;
  for (SpaceMouseController* client : clients) {
    client->deviceGone();
  }
}

// ---------------------------------------------------------------------------
// A design's controller

SpaceMouseController::SpaceMouseController(Hooks hooks, std::shared_ptr<SpaceMouseConnection> connection,
                                           QObject* parent)
    : QObject(parent), m_hooks(std::move(hooks)), m_connection(std::move(connection)) {
  if (!m_connection) {
    m_connection = std::make_shared<SpaceMouseConnection>(Factory());
  }
  m_connection->add(this);
  m_keyTimer = new QTimer(this);
  m_keyTimer->setSingleShot(true);
  connect(m_keyTimer, &QTimer::timeout, this, [this] { keysDue(); });
  // Another program's navigation stops when its input stops coming
  // (mitcad#3226); the device's normalized axes on their full scale.
  m_navigateMemory.reach = SpaceMouseReach(1.0);
  m_navigateTimer = new QTimer(this);
  m_navigateTimer->setSingleShot(true);
  connect(m_navigateTimer, &QTimer::timeout, this, [this] {
    stopNavigating(QStringLiteral("no input for %1 ms").arg(kNavigateTimeoutMs));
  });
  // A device's motion stops when the application goes to the background:
  // its release may go to another application, and so may a QuickView
  // key's (mitcad#2642), which then runs nothing.
  connect(qGuiApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
    if (state != Qt::ApplicationActive && m_fromDevice) {
      motion(SpaceMouseAxes{}, true);
    }
    if (state != Qt::ApplicationActive) {
      cancelKeys();
    }
  });
}

SpaceMouseController::SpaceMouseController(Hooks hooks, Factory factory, QObject* parent)
    : SpaceMouseController(std::move(hooks), std::make_shared<SpaceMouseConnection>(std::move(factory)), parent) {}

SpaceMouseController::~SpaceMouseController() {
  m_connection->remove(this);
}

QString SpaceMouseController::backendName() const {
  return m_connection->backendName();
}

void SpaceMouseController::activate() {
  m_connection->activate(this);
}

void SpaceMouseController::refresh() {
  const SpaceMouseSettings settings = m_hooks.settings ? m_hooks.settings() : SpaceMouseSettings();
  if (!settings.enabled) {
    if (m_wanted) {
      m_axes = {};
      m_memory = SpaceMouseMemory();
    }
    cancelKeys();
    m_wanted = false;
    m_connection->setWanted(this, false);
  } else {
    m_wanted = true;
    m_connection->setWanted(this, true);
  }
  apply();
  reportRotationLock();
}

void SpaceMouseController::deviceGone() {
  motion(SpaceMouseAxes{}, true);
  m_memory = SpaceMouseMemory();
  // A QuickView key held as the device went runs nothing (mitcad#2642).
  cancelKeys();
}

void SpaceMouseController::connected(const QString& device) {
  // Another device may reach further or less far (mitcad#1720).
  m_memory = SpaceMouseMemory();
  // Its driver's axes are read afresh (mitcad#5095).
  m_oneAxis.reset();
  spaceMouseStatus().driverOneAxis = false;
  cancelKeys();
  // The device's labeled keys run their commands by default when their
  // numbers are known: the rotation lock key Lock Rotation (mitcad#1910), a
  // SpaceMouse Enterprise's QuickView keys the standard views
  // (mitcad#2642); the settings keep them from then on.
  SpaceMouseSettings settings = m_hooks.settings ? m_hooks.settings() : SpaceMouseSettings();
  std::vector<int> added;
  if (addSpaceMouseDeviceButtons(settings, device, &added)) {
    for (const int index : added) {
      qInfo().noquote() << QStringLiteral("3D mouse: button %1 runs %2 by default")
                               .arg(index + 1)
                               .arg(settings.buttons.value(index));
    }
    if (m_hooks.change) {
      m_hooks.change(settings);
    }
  }
}

bool SpaceMouseController::inSketch() {
  const bool flat = m_hooks.flat && m_hooks.flat();
  if (!flat) {
    m_sketchToggled = false;
  }
  return flat;
}

bool SpaceMouseController::rotationLocked() const {
  const SpaceMouseSettings settings = m_hooks.settings ? m_hooks.settings() : SpaceMouseSettings();
  const bool flat = m_hooks.flat && m_hooks.flat();
  return spaceMouseRotationLocked(settings, flat, m_sketchToggled);
}

bool SpaceMouseController::toggleRotationLock() {
  const bool flat = inSketch();
  bool locked = true;
  if (flat) {
    // In a sketch: for this sketch only, from the state it started in
    // (locked by default, mitcad#4963); the settings stay.
    m_sketchToggled = !m_sketchToggled;
    locked = rotationLocked();
  } else {
    SpaceMouseSettings settings = m_hooks.settings ? m_hooks.settings() : SpaceMouseSettings();
    settings.lockRotation = !settings.lockRotation;
    locked = settings.lockRotation;
    if (m_hooks.change) {
      m_hooks.change(settings);
    }
  }
  qDebug().noquote() << QStringLiteral("3D mouse: rotation %1%2")
                            .arg(locked ? QStringLiteral("locked") : QStringLiteral("unlocked"),
                                 flat ? QStringLiteral(" in the sketch") : QString());
  apply(); // a cap held now follows at once
  reportRotationLock();
  return locked;
}

void SpaceMouseController::sketchChanged() {
  m_sketchToggled = false;
  apply();
  reportRotationLock();
}

void SpaceMouseController::windowPlaced() {
  // The backend's window is the active design's: any design placed may be
  // it, or share its frame (mitcad#2297).
  m_connection->windowPlaced();
}

void SpaceMouseController::targetChanged() {
  apply();
}

void SpaceMouseController::reportRotationLock() {
  if (m_hooks.rotationLock) {
    m_hooks.rotationLock(rotationLocked());
  }
}

void SpaceMouseController::motion(const SpaceMouseAxes& axes, bool device) {
  // Another program navigates (mitcad#3226): the cap at rest (a release, a
  // device that went, the 3D mouse turned off) leaves its motion alone; the
  // cap moved takes over.
  if (m_navigated && axes == SpaceMouseAxes{}) {
    return;
  }
  input(axes, device, false);
}

void SpaceMouseController::input(const SpaceMouseAxes& axes, bool device, bool navigated) {
  if (!navigated) {
    m_navigateTimer->stop();
  }
  m_axes = axes;
  m_fromDevice = device;
  m_navigated = navigated;
  // The wheel guard is for a driver that emulates the wheel from the cap
  // (mitcad#1981): another program's axes leave the wheel alone.
  if (m_hooks.deflected && !navigated) {
    m_hooks.deflected(spaceMouseDeflected(axes));
  }
  apply();
}

void SpaceMouseController::navigate(const SpaceMouseAxes& axes) {
  // All axes zero (or not numbers): the motion stops at once.
  const bool given =
      std::any_of(axes.begin(), axes.end(), [](double value) { return std::isfinite(value) && value != 0.0; });
  if (!given) {
    stopNavigating(QStringLiteral("all axes zero"));
    return;
  }
  SpaceMouseAxes clamped{};
  for (std::size_t axis = 0; axis < clamped.size(); ++axis) {
    clamped[axis] = std::isfinite(axes[axis]) ? std::clamp(axes[axis], -1.0, 1.0) : 0.0;
  }
  input(clamped, false, true);
  // Goes on only while the input comes.
  m_navigateTimer->start(kNavigateTimeoutMs);
}

void SpaceMouseController::stopNavigating(const QString& why) {
  m_navigateTimer->stop();
  if (!m_navigated) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Navigation input ended: %1").arg(why);
  // Zero rates while it is still the navigation's (the view's hooks tell
  // who moved the camera), then the input is nobody's.
  m_axes = {};
  apply();
  m_navigated = false;
  m_fromDevice = false;
}

void SpaceMouseController::apply() {
  if (!m_hooks.rates) {
    return;
  }
  // A sketch's rotation starts locked (mitcad#1910; free with Lock rotation
  // in sketches off, mitcad#4963) until Lock Rotation toggles it for that
  // sketch; freed, the cap moves the view as outside a sketch.
  SpaceMouseSettings settings = m_hooks.settings ? m_hooks.settings() : SpaceMouseSettings();
  // Preferences' 3D mouse switch is the device's: another program's input
  // moves the view while it is off (mitcad#3226).
  if (m_navigated) {
    settings.enabled = true;
  }
  const bool flat = inSketch();
  settings.lockRotation = spaceMouseRotationLocked(settings, flat, m_sketchToggled);
  const bool sketchLocked = flat && settings.lockRotation;
  // A drawing's sheet takes the pan and the zoom only (mitcad#3132): its
  // rotation stays off whatever Lock Rotation says, so that a turn of the
  // cap neither tilts the sheet nor holds Dominant axis only's axis.
  const bool planar = m_hooks.planar && m_hooks.planar();
  // The memory learns the device's reach and holds Dominant axis only's
  // axis until the cap comes to rest (mitcad#1720).
  // Another program's axes are on the full scale: the device's learned
  // reach stays its own (mitcad#3226).
  int movingAxes = 0;
  const SpaceMouseRates rates = spaceMouseRates(settings, m_axes, planar || sketchLocked,
                                                m_navigated ? &m_navigateMemory : &m_memory, &movingAxes);
  m_moving = rates.moving();
  // The motion's axes in the debug log (mitcad#1720), written as the cap
  // comes to rest, before the view's own line of the motion.
  // With it how many axes came at once (mitcad#5095), and whether the
  // device's driver seems to keep only the axis moved most.
  if (rates.moving()) {
    m_axesLog.add(m_axes, movingAxes);
    m_motionFromDevice = m_motionFromDevice && m_fromDevice && !m_navigated;
  } else {
    const QString together = m_axesLog.together();
    const int sent = m_axesLog.sentTogether();
    const int strong = m_axesLog.strongAxes();
    const QString line = m_axesLog.take(settings.actions);
    if (!line.isEmpty()) {
      qDebug().noquote() << line;
      if (!together.isEmpty()) {
        qDebug().noquote() << together;
      }
      if (m_motionFromDevice) {
        const bool before = m_oneAxis.seen();
        m_oneAxis.motionEnded(sent, strong);
        spaceMouseStatus().driverOneAxis = m_oneAxis.seen();
        if (m_oneAxis.seen() && !before) {
          qInfo().noquote() << QStringLiteral("3D mouse: the device's axes came one at a time in %1 motions along "
                                              "several axes; its driver may keep only the axis moved most (its "
                                              "Dominant setting)")
                                   .arg(SpaceMouseOneAxisEvidence::kMotions);
        } else if (!m_oneAxis.seen() && before) {
          qInfo().noquote() << QStringLiteral("3D mouse: the device's axes came several at once again");
        }
      }
    }
    m_motionFromDevice = true;
  }
  m_hooks.rates(rates);
}

void SpaceMouseController::button(int index, bool pressed) {
  if (index < 0 || index >= 32) {
    return;
  }
  SpaceMouseStatus& status = spaceMouseStatus();
  status.buttonsSeen = std::max(status.buttonsSeen, index + 1);
  // Preferences' 3D Mouse tab, shown in the active window, takes a press
  // to show the button's row (mitcad#2678): nothing runs. A key waiting
  // for its release (pressed before) still gets it below.
  if (pressed) {
    status.buttonsPressed |= std::uint32_t(1) << index;
    if (spaceMouseCaptureButton(index)) {
      qDebug().noquote() << QStringLiteral("3D mouse: button %1 shown in Preferences").arg(index + 1);
      return;
    }
  }
  if (!pressed) {
    // A QuickView key's release (mitcad#2642): its tap's view when it was
    // held less than the hold time, nothing after its hold ran. Other
    // buttons ran at their press.
    if (m_keys.waiting(index)) {
      const SpaceMouseKeyGestures::Run run = m_keys.release(index, nowMs());
      scheduleKeys();
      runKey(run);
    }
    return;
  }
  const SpaceMouseSettings settings = m_hooks.settings ? m_hooks.settings() : SpaceMouseSettings();
  if (!settings.enabled) {
    return;
  }
  const QString id = settings.buttons.value(index);
  if (id.isEmpty()) {
    qDebug().noquote() << QStringLiteral("3D mouse: button %1 has no command").arg(index + 1);
    return;
  }
  // A QuickView key of the connected device bound to a standard view
  // (mitcad#2642): nothing runs yet; its release or its hold tells which
  // view.
  int vendor = 0;
  int product = 0;
  const std::uint32_t quickViewKeys =
      spaceMouseHidIds(m_connection->device(), vendor, product) ? spaceMouseQuickViewKeys(vendor, product) : 0;
  const QString hold = spaceMouseHoldCommand(quickViewKeys, index, id);
  if (!hold.isEmpty()) {
    qDebug().noquote() << QStringLiteral("3D mouse: button %1 waits for a tap or a hold").arg(index + 1);
    m_keys.press(index, id, hold, nowMs());
    scheduleKeys();
    return;
  }
  runKey({index, id, false});
}

void SpaceMouseController::keysDue() {
  // Only the design that has the input runs a view; another one's keys
  // were forgotten when it lost the input (SpaceMouseConnection).
  if (m_connection->current() != this) {
    cancelKeys();
    return;
  }
  const std::vector<SpaceMouseKeyGestures::Run> runs = m_keys.due(nowMs());
  scheduleKeys();
  for (const SpaceMouseKeyGestures::Run& run : runs) {
    runKey(run);
  }
}

std::int64_t SpaceMouseController::nowMs() const {
  if (m_hooks.now) {
    return m_hooks.now();
  }
  return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch())
      .count();
}

void SpaceMouseController::runKey(const SpaceMouseKeyGestures::Run& run) {
  if (run.command.isEmpty()) {
    return;
  }
  qDebug().noquote() << (run.held ? QStringLiteral("3D mouse: button %1 held runs %2")
                                  : QStringLiteral("3D mouse: button %1 runs %2"))
                            .arg(run.button + 1)
                            .arg(run.command);
  if (m_hooks.runCommand) {
    m_hooks.runCommand(run.command);
  }
}

void SpaceMouseController::scheduleKeys() {
  const std::int64_t next = m_keys.nextDueMs();
  if (next < 0) {
    m_keyTimer->stop();
    return;
  }
  const std::int64_t wait = std::max<std::int64_t>(0, next - nowMs());
  m_keyTimer->start(static_cast<int>(std::min<std::int64_t>(wait, kSpaceMouseHoldMs)));
}

void SpaceMouseController::cancelKeys() {
  m_keys.cancel();
  if (m_keyTimer != nullptr) {
    m_keyTimer->stop();
  }
}

} // namespace mitcad
