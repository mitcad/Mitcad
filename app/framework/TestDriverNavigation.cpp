// SPDX-License-Identifier: MIT
#include "TestDriver.hpp"

#include "../MainWindow.hpp"
#include "../view/MouseGestureGuide.hpp"
#include "../platform/PrecisionTouchpad.hpp"
#include "../view/NavigationPreferences.hpp"
#include "../sketch/SketchPreferences.hpp" // Pause alignment hints with (mitcad#4771)
#include "GlassCard.hpp"
#include "MenuBarReveal.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <memory>
#include <utility>
#include <vector>

#include <QApplication>
#include <QGuiApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QMouseEvent>
#include <QKeyEvent>
#include <QLineEdit>
#include <QNativeGestureEvent>
#include <QMenu>
#include <QMenuBar>
#include <QPointer>
#include <QPointingDevice>
#include <QPushButton>
#include <QSlider>
#include <QTabWidget>
#include <QTimer>
#include <QTouchEvent>
#include <QWheelEvent>
#include <QWindow>

namespace mitcad {

void TestDriver::testNavigationControls(const QString& mode) {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  NavigationPreferences* controls = nullptr;
  for (QWidget* top : QApplication::topLevelWidgets()) {
    if (!top->isVisible()) continue;
    for (QWidget* widget : top->findChildren<QWidget*>()) {
      if (auto* candidate = dynamic_cast<NavigationPreferences*>(widget); candidate && candidate->isVisible()) {
        controls = candidate;
        break;
      }
    }
  }
  if (!window || !controls) {
    fail(m_line, QStringLiteral("navigation controls require the visible Navigation settings page"));
    return;
  }
  const auto check = [this](bool value, const QString& why) {
    if (!value) fail(m_line, why);
    return value;
  };
  auto* scheme = controls->findChild<QComboBox*>(QStringLiteral("navigationScheme"));
  auto* table = controls->findChild<QTableWidget*>(QStringLiteral("navigationBindings"));
  auto* guide = controls->findChild<QWidget*>(QStringLiteral("navigationVisualGuide"));
  if (!check(scheme && table && guide && !guide->accessibleDescription().isEmpty(),
             QStringLiteral("navigation table or active visual guide is missing"))) return;
  if (!check(table->rowCount() == navigationBindings(NavigationScheme::MiddlePan).size(),
             QStringLiteral("navigation binding table omits inputs"))) return;
  const std::array<const char*, 4> names{{"navigationOrbitSpeed", "navigationPanSpeed",
                                         "navigationZoomSpeed", "navigationTrackpadSpeed"}};
  std::array<QSlider*, 4> sliders{};
  for (std::size_t i = 0; i < sliders.size(); ++i) {
    sliders[i] = controls->findChild<QSlider*>(QString::fromLatin1(names[i]));
    if (!check(sliders[i] && sliders[i]->minimum() == 10 && sliders[i]->maximum() == 400,
               QStringLiteral("navigation speed control has no safe range"))) return;
  }
  // A real disabled editor prevents reserved left drags from becoming a
  // camera gesture through the preferences page.
  const auto canonical = navigationBindings(NavigationScheme::MiddlePan);
  int middle = -1;
  for (int row = 0; row < canonical.size(); ++row) {
    const auto& binding = canonical[row];
    auto* editor = qobject_cast<QComboBox*>(table->cellWidget(row, 1));
    if (!check(editor != nullptr, QStringLiteral("navigation row has no action editor"))) return;
    if (!navigationBindingAllowed(binding) &&
        !check(!editor->isEnabled(), QStringLiteral("reserved selection binding can be edited"))) return;
    if (binding.input == NavigationInput::ThreeFingerScroll &&
        QGuiApplication::platformName() == QLatin1String("cocoa") &&
        !check(!table->isRowHidden(row) && editor->isEnabled(),
               QStringLiteral("the macOS three-finger scroll row cannot be set"))) return;
    if (binding.input == NavigationInput::MiddleButton && binding.modifiers == Qt::NoModifier) middle = row;
  }
  if (!check(middle >= 0, QStringLiteral("middle-button navigation row is missing"))) return;
  // The 3D Mouse tab's Navigation mode and Lock horizon (mitcad#978).
  auto* spaceMode = controls->findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseMode"));
  auto* lockHorizon = controls->findChild<QCheckBox*>(QStringLiteral("navigationSpaceMouseLockHorizon"));
  if (!check(spaceMode && lockHorizon && spaceMode->count() == 3 &&
                 spaceMode->findData(int(SpaceMouseMode::Object)) >= 0 &&
                 spaceMode->findData(int(SpaceMouseMode::Camera)) >= 0 &&
                 spaceMode->findData(int(SpaceMouseMode::Fly)) >= 0,
             QStringLiteral("the 3D Mouse tab has no Navigation mode or Lock horizon"))) return;
  // Its Orbit center (mitcad#4007): Model and Selection.
  auto* spaceCenter = controls->findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseOrbitCenter"));
  if (!check(spaceCenter && spaceCenter->count() == 2 &&
                 spaceCenter->findData(int(SpaceMouseOrbitCenter::Model)) >= 0 &&
                 spaceCenter->findData(int(SpaceMouseOrbitCenter::Selection)) >= 0,
             QStringLiteral("the 3D Mouse tab has no Orbit center"))) return;
  if (mode == QStringLiteral("mouse-gestures")) {
    // The Mouse Gestures tab (mitcad#3225): off and unassigned at first,
    // turned on, Top View to the right and Front View up, the others left
    // unassigned; applied to the view at once.
    auto* on = controls->findChild<QCheckBox*>(QStringLiteral("navigationMouseGestures"));
    auto* right = controls->findChild<QComboBox*>(QStringLiteral("navigationMouseGesture0"));
    auto* up = controls->findChild<QComboBox*>(QStringLiteral("navigationMouseGesture2"));
    auto* keys = controls->findChild<QLabel*>(QStringLiteral("navigationMouseGestureKeys"));
    if (!check(on && right && up && keys, QStringLiteral("the Mouse Gestures tab has no switch or directions"))) return;
    if (!check(!on->isChecked() && !controls->chosen().gestures.anyAssigned(),
               QStringLiteral("mouse gestures were not off and unassigned at first"))) return;
    on->setChecked(true);
    const int top = right->findData(QStringLiteral("view.top"));
    const int front = up->findData(QStringLiteral("view.front"));
    if (!check(top >= 0 && front >= 0, QStringLiteral("the directions do not offer Top View and Front View"))) return;
    right->setCurrentIndex(top);
    up->setCurrentIndex(front);
    const MouseGestureSettings& live = window->viewer().navigation().gestures;
    if (!check(live.enabled && live.command(0) == QStringLiteral("view.top") &&
                   live.command(2) == QStringLiteral("view.front"),
               QStringLiteral("the mouse gestures were not applied to the view"))) return;
    for (const int unassigned : {1, 3, 4, 5, 6, 7}) {
      if (!check(live.command(unassigned).isEmpty(), QStringLiteral("a direction left unassigned has a command"))) {
        return;
      }
    }
    qInfo().noquote() << QStringLiteral("Navigation controls: mouse gestures right %1, up %2; %3")
                             .arg(right->currentText(), up->currentText(), keys->text());
    return;
  }
  if (mode == QStringLiteral("lock-rotation-button")) {
    // Button 2 chosen to run Lock Rotation (mitcad#1910): the command is
    // offered beside the view commands, and the choice applies at once.
    auto* button = controls->findChild<QComboBox*>(QStringLiteral("navigationSpaceMouseButton1"));
    const int row = button ? button->findData(spaceMouseLockRotationCommand()) : -1;
    if (!check(row >= 0, QStringLiteral("the 3D Mouse tab's buttons do not offer Lock Rotation"))) return;
    button->setCurrentIndex(row);
    if (!check(controls->chosen().spaceMouse.buttons.value(1) == spaceMouseLockRotationCommand() &&
                   window->viewer().navigation().spaceMouse.buttons.value(1) == spaceMouseLockRotationCommand(),
               QStringLiteral("button 2's Lock Rotation was not applied"))) return;
    qInfo().noquote() << QStringLiteral("Navigation controls: 3D mouse button 2 runs %1 (%2)")
                             .arg(spaceMouseLockRotationCommand(), button->currentText());
    return;
  }
  // The named presets (mitcad#3138): each listed by its abbreviation and
  // its summary (mitcad#3610) with a tooltip, chosen applies its scheme at once to the page and the view;
  // the entry chosen before comes back by its own name with its scheme; CA
  // stays chosen for the restart (`presets`), and after it the list shows
  // CA again (`preset-restored`).
  if (mode == QStringLiteral("presets") || mode == QStringLiteral("preset-restored")) {
    const auto shows = [controls, scheme, window](const NavigationPresetSpec& spec) {
      const NavigationSettings chosen = controls->chosen();
      const NavigationSettings& live = window->viewer().navigation();
      return scheme->currentText() == navigationPresetChoiceText(spec) && chosen.scheme == spec.scheme &&
             chosen.preset == spec.preset && live.scheme == spec.scheme && live.preset == spec.preset;
    };
    const NavigationPresetSpec* ca = navigationPresetSpec(NavigationPreset::Ca);
    if (mode == QStringLiteral("preset-restored")) {
      if (!check(ca != nullptr && shows(*ca), QStringLiteral("the CA preset was not chosen after the restart"))) return;
      qInfo().noquote() << QStringLiteral("Navigation controls: preset CA restored");
      return;
    }
    // The list is called Mouse mapping (mitcad#3610).
    if (!check(scheme->accessibleName() == QStringLiteral("Mouse mapping"),
               QStringLiteral("the navigation list is not called Mouse mapping"))) return;
    const int previous = scheme->currentIndex();
    const QString previousName = scheme->currentText();
    const NavigationScheme previousScheme = controls->chosen().scheme;
    for (const NavigationPresetSpec& spec : kNavigationPresets) {
      const QString label = QLatin1String(spec.label);
      const int index = scheme->findText(navigationPresetChoiceText(spec));
      if (!check(index >= 0 && !scheme->itemData(index, Qt::ToolTipRole).toString().isEmpty(),
                 QStringLiteral("the preset %1 is not listed with a tooltip").arg(label))) return;
      scheme->setCurrentIndex(index);
      if (!check(shows(spec) && table->rowCount() == navigationBindings(spec.scheme).size(),
                 QStringLiteral("the preset %1 did not apply its scheme").arg(label))) return;
    }
    scheme->setCurrentIndex(previous);
    const NavigationSettings back = controls->chosen();
    if (!check(scheme->currentText() == previousName && back.scheme == previousScheme &&
                   back.preset == NavigationPreset::None && window->viewer().navigation().scheme == previousScheme &&
                   window->viewer().navigation().preset == NavigationPreset::None,
               QStringLiteral("choosing '%1' again did not restore its scheme").arg(previousName))) return;
    scheme->setCurrentIndex(ca != nullptr ? scheme->findText(navigationPresetChoiceText(*ca)) : -1);
    if (!check(ca != nullptr && shows(*ca), QStringLiteral("the CA preset was not chosen"))) return;
    qInfo().noquote() << QStringLiteral("Navigation controls: presets SW, I, F, FC, BL, CA applied with tooltips, "
                                        "'%1' restored, CA chosen")
                             .arg(previousName);
    return;
  }
  if (mode == QStringLiteral("configure")) {
    scheme->setCurrentIndex(scheme->findData(int(NavigationScheme::MiddlePan)));
    auto* editor = qobject_cast<QComboBox*>(table->cellWidget(middle, 1));
    editor->setCurrentIndex(editor->findData(int(NavigationAction::Orbit)));
    if (!check(scheme->currentData().toInt() == int(NavigationScheme::Custom),
               QStringLiteral("editing a preset did not select Custom"))) return;
    for (std::size_t i = 0; i < sliders.size(); ++i) sliders[i]->setValue(125 + int(i) * 25);
    // Orbit center Selection while Object is chosen (mitcad#4007), kept
    // when Camera then makes it wait.
    if (!check(spaceCenter->isEnabled(), QStringLiteral("the 3D mouse's Orbit center is unavailable in Object mode"))) return;
    spaceCenter->setCurrentIndex(spaceCenter->findData(int(SpaceMouseOrbitCenter::Selection)));
    spaceMode->setCurrentIndex(spaceMode->findData(int(SpaceMouseMode::Camera)));
    lockHorizon->setChecked(true);
  } else if (mode == QStringLiteral("reset")) {
    for (const char* name : names) {
      auto* reset = controls->findChild<QPushButton*>(QString::fromLatin1(name) + QStringLiteral("Reset"));
      if (!check(reset != nullptr, QStringLiteral("navigation speed has no reset button"))) return;
      reset->click();
    }
  } else if (mode != QStringLiteral("default") && mode != QStringLiteral("restored")) {
    fail(m_line, QStringLiteral("navigation controls mode must be default, configure, restored, reset or "
                                "lock-rotation-button"));
    return;
  }
  const auto chosen = controls->chosen();
  const auto& live = window->viewer().navigation();
  if (mode == QStringLiteral("default")) {
#ifdef Q_OS_MACOS
    constexpr auto expected = NavigationScheme::Trackpad;
#else
    constexpr auto expected = NavigationScheme::MiddlePan;
#endif
    if (!check(chosen.scheme == expected && live.scheme == expected,
               QStringLiteral("fresh settings changed the platform's default navigation preset"))) return;
  }
  if (mode == QStringLiteral("configure") || mode == QStringLiteral("restored")) {
    if (!check(chosen.scheme == NavigationScheme::Custom && live.scheme == NavigationScheme::Custom &&
                   navigationAction(chosen, NavigationInput::MiddleButton, Qt::NoModifier) == NavigationAction::Orbit &&
                   navigationAction(live, NavigationInput::MiddleButton, Qt::NoModifier) == NavigationAction::Orbit,
               QStringLiteral("custom navigation binding was not applied or restored"))) return;
  }
  // Fresh settings: Object and no Lock horizon; chosen ones apply at once
  // and survive a restart (a speed's reset leaves them).
  const bool chosenSpace = mode != QStringLiteral("default");
  const SpaceMouseMode expectedMode = chosenSpace ? SpaceMouseMode::Camera : SpaceMouseMode::Object;
  if (!check(spaceMode->currentData().toInt() == int(expectedMode) && lockHorizon->isChecked() == chosenSpace &&
                 chosen.spaceMouse.mode == expectedMode && live.spaceMouse.mode == expectedMode &&
                 chosen.spaceMouse.lockHorizon == chosenSpace && live.spaceMouse.lockHorizon == chosenSpace,
             QStringLiteral("the 3D mouse's Navigation mode or Lock horizon was not applied or restored"))) return;
  const SpaceMouseOrbitCenter expectedCenter =
      chosenSpace ? SpaceMouseOrbitCenter::Selection : SpaceMouseOrbitCenter::Model;
  if (!check(spaceCenter->currentData().toInt() == int(expectedCenter) &&
                 chosen.spaceMouse.orbitCenter == expectedCenter && live.spaceMouse.orbitCenter == expectedCenter &&
                 spaceCenter->isEnabled() == (expectedMode == SpaceMouseMode::Object),
             QStringLiteral("the 3D mouse's Orbit center was not applied or restored"))) return;
  const std::array<double, 4> actual{{live.orbitSpeed, live.panSpeed, live.zoomSpeed, live.trackpadSpeed}};
  for (std::size_t i = 0; i < sliders.size(); ++i) {
    const int expected = mode == QStringLiteral("configure") || mode == QStringLiteral("restored")
                             ? 125 + int(i) * 25 : 100;
    if (!check(sliders[i]->value() == expected && std::abs(actual[i] - expected / 100.0) < 1e-9,
               QStringLiteral("navigation speed was not applied or restored: %1").arg(QString::fromLatin1(names[i])))) return;
  }
  qInfo().noquote() << QStringLiteral("Navigation controls: %1, reserved rows disabled, live speeds match, visual guide populated, "
                                      "3D mouse %2 mode, horizon %3")
                            .arg(mode, QLatin1String(spaceMouseModeId(live.spaceMouse.mode)),
                                 live.spaceMouse.lockHorizon ? QStringLiteral("locked") : QStringLiteral("free"));
}

void TestDriver::testNavigationRuntime() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("navigation runtime requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState originalCamera;
    CameraState before;
    std::array<std::array<double, 2>, 6> values{};
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->originalCamera = state->view->camera();
  const auto send = [state](QEvent::Type type, const QPointF& point, Qt::MouseButton button,
                             Qt::KeyboardModifiers modifiers) {
    if (!state->view) return;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())),
                      type == QEvent::MouseMove ? Qt::NoButton : button,
                      type == QEvent::MouseButtonRelease ? Qt::NoButton : button, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  for (int action = 0; action < 6; ++action) {
    for (int speed = 0; speed < 2; ++speed) {
      queue([state, action, speed] {
        NavigationSettings settings;
        settings.scheme = action == 1 || action == 4 ? NavigationScheme::MiddleOrbit :
                          action == 3 ? NavigationScheme::Trackpad : NavigationScheme::MiddlePan;
        if (action == 5) {
          settings.customBindings = navigationBindings(NavigationScheme::MiddlePan);
          for (auto& binding : settings.customBindings) {
            if (binding.input == NavigationInput::MiddleButton && binding.modifiers == Qt::NoModifier) {
              binding.action = NavigationAction::Orbit;
            }
          }
          settings.scheme = NavigationScheme::Custom;
        }
        settings.animate = false;
        settings.zoomToCursor = false;
        const double multiplier = speed == 0 ? 1.0 : 2.0;
        if (action == 0) settings.panSpeed = multiplier;
        if (action == 1 || action == 5) settings.orbitSpeed = multiplier;
        if (action == 2 || action == 4) settings.zoomSpeed = multiplier;
        if (action == 3) settings.trackpadSpeed = multiplier;
        state->view->setNavigation(settings);
        CameraState camera;
        camera.eye = gp_Pnt(200, -300, 200);
        camera.target = gp_Pnt(0, 0, 0);
        camera.up = gp_Dir(0, 0, 1);
        camera.height = 200;
        state->view->setCamera(camera);
        state->view->settleCamera();
        state->before = state->view->camera();
      });
      if (action <= 1 || action >= 4) {
        for (int event = 0; event <= 7; ++event) {
          queue([state, send, event, action] {
            const QPointF at(state->view->width() * 0.48 + std::min(event, 6) * 4,
                             state->view->height() * 0.50 + std::min(event, 6) * 2);
            send(event == 0 ? QEvent::MouseButtonPress : event == 7 ? QEvent::MouseButtonRelease : QEvent::MouseMove,
                 at, Qt::MiddleButton, action == 4 ? Qt::ShiftModifier : Qt::NoModifier);
          });
        }
      } else {
        for (int event = 0; event < (action == 3 ? 3 : 1); ++event) {
          queue([state, action, event] {
            const QPointF at(state->view->width() * 0.5, state->view->height() * 0.5);
            const QPoint pixel = action == 3 && event == 1 ? QPoint(24, 12) : QPoint();
            const QPoint angle = action == 2 ? QPoint(0, 120) : QPoint();
            QWheelEvent wheel(at, QPointF(state->view->mapToGlobal(at.toPoint())), pixel, angle,
                              Qt::NoButton, Qt::NoModifier,
                              action == 2 ? Qt::NoScrollPhase : event == 0 ? Qt::ScrollBegin :
                              event == 1 ? Qt::ScrollUpdate : Qt::ScrollEnd, false);
            QCoreApplication::sendEvent(state->view, &wheel);
          });
        }
      }
      queue([] {}); // Let OCCT consume the queued gesture in a normal paint.
      queue([this, state, action, speed] {
        state->view->settleCamera();
        const auto after = state->view->camera();
        double value = state->before.target.Distance(after.target);
        if (action == 1 || action == 5) value = gp_Vec(state->before.eye, state->before.target).Angle(gp_Vec(after.eye, after.target));
        if (action == 2 || action == 4) value = std::abs(std::log(after.height / state->before.height));
        state->values[action][speed] = value;
        if (!std::isfinite(value) || value < 1e-5) {
          fail(m_line, QStringLiteral("navigation gesture %1 at speed %2 did not move its actual camera").arg(action).arg(speed));
        }
      });
    }
  }
  queue([this, state] {
    state->view->setNavigation(state->original);
    state->view->setCamera(state->originalCamera);
    state->view->settleCamera();
    const std::array<const char*, 6> labels{{"Pan", "Orbit", "Zoom", "Trackpad", "Drag zoom", "Custom orbit"}};
    for (int action = 0; action < 6; ++action) {
      const double ratio = state->values[action][1] / state->values[action][0];
      if (!std::isfinite(ratio) || ratio < 1.5 || ratio > 2.5) {
        fail(m_line, QStringLiteral("%1 speed does not scale actual camera motion: ratio %2")
                         .arg(QString::fromLatin1(labels[action])).arg(ratio));
        return;
      }
    }
    qInfo() << "Navigation runtime: actual pan, orbit, wheel zoom and trackpad camera motion follows speed";
    qInfo() << "Navigation runtime: drag zoom and a custom binding change the actual camera";
  });
}

