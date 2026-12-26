// SPDX-License-Identifier: MIT
// The motion of the view each axis of a 3D mouse's cap drives (mitcad#6563,
// SpaceMouseSettings::actions): by default its own, exactly as before; an
// axis set to another gives that motion alone, with its own Reverse; the
// locks, a flat view and the curve's kinds go by the motion, the filters by
// the cap's axes; axes set to one motion add up; the settings, the debug
// log's line, and the controller in the 3D view, a sketch and a drawing.
#include "UnitTests.hpp"
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <utility>

#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QtGlobal>

#include "view/SpaceMouseController.hpp"
#include "view/SpaceMouseNavigation.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "space_mouse_action.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using namespace mitcad;

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9; }

// A deflection past the dead zone, rescaled.
double past(double value) { return (value - kSpaceMouseDeadzone) / (1.0 - kSpaceMouseDeadzone); }

// The rates in the motions' order.
std::array<double, 6> inOrder(const SpaceMouseRates& rates) {
  return {rates.panX, rates.panY, rates.zoom, rates.pitch, rates.yaw, rates.roll};
}

// The default settings without the cross-talk filter.
SpaceMouseSettings unfiltered() {
  SpaceMouseSettings settings;
  settings.crossTalk = 0;
  return settings;
}

SpaceMouseSettings drives(std::size_t axis, SpaceMouseMotion motion) {
  SpaceMouseSettings settings = unfiltered();
  settings.actions[axis] = motion;
  return settings;
}

// A push to the right (tx) and a roll of the cap (rz).
constexpr SpaceMouseAxes kPush{0.7, 0.0, 0.0, 0.0, 0.0, 0.0};
constexpr SpaceMouseAxes kTwist{0.0, 0.0, 0.0, 0.0, 0.0, 0.7};

void mappingTests() {
  const std::array<double, 6> scale{kSpaceMousePanRate,  kSpaceMousePanRate,  kSpaceMouseZoomRate,
                                    kSpaceMouseTurnRate, kSpaceMouseTurnRate, kSpaceMouseTurnRate};
  CHECK(SpaceMouseSettings().actions == kSpaceMouseOwnMotions);
  // Every axis with every action (its own the default), both ways, reversed
  // or not: that motion's rate and nothing else.
  for (std::size_t axis = 0; axis < 6; ++axis) {
    for (std::size_t motion = 0; motion < 6; ++motion) {
      for (const double value : {0.6, -0.6}) {
        SpaceMouseSettings settings = drives(axis, kSpaceMouseOwnMotions[motion]);
        SpaceMouseAxes alone{};
        alone[axis] = value;
        int moving = -1;
        const std::array<double, 6> rates = inOrder(spaceMouseRates(settings, alone, false, nullptr, &moving));
        settings.reversed[axis] = true;
        const std::array<double, 6> reversed = inOrder(spaceMouseRates(settings, alone, false));
        CHECK(moving == 1);
        for (std::size_t other = 0; other < 6; ++other) {
          const double expected = other == motion ? spaceMouseResponse(value) * scale[motion] : 0.0;
          CHECK(rates[other] == expected && reversed[other] == -expected);
        }
      }
    }
  }
  // An axis switched off stays off whatever it drives, and the 3D mouse
  // switched off moves nothing.
  SpaceMouseSettings settings = drives(5, SpaceMouseMotion::PanX);
  settings.axisOn[5] = false;
  CHECK(!spaceMouseRates(settings, kTwist, false).moving());
  settings.axisOn[5] = true;
  settings.enabled = false;
  int moving = -1;
  CHECK(!spaceMouseRates(settings, kTwist, false, nullptr, &moving).moving() && moving == 0);
}

