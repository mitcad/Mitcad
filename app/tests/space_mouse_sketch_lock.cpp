// SPDX-License-Identifier: MIT
// The 3D mouse's Lock rotation in sketches (mitcad#4963, GitHub
// mitcad/Mitcad#1651): the setting's default and its key, the lock in force
// for each combination of it, Lock rotation and a toggle in the sketch; the
// controller with the setting on (a sketch starts locked and Lock Rotation
// frees it, as since mitcad#1910) and off (a sketch starts as Lock rotation
// says, Lock Rotation locks it for that sketch, the next sketch starts free
// again); outside a sketch Lock rotation alone decides; the 3D Mouse tab's
// check box and Preferences' search finding it.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>
#include <memory>
#include <utility>
#include <vector>

#include <QCheckBox>
#include <QPair>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVector>
#include <QtGlobal>

#include "framework/PreferencesSearch.hpp"
#include "platform/SpaceMouseDevice.hpp"
#include "view/NavigationPreferences.hpp"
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

void settingTests() {
  using namespace mitcad;
  // On by default, also for settings saved before the key existed.
  CHECK(SpaceMouseSettings().lockRotationInSketch);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings store(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
  store.setValue(QStringLiteral("view/spaceMouseLockRotation"), true);
  SpaceMouseSettings loaded;
  loadSpaceMouseSettings(store, loaded);
  CHECK(loaded.lockRotation && loaded.lockRotationInSketch);
  // Saved off, read back off, under its key.
  loaded.lockRotationInSketch = false;
  saveSpaceMouseSettings(store, loaded);
  CHECK(store.contains(QStringLiteral("view/spaceMouseLockRotationInSketch")));
  CHECK(!store.value(QStringLiteral("view/spaceMouseLockRotationInSketch")).toBool());
  SpaceMouseSettings reread;
  loadSpaceMouseSettings(store, reread);
  CHECK(!reread.lockRotationInSketch && reread.lockRotation);
  store.remove(QStringLiteral("view/spaceMouseLockRotationInSketch"));
  loadSpaceMouseSettings(store, reread);
  CHECK(reread.lockRotationInSketch);
}

void ruleTests() {
  using namespace mitcad;
  SpaceMouseSettings settings;
  for (const bool inSketch : {false, true}) {
    settings.lockRotationInSketch = inSketch;
    // Outside a sketch (a 3D sketch too): Lock rotation alone; a toggle in
    // a sketch never counts there.
    for (const bool toggled : {false, true}) {
      settings.lockRotation = false;
      CHECK(!spaceMouseRotationLocked(settings, false, toggled));
      settings.lockRotation = true;
      CHECK(spaceMouseRotationLocked(settings, false, toggled));
    }
  }
  // In a sketch with the setting on: locked whatever Lock rotation says,
  // freed by the toggle.
  settings.lockRotationInSketch = true;
  settings.lockRotation = false;
  CHECK(spaceMouseRotationLocked(settings, true, false) && !spaceMouseRotationLocked(settings, true, true));
  settings.lockRotation = true;
  CHECK(spaceMouseRotationLocked(settings, true, false) && !spaceMouseRotationLocked(settings, true, true));
  // With it off: as Lock rotation says, turned around by the toggle.
  settings.lockRotationInSketch = false;
  settings.lockRotation = false;
  CHECK(!spaceMouseRotationLocked(settings, true, false) && spaceMouseRotationLocked(settings, true, true));
  settings.lockRotation = true;
  CHECK(spaceMouseRotationLocked(settings, true, false) && !spaceMouseRotationLocked(settings, true, true));
}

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
  const SpaceMouseAxes panAndSpin{{0.0, 0.8, 0.0, 0.0, 0.8, 0.0}};

  // The setting on (the default): a sketch starts locked although Lock
  // rotation is off; the cap pans only; Lock Rotation frees it for that
  // sketch, the settings untouched; the next sketch starts locked again.
  CHECK(settings.lockRotationInSketch);
  flat = true;
  controller.sketchChanged();
  CHECK(controller.rotationLocked() && !reported.empty() && reported.back());
  controller.motion(panAndSpin, false);
  CHECK(!last.turning() && last.panY > 0.0);
  CHECK(!controller.toggleRotationLock());
  CHECK(!controller.rotationLocked() && !reported.back() && last.turning());
  CHECK(caught().contains(QStringLiteral("3D mouse: rotation unlocked in the sketch")));
  CHECK(changes == 0 && !settings.lockRotation && settings.lockRotationInSketch);
  controller.sketchChanged();
  CHECK(controller.rotationLocked() && reported.back() && !last.turning());
  flat = false;
  controller.sketchChanged();
  CHECK(!controller.rotationLocked() && !reported.back() && last.turning());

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

void preferencesTests() {
  using namespace mitcad;
  const QVector<QPair<NavigationScheme, QString>> schemes{{NavigationScheme::MiddlePan, QStringLiteral("Middle pan")},
                                                          {NavigationScheme::Custom, QStringLiteral("Custom")}};
  NavigationSettings initial;
  initial.scheme = NavigationScheme::MiddlePan;
  NavigationPreferences form(initial, schemes);
  int changes = 0;
  form.changed = [&changes] { ++changes; };
  // On the 3D Mouse tab beside Lock rotation, on by default, with a
  // tooltip; unchecked, the settings have it off.
  auto* inSketch = form.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockRotationInSketch"));
  CHECK(inSketch != nullptr);
  if (inSketch == nullptr) {
    return;
  }
  CHECK(inSketch->text() == QStringLiteral("Lock rotation in sketches"));
  CHECK(inSketch->isChecked() && form.chosen().spaceMouse.lockRotationInSketch);
  CHECK(!inSketch->toolTip().isEmpty());
  inSketch->setChecked(false);
  CHECK(changes > 0 && !form.chosen().spaceMouse.lockRotationInSketch && !form.chosen().spaceMouse.lockRotation);
  // Settings with it off open with it unchecked.
  NavigationSettings off = initial;
  off.spaceMouse.lockRotationInSketch = false;
  NavigationPreferences reopened(off, schemes);
  auto* reopenedBox = reopened.findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockRotationInSketch"));
  CHECK(reopenedBox != nullptr && !reopenedBox->isChecked());
  // Preferences' search finds it.
  PreferencesSearch search;
  search.addPage(&form, QStringLiteral("Navigation"), {});
  const std::vector<int>& counts = search.apply(QStringLiteral("rotation sketches"));
  CHECK(!counts.empty() && counts.front() >= 1);
  CHECK(search.matchTexts(0).contains(QStringLiteral("Lock rotation in sketches")));
}

} // namespace

int spaceMouseSketchLockTests() {
  settingTests();
  ruleTests();
  controllerTests();
  preferencesTests();
  return failures;
}
MITCAD_UNIT_TEST(spaceMouseSketchLockTests);