// These are application-event regressions, not physical-trackpad acceptance.
void TestDriver::testNavigationRelease() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("navigation release requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointF at;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  const auto mouse = [state](QEvent::Type type, QPointF offset, Qt::MouseButtons buttons,
                             Qt::KeyboardModifiers modifiers) {
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())),
                      type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton, buttons, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto key = [state](QEvent::Type type, int code, Qt::KeyboardModifiers modifiers) {
    QKeyEvent event(type, code, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 &&
           a.up.Angle(b.up) < 1e-9 && std::abs(a.height - b.height) < 1e-6;
  };
  for (const auto scheme : {NavigationScheme::Trackpad, NavigationScheme::TrackpadShift,
                            NavigationScheme::Custom}) {
    for (bool keyFirst : {false, true}) {
      queue([state, scheme] {
        auto settings = state->original;
        settings.scheme = scheme;
        if (scheme == NavigationScheme::Custom) settings.customBindings = navigationBindings(NavigationScheme::Trackpad);
        settings.animate = false;
        state->view->setNavigation(settings);
        state->view->setCamera(state->camera);
        state->view->settleCamera();
        state->at = QPointF(state->view->width() * 0.48, state->view->height() * 0.50);
        state->before = state->view->camera();
      });
      queue([mouse] { mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::AltModifier); });
      queue([mouse] { mouse(QEvent::MouseMove, {24, 12}, Qt::LeftButton, Qt::AltModifier); });
      queue([key, mouse, keyFirst] {
        if (keyFirst) key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
        mouse(QEvent::MouseButtonRelease, {24, 12}, Qt::NoButton, keyFirst ? Qt::NoModifier : Qt::AltModifier);
        if (!keyFirst) key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
      });
      queue([] {});
      queue([this, state, sameCamera] {
        state->view->settleCamera();
        if (sameCamera(state->before, state->view->camera())) {
          fail(m_line, QStringLiteral("intentional Alt orbit did not move the camera"));
          return;
        }
        state->before = state->view->camera();
      });
      queue([key, mouse, keyFirst] {
        key(QEvent::KeyPress, Qt::Key_Control, Qt::ControlModifier); // Cmd in Qt on macOS
        mouse(QEvent::MouseButtonPress, {24, 12}, Qt::LeftButton, Qt::ControlModifier);
        if (keyFirst) key(QEvent::KeyRelease, Qt::Key_Control, Qt::NoModifier);
        mouse(QEvent::MouseButtonRelease, {24, 12}, Qt::NoButton,
              keyFirst ? Qt::NoModifier : Qt::ControlModifier);
        if (!keyFirst) key(QEvent::KeyRelease, Qt::Key_Control, Qt::NoModifier);
      });
      queue([mouse] { mouse(QEvent::MouseMove, {60, 30}, Qt::NoButton, Qt::NoModifier); });
      queue([] {});
      queue([this, state, sameCamera] {
        state->view->settleCamera();
        if (state->view->PressedMouseButtons() != Aspect_VKeyMouse_NONE ||
            !sameCamera(state->before, state->view->camera())) {
          fail(m_line, QStringLiteral("Cmd click or button-free hover continued an earlier orbit"));
        }
      });
      // A phase-only end carries no displacement. It must still release
      // the synthetic left button before any subsequent selection click.
      queue([this, state, scheme] {
        const auto scroll = [state, scheme](Qt::ScrollPhase phase, QPoint delta) {
          QWheelEvent event(state->at, QPointF(state->view->mapToGlobal(state->at.toPoint())),
                            delta, {}, Qt::NoButton, scheme == NavigationScheme::TrackpadShift ? Qt::ShiftModifier : Qt::AltModifier,
                            phase, false);
          QCoreApplication::sendEvent(state->view, &event);
        };
        scroll(Qt::ScrollBegin, {});
        scroll(Qt::ScrollUpdate, {18, 9});
        if (state->view->PressedMouseButtons() != Aspect_VKeyMouse_LeftButton) {
          fail(m_line, QStringLiteral("pixel-scroll regression did not start a synthetic drag"));
          return;
        }
        scroll(Qt::ScrollEnd, {});
        if (state->view->PressedMouseButtons() != Aspect_VKeyMouse_NONE) {
          fail(m_line, QStringLiteral("zero-delta ScrollEnd left the synthetic trackpad button held"));
        }
      });
    }
    queue([this, state, scheme] {
      auto settings = state->original;
      settings.scheme = scheme;
      if (scheme == NavigationScheme::Custom) settings.customBindings = navigationBindings(NavigationScheme::Trackpad);
      settings.animate = false;
      state->view->setNavigation(settings);
      state->view->setCamera(state->camera);
      state->view->settleCamera();
      const auto scroll = [state](Qt::ScrollPhase phase, QPoint delta, Qt::KeyboardModifiers modifiers) {
        QWheelEvent event(state->at, QPointF(state->view->mapToGlobal(state->at.toPoint())),
                          delta, {}, Qt::NoButton, modifiers, phase, false);
        QCoreApplication::sendEvent(state->view, &event);
      };
      const auto orbitKey = scheme == NavigationScheme::TrackpadShift ? Qt::ShiftModifier : Qt::AltModifier;
      scroll(Qt::ScrollBegin, {}, orbitKey);
      scroll(Qt::ScrollUpdate, {18, 9}, orbitKey);
      // Render the real viewport synchronously: QOpenGLWidget::repaint()
      // can defer its paint, leaving the camera unchanged at this check.
      // Keep one event turn so the 150 ms quiet fallback cannot interrupt
      // this gesture when a software-rendered frame takes longer.
      state->view->grabFramebuffer();
      // An orbit stops with the fingers: the momentum ends its drag (what
      // the glide had left is applied) and moves nothing, whatever its keys
      // (no pan without the orbit key, no zoom with Cmd).
      scroll(Qt::ScrollMomentum, {18, 9}, orbitKey);
      state->view->grabFramebuffer();
      if (state->view->PressedMouseButtons() != Aspect_VKeyMouse_NONE) {
        fail(m_line, QStringLiteral("trackpad momentum went on with the orbit: pressed buttons %1, scheme %2")
                         .arg(static_cast<int>(state->view->PressedMouseButtons()))
                         .arg(static_cast<int>(scheme)));
        return;
      }
      const CameraState before = state->view->camera();
      for (const auto keys : {orbitKey, Qt::NoModifier, Qt::ControlModifier}) {
        scroll(Qt::ScrollMomentum, {18, 9}, keys);
        state->view->grabFramebuffer();
        const CameraState after = state->view->camera();
        const double angle = gp_Vec(before.eye, before.target).Angle(gp_Vec(after.eye, after.target));
        if (angle > 1e-9 || before.eye.Distance(after.eye) > 1e-6 || std::abs(before.height - after.height) > 1e-6 ||
            state->view->PressedMouseButtons() != Aspect_VKeyMouse_NONE) {
          fail(m_line, QStringLiteral("trackpad momentum after an orbit moved the view: angle %1, eye moved %2, height delta %3, pressed buttons %4, scheme %5, keys %6")
                           .arg(angle, 0, 'g', 16).arg(before.eye.Distance(after.eye), 0, 'g', 16)
                           .arg(after.height - before.height, 0, 'g', 16)
                           .arg(static_cast<int>(state->view->PressedMouseButtons()))
                           .arg(static_cast<int>(scheme)).arg(static_cast<int>(keys)));
          return;
        }
      }
      scroll(Qt::ScrollEnd, {}, Qt::NoModifier);
      if (state->view->PressedMouseButtons() != Aspect_VKeyMouse_NONE) {
        fail(m_line, QStringLiteral("phase-only end after an orbit's momentum left the button held"));
      }
    });
  }
  queue([state] {
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo() << "Navigation release: both modifier/button orders, Cmd after orbit, hover and phase-only scroll end passed";
    qInfo() << "Navigation momentum: an orbit's momentum moved nothing with the orbit key, no modifier and Cmd, "
               "phase-only end released the button";
  });
}

// view-navigation <scheme>: the view's navigation in this test process only
// (Preferences keep theirs), without camera animations.
void TestDriver::setViewNavigation(const QString& scheme) {
  static const std::array<std::pair<const char*, NavigationScheme>, 8> schemes = {{
      {"middle-pan", NavigationScheme::MiddlePan},
      {"alt-buttons", NavigationScheme::AltButtons},
      {"middle-pan-f4", NavigationScheme::MiddlePanF4},
      {"middle-orbit", NavigationScheme::MiddleOrbit},
      {"right-orbit", NavigationScheme::RightOrbit},
      {"trackpad", NavigationScheme::Trackpad},
      {"trackpad-shift", NavigationScheme::TrackpadShift},
      {"pointer-move", NavigationScheme::PointerMove}, // mitcad#2784
  }};
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  const auto found = std::find_if(schemes.cbegin(), schemes.cend(), [&scheme](const auto& entry) {
    return scheme == QLatin1String(entry.first);
  });
  // A named preset by its settings id (mitcad#3138): sw, i, f, fc, bl, ca.
  const NavigationPresetSpec* preset = navigationPresetSpec(navigationPresetFromId(scheme));
  if (!window || (found == schemes.cend() && preset == nullptr)) {
    fail(m_line, QStringLiteral("view-navigation middle-pan|alt-buttons|middle-pan-f4|middle-orbit|right-orbit|"
                                "trackpad|trackpad-shift|pointer-move|sw|i|f|fc|bl|ca requires a document window"));
    return;
  }
  const QPointer<MainWindow> target = window;
  const NavigationScheme value = preset != nullptr ? preset->scheme : found->second;
  const NavigationPreset named = preset != nullptr ? preset->preset : NavigationPreset::None;
  queue([target, value, named, scheme] {
    if (!target) return;
    NavigationSettings settings = target->viewer().navigation();
    settings.scheme = value;
    settings.preset = named;
    settings.animate = false;
    target->viewer().setNavigation(settings);
    qInfo().noquote() << QStringLiteral("View navigation: %1").arg(scheme);
  });
}

// Keys changed while a button is held (mitcad#1571), a trackpad scroll
// while a button is held and the scroll phases Qt makes of macOS's
// (mitcad#1572), and the window deactivated during a drag (mitcad#1573).
// Application events only, as testNavigationRelease: physical input is the
// checklist's (docs/macos-trackpad-checklist.md).
void TestDriver::testNavigationGestureState() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("navigation gesture state requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    QPointer<QWidget> host; // the view's window, which the panels' windows belong to
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointF at;
    int clicks = 0;      // picks the view reported as clicks
    int windowPicks = 0; // and as window selections
    Selection picks;     // what the last of them took
    QMetaObject::Connection picked;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->host = GlassCard::hostWindow(state->view);
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  const std::weak_ptr<State> weak = state;
  state->picked = QObject::connect(state->view.data(), &OcctViewer::picked, state->view.data(),
                                   [weak](const Selection& items, Qt::KeyboardModifiers, bool windowPick) {
    if (const auto alive = weak.lock()) {
      alive->picks = items;
      ++(windowPick ? alive->windowPicks : alive->clicks);
    }
  });
  // A click's selection has the selection card read its lines off the UI
  // thread (mitcad#4944), and a press while that job runs is kept until it
  // ends ("Click while the model computes"): on a loaded machine scheme 5's
  // click left a read running into scheme 6's press, which was then no
  // click yet. Each step starts once the view picks again (no job holds
  // picking; the card's reads give way, so modelBusy does not show them),
  // as a person's next click comes after the card; the driver's ticks wait
  // meanwhile.
  const auto idle = [this, state] {
    if (!state->view || !state->view->pickingSuspended()) {
      return;
    }
    m_timer->stop();
    QElapsedTimer waited;
    waited.start();
    while (state->view && state->view->pickingSuspended() && waited.elapsed() < 10000) {
      QEventLoop loop;
      QTimer::singleShot(10, &loop, &QEventLoop::quit);
      loop.exec();
    }
    // What the job's end brings (picking taken up again) before the press.
    QCoreApplication::processEvents();
    if (!m_finished) {
      m_timer->start();
    }
  };
  const auto use = [state, idle](NavigationScheme scheme) {
    idle();
    auto settings = state->original;
    settings.scheme = scheme;
    settings.animate = false;
    state->view->setNavigation(settings);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->at = QPointF(state->view->width() * 0.48, state->view->height() * 0.50);
    state->before = state->view->camera();
    state->clicks = 0;
    state->windowPicks = 0;
  };
  const auto mouse = [state](QEvent::Type type, QPointF offset, Qt::MouseButtons buttons,
                             Qt::KeyboardModifiers modifiers) {
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())),
                      type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton, buttons, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto key = [state](QEvent::Type type, int code, Qt::KeyboardModifiers modifiers) {
    QKeyEvent event(type, code, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto scroll = [state](Qt::ScrollPhase phase, QPoint delta, Qt::KeyboardModifiers modifiers,
                              Qt::MouseButtons buttons) {
    QWheelEvent event(state->at, QPointF(state->view->mapToGlobal(state->at.toPoint())), delta, {}, buttons,
                      modifiers, phase, false);
    QCoreApplication::sendEvent(state->view, &event);
  };
  // A frame now, in this turn of the event loop: OCCT applies the input
  // (camera moves, picks) without the scroll's 150 ms quiet time passing.
  const auto frame = [state] { state->view->grabFramebuffer(); };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 &&
           a.up.Angle(b.up) < 1e-9 && std::abs(a.height - b.height) < 1e-6;
  };
  const auto held = [state](Aspect_VKeyMouse buttons) { return state->view->PressedMouseButtons() == buttons; };
  // Qt's own activation state, as keyReceiver sets it where the system
  // activates nothing (a session without a desktop).
  const auto activate = [](QWidget* active) {
    QT_WARNING_PUSH
    QT_WARNING_DISABLE_DEPRECATED
    QApplication::setActiveWindow(active);
    QT_WARNING_POP
  };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };

  // --- mitcad#1571: the keys of the press decide it until the button is up.
  for (const auto scheme : {NavigationScheme::Trackpad, NavigationScheme::TrackpadShift,
                            NavigationScheme::AltButtons}) {
    const int number = static_cast<int>(scheme);
    // Option pressed during a plain select: still a window selection.
    queue([use, mouse, scheme] {
      use(scheme);
      mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::NoModifier);
    });
    queue([state, key, mouse, frame, sameCamera, held, check, number] {
      key(QEvent::KeyPress, Qt::Key_Alt, Qt::AltModifier);
      mouse(QEvent::MouseMove, {24, 12}, Qt::LeftButton, Qt::AltModifier);
      mouse(QEvent::MouseMove, {48, 24}, Qt::LeftButton, Qt::AltModifier);
      frame();
      check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_LeftButton),
            QStringLiteral("Option pressed during a select turned it into an orbit (scheme %1)").arg(number));
    });
    queue([state, key, mouse, frame, sameCamera, held, check, number] {
      mouse(QEvent::MouseButtonRelease, {48, 24}, Qt::NoButton, Qt::AltModifier);
      key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
      frame();
      check(state->windowPicks == 1 && held(Aspect_VKeyMouse_NONE) && sameCamera(state->before, state->view->camera()),
            QStringLiteral("a select with Option pressed during it did not end as a window selection: "
                           "%1 window picks, buttons %2 (scheme %3)")
                .arg(state->windowPicks).arg(static_cast<int>(state->view->PressedMouseButtons())).arg(number));
    });
    // Option released during an orbit: the orbit goes on, nothing picked.
    queue([use, mouse, scheme] {
      use(scheme);
      mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::AltModifier);
    });
    queue([state, mouse, frame, sameCamera, check, number] {
      mouse(QEvent::MouseMove, {24, 12}, Qt::LeftButton, Qt::AltModifier);
      frame();
      if (check(!sameCamera(state->before, state->view->camera()),
                QStringLiteral("Option+drag did not orbit (scheme %1)").arg(number))) {
        state->before = state->view->camera();
      }
    });
    queue([state, key, mouse, frame, sameCamera, check, number] {
      key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
      mouse(QEvent::MouseMove, {48, 24}, Qt::LeftButton, Qt::NoModifier);
      frame();
      check(!sameCamera(state->before, state->view->camera()),
            QStringLiteral("the orbit stopped when Option was released before the button (scheme %1)").arg(number));
    });
    queue([state, mouse, frame, held, check, number] {
      mouse(QEvent::MouseButtonRelease, {48, 24}, Qt::NoButton, Qt::NoModifier);
      frame();
      check(state->windowPicks == 0 && state->clicks == 0 && held(Aspect_VKeyMouse_NONE),
            QStringLiteral("an orbit with Option released before the button picked: %1 window picks, %2 clicks "
                           "(scheme %3)").arg(state->windowPicks).arg(state->clicks).arg(number));
    });
    // Alt pressed and let go without a drag (mitcad#8142): a click that takes
    // the whole body, and the view stays; the drag above picked nothing.
    queue([state, use, key, mouse, frame, sameCamera, held, check, scheme, number] {
      use(scheme);
      mouse(QEvent::MouseMove, {}, Qt::NoButton, Qt::AltModifier);
      mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::AltModifier);
      mouse(QEvent::MouseButtonRelease, {}, Qt::NoButton, Qt::AltModifier);
      frame();
      key(QEvent::KeyRelease, Qt::Key_Alt, Qt::AltModifier);
      check(state->clicks == 1 && state->windowPicks == 0 && state->picks.size() == 1 &&
                state->picks.first().kind == SelectKind::Body && held(Aspect_VKeyMouse_NONE) &&
                sameCamera(state->before, state->view->camera()),
            QStringLiteral("Option + click without a drag did not pick the body: %1 clicks, %2 (scheme %3)")
                .arg(state->clicks).arg(summarize(state->picks)).arg(number));
    });
  }

  // --- mitcad#1572: a scroll while a button is held, and the phases Qt
  // gives macOS's (qnsview_mouse.mm, scrollWheel:): MayBegin is a
  // zero-delta ScrollBegin, Cancelled a zero-delta ScrollEnd; Ended is a
  // ScrollEnd that keeps its delta when Qt sees no momentum queued, and
  // a momentum Began after it is a new ScrollBegin; the momentum keeps the
  // keys of the scroll's last event. Each in one turn: no quiet time.
  for (const auto scheme : {NavigationScheme::Trackpad, NavigationScheme::TrackpadShift}) {
    const int number = static_cast<int>(scheme);
    const Qt::KeyboardModifiers orbit =
        scheme == NavigationScheme::TrackpadShift ? Qt::ShiftModifier : Qt::AltModifier;
    queue([state, use, mouse, scroll, frame, sameCamera, held, check, scheme, orbit, number] {
      use(scheme);
      mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::NoModifier);
      scroll(Qt::ScrollBegin, {}, orbit, Qt::LeftButton);
      scroll(Qt::ScrollUpdate, {18, 9}, orbit, Qt::LeftButton);
      frame();
      if (!check(held(Aspect_VKeyMouse_LeftButton) && sameCamera(state->before, state->view->camera()),
                 QStringLiteral("an orbit scroll replaced the held button's press (scheme %1)").arg(number))) {
        return;
      }
      mouse(QEvent::MouseButtonRelease, {}, Qt::NoButton, Qt::NoModifier);
      frame();
      if (!check(state->clicks == 1 && state->windowPicks == 0 && held(Aspect_VKeyMouse_NONE),
                 QStringLiteral("the press held during an orbit scroll was not a click: %1 clicks, %2 window "
                                "picks (scheme %3)").arg(state->clicks).arg(state->windowPicks).arg(number))) {
        return;
      }
      scroll(Qt::ScrollUpdate, {18, 9}, orbit, Qt::NoButton);
      frame();
      check(held(Aspect_VKeyMouse_NONE) && sameCamera(state->before, state->view->camera()),
            QStringLiteral("the scroll went on orbiting after the click (scheme %1)").arg(number));
      scroll(Qt::ScrollEnd, {}, orbit, Qt::NoButton);
    });
    queue([state, use, scroll, frame, sameCamera, held, check, scheme, orbit, number] {
      use(scheme);
      // Ended with a delta: applied, and the button up at once.
      scroll(Qt::ScrollBegin, {}, orbit, Qt::NoButton);
      scroll(Qt::ScrollUpdate, {18, 9}, orbit, Qt::NoButton);
      frame();
      if (!check(held(Aspect_VKeyMouse_LeftButton) && !sameCamera(state->before, state->view->camera()),
                 QStringLiteral("an orbit scroll did not orbit (scheme %1)").arg(number))) {
        return;
      }
      scroll(Qt::ScrollUpdate, {18, 9}, orbit, Qt::NoButton);
      scroll(Qt::ScrollEnd, {12, 6}, orbit, Qt::NoButton);
      if (!check(held(Aspect_VKeyMouse_NONE),
                 QStringLiteral("a ScrollEnd with a delta left the trackpad button held (scheme %1)").arg(number))) {
        return;
      }
      frame();
      // Resting fingers: MayBegin, then Cancelled.
      state->before = state->view->camera();
      scroll(Qt::ScrollBegin, {}, orbit, Qt::NoButton);
      scroll(Qt::ScrollEnd, {}, orbit, Qt::NoButton);
      frame();
      if (!check(held(Aspect_VKeyMouse_NONE) && sameCamera(state->before, state->view->camera()),
                 QStringLiteral("resting fingers moved the camera or held the button (scheme %1)").arg(number))) {
        return;
      }
      // Ended with a delta, then the momentum Qt did not see coming.
      scroll(Qt::ScrollBegin, {}, orbit, Qt::NoButton);
      scroll(Qt::ScrollUpdate, {18, 9}, orbit, Qt::NoButton);
      scroll(Qt::ScrollEnd, {12, 6}, orbit, Qt::NoButton);
      if (!check(held(Aspect_VKeyMouse_NONE),
                 QStringLiteral("Ended with a delta left the button held (scheme %1)").arg(number))) {
        return;
      }
      frame();
      // An orbit has no momentum: one begun as a new scroll right after the
      // end, with the cursor where it was, moves nothing either.
      state->before = state->view->camera();
      scroll(Qt::ScrollBegin, {12, 6}, orbit, Qt::NoButton);
      scroll(Qt::ScrollMomentum, {9, 4}, orbit, Qt::NoButton);
      frame();
      if (!check(held(Aspect_VKeyMouse_NONE) && sameCamera(state->before, state->view->camera()),
                 QStringLiteral("a momentum begun as a new scroll orbited (scheme %1)").arg(number))) {
        return;
      }
      scroll(Qt::ScrollEnd, {}, orbit, Qt::NoButton);
      check(held(Aspect_VKeyMouse_NONE),
            QStringLiteral("the momentum's end left the trackpad button held (scheme %1)").arg(number));
    });
  }

  // --- mitcad#1573: the window deactivated during a drag ends it.
  // An F4 orbit (the cube's flags) and an Option orbit, then a click.
  for (const auto scheme : {NavigationScheme::MiddlePanF4, NavigationScheme::AltButtons}) {
    const bool f4 = scheme == NavigationScheme::MiddlePanF4;
    const Qt::KeyboardModifiers keys = f4 ? Qt::NoModifier : Qt::AltModifier;
    queue([state, use, key, mouse, activate, check, scheme, f4, keys] {
      use(scheme);
      activate(state->host);
      if (f4) key(QEvent::KeyPress, Qt::Key_F4, Qt::NoModifier);
      mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, keys);
      check(!f4 || state->view->cubeInteraction(), QStringLiteral("F4 and the left button did not start an F4 orbit"));
    });
    queue([state, mouse, frame, sameCamera, held, activate, check, f4, keys] {
      mouse(QEvent::MouseMove, {24, 12}, Qt::LeftButton, keys);
      frame();
      if (!check(!sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_LeftButton),
                 QStringLiteral("the %1 orbit did not move the camera").arg(f4 ? QStringLiteral("F4") : QStringLiteral("Option")))) {
        return;
      }
      activate(nullptr); // Cmd-Tab: the release and F4's release go elsewhere
      check(held(Aspect_VKeyMouse_NONE) && !state->view->cubeInteraction(),
            QStringLiteral("the window deactivated during the %1 orbit left it held")
                .arg(f4 ? QStringLiteral("F4") : QStringLiteral("Option")));
      activate(state->host);
      state->before = state->view->camera();
    });
    queue([state, mouse, frame, sameCamera, held, check, f4] {
      state->clicks = 0;
      state->windowPicks = 0;
      mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::NoModifier);
      check(!state->view->cubeInteraction(), QStringLiteral("after the deactivation a click was an F4 orbit"));
      mouse(QEvent::MouseButtonRelease, {}, Qt::NoButton, Qt::NoModifier);
      frame();
      check(state->clicks == 1 && held(Aspect_VKeyMouse_NONE) && sameCamera(state->before, state->view->camera()),
            QStringLiteral("after the window was deactivated during the %1 orbit, a click did not pick: %2 clicks")
                .arg(f4 ? QStringLiteral("F4") : QStringLiteral("Option")).arg(state->clicks));
    });
  }
  // A trackpad scroll's drag, and the window deactivated.
  queue([use, scroll, held, activate, check, state] {
    use(NavigationScheme::Trackpad);
    activate(state->host);
    scroll(Qt::ScrollBegin, {}, Qt::AltModifier, Qt::NoButton);
    scroll(Qt::ScrollUpdate, {18, 9}, Qt::AltModifier, Qt::NoButton);
    if (!check(held(Aspect_VKeyMouse_LeftButton), QStringLiteral("an orbit scroll did not start its drag"))) return;
    activate(nullptr);
    check(held(Aspect_VKeyMouse_NONE), QStringLiteral("the window deactivated during a scroll's orbit left it held"));
    activate(state->host);
  });
  // The keyboard taken by a panel during a drag (a field of the view's own
  // window, or a floating panel's own window) does not end the drag.
  const auto panelTakes = std::make_shared<QString>();
  queue([use, mouse, frame, sameCamera, held, check, state] {
    use(NavigationScheme::AltButtons);
    mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::AltModifier);
    mouse(QEvent::MouseMove, {24, 12}, Qt::LeftButton, Qt::AltModifier);
    frame();
    if (check(!sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_LeftButton),
              QStringLiteral("Option+drag did not orbit"))) {
      state->before = state->view->camera();
    }
  });
  queue([mouse, frame, sameCamera, held, activate, check, state, panelTakes] {
    QFocusEvent out(QEvent::FocusOut, Qt::TabFocusReason);
    QCoreApplication::sendEvent(state->view, &out);
    QWidget* card = nullptr;
    for (QWidget* top : QApplication::topLevelWidgets()) {
      if (top != state->host && top->isVisible() && qobject_cast<GlassCard*>(top) != nullptr &&
          GlassCard::hostWindow(top) == state->host) {
        card = top;
        break;
      }
    }
    if (card != nullptr) {
      activate(state->host);
      activate(card);
      *panelTakes = QStringLiteral("a floating panel's window took the activation");
    } else {
      *panelTakes = QStringLiteral("no floating panel window in this layout");
    }
    if (!check(held(Aspect_VKeyMouse_LeftButton),
               QStringLiteral("the keyboard taken by a panel ended the drag on the view (%1)").arg(*panelTakes))) {
      activate(state->host);
      return;
    }
    mouse(QEvent::MouseMove, {48, 24}, Qt::LeftButton, Qt::AltModifier);
    frame();
    activate(state->host);
    check(!sameCamera(state->before, state->view->camera()),
          QStringLiteral("the orbit stopped when a panel took the keyboard (%1)").arg(*panelTakes));
    mouse(QEvent::MouseButtonRelease, {48, 24}, Qt::NoButton, Qt::AltModifier);
  });
  queue([state, panelTakes] {
    QObject::disconnect(state->picked);
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo() << "Navigation gesture state: keys changed during a press kept its gesture and its click";
    qInfo() << "Navigation gesture state: a scroll with a button held, ScrollEnd with a delta and Qt's macOS phases released the button";
    qInfo().noquote() << QStringLiteral("Navigation gesture state: a deactivated window ended F4, Option and scroll drags; %1 kept the drag")
                             .arg(*panelTakes);
  });
}