// The locks and Lock horizon act on the motion an axis drives.
void lockTests() {
  const SpaceMouseSettings pushSpins = drives(0, SpaceMouseMotion::Spin);
  const SpaceMouseSettings twistPans = drives(5, SpaceMouseMotion::PanX);
  CHECK(spaceMouseRates(pushSpins, kPush, false).yaw > 0.0);
  // A flat view (a sketch, a drawing's sheet) and Lock rotation.
  CHECK(!spaceMouseRates(pushSpins, kPush, true).moving());
  CHECK(spaceMouseRates(twistPans, kTwist, true).panX > 0.0);
  SpaceMouseSettings locked = pushSpins;
  locked.lockRotation = true;
  CHECK(!spaceMouseRates(locked, kPush, false).moving());
  locked = twistPans;
  locked.lockRotation = true;
  CHECK(spaceMouseRates(locked, kTwist, false).panX > 0.0);
  // Lock translation the other way round.
  locked = twistPans;
  locked.lockTranslation = true;
  CHECK(!spaceMouseRates(locked, kTwist, false).moving());
  locked = pushSpins;
  locked.lockTranslation = true;
  CHECK(spaceMouseRates(locked, kPush, false).yaw > 0.0);
  // Lock horizon takes no roll, whichever axis drives it.
  SpaceMousePose pose;
  pose.eye = {0.0, -100.0, 0.0};
  pose.height = 50.0;
  const SpaceMouseVec pivot{0.0, 0.0, 0.0};
  const SpaceMouseRates rolling = spaceMouseRates(drives(0, SpaceMouseMotion::Roll), kPush, false);
  SpaceMouseStyle style;
  CHECK(std::abs(spaceMouseMove(pose, pivot, rolling, 0.2, style).up[0]) > 0.01);
  style.lockHorizon = true;
  CHECK(nearly(spaceMouseMove(pose, pivot, rolling, 0.2, style).up[0], 0.0));
}

void blendTests() {
  // Two axes set to one motion: their amounts add, a reversed one against
  // the other; both count as moving the view.
  SpaceMouseSettings settings = drives(5, SpaceMouseMotion::PanX);
  const SpaceMouseAxes both{0.5, 0.0, 0.0, 0.0, 0.0, 0.3};
  const double gain = spaceMouseCurveGain(std::hypot(past(0.5), past(0.3)));
  int moving = 0;
  SpaceMouseRates rates = spaceMouseRates(settings, both, false, nullptr, &moving);
  CHECK(nearly(rates.panX, (past(0.5) + past(0.3)) * gain * kSpaceMousePanRate) && !rates.turning() && moving == 2);
  settings.reversed[5] = true;
  rates = spaceMouseRates(settings, both, false);
  CHECK(nearly(rates.panX, (past(0.5) - past(0.3)) * gain * kSpaceMousePanRate));
  // The curve's kinds go by the motion: a push set to Spin blends with the
  // tilt beside it and keeps the cap's proportion (mitcad#5095).
  rates = spaceMouseRates(drives(0, SpaceMouseMotion::Spin), {0.2, 0.0, 0.0, 0.6, 0.0, 0.0}, false);
  CHECK(nearly(rates.yaw / rates.pitch, past(0.2) / past(0.6)));

  // The filters compare the cap's axes, before the mapping: the twist's
  // share is of the rotation's reach, although it pans, so the push (set to
  // zoom) is the stronger one, of the translation's half as long reach.
  settings = drives(5, SpaceMouseMotion::PanX);
  settings.actions[0] = SpaceMouseMotion::Zoom;
  SpaceMouseMemory memory;
  memory.reach.add({0.0, 0.0, 0.0, 1.0, 0.0, 0.0});
  const SpaceMouseAxes pushAndTwist{0.45, 0.0, 0.0, 0.0, 0.0, 0.6};
  settings.dominantAxis = true;
  rates = spaceMouseRates(settings, pushAndTwist, false, &memory);
  CHECK(rates.zoom > 0.0 && rates.panX == 0.0 && memory.dominant.held() == 0);
  settings.dominantAxis = false;
  settings.crossTalk = 90;
  rates = spaceMouseRates(settings, pushAndTwist, false, &memory);
  CHECK(rates.zoom > 0.0 && rates.panX == 0.0);
}

