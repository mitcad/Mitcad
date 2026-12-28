// SPDX-License-Identifier: MIT
// The 3D mouse's Lock rotation in sketches (mitcad#4963, GitHub
// mitcad/Mitcad#1651): the controller with the setting off (a sketch starts
// as Lock rotation says, Lock Rotation locks it for that sketch, the next
// sketch starts free again; with it on: space_mouse.cpp); outside a sketch
// Lock rotation alone decides.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>
#include <memory>
#include <utility>
#include <vector>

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
    std::fprintf(stderr, "space_mouse_sketch_lock.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

QStringList& caught() {
  static QStringList messages;
  return messages;
}
void catchMessage(QtMsgType, const QMessageLogContext&, const QString& message) { caught().append(message); }

// A backend with a device; the test gives the axes itself.
class Backend final : public mitcad::SpaceMouseBackend {
public:
  QString name() const override { return QStringLiteral("Sketch lock test"); }
  bool start(QString& device) override {
    device = QStringLiteral("Test device");
    return true;
  }
};

void controllerTests() {
  using namespace mitcad;
  SpaceMouseSettings settings;
  bool flat = false;
  SpaceMouseRates last;
  int changes = 0;
  std::vector<bool> reported;
  SpaceMouseController::Hooks hooks;
  hooks.settings = [&settings] { return settings; };
  hooks.flat = [&flat] { return flat; };
  hooks.rates = [&last](const SpaceMouseRates& rates) { last = rates; };
  hooks.change = [&settings, &changes](const SpaceMouseSettings& changed) {
    settings = changed;
    ++changes;
  };
  hooks.rotationLock = [&reported](bool locked) { reported.push_back(locked); };
  const auto factory = []() -> std::unique_ptr<SpaceMouseBackend> { return std::make_unique<Backend>(); };
  SpaceMouseController controller(std::move(hooks), factory);
  const QtMessageHandler previous = qInstallMessageHandler(catchMessage);
  caught().clear();
  controller.refresh();
  const SpaceMouseAxes spin{{0.0, 0.0, 0.0, 0.0, 0.8, 0.0}};

  // The setting on (the default) is space_mouse.cpp's (rotationLockTests).

  // The setting off: a sketch starts free, as outside it with Lock rotation
  // off: the cap turns the view at once, with no Lock Rotation pressed.
  settings.lockRotationInSketch = false;
  controller.refresh();
  flat = true;
  caught().clear();
  controller.sketchChanged();
  CHECK(!controller.rotationLocked() && !reported.back());
  controller.motion(spin, false);
  CHECK(last.turning());
  // Lock Rotation locks it for that sketch only, the settings untouched:
  // its check mark (the hook) shows the lock in force.
  CHECK(controller.toggleRotationLock());
  CHECK(controller.rotationLocked() && reported.back() && !last.turning());
  CHECK(caught().contains(QStringLiteral("3D mouse: rotation locked in the sketch")));
  CHECK(changes == 0 && !settings.lockRotation && !settings.lockRotationInSketch);
  // Toggled again: free in the sketch again.
  CHECK(!controller.toggleRotationLock());
  CHECK(!controller.rotationLocked() && !reported.back() && last.turning());
  CHECK(controller.toggleRotationLock() && !last.turning());
  // The next sketch (or the same one entered again) starts free again.
  controller.sketchChanged();
  CHECK(!controller.rotationLocked() && !reported.back() && last.turning());
  // A view no longer flat forgets the sketch's toggle even without a word
  // of the sketch's end.
  CHECK(controller.toggleRotationLock() && !last.turning());
  flat = false;
  controller.motion(spin, false);
  CHECK(!controller.rotationLocked() && last.turning());
  flat = true;
  controller.motion(spin, false);
  CHECK(!controller.rotationLocked() && last.turning());

  // The setting off with Lock rotation on: a sketch starts locked, as
  // outside it; Lock Rotation frees it for that sketch only and leaves Lock
  // rotation on.
  flat = false;
  controller.sketchChanged();
  CHECK(controller.toggleRotationLock());
  CHECK(settings.lockRotation && changes == 1 && controller.rotationLocked());
  flat = true;
  controller.sketchChanged();
  CHECK(controller.rotationLocked() && reported.back());
  controller.motion(spin, false);
  CHECK(!last.turning());
  CHECK(!controller.toggleRotationLock());
  CHECK(!controller.rotationLocked() && last.turning() && settings.lockRotation && changes == 1);
  controller.sketchChanged();
  CHECK(controller.rotationLocked() && !last.turning());

  // Outside a sketch Lock rotation alone decides, the setting on or off.
  flat = false;
  for (const bool inSketch : {false, true}) {
    settings.lockRotationInSketch = inSketch;
    settings.lockRotation = true;
    controller.sketchChanged();
    CHECK(controller.rotationLocked() && reported.back() && !last.turning());
    settings.lockRotation = false;
    controller.refresh();
    controller.sketchChanged();
    CHECK(!controller.rotationLocked() && !reported.back() && last.turning());
  }
  controller.motion({}, false);
  qInstallMessageHandler(previous);
}

} // namespace

int spaceMouseSketchLockTests() {
  controllerTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseSketchLockTests);