// A drag bound to Zoom in the view's scheme (mitcad#1867, GitHub
// mitcad/Mitcad#330): straight up comes closer, straight down goes away,
// sideways alone keeps the zoom, and an upward drag that wobbles sideways
// comes closer at every step. Application events, a frame after each.
void TestDriver::testDragZoom() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("drag zoom requires an idle document"));
    return;
  }
  const NavigationSettings original = window->viewer().navigation();
  const auto bindings = original.scheme == NavigationScheme::Custom ? original.customBindings
                                                                    : navigationBindings(original.scheme);
  const auto zoom = std::find_if(bindings.cbegin(), bindings.cend(), [](const NavigationBinding& binding) {
    return binding.action == NavigationAction::Zoom && !binding.f4 && !navigationInputIsChord(binding.input) &&
           binding.input != NavigationInput::TrackpadScroll && binding.input != NavigationInput::PointerMove &&
           binding.input != NavigationInput::ThreeFingerScroll && navigationBindingAllowed(binding);
  });
  if (zoom == bindings.cend()) {
    fail(m_line, QStringLiteral("drag zoom: the view's navigation binds no drag to Zoom"));
    return;
  }
  const Qt::MouseButton button = zoom->input == NavigationInput::LeftButton     ? Qt::LeftButton
                                 : zoom->input == NavigationInput::MiddleButton ? Qt::MiddleButton
                                                                                : Qt::RightButton;
  const Qt::KeyboardModifiers keys = zoom->modifiers;
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera;
    QPointF at;
    QPointF offset; // the pointer's last place from at
    double last = 0.0; // the view's height after the last step
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->original = original;
  state->view->settleCamera();
  state->camera = state->view->camera();
  const auto mouse = [state, button, keys](QEvent::Type type, const QPointF& offset) {
    if (!state->view) return;
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())),
                      type == QEvent::MouseMove ? Qt::NoButton : button,
                      type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::MouseButtons(button), keys);
    QCoreApplication::sendEvent(state->view, &event);
  };
  // A frame now: OCCT applies the zoom the moves asked for.
  const auto height = [state] {
    state->view->grabFramebuffer();
    return state->view->camera().height;
  };
  struct Drag {
    const char* name;
    int dy;     // per move, logical pixels (down is positive)
    int wobble; // sideways, alternating in sign
    int closer; // 1: every step comes closer, -1: goes away, 0: no change
  };
  static const std::array<Drag, 4> drags{{
      {"straight up", -6, 0, 1},
      {"straight down", 6, 0, -1},
      {"sideways", 0, 30, 0},
      {"up with a sideways wobble", -4, 25, 1},
  }};
  for (const Drag& drag : drags) {
    queue([state, mouse, height] {
      if (!state->view) return;
      NavigationSettings settings = state->original;
      settings.animate = false;
      state->view->setNavigation(settings);
      state->view->setCamera(state->camera);
      state->view->settleCamera();
      state->at = QPointF(state->view->width() * 0.5, state->view->height() * 0.5);
      state->offset = {};
      state->last = height();
      mouse(QEvent::MouseButtonPress, {});
    });
    for (int step = 1; step <= 8; ++step) {
      queue([this, state, mouse, height, drag, step] {
        if (!state->view) return;
        const double x = drag.wobble * (step % 2 == 1 ? 1 : -1);
        state->offset = QPointF(x, drag.dy * step);
        mouse(QEvent::MouseMove, state->offset);
        const double now = height();
        const double change = std::log(now / state->last); // negative: closer
        const bool ok = drag.closer > 0   ? change < -1e-9
                        : drag.closer < 0 ? change > 1e-9
                                          : std::abs(change) <= 1e-9;
        if (!std::isfinite(change) || !ok) {
          fail(m_line, QStringLiteral("drag zoom %1: step %2 changed the view's height from %3 to %4")
                           .arg(QString::fromLatin1(drag.name)).arg(step).arg(state->last).arg(now));
          return;
        }
        state->last = now;
      });
    }
    queue([state, mouse] {
      if (!state->view) return;
      mouse(QEvent::MouseButtonRelease, state->offset);
    });
  }
  QString input = button == Qt::LeftButton ? QStringLiteral("left") : button == Qt::MiddleButton
                                                                        ? QStringLiteral("middle")
                                                                        : QStringLiteral("right");
  if (keys.testFlag(Qt::AltModifier)) input.prepend(QStringLiteral("Alt + "));
  if (keys.testFlag(Qt::ControlModifier)) input.prepend(QStringLiteral("Ctrl + "));
  if (keys.testFlag(Qt::ShiftModifier)) input.prepend(QStringLiteral("Shift + "));
  queue([state, input] {
    if (!state->view) return;
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo().noquote() << QStringLiteral("Drag zoom: straight up came closer, straight down went away, sideways kept "
                                        "the zoom, an upward drag with a sideways wobble came closer at every step "
                                        "(%1)")
                             .arg(input);
  });
}

// Wheel steps with no phase and no pixel deltas, as Linux's xcb platform
// gives a touchpad's two-finger scroll (GitHub mitcad/Mitcad#381), in the
// Trackpad scheme: from a touchpad device they pan, both ways, and with Alt
// a vertical move (its axes swapped, as xcb sends it) orbits vertically;
// from a mouse, a whole and a partial notch zoom. Off xcb the view does not
// look at the device, so there a touchpad's wheel steps keep zooming.
// Application events, a frame after each case.
void TestDriver::testDeviceScroll() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("device scroll requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointer<QPointingDevice> touchpad;
    QPointer<QPointingDevice> mouse;
    gp_Vec verticalPan;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  const QInputDevice::Capabilities caps = QInputDevice::Capability::Position | QInputDevice::Capability::Scroll;
  state->touchpad = new QPointingDevice(QStringLiteral("Test touchpad"), 9381, QInputDevice::DeviceType::TouchPad,
                                        QPointingDevice::PointerType::Finger, caps, 2, 0, QString(),
                                        QPointingDeviceUniqueId(), window);
  state->mouse = new QPointingDevice(QStringLiteral("Test mouse"), 9382, QInputDevice::DeviceType::Mouse,
                                     QPointingDevice::PointerType::Generic, caps, 1, 3, QString(),
                                     QPointingDeviceUniqueId(), window);
  constexpr double kQuarterTurn = 1.57079632679489661923; // pi / 2
  const bool xcb = QGuiApplication::platformName() == QLatin1String("xcb");
  const auto use = [state] {
    NavigationSettings settings = state->original;
    settings.scheme = NavigationScheme::Trackpad;
    settings.animate = false;
    settings.zoomToCursor = false;
    settings.orbitStyle = OrbitStyle::Turntable; // a vertical orbit alone changes the elevation
    settings.reverseZoom = false;
    settings.reversePanHorizontal = false;
    settings.reversePanVertical = false;
    settings.reverseScrollOrbit = false;
    settings.orbitSpeed = 1.0;
    settings.panSpeed = 1.0;
    settings.zoomSpeed = 1.0;
    settings.trackpadSpeed = 1.0;
    state->view->setNavigation(settings); // ends the last case's scroll drag
    CameraState camera = state->camera;
    camera.eye = gp_Pnt(200, -300, 200);
    camera.target = gp_Pnt(0, 0, 0);
    camera.up = gp_Dir(0, 0, 1);
    camera.height = 200;
    state->view->setCamera(camera);
    state->view->settleCamera();
    state->before = state->view->camera();
  };
  // Two wheel steps of a device, then a frame: OCCT applies them now.
  const auto wheel = [state](const QPointingDevice* device, QPoint angle, Qt::KeyboardModifiers modifiers) {
    const QPointF at(state->view->width() * 0.5, state->view->height() * 0.5);
    for (int i = 0; i < 2; ++i) {
      QWheelEvent event(at, QPointF(state->view->mapToGlobal(at.toPoint())), QPoint(), angle, Qt::NoButton,
                        modifiers, Qt::NoScrollPhase, false, Qt::MouseEventNotSynthesized, device);
      QCoreApplication::sendEvent(state->view, &event);
    }
    state->view->grabFramebuffer();
    state->view->settleCamera();
  };
  const auto zoomed = [state] {
    const CameraState after = state->view->camera();
    return std::abs(std::log(after.height / state->before.height)) > 1e-4 &&
           state->before.target.Distance(after.target) < 1e-6;
  };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };
  if (!xcb) {
    queue([state, use, wheel, zoomed, check] {
      if (!state->view || !state->touchpad) return;
      use();
      wheel(state->touchpad, QPoint(0, 120), Qt::NoModifier);
      if (!check(zoomed(), QStringLiteral("off xcb, a touchpad's wheel steps did not zoom"))) return;
      qInfo().noquote() << QStringLiteral("Device scroll: on %1 a touchpad's wheel steps zoom as before")
                               .arg(QGuiApplication::platformName());
    });
  } else {
    // A vertical and a horizontal two-finger move pan, without zooming.
    for (const bool vertical : {true, false}) {
      queue([state, use, wheel, check, vertical] {
        if (!state->view || !state->touchpad) return;
        use();
        wheel(state->touchpad, vertical ? QPoint(0, 120) : QPoint(120, 0), Qt::NoModifier);
        const CameraState after = state->view->camera();
        const gp_Vec moved(state->before.target, after.target);
        const QString which = vertical ? QStringLiteral("vertical") : QStringLiteral("horizontal");
        if (!check(moved.Magnitude() > 1e-3 && std::abs(std::log(after.height / state->before.height)) < 1e-6,
                   QStringLiteral("a touchpad's %1 wheel steps did not pan (moved %2 mm, height %3 to %4)")
                       .arg(which).arg(moved.Magnitude()).arg(state->before.height).arg(after.height))) {
          return;
        }
        if (vertical) {
          state->verticalPan = moved;
          return;
        }
        if (state->verticalPan.Magnitude() <= 1e-3) return; // its own failure was reported
        const double angle = state->verticalPan.Angle(moved);
        check(angle > kQuarterTurn / 2 && angle < 3 * kQuarterTurn / 2,
              QStringLiteral("a touchpad's horizontal pan went the vertical pan's way (%1 rad apart)").arg(angle));
      });
    }
    // Alt + a vertical two-finger move: xcb swaps the axes, so it arrives
    // as a horizontal step; the view undoes that and orbits vertically.
    queue([state, use, wheel, check] {
      if (!state->view || !state->touchpad) return;
      use();
      wheel(state->touchpad, QPoint(120, 0), Qt::AltModifier);
      const CameraState after = state->view->camera();
      const gp_Vec from(state->before.eye, state->before.target);
      const gp_Vec to(after.eye, after.target);
      const double elevation = std::asin(to.Normalized().Z()) - std::asin(from.Normalized().Z());
      const double azimuth = std::remainder(std::atan2(to.Y(), to.X()) - std::atan2(from.Y(), from.X()), 4 * kQuarterTurn);
      check(std::abs(elevation) > 1e-3 && std::abs(elevation) > 3 * std::abs(azimuth),
            QStringLiteral("Alt + a touchpad's vertical move did not orbit vertically (elevation %1, azimuth %2 rad)")
                .arg(elevation).arg(azimuth));
    });
  }
  // A mouse wheel zooms, a whole notch and a partial one (a high-resolution
  // or free-spinning wheel).
  for (const int notch : {120, 40}) {
    queue([state, use, wheel, zoomed, check, notch] {
      if (!state->view || !state->mouse) return;
      use();
      wheel(state->mouse, QPoint(0, notch), Qt::NoModifier);
      check(zoomed(), QStringLiteral("a mouse wheel's %1 step did not zoom").arg(notch));
    });
  }
  queue([state, xcb] {
    if (state->view) {
      state->view->setNavigation(state->original);
      state->view->setCamera(state->camera);
      state->view->settleCamera();
    }
    delete state->touchpad.data();
    delete state->mouse.data();
    if (xcb) {
      qInfo() << "Device scroll: a touchpad's wheel steps panned both ways and Alt orbited vertically";
    }
    qInfo() << "Device scroll: a mouse wheel's whole and partial notches zoomed";
  });
}

