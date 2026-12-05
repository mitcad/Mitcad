// SPDX-License-Identifier: MIT
// Another program's six axes for the 3D mouse's navigation (live MCP's
// ui_navigate, mitcad#3226; SpaceMouseController::navigate): they give the
// rates a device's axes give, with the speed, a reversed axis, Lock rotation
// and a sketch's locked rotation; they move the view while Preferences has
// the 3D mouse off; all axes zero stop the motion at once and so does no
// input for kNavigateTimeoutMs (the timer, on the event loop); the device
// moved takes over, its cap at rest does not stop the navigation, and the
// navigation's timer never stops the device's motion; the device's learned
// reach is left as it was.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <memory>
#include <utility>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QString>
#include <QStringList>
#include <QtGlobal>

#include "platform/SpaceMouseDevice.hpp"
#include "view/SpaceMouseController.hpp"
#include "view/SpaceMouseNavigation.hpp"

namespace {

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "space_mouse_navigate.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }

QStringList& caught() {
  static QStringList messages;
  return messages;
}
void catchMessage(QtMsgType, const QMessageLogContext&, const QString& message) { caught().append(message); }

// A backend with a device that the test moves itself (its hooks).
class Backend final : public mitcad::SpaceMouseBackend {
public:
  QString name() const override { return QStringLiteral("Navigate test"); }
  bool start(QString& device) override {
    device = QStringLiteral("Test device");
    return true;
  }
};

// Runs the event loop until `done` or `seconds` passed; whether `done`.
template <typename Done> bool waitFor(Done done, double seconds) {
  QElapsedTimer clock;
  clock.start();
  while (!done()) {
    if (clock.elapsed() > static_cast<qint64>(seconds * 1000.0)) {
      return false;
    }
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
  }
  return true;
}

void navigateTests() {
  using namespace mitcad;
  SpaceMouseSettings settings;
  bool flat = false;
  SpaceMouseRates last;
  int rateCalls = 0;
  int deflections = 0;
  SpaceMouseController::Hooks hooks;
  hooks.settings = [&settings] { return settings; };
  hooks.flat = [&flat] { return flat; };
  hooks.rates = [&last, &rateCalls](const SpaceMouseRates& rates) {
    last = rates;
    ++rateCalls;
  };
  hooks.deflected = [&deflections](bool) { ++deflections; };
  const auto factory = []() -> std::unique_ptr<SpaceMouseBackend> { return std::make_unique<Backend>(); };
  SpaceMouseController controller(std::move(hooks), factory);
  const QtMessageHandler previous = qInstallMessageHandler(catchMessage);
  caught().clear();
  controller.refresh();
  CHECK(!controller.navigating() && !controller.moving());

  // The same rates as the device's axes give: a pan and a turn.
  controller.navigate({1.0, 0.0, 0.0, 0.0, 1.0, 0.0});
  CHECK(controller.navigating() && controller.moving());
  CHECK(nearly(last.panX, kSpaceMousePanRate) && nearly(last.yaw, kSpaceMouseTurnRate) && last.zoom == 0.0);
  // The wheel guard is the device's: no deflection reported.
  CHECK(deflections == 0);
  // The speed and a reversed axis follow the settings at once.
  settings.speed = 2.0;
  settings.reversed[0] = true;
  controller.refresh();
  CHECK(controller.navigating() && nearly(last.panX, -2.0 * kSpaceMousePanRate) &&
        nearly(last.yaw, 2.0 * kSpaceMouseTurnRate));
  settings = SpaceMouseSettings();
  // Lock rotation: the turn is held, the zoom moves.
  settings.lockRotation = true;
  controller.navigate({0.0, 0.0, 0.8, 0.0, 0.8, 0.0});
  CHECK(controller.navigating() && controller.moving() && !last.turning() && last.zoom > 0.0);
  // Only a turn while it is locked: nothing moves, the navigation goes on.
  controller.navigate({0.0, 0.0, 0.0, 0.8, 0.0, 0.0});
  CHECK(controller.navigating() && !controller.moving() && !last.moving());
  settings = SpaceMouseSettings();
  // A sketch: its rotation locked, as for the device.
  flat = true;
  controller.sketchChanged();
  controller.navigate({0.0, 0.8, 0.0, 0.8, 0.0, 0.0});
  CHECK(controller.rotationLocked() && !last.turning() && last.panY > 0.0);
  flat = false;
  controller.sketchChanged();

  // All axes zero: stopped at once, logged.
  caught().clear();
  controller.navigate({0.0, 0.0, 0.0, 0.0, 0.0, 0.0});
  CHECK(!controller.navigating() && !last.moving());
  CHECK(caught().contains(QStringLiteral("Navigation input ended: all axes zero")));
  // Zero axes with no navigation running change nothing.
  caught().clear();
  controller.navigate({});
  CHECK(caught().isEmpty() && !controller.navigating());

  // The 3D mouse off in Preferences: the navigation still moves the view;
  // a device's input does not.
  settings.enabled = false;
  controller.refresh();
  controller.motion({1.0, 0.0, 0.0, 0.0, 0.0, 0.0}, false);
  CHECK(!last.moving());
  controller.navigate({0.0, 0.0, -0.5, 0.0, 0.0, 0.0});
  CHECK(controller.navigating() && last.zoom < 0.0);
  controller.navigate({});
  CHECK(!controller.navigating() && !last.moving());
  settings.enabled = true;
  controller.refresh();

  // No input for the timeout: the motion stops by itself, logged.
  caught().clear();
  controller.navigate({0.6, 0.0, 0.0, 0.0, 0.0, 0.0});
  CHECK(controller.navigating() && last.moving());
  CHECK(waitFor([&controller] { return !controller.navigating(); }, 5.0));
  CHECK(!last.moving());
  CHECK(caught().contains(QStringLiteral("Navigation input ended: no input for %1 ms")
                              .arg(SpaceMouseController::kNavigateTimeoutMs)));
  controller.navigate({0.6, 0.0, 0.0, 0.0, 0.0, 0.0});
  CHECK(controller.navigating() && last.moving());

  // The device's cap at rest leaves the navigation going; the cap moved
  // takes over, and the navigation's timer then stops nothing.
  controller.motion({}, true);
  CHECK(controller.navigating() && last.moving());
  controller.motion({0.0, 0.7, 0.0, 0.0, 0.0, 0.0}, true);
  CHECK(!controller.navigating() && last.panY > 0.0 && last.panX == 0.0 && deflections > 0);
  caught().clear();
  waitFor([] { return false; }, 0.4);
  CHECK(last.panY > 0.0 && !caught().contains(QStringLiteral("Navigation input ended: no input for %1 ms")
                                                  .arg(SpaceMouseController::kNavigateTimeoutMs)));
  controller.motion({}, true);
  CHECK(!last.moving());

  // stopNavigating (a camera set): ended with its reason; nothing without
  // a navigation.
  controller.navigate({0.0, 0.0, 0.0, 0.0, 0.0, 0.5});
  CHECK(controller.navigating() && last.turning());
  caught().clear();
  controller.stopNavigating(QStringLiteral("the camera was set"));
  CHECK(!controller.navigating() && !last.moving());
  CHECK(caught().contains(QStringLiteral("Navigation input ended: the camera was set")));
  caught().clear();
  controller.stopNavigating(QStringLiteral("the camera was set"));
  CHECK(caught().isEmpty());
  qInstallMessageHandler(previous);
  CHECK(rateCalls > 0);
}

// The device's learned reach is its own (mitcad#1720): another program's
// full deflections do not widen it, so the device's cross-talk filter
// compares its axes as before.
void reachTests() {
  using namespace mitcad;
  SpaceMouseSettings settings;
  settings.crossTalk = 50;
  SpaceMouseRates last;
  SpaceMouseController::Hooks hooks;
  hooks.settings = [&settings] { return settings; };
  hooks.rates = [&last](const SpaceMouseRates& rates) { last = rates; };
  const auto factory = []() -> std::unique_ptr<SpaceMouseBackend> { return std::make_unique<Backend>(); };
  SpaceMouseController controller(std::move(hooks), factory);
  const QtMessageHandler previous = qInstallMessageHandler(catchMessage);
  controller.refresh();
  // On the device's start reach (0.5 for both kinds) a pan of 0.4 is a
  // share of 0.8 and a turn of 0.12 one of 0.24, under half of it: the
  // cross-talk filter drops the turn.
  const SpaceMouseAxes push{{0.4, 0.0, 0.0, 0.0, 0.12, 0.0}};
  controller.motion(push, true);
  CHECK(last.panX != 0.0 && last.yaw == 0.0);
  controller.motion({}, true);
  // Another program's full translation in between: had it widened the
  // device's translation reach to 1, the pan would be a share of 0.4 and
  // the turn would pass the filter.
  controller.navigate({1.0, 0.0, 0.0, 0.0, 0.0, 0.0});
  CHECK(controller.navigating() && last.panX != 0.0);
  controller.navigate({});
  controller.motion(push, true);
  CHECK(last.panX != 0.0 && last.yaw == 0.0);
  controller.motion({}, true);
  qInstallMessageHandler(previous);
}

} // namespace

int spaceMouseNavigateTests() {
  navigateTests();
  reachTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseNavigateTests);