void settingsTests() {
  for (const SpaceMouseMotion motion : kSpaceMouseOwnMotions) {
    const QString id = QLatin1String(spaceMouseMotionId(motion));
    CHECK(spaceMouseMotionFromId(id, SpaceMouseMotion::PanX) == motion &&
          spaceMouseMotionFromId(id, SpaceMouseMotion::Roll) == motion);
  }
  QTemporaryDir directory;
  CHECK(directory.isValid());
  if (!directory.isValid()) {
    return;
  }
  const QString path = directory.filePath(QStringLiteral("actions.ini"));
  const QString key = QStringLiteral("view/spaceMouseAxesAction");
  SpaceMouseSettings loaded = drives(5, SpaceMouseMotion::PanX);
  {
    // Settings from before the key: each axis its own, the rest as saved.
    QSettings store(path, QSettings::IniFormat);
    store.setValue(QStringLiteral("view/spaceMouseAxesReversed"), QStringList{QStringLiteral("tx")});
    loadSpaceMouseSettings(store, loaded);
    CHECK(loaded.actions == kSpaceMouseOwnMotions && loaded.reversed[0]);
    SpaceMouseSettings chosen = drives(5, SpaceMouseMotion::PanX);
    chosen.actions[1] = SpaceMouseMotion::Tilt;
    saveSpaceMouseSettings(store, chosen);
    CHECK(store.value(key).toString() == QStringLiteral("pan-x,tilt,zoom,tilt,spin,pan-x"));
  }
  QSettings store(path, QSettings::IniFormat);
  loadSpaceMouseSettings(store, loaded);
  SpaceMouseActions expected = kSpaceMouseOwnMotions;
  expected[1] = SpaceMouseMotion::Tilt;
  expected[5] = SpaceMouseMotion::PanX;
  CHECK(loaded.actions == expected);
  // An entry of no motion, or missing: the axis its own; a text the store
  // read as a list is the same.
  expected = kSpaceMouseOwnMotions;
  expected[0] = SpaceMouseMotion::Roll;
  store.setValue(key, QStringLiteral("roll,sideways"));
  loadSpaceMouseSettings(store, loaded);
  CHECK(loaded.actions == expected);
  store.setValue(key, QStringList{QStringLiteral("roll"), QStringLiteral("sideways")});
  loadSpaceMouseSettings(store, loaded);
  CHECK(loaded.actions == expected);
}

// The log lines the controller writes, caught while a test runs.
QStringList& caught() {
  static QStringList lines;
  return lines;
}
void catchMessage(QtMsgType, const QMessageLogContext&, const QString& message) { caught().append(message); }

class QuietBackend final : public SpaceMouseBackend {
public:
  QString name() const override { return QStringLiteral("Quiet"); }
  bool start(QString&) override { return false; }
};

void controllerTests() {
  // The twist pans and the push spins: in the 3D view, in a sketch with
  // its rotation locked and on a drawing's sheet, where only the twist
  // moves anything.
  SpaceMouseSettings settings = drives(5, SpaceMouseMotion::PanX);
  settings.actions[0] = SpaceMouseMotion::Spin;
  bool flat = false;
  bool planar = false;
  SpaceMouseRates last;
  SpaceMouseController::Hooks hooks;
  hooks.settings = [&settings] { return settings; };
  hooks.flat = [&flat] { return flat; };
  hooks.planar = [&planar] { return planar; };
  hooks.rates = [&last](const SpaceMouseRates& rates) { last = rates; };
  const auto factory = []() -> std::unique_ptr<SpaceMouseBackend> { return std::make_unique<QuietBackend>(); };
  const QtMessageHandler previous = qInstallMessageHandler(catchMessage);
  caught().clear();
  {
    SpaceMouseController controller(std::move(hooks), factory);
    for (const int place : {0, 1, 2}) {
      flat = place == 1;
      planar = place == 2;
      controller.motion(kTwist, false);
      CHECK(last.panX > 0.0 && !last.turning());
      controller.motion(SpaceMouseAxes{}, false);
      controller.motion(kPush, false);
      CHECK(last.panX == 0.0 && (last.yaw > 0.0) == (place == 0));
      controller.motion(SpaceMouseAxes{}, false);
      CHECK(!last.moving());
    }
  }
  qInstallMessageHandler(previous);
  // The log names the motion the strongest axis drives when it is not the
  // axis's own, and what the model does then.
  CHECK(caught().contains(QStringLiteral("3D mouse axes: tx 0.00, ty 0.00, tz 0.00, rx 0.00, ry 0.00, rz 0.70; "
                                         "strongest rz, set to pan-x: in Object mode the model moves right")));
  CHECK(caught().contains(QStringLiteral("3D mouse axes: tx 0.70, ty 0.00, tz 0.00, rx 0.00, ry 0.00, rz 0.00; "
                                         "strongest tx, set to spin: in Object mode the model turns "
                                         "counter-clockwise seen from above")));
  SpaceMouseAxesLog log;
  log.add(kPush);
  CHECK(log.take(drives(5, SpaceMouseMotion::PanX).actions)
            .endsWith(QStringLiteral("; strongest tx: in Object mode the model moves right")));
}

} // namespace

int spaceMouseActionTests() {
  failures = 0;
  mappingTests();
  lockTests();
  blendTests();
  settingsTests();
  controllerTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseActionTests);