// The pointer move gesture (mitcad#2784, GitHub mitcad/Mitcad#737) through
// application events, a frame after each step, on the demo block: in the
// Move without a click scheme Shift + a move pans, Alt orbits, Ctrl + Shift
// zooms (up closer, down away, sideways not at all), each from where it
// began, without a jump as it starts or ends; a key released, other keys, a
// press (Shift + click is still a click) and a scroll end it; plain moves
// and the other schemes leave the camera; an Alt drag and a two-finger
// scroll still navigate in the scheme. Physical input is the checklist's.
//
// `mode` sketch-tool (mitcad#4771, GitHub mitcad/Mitcad#1539): a 2D sketch
// tool runs (the script started it, and may have clicked its first point):
// with Pause alignment hints with at Alt or Shift no gesture starts; at Alt,
// Shift pans and Ctrl + Shift zooms, also with the tool's value field
// taking the keyboard, while Alt pauses the hints and moves nothing; at
// Shift, Alt orbits and Shift moves nothing. The tool stays, the setting
// and the camera are put back.
void TestDriver::testPointerMoveNavigation(const QString& mode) {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!mode.isEmpty() && mode != QLatin1String("sketch-tool")) {
    fail(m_line, QStringLiteral("expect-pointer-move-navigation takes no argument or sketch-tool"));
    return;
  }
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("pointer move navigation requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    QPointer<QWidget> host; // the view's window, made the active one
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointF at;
    int clicks = 0; // picks the view reported as clicks
    QMetaObject::Connection picked;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->host = GlassCard::hostWindow(state->view);
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  const std::weak_ptr<State> weak = state;
  state->picked = QObject::connect(state->view.data(), &OcctViewer::picked, state->view.data(),
                                   [weak](const Selection&, Qt::KeyboardModifiers, bool windowPick) {
    const auto alive = weak.lock();
    if (alive && !windowPick) {
      ++alive->clicks;
    }
  });
  const auto use = [state](NavigationScheme scheme) {
    auto settings = state->original;
    settings.scheme = scheme;
    settings.animate = false;
    state->view->setNavigation(settings);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    // The gesture needs the view's window active and the keyboard out of
    // a text field (OcctViewer::pointerMoveAllowed): Qt's own activation,
    // where the session activates nothing.
    QT_WARNING_PUSH
    QT_WARNING_DISABLE_DEPRECATED
    QApplication::setActiveWindow(state->host.data());
    QT_WARNING_POP
    state->view->setFocus(Qt::OtherFocusReason);
    state->at = QPointF(state->view->width() * 0.48, state->view->height() * 0.50);
    state->before = state->view->camera();
    state->clicks = 0;
  };
  const auto mouse = [state](QEvent::Type type, QPointF offset, Qt::MouseButtons buttons,
                             Qt::KeyboardModifiers modifiers) {
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())),
                      type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton, buttons, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto moveTo = [mouse](QPointF offset, Qt::KeyboardModifiers modifiers) {
    mouse(QEvent::MouseMove, offset, Qt::NoButton, modifiers);
  };
  const auto key = [state](QEvent::Type type, int code, Qt::KeyboardModifiers modifiers) {
    QKeyEvent event(type, code, modifiers);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto frame = [state] { state->view->grabFramebuffer(); };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 &&
           a.up.Angle(b.up) < 1e-9 && std::abs(a.height - b.height) < 1e-6;
  };
  const auto turned = [](const CameraState& a, const CameraState& b) {
    return gp_Vec(a.eye, a.target).Angle(gp_Vec(b.eye, b.target)) > 1e-4;
  };
  const auto held = [state](Aspect_VKeyMouse buttons) { return state->view->PressedMouseButtons() == buttons; };
  const auto gesture = [state] { return state->view->pointerMoveAction(); };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };
  const Qt::KeyboardModifiers zoomKeys = Qt::ControlModifier | Qt::ShiftModifier; // Command + Shift on macOS

  if (mode == QLatin1String("sketch-tool")) {
    // Pause alignment hints with (mitcad#4771) while a 2D sketch tool runs.
    struct Moved {
      NavigationAction action = NavigationAction::None; // the gesture the keys started
      bool moved = false;
      bool turned = false;
    };
    // Three moves with `keys`, then one without, which ends a gesture.
    const auto moveWith = [state, moveTo, frame, sameCamera, turned, gesture](Qt::KeyboardModifiers keys) {
      const CameraState before = state->view->camera();
      moveTo({}, keys);
      moveTo({30, 15}, keys);
      Moved result;
      result.action = gesture();
      moveTo({60, 30}, keys);
      frame();
      const CameraState after = state->view->camera();
      result.moved = !sameCamera(before, after);
      result.turned = turned(before, after);
      moveTo({60, 30}, Qt::NoModifier);
      frame();
      return result;
    };
    const auto keysName = [zoomKeys](Qt::KeyboardModifiers keys) {
      return keys == zoomKeys ? QStringLiteral("Ctrl + Shift")
             : keys == Qt::KeyboardModifiers(Qt::AltModifier) ? QStringLiteral("Alt")
                                                               : QStringLiteral("Shift");
    };
    const auto pauses = [](Qt::KeyboardModifier key) { return sketch::pausesAlignmentHints(key); };
    const auto originalKey = std::make_shared<sketch::HintPauseKey>(sketch::hintPauseKey());
    // Alt or Shift, the default: both keys pause the hints and no gesture
    // starts, as before the setting.
    queue([state, use, moveWith, keysName, pauses, held, check, zoomKeys] {
      if (!check(state->view->sketchHintKeyNavigation(),
                 QStringLiteral("expect-pointer-move-navigation sketch-tool needs a 2D sketch tool running"))) {
        return;
      }
      sketch::saveHintPauseKey(sketch::HintPauseKey::AltOrShift);
      use(NavigationScheme::PointerMove);
      if (!check(pauses(Qt::AltModifier) && pauses(Qt::ShiftModifier),
                 QStringLiteral("with Alt or Shift chosen, Alt and Shift did not both pause the alignment hints"))) {
        return;
      }
      for (const Qt::KeyboardModifiers keys : {Qt::KeyboardModifiers(Qt::ShiftModifier),
                                               Qt::KeyboardModifiers(Qt::AltModifier), zoomKeys}) {
        const Moved moved = moveWith(keys);
        if (!check(moved.action == NavigationAction::None && !moved.moved && held(Aspect_VKeyMouse_NONE),
                   QStringLiteral("with Alt or Shift chosen, %1 + pointer move moved the view while a sketch tool "
                                  "ran").arg(keysName(keys)))) {
          return;
        }
      }
    });
    // Alt: Shift pans and Ctrl + Shift zooms, also with the tool's value
    // field taking the keyboard (the Line tool's after its first point);
    // Alt pauses the hints and moves nothing.
    auto fieldFocused = std::make_shared<bool>(false);
    queue([state, use, moveWith, pauses, held, check, zoomKeys, fieldFocused] {
      sketch::saveHintPauseKey(sketch::HintPauseKey::Alt);
      use(NavigationScheme::PointerMove);
      for (QLineEdit* field : state->view->findChildren<QLineEdit*>()) {
        if (field->isVisible() && field->isEnabled()) {
          field->setFocus(Qt::OtherFocusReason);
          *fieldFocused = QApplication::focusWidget() == field;
          break;
        }
      }
      const QString focused = *fieldFocused ? QStringLiteral(" (its value field taking the keyboard)") : QString();
      if (!check(pauses(Qt::AltModifier) && !pauses(Qt::ShiftModifier),
                 QStringLiteral("with Alt chosen, Shift paused the alignment hints or Alt did not"))) {
        return;
      }
      const Moved panned = moveWith(Qt::ShiftModifier);
      if (!check(panned.action == NavigationAction::Pan && panned.moved && !panned.turned &&
                     held(Aspect_VKeyMouse_NONE),
                 QStringLiteral("with Alt chosen, Shift + pointer move did not pan while a sketch tool ran%1: "
                                "gesture %2").arg(focused).arg(static_cast<int>(panned.action)))) {
        return;
      }
      const Moved paused = moveWith(Qt::AltModifier);
      if (!check(paused.action == NavigationAction::None && !paused.moved,
                 QStringLiteral("with Alt chosen, Alt + pointer move moved the view while a sketch tool ran"))) {
        return;
      }
      const Moved zoomed = moveWith(zoomKeys);
      if (!check(zoomed.action == NavigationAction::Zoom && zoomed.moved,
                 QStringLiteral("with Alt chosen, Ctrl + Shift + pointer move did not zoom while a sketch tool "
                                "ran%1").arg(focused))) {
        return;
      }
      check(state->view->sketchHintKeyNavigation(), QStringLiteral("the sketch tool ended during the gestures"));
    });
    // Shift: Alt orbits, Shift pauses the hints and moves nothing.
    queue([state, use, moveWith, pauses, held, check] {
      sketch::saveHintPauseKey(sketch::HintPauseKey::Shift);
      use(NavigationScheme::PointerMove);
      if (!check(!pauses(Qt::AltModifier) && pauses(Qt::ShiftModifier),
                 QStringLiteral("with Shift chosen, Alt paused the alignment hints or Shift did not"))) {
        return;
      }
      const Moved orbited = moveWith(Qt::AltModifier);
      if (!check(orbited.action == NavigationAction::Orbit && orbited.turned && held(Aspect_VKeyMouse_NONE),
                 QStringLiteral("with Shift chosen, Alt + pointer move did not orbit while a sketch tool ran: "
                                "gesture %1").arg(static_cast<int>(orbited.action)))) {
        return;
      }
      const Moved paused = moveWith(Qt::ShiftModifier);
      if (!check(paused.action == NavigationAction::None && !paused.moved,
                 QStringLiteral("with Shift chosen, Shift + pointer move moved the view while a sketch tool ran"))) {
        return;
      }
      check(state->view->sketchHintKeyNavigation(), QStringLiteral("the sketch tool ended during the gestures"));
    });
    queue([state, originalKey, fieldFocused] {
      QObject::disconnect(state->picked);
      sketch::saveHintPauseKey(*originalKey);
      state->view->setNavigation(state->original);
      state->view->setCamera(state->camera);
      state->view->settleCamera();
      qInfo().noquote() << QStringLiteral("Pointer move navigation in a sketch tool: Alt or Shift moved nothing; "
                                          "Alt chosen: Shift panned%1, Ctrl + Shift zoomed, Alt paused the hints; "
                                          "Shift chosen: Alt orbited, Shift paused the hints")
                               .arg(*fieldFocused ? QStringLiteral(" with the value field focused") : QString());
    });
    return;
  }

  // The other schemes bind no pointer move: every move is the hover.
  for (const auto scheme : {NavigationScheme::MiddlePan, NavigationScheme::Trackpad}) {
    queue([state, use, moveTo, frame, sameCamera, held, gesture, check, zoomKeys, scheme] {
      use(scheme);
      for (const Qt::KeyboardModifiers keys : {Qt::KeyboardModifiers(Qt::ShiftModifier),
                                               Qt::KeyboardModifiers(Qt::AltModifier), zoomKeys}) {
        moveTo({}, keys);
        moveTo({40, 20}, keys);
        moveTo({40, -20}, keys);
      }
      frame();
      check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE) &&
                gesture() == NavigationAction::None,
            QStringLiteral("a pointer move with keys moved the view in a scheme without pointer moves (scheme %1)")
                .arg(static_cast<int>(scheme)));
    });
  }
  // Plain moves hover; Shift + move pans from where it began.
  queue([state, use, moveTo, key, frame, sameCamera, turned, held, gesture, check] {
    use(NavigationScheme::PointerMove);
    moveTo({}, Qt::NoModifier);
    moveTo({40, 20}, Qt::NoModifier);
    frame();
    if (!check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE) &&
                   gesture() == NavigationAction::None,
               QStringLiteral("a pointer move without keys moved the view"))) {
      return;
    }
    key(QEvent::KeyPress, Qt::Key_Shift, Qt::ShiftModifier);
    moveTo({40, 20}, Qt::ShiftModifier);
    frame();
    if (!check(gesture() == NavigationAction::Pan && held(Aspect_VKeyMouse_LeftButton) &&
                   sameCamera(state->before, state->view->camera()),
               QStringLiteral("Shift + pointer move did not start a pan where the pointer was: gesture %1, "
                              "buttons %2").arg(static_cast<int>(gesture()))
                   .arg(static_cast<int>(state->view->PressedMouseButtons())))) {
      return;
    }
    moveTo({80, 40}, Qt::ShiftModifier);
    frame();
    const CameraState panned = state->view->camera();
    if (!check(!sameCamera(state->before, panned) && !turned(state->before, panned) &&
                   std::abs(panned.height - state->before.height) < 1e-6 * state->before.height,
               QStringLiteral("Shift + pointer move did not pan the view"))) {
      return;
    }
    state->before = panned;
    key(QEvent::KeyRelease, Qt::Key_Shift, Qt::NoModifier);
    frame();
    if (!check(gesture() == NavigationAction::None && held(Aspect_VKeyMouse_NONE) &&
                   sameCamera(state->before, state->view->camera()),
               QStringLiteral("releasing Shift did not end the pan where it was"))) {
      return;
    }
    moveTo({120, 60}, Qt::NoModifier);
    frame();
    check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE) &&
              gesture() == NavigationAction::None,
          QStringLiteral("a pointer move without keys after the pan moved the view"));
  });
  // Alt + move orbits; other keys end it where it got to and begin their
  // own gesture there: Ctrl + Shift zooms, up closer, sideways not at all,
  // down away.
  queue([state, use, moveTo, key, frame, sameCamera, turned, held, gesture, check, zoomKeys] {
    use(NavigationScheme::PointerMove);
    key(QEvent::KeyPress, Qt::Key_Alt, Qt::AltModifier);
    moveTo({}, Qt::AltModifier);
    frame();
    if (!check(gesture() == NavigationAction::Orbit && sameCamera(state->before, state->view->camera()),
               QStringLiteral("Alt + pointer move did not start an orbit where the pointer was"))) {
      return;
    }
    moveTo({30, 15}, Qt::AltModifier);
    moveTo({60, 30}, Qt::AltModifier);
    frame();
    if (!check(turned(state->before, state->view->camera()), QStringLiteral("Alt + pointer move did not orbit"))) {
      return;
    }
    state->before = state->view->camera();
    key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
    moveTo({60, 30}, zoomKeys);
    frame();
    if (!check(gesture() == NavigationAction::Zoom && held(Aspect_VKeyMouse_LeftButton) &&
                   sameCamera(state->before, state->view->camera()),
               QStringLiteral("Ctrl + Shift after the orbit did not start a zoom where the orbit ended: gesture %1")
                   .arg(static_cast<int>(gesture())))) {
      return;
    }
    moveTo({60, 0}, zoomKeys);
    frame();
    const CameraState closer = state->view->camera();
    if (!check(closer.height < state->before.height * 0.999,
               QStringLiteral("Ctrl + Shift + pointer move up did not zoom in: height %1 to %2")
                   .arg(state->before.height).arg(closer.height))) {
      return;
    }
    moveTo({100, 0}, zoomKeys);
    frame();
    const CameraState sideways = state->view->camera();
    if (!check(std::abs(sideways.height - closer.height) < 1e-6 * closer.height,
               QStringLiteral("Ctrl + Shift + pointer move sideways changed the zoom: height %1 to %2")
                   .arg(closer.height).arg(sideways.height))) {
      return;
    }
    moveTo({100, 30}, zoomKeys);
    frame();
    const CameraState farther = state->view->camera();
    if (!check(farther.height > sideways.height * 1.001,
               QStringLiteral("Ctrl + Shift + pointer move down did not zoom out: height %1 to %2")
                   .arg(sideways.height).arg(farther.height))) {
      return;
    }
    moveTo({100, 30}, Qt::NoModifier);
    frame();
    check(gesture() == NavigationAction::None && held(Aspect_VKeyMouse_NONE) &&
              sameCamera(farther, state->view->camera()),
          QStringLiteral("a move without keys did not end the zoom where it was"));
  });
  // A press ends the gesture: Shift + click is still a click, an Alt drag
  // still orbits and picks nothing.
  queue([state, use, mouse, moveTo, key, frame, sameCamera, turned, held, gesture, check] {
    use(NavigationScheme::PointerMove);
    key(QEvent::KeyPress, Qt::Key_Shift, Qt::ShiftModifier);
    moveTo({}, Qt::ShiftModifier);
    frame();
    mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::ShiftModifier);
    if (!check(gesture() == NavigationAction::None, QStringLiteral("a press did not end the Shift pan"))) {
      return;
    }
    mouse(QEvent::MouseButtonRelease, {}, Qt::NoButton, Qt::ShiftModifier);
    key(QEvent::KeyRelease, Qt::Key_Shift, Qt::NoModifier);
    frame();
    if (!check(state->clicks == 1 && held(Aspect_VKeyMouse_NONE) && sameCamera(state->before, state->view->camera()),
               QStringLiteral("Shift + click after a Shift pan was not a click: %1 clicks, buttons %2")
                   .arg(state->clicks).arg(static_cast<int>(state->view->PressedMouseButtons())))) {
      return;
    }
    key(QEvent::KeyPress, Qt::Key_Alt, Qt::AltModifier);
    moveTo({}, Qt::AltModifier);
    mouse(QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::AltModifier);
    mouse(QEvent::MouseMove, {30, 15}, Qt::LeftButton, Qt::AltModifier);
    frame();
    const bool orbited = turned(state->before, state->view->camera());
    mouse(QEvent::MouseButtonRelease, {30, 15}, Qt::NoButton, Qt::AltModifier);
    key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
    frame();
    check(orbited && state->clicks == 1 && held(Aspect_VKeyMouse_NONE) && gesture() == NavigationAction::None,
          QStringLiteral("an Alt drag after an Alt pointer move did not orbit without a pick: %1 clicks")
              .arg(state->clicks));
  });
  // A two-finger scroll ends the gesture and pans, as in the Trackpad scheme.
  queue([state, use, moveTo, key, frame, sameCamera, held, gesture, check] {
    use(NavigationScheme::PointerMove);
    key(QEvent::KeyPress, Qt::Key_Alt, Qt::AltModifier);
    moveTo({}, Qt::AltModifier);
    const bool orbiting = gesture() == NavigationAction::Orbit;
    const auto scroll = [state](Qt::ScrollPhase phase, QPoint delta) {
      QWheelEvent event(state->at, QPointF(state->view->mapToGlobal(state->at.toPoint())), delta, {}, Qt::NoButton,
                        Qt::NoModifier, phase, false);
      QCoreApplication::sendEvent(state->view, &event);
    };
    scroll(Qt::ScrollBegin, {});
    scroll(Qt::ScrollUpdate, {18, 9});
    frame();
    const bool scrolling = orbiting && gesture() == NavigationAction::None && held(Aspect_VKeyMouse_LeftButton);
    scroll(Qt::ScrollEnd, {});
    key(QEvent::KeyRelease, Qt::Key_Alt, Qt::NoModifier);
    frame();
    check(scrolling && held(Aspect_VKeyMouse_NONE) && !sameCamera(state->before, state->view->camera()),
          QStringLiteral("a two-finger scroll after an Alt pointer move did not pan"));
  });
  // The menus and Alt (mitcad#2985, GitHub mitcad/Mitcad#991): Alt pressed
  // and released alone opens the window's menus (Windows and Linux: the ☰
  // menu of the top bar, MenuBarReveal's opener; macOS has the system's
  // menu bar), Alt+F opens File, but an Alt the view's pointer move gesture
  // used opens none as it is released: after an orbit of the preset, after
  // a pan of a Custom Alt row, and after the pointer left the view before
  // the release. Each check is a step of its own, after the opener's call.
  const bool altMenus = MenuBarReveal::instance().keepsHidden(window->menuBar());
  const auto openMenu = [] { return qobject_cast<QMenu*>(QApplication::activePopupWidget()); };
  const auto closeMenus = [] {
    for (int i = 0; i < 8 && QApplication::activePopupWidget() != nullptr; ++i) {
      QApplication::activePopupWidget()->close();
    }
  };
  const auto noMenu = [openMenu, closeMenus, check](const QString& after) {
    const QMenu* menu = openMenu();
    const QString title = menu != nullptr ? menu->title().remove(QLatin1Char('&')) : QString();
    closeMenus();
    return check(menu == nullptr, QStringLiteral("releasing Alt after %1 opened a menu ('%2')").arg(after, title));
  };
  // Alt as the platforms deliver it: QKeyEvent::modifiers() flips a
  // modifier key's own modifier (they report the state before the key), so
  // a press made without Alt reads as Alt held and a release made with it
  // as none. (A press made with Alt read as no modifier: the menu filter
  // never took it for Alt alone.)
  const auto alt = [key](bool down) {
    key(down ? QEvent::KeyPress : QEvent::KeyRelease, Qt::Key_Alt, down ? Qt::NoModifier : Qt::AltModifier);
  };
  // What the menu side saw of the tap, for a failure's message.
  auto tapSeen = std::make_shared<QString>();
  queue([use, alt, closeMenus, tapSeen, window] {
    use(NavigationScheme::PointerMove);
    closeMenus();
    const MenuBarReveal& reveal = MenuBarReveal::instance();
    alt(true);
    const bool armed = reveal.altPressedAlone();
    const QWidget* active = QApplication::activeWindow();
    const QWidget* barWindow = window->menuBar()->window();
    const auto name = [](const QObject* object) {
      return object == nullptr ? QStringLiteral("none")
                               : QString::fromLatin1(object->metaObject()->className()) + QLatin1Char(' ') +
                                     object->objectName();
    };
    *tapSeen = QStringLiteral("Alt alone after the press %1; active window %2; the menu bar's window %3; "
                              "focus window %4; the bar kept hidden %5")
                   .arg(armed ? QStringLiteral("yes") : QStringLiteral("no"), name(active), name(barWindow),
                        name(QGuiApplication::focusWindow()),
                        reveal.keepsHidden(window->menuBar()) ? QStringLiteral("yes") : QStringLiteral("no"));
    alt(false);
  });
  // A turn of the event loop between Alt's release and the look at the
  // menus (mitcad#5991): the opener opens them in a 0 ms timer after the
  // release (MenuBarReveal), and on a loaded machine, where the tap's own
  // step outlasted the driver's interval, the driver's next step came
  // before that timer and saw no menu. After this empty step the timer,
  // already due, fires before the driver's timer started again.
  queue([] {});
  queue([state, sameCamera, held, gesture, check, altMenus, openMenu, closeMenus, tapSeen] {
    const bool opened = openMenu() != nullptr;
    closeMenus();
    if (!check(opened == altMenus,
               (altMenus ? QStringLiteral("Alt pressed and released alone opened no menu (%1)")
                         : QStringLiteral("Alt pressed and released alone opened a menu (%1)"))
                   .arg(*tapSeen))) {
      return;
    }
    check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE) &&
              gesture() == NavigationAction::None,
          QStringLiteral("Alt pressed and released alone moved the view"));
  });
  // Alt+F: the shortcut override the platform sends before the press (as
  // TestDriver::sendKey sends it), which gives the opener File; the
  // mnemonic's key is swallowed up to its release.
  queue([use, key, alt, closeMenus, altMenus] {
    if (!altMenus) {
      return;
    }
    use(NavigationScheme::PointerMove);
    closeMenus();
    alt(true);
    key(QEvent::ShortcutOverride, Qt::Key_F, Qt::AltModifier);
    key(QEvent::KeyRelease, Qt::Key_F, Qt::AltModifier);
    alt(false);
  });
  queue([] {}); // The opener's timer first, as after Alt alone.
  queue([check, altMenus, openMenu, closeMenus] {
    if (!altMenus) {
      return;
    }
    const QMenu* menu = openMenu();
    const QString title = menu != nullptr ? menu->title().remove(QLatin1Char('&')) : QString();
    closeMenus();
    check(title == QLatin1String("File"), QStringLiteral("Alt+F did not open File: '%1'").arg(title));
  });
  // The preset's Alt orbit, Alt released over the view.
  queue([state, use, moveTo, alt, frame, turned, check, closeMenus, altMenus] {
    use(NavigationScheme::PointerMove);
    closeMenus();
    alt(true);
    if (!check(!altMenus || MenuBarReveal::instance().altPressedAlone(),
               QStringLiteral("Alt pressed alone did not count as Alt alone"))) {
      return;
    }
    moveTo({}, Qt::AltModifier);
    moveTo({30, 15}, Qt::AltModifier);
    moveTo({60, 30}, Qt::AltModifier);
    frame();
    if (!check(turned(state->before, state->view->camera()), QStringLiteral("Alt + pointer move did not orbit")) ||
        !check(!MenuBarReveal::instance().altPressedAlone(),
               QStringLiteral("the Alt of an Alt + pointer move orbit still counts as Alt alone"))) {
      return;
    }
    alt(false);
  });
  queue([] {}); // A menu opened by mistake has opened by the look.
  queue([held, gesture, check, noMenu] {
    if (noMenu(QStringLiteral("an Alt pointer move orbit"))) {
      check(held(Aspect_VKeyMouse_NONE) && gesture() == NavigationAction::None,
            QStringLiteral("releasing Alt did not end the orbit"));
    }
  });
  // The orbit ended by the pointer leaving the view, Alt released after.
  queue([state, use, moveTo, alt, frame, turned, gesture, check, closeMenus] {
    use(NavigationScheme::PointerMove);
    closeMenus();
    alt(true);
    moveTo({}, Qt::AltModifier);
    moveTo({30, 15}, Qt::AltModifier);
    frame();
    QEvent leave(QEvent::Leave);
    QCoreApplication::sendEvent(state->view, &leave);
    frame();
    if (!check(turned(state->before, state->view->camera()) && gesture() == NavigationAction::None,
               QStringLiteral("the pointer leaving the view did not end the Alt orbit where it was")) ||
        !check(!MenuBarReveal::instance().altPressedAlone(),
               QStringLiteral("the Alt of an orbit ended out of the view still counts as Alt alone"))) {
      return;
    }
    alt(false);
  });
  queue([] {});
  queue([noMenu] { noMenu(QStringLiteral("an Alt orbit that ended as the pointer left the view")); });
  // A Custom scheme whose Alt + Pointer move row pans.
  queue([state, moveTo, alt, frame, sameCamera, turned, gesture, check, closeMenus] {
    auto settings = state->original;
    settings.scheme = NavigationScheme::Custom;
    settings.animate = false;
    settings.customBindings = navigationBindings(NavigationScheme::PointerMove);
    bool bound = false;
    for (auto& row : settings.customBindings) {
      if (row.input == NavigationInput::PointerMove && row.modifiers == Qt::AltModifier && !row.f4) {
        row.action = NavigationAction::Pan;
        bound = true;
      }
    }
    if (!check(bound, QStringLiteral("the Custom bindings have no Alt + Pointer move row"))) {
      return;
    }
    state->view->setNavigation(settings);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->view->setFocus(Qt::OtherFocusReason);
    state->before = state->view->camera();
    closeMenus();
    alt(true);
    moveTo({}, Qt::AltModifier);
    const bool panning = gesture() == NavigationAction::Pan;
    moveTo({40, 20}, Qt::AltModifier);
    frame();
    const CameraState panned = state->view->camera();
    if (!check(panning && !sameCamera(state->before, panned) && !turned(state->before, panned),
               QStringLiteral("a Custom Alt + Pointer move row bound to Pan did not pan")) ||
        !check(!MenuBarReveal::instance().altPressedAlone(),
               QStringLiteral("the Alt of a Custom Alt pointer move pan still counts as Alt alone"))) {
      return;
    }
    alt(false);
  });
  queue([] {});
  queue([noMenu] { noMenu(QStringLiteral("a Custom Alt pointer move pan")); });
  queue([state] {
    QObject::disconnect(state->picked);
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo() << "Pointer move navigation: Shift panned, Alt orbited, Ctrl + Shift zoomed up and down, without a jump; "
               "keys, a press and a scroll ended it, plain moves and other schemes left the camera";
    qInfo() << "Pointer move navigation: Alt released after an Alt gesture opened no menu (over the view, out of it, "
               "Custom); Alt alone and Alt+F opened theirs where Alt opens the menus";
  });
}

// expect-middle-right-navigation zoom|pan: the middle and the right button
// together (mitcad#3138) in the view's navigation, which the script set to
// a named preset that binds them (view-navigation ca or fc): a middle drag
// pans; both held and dragged orbit; with the middle held, a still right
// tap and then a drag up comes closer and down goes away (`zoom`, ca) or
// pans as any middle drag (`pan`, fc); a right button pressed while the
// middle one was held opens no context menu as it goes up, also when the
// middle one went up first. Application events, a frame after each move;
// the camera is put back at the end.
void TestDriver::testMiddleRightNavigation(const QString& afterTap) {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy() ||
      (afterTap != QLatin1String("zoom") && afterTap != QLatin1String("pan"))) {
    fail(m_line, QStringLiteral("expect-middle-right-navigation zoom|pan requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    CameraState camera; // as the step began
    CameraState before; // as the gesture checked began
    QPointF at;
    int menus = 0; // context menus the view asked for
    QMetaObject::Connection menu;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->camera = state->view->camera();
  const std::weak_ptr<State> weak = state;
  // MainWindow opens the menu later (a queued connection); the count is
  // taken as the view asks.
  state->menu = QObject::connect(state->view.data(), &OcctViewer::contextMenuRequested, state->view.data(),
                                 [weak](const QPoint&, const SelectionItem&) {
                                   if (const auto alive = weak.lock()) ++alive->menus;
                                 });
  const auto check = [this](bool value, const QString& why) {
    if (!value) fail(m_line, why);
    return value;
  };
  const auto mouse = [state](QEvent::Type type, Qt::MouseButton button, Qt::MouseButtons buttons, QPointF offset) {
    if (!state->view) return;
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())), button, buttons,
                      Qt::NoModifier);
    QCoreApplication::sendEvent(state->view, &event);
    state->view->grabFramebuffer(); // a frame: OCCT applies what the move asked for
  };
  const auto both = Qt::MouseButtons(Qt::MiddleButton | Qt::RightButton);
  const auto direction = [](const CameraState& camera) { return gp_Vec(camera.eye, camera.target); };
  const auto start = [state] {
    if (!state->view) return false;
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->at = QPointF(state->view->width() * 0.5, state->view->height() * 0.5);
    state->before = state->view->camera();
    state->menus = 0;
    return true;
  };
  // A menu that opened anyway is closed, so that the step goes on to fail.
  const auto noMenu = [state, check](const QString& after) {
    for (int i = 0; i < 8 && QApplication::activePopupWidget() != nullptr; ++i) {
      QApplication::activePopupWidget()->close();
    }
    return check(state->menus == 0, QStringLiteral("%1 opened the context menu").arg(after));
  };
  // A middle drag pans: the target moves, the direction stays.
  queue([state, start, mouse, check, direction] {
    if (!start()) return;
    mouse(QEvent::MouseButtonPress, Qt::MiddleButton, Qt::MiddleButton, {});
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::MiddleButton, {20, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::MiddleButton, {40, 10});
    mouse(QEvent::MouseButtonRelease, Qt::MiddleButton, Qt::NoButton, {40, 10});
    state->view->settleCamera();
    const CameraState after = state->view->camera();
    check(after.target.Distance(state->before.target) > 1e-6 &&
              direction(after).Angle(direction(state->before)) < 1e-6,
          QStringLiteral("a middle drag did not pan"));
  });
  // Both held and dragged orbit; the right release opens no menu.
  queue([state, start, mouse, check, direction, both] {
    if (!start()) return;
    mouse(QEvent::MouseButtonPress, Qt::MiddleButton, Qt::MiddleButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {20, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {40, 0});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::MiddleButton, {40, 0});
    mouse(QEvent::MouseButtonRelease, Qt::MiddleButton, Qt::NoButton, {40, 0});
    state->view->settleCamera();
    check(direction(state->view->camera()).Angle(direction(state->before)) > 1e-3,
          QStringLiteral("a drag with the middle and the right button did not orbit"));
  });
  queue([noMenu] { noMenu(QStringLiteral("the right release of a middle + right orbit")); });
  // With the middle held, a still right tap, then drags up and down.
  for (const int dy : {-8, 8}) {
    queue([state, start, mouse, check, direction, both, afterTap, dy] {
      if (!start()) return;
      mouse(QEvent::MouseButtonPress, Qt::MiddleButton, Qt::MiddleButton, {});
      mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
      mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::MiddleButton, {});
      double last = state->view->camera().height;
      for (int step = 1; step <= 5; ++step) {
        mouse(QEvent::MouseMove, Qt::NoButton, Qt::MiddleButton, {0, double(dy * step)});
        const CameraState now = state->view->camera();
        const double change = std::log(now.height / last); // negative: closer
        const bool ok = afterTap == QLatin1String("zoom")
                            ? (dy < 0 ? change < -1e-9 : change > 1e-9)
                            : std::abs(change) <= 1e-9 && now.target.Distance(state->before.target) > 1e-6;
        if (!check(std::isfinite(change) && ok,
                   QStringLiteral("a middle drag %1 after a right tap, step %2: the height went from %3 to %4")
                       .arg(dy < 0 ? QStringLiteral("up") : QStringLiteral("down"))
                       .arg(step)
                       .arg(last)
                       .arg(now.height))) {
          break;
        }
        last = now.height;
      }
      mouse(QEvent::MouseButtonRelease, Qt::MiddleButton, Qt::NoButton, {0, double(dy * 5)});
      state->view->settleCamera();
      check(direction(state->view->camera()).Angle(direction(state->before)) < 1e-6,
            QStringLiteral("a middle drag after a right tap turned the view"));
    });
    queue([noMenu] { noMenu(QStringLiteral("a right tap with the middle button held")); });
  }
  // The middle button up first, then the right one: no menu either.
  queue([start, mouse, both] {
    if (!start()) return;
    mouse(QEvent::MouseButtonPress, Qt::MiddleButton, Qt::MiddleButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
    mouse(QEvent::MouseButtonRelease, Qt::MiddleButton, Qt::RightButton, {});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, {});
  });
  queue([noMenu] { noMenu(QStringLiteral("a right release after the middle one")); });
  queue([state, afterTap] {
    QObject::disconnect(state->menu);
    if (!state->view) return;
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo().noquote() << QStringLiteral("Middle and right navigation: a middle drag panned, middle + right orbited, "
                                        "a drag after a right tap %1, no context menu")
                             .arg(afterTap == QLatin1String("zoom")
                                      ? QStringLiteral("came closer going up and went away going down")
                                      : QStringLiteral("panned"));
  });
}

// Mouse gestures in the view (mitcad#3225), with the gestures Preferences
// gave before the restart (on, Top View to the right, Front View up, the
// others unassigned): application events on the view, the camera direction
// telling which view command ran.
//   1. Middle Pan: a right drag to the right shows the guide naming Top View
//      under the pointer and runs it once at the release; up runs Front
//      View; left (unassigned) runs nothing; a still right click opens the
//      context menu and runs nothing; a drag cut off by the middle button or
//      by Escape, or brought back to its press, runs nothing; a direction
//      whose command is not available now (a sketch tool outside a sketch)
//      runs nothing and the guide says so.
//   2. Right Orbit and Trackpad: the right drag still orbits and runs
//      nothing; Ctrl + right drag runs Top View.
//   3. Custom with Ctrl + right drag panning: both right drags move the
//      camera, no gesture; Middle Pan chosen after it: the right drag is the
//      gesture again.
//   4. Gestures off: the right drag and click are as before (no guide, no
//      command, the menu on a click).
// The view's settings are put back at the end.
void TestDriver::testMouseGestures() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("expect-mouse-gestures requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings saved; // as the step began
    CameraState camera;
    CameraState before; // as the gesture checked began
    QPointF at;
    int menus = 0;
    QStringList commands; // the view's mouseGestureCommand, in order
    QMetaObject::Connection menu;
    QMetaObject::Connection gesture;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->saved = state->view->navigation();
  const MouseGestureSettings& read = state->saved.gestures;
  bool unassigned = true;
  for (const int direction : {1, 3, 4, 5, 6, 7}) unassigned = unassigned && read.command(direction).isEmpty();
  if (!read.enabled || read.command(0) != QStringLiteral("view.top") ||
      read.command(2) != QStringLiteral("view.front") || !unassigned) {
    fail(m_line, QStringLiteral("the mouse gestures chosen before the restart were not read"));
    return;
  }
  state->view->settleCamera();
  state->camera = state->view->camera();
  const std::weak_ptr<State> weak = state;
  state->menu = QObject::connect(state->view.data(), &OcctViewer::contextMenuRequested, state->view.data(),
                                 [weak](const QPoint&, const SelectionItem&) {
                                   if (const auto alive = weak.lock()) ++alive->menus;
                                 });
  state->gesture = QObject::connect(state->view.data(), &OcctViewer::mouseGestureCommand, state->view.data(),
                                    [weak](const QString& id) {
                                      if (const auto alive = weak.lock()) alive->commands.append(id);
                                    });
  const auto check = [this](bool value, const QString& why) {
    if (!value) fail(m_line, why);
    return value;
  };
  const auto mouse = [state](QEvent::Type type, Qt::MouseButton button, Qt::MouseButtons buttons, QPointF offset,
                             Qt::KeyboardModifiers keys) {
    if (!state->view) return;
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())), button, buttons, keys);
    QCoreApplication::sendEvent(state->view, &event);
    state->view->grabFramebuffer(); // a frame: OCCT applies what the move asked for
  };
  // The right button pressed and dragged to `to` in four moves, held.
  const auto drag = [mouse](QPointF to, Qt::KeyboardModifiers keys) {
    mouse(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton, {}, keys);
    for (int step = 1; step <= 4; ++step) {
      mouse(QEvent::MouseMove, Qt::NoButton, Qt::RightButton, to * (step / 4.0), keys);
    }
  };
  const auto release = [mouse](QPointF at, Qt::KeyboardModifiers keys) {
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, at, keys);
  };
  // With `scheme`, gestures on or off, the view's other settings as read;
  // no smooth transitions, so that a view command lands at once.
  const auto scheme = [state](NavigationScheme value, bool on, const QVector<NavigationBinding>& custom) {
    if (!state->view) return;
    NavigationSettings settings = state->saved;
    settings.scheme = value;
    settings.preset = NavigationPreset::None;
    settings.animate = false;
    settings.gestures.enabled = on;
    if (!custom.isEmpty()) settings.customBindings = custom;
    state->view->setNavigation(settings);
  };
  const auto start = [state] {
    if (!state->view) return false;
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->at = QPointF(state->view->width() * 0.5, state->view->height() * 0.5);
    state->before = state->view->camera();
    state->menus = 0;
    state->commands.clear();
    return true;
  };
  const auto direction = [](const CameraState& camera) { return gp_Vec(camera.eye, camera.target); };
  // Whether the view looks along `axis` (either way): the view command ran.
  const auto looksAlong = [state, direction](const gp_Dir& axis) {
    if (!state->view) return false;
    state->view->settleCamera();
    const gp_Vec now = direction(state->view->camera());
    const double angle = now.Magnitude() > 1e-9 ? now.Angle(gp_Vec(axis)) : 1.0;
    return angle < 1e-3 || angle > 3.14159265358979 - 1e-3;
  };
  const auto unmoved = [state, direction] {
    if (!state->view) return false;
    state->view->settleCamera();
    const CameraState now = state->view->camera();
    return direction(now).Angle(direction(state->before)) < 1e-6 && now.target.Distance(state->before.target) < 1e-6;
  };
  // A menu that opened is closed, so that the next gesture is the view's.
  const auto closeMenus = [] {
    for (int i = 0; i < 8 && QApplication::activePopupWidget() != nullptr; ++i) {
      QApplication::activePopupWidget()->close();
    }
  };

  // 1. Middle Pan: the plain right drag.
  queue([state, scheme, start, drag, release, check] {
    scheme(NavigationScheme::MiddlePan, true, {});
    if (!start()) return;
    drag({80, 0}, Qt::NoModifier);
    const MouseGestureGuide* guide = state->view->mouseGestureGuide();
    const QPointF pointer = state->at + QPointF(80, 0);
    if (check(guide != nullptr && guide->isVisible(), QStringLiteral("no guide during a right drag"))) {
      const QRectF label = guide->pointerLabelRect();
      check(guide->pointerText().contains(QStringLiteral("Top")) && label.top() > pointer.y() &&
                label.left() <= pointer.x() && label.right() >= pointer.x(),
            QStringLiteral("the guide does not name Top View under the pointer, it says '%1'")
                .arg(guide->pointerText()));
    }
    release({80, 0}, Qt::NoModifier);
    check(guide == nullptr || !guide->isVisible(), QStringLiteral("the guide stayed after the release"));
  });
  queue([state, check, looksAlong] {
    check(state->commands == QStringList{QStringLiteral("view.top")} && state->menus == 0,
          QStringLiteral("a right drag to the right ran '%1' and opened %2 menus, not Top View once")
              .arg(state->commands.join(QStringLiteral(", ")))
              .arg(state->menus));
    check(looksAlong(gp_Dir(0, 0, 1)), QStringLiteral("Top View did not turn the view"));
  });
  queue([start, drag, release] {
    if (!start()) return;
    drag({0, -80}, Qt::NoModifier);
    release({0, -80}, Qt::NoModifier);
  });
  queue([state, check, looksAlong] {
    check(state->commands == QStringList{QStringLiteral("view.front")},
          QStringLiteral("a right drag up ran '%1', not Front View once")
              .arg(state->commands.join(QStringLiteral(", "))));
    check(looksAlong(gp_Dir(0, 1, 0)), QStringLiteral("Front View did not turn the view"));
  });
  // Unassigned, back at the press, cut off by the middle button or Escape.
  queue([state, start, drag, release, mouse, check, unmoved] {
    if (!start()) return;
    drag({-80, 0}, Qt::NoModifier);
    const MouseGestureGuide* guide = state->view->mouseGestureGuide();
    check(guide != nullptr && guide->isVisible() && guide->pointerText().isEmpty(),
          QStringLiteral("the guide named a command for an unassigned direction"));
    release({-80, 0}, Qt::NoModifier);
    drag({80, 0}, Qt::NoModifier);
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::RightButton, {3, 2}, Qt::NoModifier);
    release({3, 2}, Qt::NoModifier);
    drag({80, 0}, Qt::NoModifier);
    mouse(QEvent::MouseButtonPress, Qt::MiddleButton, Qt::RightButton | Qt::MiddleButton, {80, 0}, Qt::NoModifier);
    mouse(QEvent::MouseButtonRelease, Qt::MiddleButton, Qt::RightButton, {80, 0}, Qt::NoModifier);
    release({80, 0}, Qt::NoModifier);
    drag({80, 0}, Qt::NoModifier);
    if (state->view) {
      QKeyEvent escape(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
      QCoreApplication::sendEvent(state->view, &escape);
    }
    release({80, 0}, Qt::NoModifier);
    check(state->commands.isEmpty() && state->menus == 0 && unmoved(),
          QStringLiteral("an unassigned, returned or cut-off right drag ran '%1' or moved the view")
              .arg(state->commands.join(QStringLiteral(", "))));
  });
  // A still right click: the context menu, no command.
  queue([start, mouse] {
    if (!start()) return;
    mouse(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton, {}, Qt::NoModifier);
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, {}, Qt::NoModifier);
  });
  queue([state, check, closeMenus] {
    check(state->menus == 1 && state->commands.isEmpty(),
          QStringLiteral("a right click opened %1 menus and ran '%2'")
              .arg(state->menus)
              .arg(state->commands.join(QStringLiteral(", "))));
    closeMenus();
  });
  // A command not available now: a sketch tool outside a sketch.
  queue([state, start, drag, release, check] {
    if (!state->view) return;
    NavigationSettings settings = state->view->navigation();
    settings.gestures.commands[6] = QStringLiteral("sketch.line");
    state->view->setNavigation(settings);
    if (!start()) return;
    drag({0, 80}, Qt::NoModifier);
    const MouseGestureGuide* guide = state->view->mouseGestureGuide();
    check(guide != nullptr && guide->pointerText().contains(QStringLiteral("not available")),
          QStringLiteral("the guide did not say that the command down is not available"));
    release({0, 80}, Qt::NoModifier);
  });
  queue([state, check, unmoved] {
    check(state->commands.isEmpty() && unmoved(),
          QStringLiteral("a command not available now ran: '%1'").arg(state->commands.join(QStringLiteral(", "))));
  });
  // 2. Right Orbit and Trackpad: the right drag orbits, Ctrl + right drag is
  // the gesture.
  for (const NavigationScheme orbiting : {NavigationScheme::RightOrbit, NavigationScheme::Trackpad}) {
    queue([state, scheme, start, drag, release, check, direction, orbiting] {
      scheme(orbiting, true, {});
      if (!start()) return;
      drag({80, 0}, Qt::NoModifier);
      release({80, 0}, Qt::NoModifier);
      state->view->settleCamera();
      check(state->commands.isEmpty() &&
                direction(state->view->camera()).Angle(direction(state->before)) > 1e-3,
            QStringLiteral("the right drag did not orbit, or ran '%1'")
                .arg(state->commands.join(QStringLiteral(", "))));
      if (!start()) return;
      drag({80, 0}, Qt::ControlModifier);
      release({80, 0}, Qt::ControlModifier);
    });
    queue([state, check, looksAlong] {
      check(state->commands == QStringList{QStringLiteral("view.top")},
            QStringLiteral("Ctrl + right drag ran '%1', not Top View once")
                .arg(state->commands.join(QStringLiteral(", "))));
      check(looksAlong(gp_Dir(0, 0, 1)), QStringLiteral("Top View did not turn the view"));
    });
  }
  // 3. Custom: Ctrl + right drag pans, so no gesture; Middle Pan after it.
  queue([state, scheme, start, drag, release, check, direction] {
    QVector<NavigationBinding> custom = navigationBindings(NavigationScheme::RightOrbit);
    for (auto& binding : custom) {
      if (binding.input == NavigationInput::RightButton && binding.modifiers == Qt::ControlModifier) {
        binding.action = NavigationAction::Pan;
      }
    }
    scheme(NavigationScheme::Custom, true, custom);
    if (!start()) return;
    drag({80, 0}, Qt::ControlModifier);
    release({80, 0}, Qt::ControlModifier);
    state->view->settleCamera();
    const CameraState after = state->view->camera();
    check(state->commands.isEmpty() && after.target.Distance(state->before.target) > 1e-6 &&
              direction(after).Angle(direction(state->before)) < 1e-6,
          QStringLiteral("Ctrl + right drag bound to Pan did not pan, or ran '%1'")
              .arg(state->commands.join(QStringLiteral(", "))));
    scheme(NavigationScheme::MiddlePan, true, custom);
    if (!start()) return;
    drag({80, 0}, Qt::NoModifier);
    release({80, 0}, Qt::NoModifier);
  });
  queue([state, check] {
    check(state->commands == QStringList{QStringLiteral("view.top")},
          QStringLiteral("Middle Pan after Custom: the right drag ran '%1', not Top View")
              .arg(state->commands.join(QStringLiteral(", "))));
  });
  // 4. Gestures off: as before.
  queue([state, scheme, start, drag, release, mouse, check, unmoved] {
    scheme(NavigationScheme::MiddlePan, false, {});
    if (!start()) return;
    drag({80, 0}, Qt::NoModifier);
    const MouseGestureGuide* guide = state->view->mouseGestureGuide();
    check(guide == nullptr || !guide->isVisible(), QStringLiteral("a guide with the gestures off"));
    release({80, 0}, Qt::NoModifier);
    check(state->commands.isEmpty() && unmoved(),
          QStringLiteral("with the gestures off a right drag ran '%1' or moved the view")
              .arg(state->commands.join(QStringLiteral(", "))));
    mouse(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton, {}, Qt::NoModifier);
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, {}, Qt::NoModifier);
  });
  queue([state, check, closeMenus] {
    check(state->menus == 1 && state->commands.isEmpty(),
          QStringLiteral("with the gestures off a right click opened %1 menus").arg(state->menus));
    closeMenus();
    QObject::disconnect(state->menu);
    QObject::disconnect(state->gesture);
    if (!state->view) return;
    state->view->setNavigation(state->saved);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo().noquote() << QStringLiteral("Mouse gestures: right ran Top View and up Front View once each, a click "
                                        "opened the menu, unassigned, cut-off and unavailable ones ran nothing, "
                                        "the camera's right drags came first, off as before");
  });
}

// This file's steps (mitcad#2173): their specs and their chain.
namespace {

const TestDriver::StepSpec kStepSpecs[] = {
    {"expect-navigation-runtime", 0, 0, TestDriver::kIdle},
    {"expect-navigation-release", 0, 0, TestDriver::kIdle},
    {"expect-navigation-gesture-state", 0, 0, TestDriver::kIdle},
    {"expect-drag-zoom", 0, 0, TestDriver::kIdle},
    {"expect-device-scroll", 0, 0, TestDriver::kIdle},
    {"expect-pointer-move-navigation", 0, 1, TestDriver::kIdle}, // mitcad#2784; sketch-tool: mitcad#4771
    {"view-navigation", 1, 1, TestDriver::kIdle},
    {"expect-navigation-controls", 1, 1, TestDriver::kIdle},
    // The visible Navigation page's tab by its title (mitcad#2678).
    {"navigation-tab", 1, 1, TestDriver::kPlain},
    // The middle and the right button together (mitcad#3138).
    {"expect-middle-right-navigation", 1, 1, TestDriver::kIdle},
    // Mouse gestures in the view (mitcad#3225).
    {"expect-mouse-gestures", 0, 0, TestDriver::kIdle},
    // Three fingers slid on a trackpad (mitcad#3398).
    {"expect-three-finger-navigation", 0, 0, TestDriver::kIdle},
    // A Windows precision touchpad's three-finger slide from its reports
    // (mitcad#3624).
    {"expect-touchpad-three-finger-navigation", 0, 0, TestDriver::kIdle},
    {"expect-macos-three-finger-navigation", 0, 0, TestDriver::kIdle}, // mitcad#3622
    // The left and the right button together (mitcad#3864).
    {"expect-left-right-navigation", 0, 0, TestDriver::kIdle},
    // The orientation cube's Pan and Zoom controls, and the default
    // mapping's two-finger pan (mitcad#3794).
    {"expect-cube-navigate-controls", 0, 0, TestDriver::kIdle},
    {"expect-default-touchpad-pan", 0, 0, TestDriver::kIdle},
};

} // namespace

const TestDriver::StepArea TestDriver::kNavigationSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runNavigationStep};

void TestDriver::runNavigationStep(const QString& name, const QStringList& a, int) {
  if (name == QLatin1String("expect-navigation-runtime")) {
    testNavigationRuntime();
  } else if (name == QLatin1String("expect-navigation-release")) {
    testNavigationRelease();
  } else if (name == QLatin1String("expect-drag-zoom")) {
    testDragZoom();
  } else if (name == QLatin1String("expect-device-scroll")) {
    testDeviceScroll();
  } else if (name == QLatin1String("expect-navigation-gesture-state")) {
    testNavigationGestureState();
  } else if (name == QLatin1String("expect-pointer-move-navigation")) {
    testPointerMoveNavigation(a.value(0));
  } else if (name == QLatin1String("view-navigation")) {
    setViewNavigation(a.at(0));
  } else if (name == QLatin1String("expect-middle-right-navigation")) {
    testMiddleRightNavigation(a.at(0));
  } else if (name == QLatin1String("expect-navigation-controls")) {
    testNavigationControls(a.at(0));
  } else if (name == QLatin1String("expect-mouse-gestures")) {
    testMouseGestures();
  } else if (name == QLatin1String("navigation-tab")) {
    // navigation-tab '3D Mouse': the visible Navigation page shows that
    // tab, as a click on it does (mitcad#2678); logs "Navigation tab
    // shown: 3D Mouse" (not a "TestDriver: " line, which the driver keeps
    // out of what wait-log reads).
    const QString title = a.at(0);
    whenReady(
        [title] {
          for (QWidget* top : QApplication::topLevelWidgets()) {
            if (!top->isVisible()) continue;
            for (auto* tabs : top->findChildren<QTabWidget*>(QStringLiteral("navigationTabs"))) {
              if (!tabs->isVisible()) continue;
              for (int index = 0; index < tabs->count(); ++index) {
                if (tabs->tabText(index) == title) {
                  tabs->setCurrentIndex(index);
                  qInfo().noquote() << QStringLiteral("Navigation tab shown: %1").arg(title);
                  return true;
                }
              }
            }
          }
          return false;
        },
        6, QStringLiteral("no visible Navigation page with the tab '%1'").arg(title));
  } else if (name == QLatin1String("expect-three-finger-navigation")) {
    testThreeFingerNavigation(); // mitcad#3398
  } else if (name == QLatin1String("expect-touchpad-three-finger-navigation")) {
    testTouchpadThreeFingerNavigation(); // mitcad#3624
  } else if (name == QLatin1String("expect-macos-three-finger-navigation")) {
    testTouchpadThreeFingerNavigation(true);
  } else if (name == QLatin1String("expect-left-right-navigation")) {
    testLeftRightNavigation(); // mitcad#3864
  } else if (name == QLatin1String("expect-cube-navigate-controls")) {
    testCubeNavigateControls(); // mitcad#3794
  } else if (name == QLatin1String("expect-default-touchpad-pan")) {
    testDefaultTouchpadPan(); // mitcad#3794
  }
}

// expect-three-finger-navigation (mitcad#3398, GitHub mitcad/Mitcad#1084):
// three fingers slid on a trackpad as Linux's platforms give them (pan
// gestures with a finger count of three, an end that counts none) in the
// view. Unassigned, every scheme's default, they leave the camera; with a
// Custom table from the Trackpad scheme whose Three-finger scroll row
// orbits, they orbit while the drag's button is down and let it up at
// their end, four fingers leave the camera (the desktop's), the two-finger
// scroll still pans and the pinch still zooms. Application events, a frame
// after each step.
void TestDriver::testThreeFingerNavigation() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("three-finger navigation requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointF at;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  // The Trackpad scheme, or a Custom table from it with the three-finger
  // row set to `threeFingers`.
  const auto use = [state](bool custom, NavigationAction threeFingers) {
    auto settings = state->original;
    settings.animate = false;
    settings.scheme = custom ? NavigationScheme::Custom : NavigationScheme::Trackpad;
    settings.customBindings = navigationBindings(NavigationScheme::Trackpad);
    for (auto& row : settings.customBindings) {
      if (row.input == NavigationInput::ThreeFingerScroll) {
        row.action = threeFingers;
      }
    }
    state->view->setNavigation(settings);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->view->setFocus(Qt::OtherFocusReason);
    state->at = QPointF(state->view->width() * 0.48, state->view->height() * 0.50);
    state->before = state->view->camera();
  };
  const auto gesture = [state](Qt::NativeGestureType type, int fingers, QPointF delta, double value) {
    const QPoint at = state->at.toPoint();
    QNativeGestureEvent event(type, QPointingDevice::primaryPointingDevice(), fingers, state->at,
                              QPointF(state->view->mapTo(state->view->window(), at)),
                              QPointF(state->view->mapToGlobal(at)), value, delta);
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto frame = [state] { state->view->grabFramebuffer(); };
  // A slide of `fingers` by `delta` pixels in four steps, a frame after
  // each; its end (counting no fingers, as xcb's) only with `end`.
  const auto slide = [gesture, frame](int fingers, QPointF delta, bool end) {
    gesture(Qt::BeginNativeGesture, fingers, QPointF(), 0.0);
    for (int step = 0; step < 4; ++step) {
      gesture(Qt::PanNativeGesture, fingers, delta / 4.0, 0.0);
      frame();
    }
    if (end) {
      gesture(Qt::EndNativeGesture, 0, QPointF(), 0.0);
      frame();
    }
  };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 &&
           a.up.Angle(b.up) < 1e-9 && std::abs(a.height - b.height) < 1e-6;
  };
  const auto turned = [](const CameraState& a, const CameraState& b) {
    return gp_Vec(a.eye, a.target).Angle(gp_Vec(b.eye, b.target)) > 1e-4;
  };
  const auto held = [state](Aspect_VKeyMouse buttons) { return state->view->PressedMouseButtons() == buttons; };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };
  // Unassigned: the Trackpad scheme, and a Custom table that leaves the row.
  for (const bool custom : {false, true}) {
    queue([state, use, slide, sameCamera, held, check, custom] {
      use(custom, NavigationAction::None);
      slide(3, QPointF(80, 30), true);
      check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE),
            QStringLiteral("an unassigned three-finger slide moved the view (%1)")
                .arg(custom ? QStringLiteral("Custom") : QStringLiteral("Trackpad")));
    });
  }
  // Bound to Orbit: the drag is down while the fingers slide, up at the
  // end, and the view turned.
  queue([state, use, slide, gesture, frame, sameCamera, turned, held, check] {
    use(true, NavigationAction::Orbit);
    slide(3, QPointF(80, 30), false);
    if (!check(held(Aspect_VKeyMouse_LeftButton),
               QStringLiteral("a three-finger slide bound to Orbit did not begin the view's drag"))) {
      return;
    }
    gesture(Qt::EndNativeGesture, 0, QPointF(), 0.0);
    frame();
    const CameraState orbited = state->view->camera();
    if (!check(held(Aspect_VKeyMouse_NONE) && turned(state->before, orbited),
               QStringLiteral("a three-finger slide bound to Orbit did not orbit the view and end its drag"))) {
      return;
    }
    // Four fingers are the desktop's: the camera stays.
    state->before = orbited;
    slide(4, QPointF(80, 30), true);
    check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE),
          QStringLiteral("a four-finger slide moved the view"));
  });
  // The two-finger scroll still pans and the pinch still zooms.
  queue([state, use, gesture, frame, sameCamera, turned, held, check] {
    use(true, NavigationAction::Orbit);
    const QPointF global(state->view->mapToGlobal(state->at.toPoint()));
    for (const Qt::ScrollPhase phase : {Qt::ScrollBegin, Qt::ScrollUpdate, Qt::ScrollUpdate, Qt::ScrollEnd}) {
      const QPoint pixels = phase == Qt::ScrollUpdate ? QPoint(0, 60) : QPoint();
      QWheelEvent event(state->at, global, pixels, QPoint(), Qt::NoButton, Qt::NoModifier, phase, false);
      QCoreApplication::sendEvent(state->view, &event);
      frame();
    }
    const CameraState panned = state->view->camera();
    if (!check(!sameCamera(state->before, panned) && !turned(state->before, panned) && held(Aspect_VKeyMouse_NONE),
               QStringLiteral("the two-finger scroll did not pan beside a three-finger orbit"))) {
      return;
    }
    gesture(Qt::BeginNativeGesture, 2, QPointF(), 0.0);
    gesture(Qt::ZoomNativeGesture, 2, QPointF(), 0.2);
    gesture(Qt::EndNativeGesture, 2, QPointF(), 0.0);
    frame();
    check(state->view->camera().height < panned.height * 0.97,
          QStringLiteral("the pinch did not zoom beside a three-finger orbit"));
  });
  queue([state] {
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo() << "Three-finger navigation: unassigned it left the camera; bound to Orbit it orbited and let its "
               "drag up at its end; four fingers left the camera; the two-finger scroll panned and the pinch zoomed";
  });
}

// expect-touchpad-three-finger-navigation (mitcad#3624, GitHub
// mitcad/Mitcad#1084): a Windows precision touchpad's three-finger slide
// without a touchpad. Synthesized contact reports, as a hybrid touchpad
// sends them (a scan's contact count in its first report, two finger slots
// a report), go through the frames and the slide
// (platform/PrecisionTouchpadReports.hpp) and are handed to the view as the
// Windows backend hands them (deliverThreeFingerStep). With a Custom table
// from the Trackpad scheme whose Three-finger scroll row orbits, the slide
// holds the view's drag and orbits, and a finger lifting lets the drag up;
// two fingers sliding and three resting fingers' jitter leave the camera,
// and so does a slide while the row is unassigned. Application events, a
// frame after each scan. The macOS fixture delivers Qt's raw touchpad
// contacts to the widget instead (mitcad#3622), including cancellation.
void TestDriver::testTouchpadThreeFingerNavigation(bool rawMacContacts) {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("touchpad three-finger navigation requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointF at;
    TouchpadFrameAssembler frames;
    ThreeFingerTracker tracker;
    quint64 stamp = 0;
    bool macSequence = false;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  // A Custom table from the Trackpad scheme, its three-finger row set to
  // `threeFingers`.
  const auto use = [state](NavigationAction threeFingers) {
    auto settings = state->original;
    settings.animate = false;
    settings.scheme = NavigationScheme::Custom;
    settings.customBindings = navigationBindings(NavigationScheme::Trackpad);
    for (auto& row : settings.customBindings) {
      if (row.input == NavigationInput::ThreeFingerScroll) {
        row.action = threeFingers;
      }
    }
    state->view->setNavigation(settings);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->view->setFocus(Qt::OtherFocusReason);
    state->at = QPointF(state->view->width() * 0.48, state->view->height() * 0.50);
    state->before = state->view->camera();
    state->frames.reset();
    state->tracker.reset();
    state->macSequence = false;
  };
  const auto finger = [](int id, double x, double y, bool tip) {
    TouchpadContact contact;
    contact.id = id;
    contact.tip = tip;
    contact.x = x;
    contact.y = y;
    return contact;
  };
  // Three fingers moved by (dx, dy) millimeters, the third lifted without
  // `thirdDown`.
  const auto three = [finger](double dx, double dy, bool thirdDown) {
    return std::vector<TouchpadContact>{finger(11, 20.0 + dx, 30.0 + dy, true), finger(12, 35.0 + dx, 28.0 + dy, true),
                                        finger(13, 50.0 + dx, 31.0 + dy, thirdDown)};
  };
  const auto macTouch = [state](QEvent::Type type, const std::vector<TouchpadContact>& contacts) {
    static const QPointingDevice trackpad(QStringLiteral("Test trackpad"), -1, QInputDevice::DeviceType::TouchPad,
                                         QPointingDevice::PointerType::Finger,
                                         QInputDevice::Capability::Position | QInputDevice::Capability::MouseEmulation,
                                         5, 0);
    QList<QEventPoint> points;
    const QPointF origin = state->view->mapToGlobal(state->at);
    constexpr double pointsPerMillimeter = 72.0 / 25.4;
    for (const auto& contact : contacts) {
      const auto phase = !contact.tip ? QEventPoint::State::Released
                         : type == QEvent::TouchBegin ? QEventPoint::State::Pressed
                                                     : QEventPoint::State::Updated;
      const QPointF delta = QPointF(contact.x - 20.0, contact.y - 30.0) * pointsPerMillimeter;
      points.emplace_back(contact.id, phase, state->at + delta, origin + delta);
    }
    QTouchEvent event(type, &trackpad, Qt::NoModifier, points);
    event.setTimestamp(++state->stamp);
    QCoreApplication::sendEvent(state->view, &event);
  };
  // A scan of contacts as Cocoa touch points or reports of two slots, then
  // render the motion that the event queued.
  const auto scan = [state, finger, rawMacContacts, macTouch](const std::vector<TouchpadContact>& contacts) {
    if (rawMacContacts) {
      const QEvent::Type type = contacts.empty() ? QEvent::TouchEnd
                                : state->macSequence ? QEvent::TouchUpdate : QEvent::TouchBegin;
      macTouch(type, contacts);
      state->macSequence = !contacts.empty();
      state->view->grabFramebuffer();
      return;
    }
    std::size_t first = 0;
    do {
      TouchpadReport report;
      report.contactCount = first == 0 ? static_cast<int>(contacts.size()) : 0;
      for (std::size_t slot = first; slot < first + 2; ++slot) {
        report.contacts.push_back(slot < contacts.size() ? contacts[slot] : finger(99, 0.0, 0.0, false));
      }
      std::vector<TouchpadContact> frame;
      if (state->frames.add(report, frame)) {
        deliverThreeFingerStep(state->view, state->at, state->tracker.frame(frame), ++state->stamp);
      }
      first += 2;
    } while (first < contacts.size());
    state->view->grabFramebuffer();
  };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 && a.up.Angle(b.up) < 1e-9 &&
           std::abs(a.height - b.height) < 1e-6;
  };
  const auto turned = [](const CameraState& a, const CameraState& b) {
    return gp_Vec(a.eye, a.target).Angle(gp_Vec(b.eye, b.target)) > 1e-4;
  };
  const auto held = [state](Aspect_VKeyMouse buttons) { return state->view->PressedMouseButtons() == buttons; };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };
  // Bound to Orbit: three fingers slide 2 mm across and 0.8 mm down a scan,
  // the drag down while they slide; then the third finger lifts.
  queue([state, use, three, scan, turned, held, check] {
    use(NavigationAction::Orbit);
    for (int step = 0; step <= 8; ++step) {
      scan(three(2.0 * step, 0.8 * step, true));
    }
    if (!check(held(Aspect_VKeyMouse_LeftButton),
               QStringLiteral("a touchpad three-finger slide bound to Orbit did not begin the view's drag"))) {
      return;
    }
    scan(three(16.0, 6.4, false));
    check(held(Aspect_VKeyMouse_NONE) && turned(state->before, state->view->camera()),
          QStringLiteral("a touchpad three-finger slide bound to Orbit did not orbit the view and end its drag "
                         "as a finger lifted"));
    scan({});
  });
  // Two fingers sliding and three resting fingers' jitter: the camera stays.
  queue([state, use, finger, three, scan, sameCamera, held, check, rawMacContacts] {
    use(NavigationAction::Orbit);
    for (int step = 0; step <= 8; ++step) {
      scan({finger(11, 20.0 + 2.0 * step, 30.0, true), finger(12, 35.0 + 2.0 * step, 28.0, true)});
    }
    scan({});
    if (rawMacContacts) {
      for (int step = 0; step <= 8; ++step) {
        auto four = three(2.0 * step, 0.8 * step, true);
        four.push_back(finger(14, 65.0 + 2.0 * step, 33.0 + 0.8 * step, true));
        scan(four);
      }
      scan({});
    }
    for (int step = 0; step < 12; ++step) {
      const double shake = step % 2 == 0 ? 0.4 : -0.4;
      scan(three(shake, -shake, true));
    }
    scan({});
    check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE),
          QStringLiteral("a different finger count or resting fingers' jitter on the touchpad moved the view"));
  });
  // Unassigned: the slide leaves the camera.
  queue([state, use, three, scan, sameCamera, held, check] {
    use(NavigationAction::None);
    for (int step = 0; step <= 8; ++step) {
      scan(three(2.0 * step, 0.8 * step, true));
    }
    scan({});
    check(sameCamera(state->before, state->view->camera()) && held(Aspect_VKeyMouse_NONE),
          QStringLiteral("an unassigned touchpad three-finger slide moved the view"));
  });
  if (rawMacContacts) {
    queue([state, use, three, scan, macTouch, sameCamera, held, check] {
      use(NavigationAction::Orbit);
      for (int step = 0; step <= 4; ++step) {
        scan(three(2.0 * step, 0.8 * step, true));
      }
      if (!check(held(Aspect_VKeyMouse_LeftButton),
                 QStringLiteral("raw macOS contacts did not begin an orbit before cancellation"))) return;
      macTouch(QEvent::TouchCancel, {});
      state->view->grabFramebuffer();
      const CameraState cancelled = state->view->camera();
      // These contacts are from the cancelled sequence, so they cannot
      // restart the drag without a new TouchBegin.
      scan(three(24.0, 8.0, true));
      scan({});
      check(held(Aspect_VKeyMouse_NONE) && sameCamera(cancelled, state->view->camera()),
            QStringLiteral("cancelled raw macOS contacts left or restarted the drag"));
    });
  }
  queue([state, rawMacContacts] {
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    if (rawMacContacts) {
      qInfo() << "macOS three-finger navigation: raw contacts orbited, lifted or cancelled cleanly; "
                 "other finger counts, jitter and the unassigned row left the camera";
    } else {
      qInfo() << "Touchpad three-finger navigation: decoded reports orbited with Orbit bound and let the drag up as "
                 "a finger lifted; two fingers, resting fingers' jitter and the unassigned row left the camera";
    }
  });
}

// expect-left-right-navigation (mitcad#3864): the left and the right button
// held together and dragged in the view, with a Custom table from Middle
// pan whose Left + right drag row is set (application events on the view,
// a frame after each, at its middle, on the demo block):
//   - Orbit: pressed in either order and released in either order, the
//     drag turns the view, picks nothing (no click, no window selection),
//     asks for no context menu and leaves the view's buttons up; the button
//     still held after the other went up moves nothing and goes up without a
//     click; the next plain left click picks once, a plain right click asks
//     for the menu;
//   - a release that went elsewhere ends the drag at the next move, and a
//     cut-off drag (as a dialog or another window does) ends at once; the
//     buttons' later releases pick nothing, the next click picks;
//   - a left drag already begun when the right button comes stays the left
//     drag's: the view does not turn;
//   - Pan slides the view without turning it, Zoom comes closer as the drag
//     goes up;
//   - None: the same presses leave the view's direction as it was.
// The view's navigation and camera are put back at the end.
void TestDriver::testLeftRightNavigation() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("expect-left-right-navigation requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera; // as the step began
    CameraState before; // as the gesture checked began
    QPointF at;
    int picks = 0; // clicks and window selections the view reported
    int menus = 0; // context menus the view asked for
    QMetaObject::Connection pick;
    QMetaObject::Connection menu;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  const std::weak_ptr<State> weak = state;
  state->pick = QObject::connect(state->view.data(), &OcctViewer::picked, state->view.data(),
                                 [weak](const Selection&, Qt::KeyboardModifiers, bool, quint64) {
                                   if (const auto alive = weak.lock()) ++alive->picks;
                                 });
  // MainWindow opens the menu later (a queued connection); the count is
  // taken as the view asks.
  state->menu = QObject::connect(state->view.data(), &OcctViewer::contextMenuRequested, state->view.data(),
                                 [weak](const QPoint&, const SelectionItem&) {
                                   if (const auto alive = weak.lock()) ++alive->menus;
                                 });
  const auto check = [this](bool value, const QString& why) {
    if (!value) fail(m_line, why);
    return value;
  };
  const auto mouse = [state](QEvent::Type type, Qt::MouseButton button, Qt::MouseButtons buttons, QPointF offset) {
    if (!state->view) return;
    const QPointF point = state->at + offset;
    QMouseEvent event(type, point, QPointF(state->view->mapToGlobal(point.toPoint())), button, buttons,
                      Qt::NoModifier);
    QCoreApplication::sendEvent(state->view, &event);
    state->view->grabFramebuffer(); // a frame: OCCT applies what the event asked for
  };
  const auto both = Qt::MouseButtons(Qt::LeftButton | Qt::RightButton);
  const auto direction = [](const CameraState& camera) { return gp_Vec(camera.eye, camera.target); };
  const auto turned = [direction](const CameraState& a, const CameraState& b) {
    return direction(a).Angle(direction(b)) > 1e-3;
  };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 && a.up.Angle(b.up) < 1e-9 &&
           std::abs(a.height - b.height) < 1e-6;
  };
  const auto buttonsUp = [state] { return state->view && state->view->PressedMouseButtons() == Aspect_VKeyMouse_NONE; };
  // The navigation: a Custom table from Middle pan, its Left + right drag
  // row set to `action`.
  const auto use = [state](NavigationAction action) {
    if (!state->view) return false;
    NavigationSettings settings = state->original;
    settings.animate = false;
    settings.scheme = NavigationScheme::Custom;
    settings.preset = NavigationPreset::None;
    settings.customBindings = navigationBindings(NavigationScheme::MiddlePan);
    for (auto& row : settings.customBindings) {
      if (row.input == NavigationInput::LeftRightButtons) row.action = action;
    }
    state->view->setNavigation(settings);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    state->at = QPointF(state->view->width() * 0.5, state->view->height() * 0.5);
    state->before = state->view->camera();
    state->picks = 0;
    state->menus = 0;
    return true;
  };
  // A click's selection has the selection card read its lines off the UI
  // thread (mitcad#4944), and a click while that job holds picking is kept
  // until it ends ("Click while the model computes"): the earlier click's
  // read (slow in the Windows VM) held the next click's pick. The click
  // waits until the view picks again, as a person's next click comes after
  // the card (testNavigationGestureState does the same); the driver's ticks
  // wait meanwhile.
  const auto idle = [this, state] {
    if (!state->view || !state->view->pickingSuspended()) {
      return;
    }
    m_timer->stop();
    QElapsedTimer waited;
    waited.start();
    while (state->view && state->view->pickingSuspended() && waited.elapsed() < 10000) {
      QEventLoop loop;
      QTimer::singleShot(10, &loop, &QEventLoop::quit);
      loop.exec();
    }
    QCoreApplication::processEvents();
    if (!m_finished) {
      m_timer->start();
    }
  };
  // A plain left click at the press's place: it picks once, as before.
  const auto clickPicks = [state, mouse, check, idle](const QString& after) {
    idle();
    const int picks = state->picks;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::NoButton, {});
    check(state->picks == picks + 1, QStringLiteral("a left click after %1 did not pick").arg(after));
  };
  // A menu that opened anyway (or the plain right click's) is closed.
  const auto closeMenus = [] {
    for (int i = 0; i < 8 && QApplication::activePopupWidget() != nullptr; ++i) {
      QApplication::activePopupWidget()->close();
    }
  };
  // Orbit, the left button first, the right one up first: the left one
  // still held moves nothing and goes up without a click.
  queue([state, use, mouse, check, turned, sameCamera, buttonsUp, clickPicks, both] {
    if (!use(NavigationAction::Orbit)) return;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {1, 1});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {20, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {40, 10});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::LeftButton, {40, 10});
    state->view->settleCamera();
    const CameraState ended = state->view->camera();
    check(turned(state->before, ended), QStringLiteral("a left + right drag (left first) did not orbit"));
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::LeftButton, {80, 30});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::NoButton, {80, 30});
    state->view->settleCamera();
    check(sameCamera(ended, state->view->camera()),
          QStringLiteral("the left button still held after a left + right drag moved the view"));
    check(state->picks == 0, QStringLiteral("a left + right drag (left first) picked or selected"));
    check(state->menus == 0, QStringLiteral("a left + right drag (left first) asked for the context menu"));
    check(buttonsUp(), QStringLiteral("a left + right drag (left first) left a button down in the view"));
    clickPicks(QStringLiteral("a left + right drag"));
  });
  // The right button first, the left one up first: no menu as the right one
  // goes up; then a plain right click asks for it.
  queue([state, use, mouse, check, turned, buttonsUp, both] {
    if (!use(NavigationAction::Orbit)) return;
    mouse(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton, {});
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, both, {});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {0, 20});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {10, 40});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::RightButton, {10, 40});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, {10, 40});
    state->view->settleCamera();
    check(turned(state->before, state->view->camera()),
          QStringLiteral("a left + right drag (right first) did not orbit"));
    check(state->picks == 0, QStringLiteral("a left + right drag (right first) picked or selected"));
    check(state->menus == 0, QStringLiteral("a left + right drag (right first) asked for the context menu"));
    check(buttonsUp(), QStringLiteral("a left + right drag (right first) left a button down in the view"));
    mouse(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton, {});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, {});
    check(state->menus == 1, QStringLiteral("a right click after a left + right drag did not ask for the menu"));
  });
  queue([closeMenus] { closeMenus(); });
  // A release that went elsewhere: the next move shows it; the left one's
  // too; then a click picks.
  queue([state, use, mouse, check, turned, sameCamera, buttonsUp, clickPicks, both] {
    if (!use(NavigationAction::Orbit)) return;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {30, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::LeftButton, {40, 0}); // the right release went elsewhere
    state->view->settleCamera();
    const CameraState ended = state->view->camera();
    check(turned(state->before, ended), QStringLiteral("a left + right drag did not orbit before a lost release"));
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::LeftButton, {80, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::NoButton, {80, 0}); // the left one's too
    state->view->settleCamera();
    check(sameCamera(ended, state->view->camera()),
          QStringLiteral("a left + right drag went on after a release that went elsewhere"));
    check(state->picks == 0 && state->menus == 0,
          QStringLiteral("a left + right drag with a lost release picked or asked for the menu"));
    check(buttonsUp(), QStringLiteral("a left + right drag with a lost release left a button down in the view"));
    clickPicks(QStringLiteral("a left + right drag whose releases went elsewhere"));
  });
  // Cut off (a dialog, another window): the drag ends at once; the
  // buttons' releases afterwards pick nothing.
  queue([state, use, mouse, check, sameCamera, buttonsUp, clickPicks, both] {
    if (!use(NavigationAction::Orbit)) return;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {30, 0});
    state->view->cancelPointerInteraction();
    state->view->settleCamera();
    const CameraState cut = state->view->camera();
    mouse(QEvent::MouseMove, Qt::NoButton, both, {80, 20});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::LeftButton, {80, 20});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::NoButton, {80, 20});
    state->view->settleCamera();
    check(sameCamera(cut, state->view->camera()), QStringLiteral("a cut-off left + right drag went on"));
    check(state->picks == 0 && state->menus == 0,
          QStringLiteral("the releases after a cut-off left + right drag picked or asked for the menu"));
    check(buttonsUp(), QStringLiteral("a cut-off left + right drag left a button down in the view"));
    clickPicks(QStringLiteral("a cut-off left + right drag"));
  });
  // A left drag already begun: the right button does not make it an orbit.
  queue([state, use, mouse, check, direction, both] {
    if (!use(NavigationAction::Orbit)) return;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseMove, Qt::NoButton, Qt::LeftButton, {-30, -20});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {-30, -20});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {-60, -30});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::LeftButton, {-60, -30});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::NoButton, {-60, -30});
    state->view->settleCamera();
    check(direction(state->view->camera()).Angle(direction(state->before)) < 1e-6,
          QStringLiteral("a left drag turned the view when the right button joined it"));
  });
  queue([closeMenus] { closeMenus(); });
  // Pan and Zoom.
  queue([state, use, mouse, check, direction, both] {
    if (!use(NavigationAction::Pan)) return;
    mouse(QEvent::MouseButtonPress, Qt::RightButton, Qt::RightButton, {});
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, both, {});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {20, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {40, 10});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::LeftButton, {40, 10});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::NoButton, {40, 10});
    state->view->settleCamera();
    const CameraState after = state->view->camera();
    check(after.target.Distance(state->before.target) > 1e-6 &&
              direction(after).Angle(direction(state->before)) < 1e-6,
          QStringLiteral("a left + right drag set to Pan did not pan"));
    check(state->picks == 0 && state->menus == 0,
          QStringLiteral("a left + right pan picked or asked for the menu"));
  });
  queue([state, use, mouse, check, direction, both] {
    if (!use(NavigationAction::Zoom)) return;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
    for (int step = 1; step <= 5; ++step) {
      mouse(QEvent::MouseMove, Qt::NoButton, both, {0, -8.0 * step});
    }
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::RightButton, {0, -40});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::NoButton, {0, -40});
    state->view->settleCamera();
    const CameraState after = state->view->camera();
    check(after.height < state->before.height && direction(after).Angle(direction(state->before)) < 1e-6,
          QStringLiteral("a left + right drag up set to Zoom did not come closer (height %1 from %2)")
              .arg(after.height)
              .arg(state->before.height));
    check(state->picks == 0 && state->menus == 0,
          QStringLiteral("a left + right zoom picked or asked for the menu"));
  });
  // None: the view does not turn.
  queue([state, use, mouse, check, direction, both] {
    if (!use(NavigationAction::None)) return;
    mouse(QEvent::MouseButtonPress, Qt::LeftButton, Qt::LeftButton, {});
    mouse(QEvent::MouseButtonPress, Qt::RightButton, both, {});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {20, 0});
    mouse(QEvent::MouseMove, Qt::NoButton, both, {40, 10});
    mouse(QEvent::MouseButtonRelease, Qt::RightButton, Qt::LeftButton, {40, 10});
    mouse(QEvent::MouseButtonRelease, Qt::LeftButton, Qt::NoButton, {40, 10});
    state->view->settleCamera();
    check(direction(state->view->camera()).Angle(direction(state->before)) < 1e-6,
          QStringLiteral("a left + right drag turned the view with its row at None"));
  });
  queue([closeMenus] { closeMenus(); });
  queue([state] {
    QObject::disconnect(state->pick);
    QObject::disconnect(state->menu);
    if (!state->view) return;
    state->view->setNavigation(state->original);
    state->view->setCamera(state->camera);
    state->view->settleCamera();
    qInfo() << "Left and right navigation: either press and release order orbited without a pick or a menu, "
               "a lost or cut-off release ended it, Pan and Zoom moved the view, None left it";
  });
}

// expect-cube-navigate-controls (mitcad#3794, GitHub mitcad/Mitcad#1307):
// the orientation cube's Pan and Zoom controls through application events
// sent to them, a frame after each step, on the demo block. A drag of Pan
// moves the view without turning or zooming it, twice as far at pan speed
// 200 %, in Middle pan, Trackpad and a Custom table that binds nothing; a
// drag of Zoom up zooms in, down out, twice as much at zoom speed 200 %. A
// click, a release far from the control, a drag cut off by the view
// (setNavigation cancels the view's input) and a release the control never
// got leave no button held; the click and the moves after a cut-off leave
// the camera. No drag picks, orbits or moves the cube's corner. The frames
// are most of the step's time on a software renderer (mitcad#6550), so a
// drag has two moves: the one that starts it and one that goes on.
void TestDriver::testCubeNavigateControls() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("the cube's navigation controls require an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    QPointer<QWidget> pan;
    QPointer<QWidget> zoom;
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    CubePlace place;
    QMetaObject::Connection picked;
    int picks = 0;
    double panOne = 0.0;
    double zoomOne = 0.0;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->pan = state->view->findChild<QWidget*>(QStringLiteral("orientationCubePan"));
  state->zoom = state->view->findChild<QWidget*>(QStringLiteral("orientationCubeZoom"));
  if (!state->pan || !state->zoom || !state->pan->isVisible() || !state->zoom->isVisible()) {
    fail(m_line, QStringLiteral("the orientation cube shows no Pan and Zoom controls"));
    return;
  }
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  state->place = state->view->cubePlace();
  const std::weak_ptr<State> weak = state;
  state->picked = QObject::connect(state->view.data(), &OcctViewer::picked, state->view.data(),
                                   [weak](const Selection&, Qt::KeyboardModifiers, bool) {
                                     if (const auto alive = weak.lock()) {
                                       ++alive->picks;
                                     }
                                   });
  const auto use = [state](NavigationScheme scheme, double panSpeed, double zoomSpeed) {
    NavigationSettings settings = state->original;
    settings.scheme = scheme;
    settings.animate = false;
    settings.reverseZoom = false;
    settings.panSpeed = panSpeed;
    settings.zoomSpeed = zoomSpeed;
    if (scheme == NavigationScheme::Custom) {
      settings.customBindings = navigationBindings(NavigationScheme::Custom);
      for (NavigationBinding& row : settings.customBindings) {
        row.action = NavigationAction::None; // nothing bound: the controls still work
      }
    }
    state->view->setNavigation(settings);
    CameraState camera = state->camera;
    camera.eye = gp_Pnt(200, -300, 200);
    camera.target = gp_Pnt(0, 0, 0);
    camera.up = gp_Dir(0, 0, 1);
    camera.height = 200;
    state->view->setCamera(camera);
    state->view->settleCamera();
    state->before = state->view->camera();
    state->picks = 0;
  };
  const auto frame = [state] {
    state->view->grabFramebuffer();
    state->view->settleCamera();
  };
  // A mouse event on a control, `offset` from its middle.
  const auto send = [](QWidget* control, QEvent::Type type, QPointF offset, Qt::MouseButton button,
                       Qt::MouseButtons buttons) {
    const QPointF local = QRectF(control->rect()).center() + offset;
    QMouseEvent event(type, local, QPointF(control->mapTo(control->window(), local.toPoint())),
                      QPointF(control->mapToGlobal(local.toPoint())), button, buttons, Qt::NoModifier);
    QCoreApplication::sendEvent(control, &event);
  };
  // Pressed on the control, moved to `to` in two steps (a frame after
  // each: the first begins the drag, the second goes on with it), and let
  // go there with `release`.
  const auto drag = [send, frame](QWidget* control, QPointF to, bool release) {
    constexpr int kMoves = 2;
    send(control, QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::LeftButton);
    for (int step = 1; step <= kMoves; ++step) {
      send(control, QEvent::MouseMove, to * (step / static_cast<double>(kMoves)), Qt::NoButton, Qt::LeftButton);
      frame();
    }
    if (release) {
      send(control, QEvent::MouseButtonRelease, to, Qt::LeftButton, Qt::NoButton);
      frame();
    }
  };
  const auto direction = [](const CameraState& camera) { return gp_Vec(camera.eye, camera.target); };
  const auto sameCamera = [](const CameraState& a, const CameraState& b) {
    return a.eye.Distance(b.eye) < 1e-6 && a.target.Distance(b.target) < 1e-6 && a.up.Angle(b.up) < 1e-9 &&
           std::abs(a.height - b.height) < 1e-6;
  };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };
  // What every drag leaves: no button held, nothing picked, the corner where it was.
  const auto clean = [state, check](const QString& what) {
    return check(state->view->PressedMouseButtons() == Aspect_VKeyMouse_NONE && state->picks == 0 &&
                     state->view->cubePlace() == state->place,
                 QStringLiteral("%1 left a button held, picked or moved the cube's corner (%2 picks)")
                     .arg(what)
                     .arg(state->picks));
  };
  // Pan, in three mappings, and twice as far at pan speed 200 %.
  for (const NavigationScheme scheme :
       {NavigationScheme::MiddlePan, NavigationScheme::Trackpad, NavigationScheme::Custom}) {
    for (const double speed : {1.0, 2.0}) {
      if (speed == 2.0 && scheme != NavigationScheme::MiddlePan) {
        continue;
      }
      queue([state, use, drag, direction, check, clean, scheme, speed] {
        if (!state->view || !state->pan) return;
        use(scheme, speed, 1.0);
        drag(state->pan, QPointF(40, 24), true);
        const CameraState after = state->view->camera();
        const double moved = state->before.target.Distance(after.target);
        const QString which = QStringLiteral("scheme %1, pan speed %2").arg(int(scheme)).arg(speed);
        if (!check(moved > 1e-3 && direction(state->before).Angle(direction(after)) < 1e-6 &&
                       std::abs(std::log(after.height / state->before.height)) < 1e-6,
                   QStringLiteral("a drag of the cube's Pan did not pan alone (%1: moved %2 mm, height %3 to %4)")
                       .arg(which)
                       .arg(moved)
                       .arg(state->before.height)
                       .arg(after.height))) {
          return;
        }
        if (!clean(QStringLiteral("a drag of the cube's Pan (%1)").arg(which))) return;
        if (scheme == NavigationScheme::MiddlePan && speed == 1.0) {
          state->panOne = moved;
        } else if (speed == 2.0 && state->panOne > 0.0) {
          const double ratio = moved / state->panOne;
          check(ratio > 1.6 && ratio < 2.4,
                QStringLiteral("the cube's Pan did not follow the pan speed (200 %: %1 times as far)").arg(ratio));
        }
      });
    }
  }
  // Zoom: up in, down out, twice as much at zoom speed 200 %.
  for (const int way : {-1, 1}) {
    for (const double speed : {1.0, 2.0}) {
      if (speed == 2.0 && way == 1) {
        continue;
      }
      queue([state, use, drag, direction, check, clean, way, speed] {
        if (!state->view || !state->zoom) return;
        use(NavigationScheme::MiddlePan, 1.0, speed);
        drag(state->zoom, QPointF(0, 40 * way), true);
        const CameraState after = state->view->camera();
        const double change = std::log(after.height / state->before.height);
        const bool closer = way < 0;
        if (!check(direction(state->before).Angle(direction(after)) < 1e-6 &&
                       (closer ? change < -1e-4 : change > 1e-4),
                   QStringLiteral("a drag of the cube's Zoom %1 did not zoom %2 (height %3 to %4)")
                       .arg(closer ? QStringLiteral("up") : QStringLiteral("down"),
                            closer ? QStringLiteral("in") : QStringLiteral("out"))
                       .arg(state->before.height)
                       .arg(after.height))) {
          return;
        }
        if (!clean(QStringLiteral("a drag of the cube's Zoom"))) return;
        if (closer && speed == 1.0) {
          state->zoomOne = std::abs(change);
        } else if (speed == 2.0 && state->zoomOne > 0.0) {
          const double ratio = std::abs(change) / state->zoomOne;
          check(ratio > 1.5 && ratio < 2.5,
                QStringLiteral("the cube's Zoom did not follow the zoom speed (200 %: %1 times as much)").arg(ratio));
        }
      });
    }
  }
  // A click of either: the camera stays.
  queue([state, use, send, frame, sameCamera, check, clean] {
    if (!state->view || !state->pan || !state->zoom) return;
    use(NavigationScheme::MiddlePan, 1.0, 1.0);
    for (QWidget* control : {state->pan.data(), state->zoom.data()}) {
      send(control, QEvent::MouseButtonPress, {}, Qt::LeftButton, Qt::LeftButton);
      send(control, QEvent::MouseMove, QPointF(1, 1), Qt::NoButton, Qt::LeftButton);
      send(control, QEvent::MouseButtonRelease, QPointF(1, 1), Qt::LeftButton, Qt::NoButton);
      frame();
    }
    check(sameCamera(state->before, state->view->camera()), QStringLiteral("a click of the cube's Pan or Zoom moved the view"));
    clean(QStringLiteral("a click of the cube's Pan or Zoom"));
  });
  // Let go far from the control, over the view: the drag ends there.
  queue([state, use, send, frame, drag, sameCamera, check, clean] {
    if (!state->view || !state->pan) return;
    use(NavigationScheme::MiddlePan, 1.0, 1.0);
    drag(state->pan, QPointF(-300, 200), true);
    clean(QStringLiteral("a release of the cube's Pan away from it"));
    const CameraState ended = state->view->camera();
    send(state->pan, QEvent::MouseMove, QPointF(-200, 100), Qt::NoButton, Qt::NoButton);
    frame();
    check(sameCamera(ended, state->view->camera()), QStringLiteral("a move after the cube's Pan was let go still panned"));
  });
  // Cut off by the view (as a dialog or another window does): nothing held,
  // and the next moves of the still pressed button move nothing.
  queue([state, use, send, frame, drag, sameCamera, check] {
    if (!state->view || !state->zoom) return;
    use(NavigationScheme::MiddlePan, 1.0, 1.0);
    drag(state->zoom, QPointF(0, -30), false);
    state->view->setNavigation(state->view->navigation()); // cancels the view's input
    frame();
    const CameraState cut = state->view->camera();
    send(state->zoom, QEvent::MouseMove, QPointF(0, -80), Qt::NoButton, Qt::LeftButton);
    frame();
    send(state->zoom, QEvent::MouseButtonRelease, QPointF(0, -80), Qt::LeftButton, Qt::NoButton);
    frame();
    check(state->view->PressedMouseButtons() == Aspect_VKeyMouse_NONE && sameCamera(cut, state->view->camera()),
          QStringLiteral("a drag of the cube's Zoom went on after the view's input was cut off"));
  });
  // A release the control never got: the next move without the button ends it.
  queue([state, use, send, frame, drag, check] {
    if (!state->view || !state->pan) return;
    use(NavigationScheme::MiddlePan, 1.0, 1.0);
    drag(state->pan, QPointF(30, 0), false);
    send(state->pan, QEvent::MouseMove, QPointF(32, 0), Qt::NoButton, Qt::NoButton);
    frame();
    check(state->view->PressedMouseButtons() == Aspect_VKeyMouse_NONE,
          QStringLiteral("the cube's Pan held its drag after a release it never got"));
  });
  queue([state] {
    QObject::disconnect(state->picked);
    if (state->view) {
      state->view->setNavigation(state->original);
      state->view->setCamera(state->camera);
      state->view->settleCamera();
    }
    qInfo() << "Cube navigate controls: Pan panned in three mappings by the pan speed, Zoom zoomed up in and down "
               "out by the zoom speed; clicks, releases away, cut-off and lost releases left nothing held";
  });
}

// expect-default-touchpad-pan (mitcad#3794, GitHub mitcad/Mitcad#1312):
// the default mapping (Middle pan) through application events on the demo
// block. On Windows and Linux a two-finger scroll without keys that is
// recognized as a touchpad's (a scroll phase, or a touchpad device) pans
// without zooming; with Ctrl it zooms; a mouse wheel's notch, and a scroll
// with pixel deltas alone (not to be told from a smooth wheel's), zoom as
// before. On macOS Middle pan zooms with every scroll, as before.
void TestDriver::testDefaultTouchpadPan() {
  auto* window = qobject_cast<MainWindow*>(m_main.data());
  if (!window || window->modelBusy()) {
    fail(m_line, QStringLiteral("the default touchpad pan requires an idle document"));
    return;
  }
  struct State {
    QPointer<OcctViewer> view;
    NavigationSettings original;
    CameraState camera;
    CameraState before;
    QPointer<QPointingDevice> touchpad;
    QPointer<QPointingDevice> mouse;
  };
  auto state = std::make_shared<State>();
  state->view = &window->viewer();
  state->view->settleCamera();
  state->original = state->view->navigation();
  state->camera = state->view->camera();
  const QInputDevice::Capabilities caps = QInputDevice::Capability::Position | QInputDevice::Capability::Scroll;
  state->touchpad = new QPointingDevice(QStringLiteral("Test touchpad"), 9391, QInputDevice::DeviceType::TouchPad,
                                        QPointingDevice::PointerType::Finger, caps, 2, 0, QString(),
                                        QPointingDeviceUniqueId(), window);
  state->mouse = new QPointingDevice(QStringLiteral("Test mouse"), 9392, QInputDevice::DeviceType::Mouse,
                                     QPointingDevice::PointerType::Generic, caps, 1, 3, QString(),
                                     QPointingDeviceUniqueId(), window);
  const auto use = [state] {
    NavigationSettings settings = state->original;
    settings.scheme = NavigationScheme::MiddlePan;
    settings.animate = false; // the wheel zooms at once
    settings.zoomToCursor = false;
    settings.reverseZoom = false;
    settings.reversePanHorizontal = false;
    settings.reversePanVertical = false;
    settings.panSpeed = 1.0;
    settings.zoomSpeed = 1.0;
    settings.trackpadSpeed = 1.0;
    state->view->setNavigation(settings); // ends the last case's scroll drag
    CameraState camera = state->camera;
    camera.eye = gp_Pnt(200, -300, 200);
    camera.target = gp_Pnt(0, 0, 0);
    camera.up = gp_Dir(0, 0, 1);
    camera.height = 200;
    state->view->setCamera(camera);
    state->view->settleCamera();
    state->before = state->view->camera();
  };
  // A scroll's events at the view's middle, then a frame.
  const auto scroll = [state](const QPointingDevice* device, Qt::ScrollPhase phase, QPoint pixels, QPoint angle,
                              Qt::KeyboardModifiers keys) {
    const QPointF at(state->view->width() * 0.5, state->view->height() * 0.5);
    QWheelEvent event(at, QPointF(state->view->mapToGlobal(at.toPoint())), pixels, angle, Qt::NoButton, keys, phase,
                      false, Qt::MouseEventNotSynthesized,
                      device != nullptr ? device : QPointingDevice::primaryPointingDevice());
    QCoreApplication::sendEvent(state->view, &event);
  };
  const auto frame = [state] {
    state->view->grabFramebuffer();
    state->view->settleCamera();
  };
  const auto panned = [state] {
    const CameraState after = state->view->camera();
    return state->before.target.Distance(after.target) > 1e-3 &&
           std::abs(std::log(after.height / state->before.height)) < 1e-6;
  };
  const auto zoomed = [state] {
    const CameraState after = state->view->camera();
    return std::abs(std::log(after.height / state->before.height)) > 1e-4;
  };
  const auto check = [this](bool ok, const QString& why) {
    if (!ok) fail(m_line, why);
    return ok;
  };
  // Off macOS; there Middle pan is a choice the user made, and every scroll
  // zooms in it.
  const bool pans = navigationPansRecognizedTouchpad(NavigationScheme::MiddlePan);
  // A phase scroll without keys (Wayland's finger scroll).
  queue([state, use, scroll, frame, panned, zoomed, check, pans] {
    if (!state->view) return;
    use();
    scroll(nullptr, Qt::ScrollBegin, {}, {}, Qt::NoModifier);
    scroll(nullptr, Qt::ScrollUpdate, QPoint(12, 18), QPoint(16, 24), Qt::NoModifier);
    frame();
    scroll(nullptr, Qt::ScrollEnd, {}, {}, Qt::NoModifier);
    frame();
    check(pans ? panned() : zoomed(),
          pans ? QStringLiteral("the default mapping's two-finger scroll with a phase did not pan")
               : QStringLiteral("on macOS Middle pan's two-finger scroll did not zoom"));
  });
  // A touchpad device's wheel steps without keys (xcb's): pan; with Ctrl: zoom.
  for (const bool ctrl : {false, true}) {
    queue([state, use, scroll, frame, panned, zoomed, check, pans, ctrl] {
      if (!state->view || !state->touchpad) return;
      use();
      for (int step = 0; step < 2; ++step) {
        scroll(state->touchpad, Qt::NoScrollPhase, {}, QPoint(0, 120), ctrl ? Qt::ControlModifier : Qt::NoModifier);
      }
      frame();
      if (ctrl) {
        check(zoomed(), QStringLiteral("Ctrl and a touchpad's scroll did not zoom in the default mapping"));
      } else {
        check(pans ? panned() : zoomed(), QStringLiteral("a touchpad device's scroll in the default mapping did "
                                                          "not %1").arg(pans ? QStringLiteral("pan") : QStringLiteral("zoom")));
      }
    });
  }
  // A mouse wheel's notch, and pixel deltas alone from a generic device:
  // the wheel's zoom.
  for (const bool pixels : {false, true}) {
    queue([state, use, scroll, frame, zoomed, check, pixels] {
      if (!state->view || !state->mouse) return;
      use();
      scroll(state->mouse, Qt::NoScrollPhase, pixels ? QPoint(0, 20) : QPoint(), QPoint(0, 120), Qt::NoModifier);
      frame();
      check(zoomed(), pixels ? QStringLiteral("a scroll with pixel deltas alone did not zoom in the default mapping")
                             : QStringLiteral("a mouse wheel's notch did not zoom in the default mapping"));
    });
  }
  queue([state, pans] {
    if (state->view) {
      state->view->setNavigation(state->original);
      state->view->setCamera(state->camera);
      state->view->settleCamera();
    }
    delete state->touchpad.data();
    delete state->mouse.data();
    qInfo().noquote() << (pans ? QStringLiteral("Default touchpad pan: a recognized two-finger scroll panned, Ctrl, "
                                                "a mouse wheel and pixel deltas alone zoomed")
                               : QStringLiteral("Default touchpad pan: macOS Middle pan zoomed with every scroll"));
  });
}

} // namespace mitcad
