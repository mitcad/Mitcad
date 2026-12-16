// SPDX-License-Identifier: MIT
#pragma once

#include <limits>

#include <QTemporaryDir>

#include "view/Navigation.hpp"

namespace mitcad::tests {

inline void navigationSettingsTests(void (*verify)(bool, const char*, int)) {
#define NAV_CHECK(expression) verify((expression), #expression, __LINE__)
  using Action = NavigationAction;
  using Input = NavigationInput;
  NavigationSettings settings;
  NAV_CHECK(settings.scheme == NavigationScheme::MiddlePan);
  NAV_CHECK(settings.orbitSpeed == 1.0 && settings.panSpeed == 1.0 && settings.zoomSpeed == 1.0 &&
            settings.trackpadSpeed == 1.0);
  NAV_CHECK(settings.turnStep == 15.0); // the arrow keys' step (mitcad#1211)
  NAV_CHECK(settings.orbitCenter == OrbitCenter::Model); // the orbit's center (mitcad#1791)
  NAV_CHECK(!settings.keepZoomOnFaces); // cube and face turns fit by default (mitcad#2684, mitcad#3096)
  NAV_CHECK(!settings.middleClickAccepts); // Middle click accepts is off by default (mitcad#4136)
  NAV_CHECK(!settings.orbitEdgeRoll);      // Roll near the edge is off by default (mitcad#5006)
  // View › Turntable: 30 degrees a second, a turn in 12 s (mitcad#3249).
  NAV_CHECK(settings.turntableSpeed == 30.0 && kTurntableDefaultSpeed == 30.0);
  NAV_CHECK(sanitizeTurntableSpeed(0.0) == 1.0 && sanitizeTurntableSpeed(1000.0) == 360.0 &&
            sanitizeTurntableSpeed(45.0) == 45.0 && sanitizeTurntableSpeed(std::numeric_limits<double>::quiet_NaN()) == 30.0);
  NAV_CHECK(orbitCenterFromId(QStringLiteral("cursor")) == OrbitCenter::Cursor &&
            orbitCenterFromId(QStringLiteral("model")) == OrbitCenter::Model &&
            orbitCenterFromId(QStringLiteral("other")) == OrbitCenter::Model);
  NAV_CHECK(sanitizeTurnStep(0.0) == 1.0 && sanitizeTurnStep(120.0) == 90.0 && sanitizeTurnStep(22.5) == 22.5 &&
            sanitizeTurnStep(std::numeric_limits<double>::quiet_NaN()) == 15.0);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ShiftModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::LeftButton, Qt::NoModifier) == Action::None);
  settings.scheme = NavigationScheme::MiddleOrbit;
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::NoModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ControlModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ShiftModifier) == Action::Zoom);
  settings.scheme = NavigationScheme::AltButtons;
  NAV_CHECK(navigationAction(settings, Input::LeftButton, Qt::AltModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::AltModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::RightButton, Qt::AltModifier) == Action::Zoom);
  settings.scheme = NavigationScheme::RightOrbit;
  NAV_CHECK(navigationAction(settings, Input::RightButton, Qt::NoModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::RightButton, Qt::ShiftModifier) == Action::Pan);
  settings.scheme = NavigationScheme::MiddlePanF4;
  NAV_CHECK(navigationAction(settings, Input::LeftButton, Qt::NoModifier, true) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::LeftButton, Qt::ShiftModifier, true) == Action::Orbit);
  settings.scheme = NavigationScheme::Trackpad;
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::NoModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::AltModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::AltModifier | Qt::ShiftModifier) == Action::Zoom);
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::ControlModifier) == Action::Zoom);
  settings.scheme = NavigationScheme::TrackpadShift;
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::ShiftModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::AltModifier) == Action::Zoom);
  // Pointer moves with every button up (mitcad#2784): only their own
  // scheme binds them; a move without a key is the hover in every scheme.
  for (const auto scheme : {NavigationScheme::MiddlePan, NavigationScheme::AltButtons, NavigationScheme::MiddlePanF4,
                            NavigationScheme::MiddleOrbit, NavigationScheme::RightOrbit, NavigationScheme::Trackpad,
                            NavigationScheme::TrackpadShift}) {
    settings.scheme = scheme;
    for (const NavigationBinding& binding : navigationBindings(scheme)) {
      if (binding.input == Input::PointerMove) {
        NAV_CHECK(binding.action == Action::None);
      }
    }
    NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::ShiftModifier) == Action::None);
  }
  settings.scheme = NavigationScheme::PointerMove;
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::ShiftModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::AltModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::ControlModifier | Qt::ShiftModifier) == Action::Zoom);
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::NoModifier) == Action::None);
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::ControlModifier) == Action::None);
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::AltModifier | Qt::ShiftModifier) == Action::None);
  // A Meta or keypad flag beside the keys changes nothing (Control on macOS).
  NAV_CHECK(navigationAction(settings, Input::PointerMove, Qt::ShiftModifier | Qt::KeypadModifier) == Action::Pan);
  // The rest is the Alt-orbit Trackpad scheme's.
  NavigationSettings trackpad;
  trackpad.scheme = NavigationScheme::Trackpad;
  for (const NavigationBinding& binding : navigationBindings(NavigationScheme::Trackpad)) {
    if (binding.input != Input::PointerMove) {
      NAV_CHECK(navigationAction(settings, binding.input, binding.modifiers, binding.f4) ==
                navigationAction(trackpad, binding.input, binding.modifiers, binding.f4));
    }
  }
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::NoModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::TrackpadScroll, Qt::AltModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::LeftButton, Qt::AltModifier) == Action::Orbit);
  NAV_CHECK(navigationScrollFollowsTable(NavigationScheme::PointerMove) &&
            navigationScrollFollowsTable(NavigationScheme::Trackpad) &&
            navigationScrollFollowsTable(NavigationScheme::Custom) &&
            !navigationScrollFollowsTable(NavigationScheme::MiddlePan));
  // The default mapping's recognized two-finger pan (mitcad#3794, GitHub
  // mitcad/Mitcad#1312): on Windows and Linux Middle pan's plain scroll row
  // says Pan and its rows with keys still zoom; on macOS (whose default is
  // Trackpad) and in every other scheme the table stays as it was.
  {
    NavigationSettings middlePan;
    middlePan.scheme = NavigationScheme::MiddlePan;
#ifdef Q_OS_MACOS
    NAV_CHECK(!navigationPansRecognizedTouchpad(NavigationScheme::MiddlePan));
    NAV_CHECK(navigationAction(middlePan, Input::TrackpadScroll, Qt::NoModifier) == Action::Zoom);
#else
    NAV_CHECK(navigationPansRecognizedTouchpad(NavigationScheme::MiddlePan));
    NAV_CHECK(navigationAction(middlePan, Input::TrackpadScroll, Qt::NoModifier) == Action::Pan);
#endif
    for (const auto keys : {Qt::KeyboardModifiers(Qt::ShiftModifier), Qt::KeyboardModifiers(Qt::ControlModifier),
                            Qt::KeyboardModifiers(Qt::AltModifier)}) {
      NAV_CHECK(navigationAction(middlePan, Input::TrackpadScroll, keys) == Action::Zoom);
    }
    for (const NavigationScheme other :
         {NavigationScheme::AltButtons, NavigationScheme::MiddlePanF4, NavigationScheme::MiddleOrbit,
          NavigationScheme::RightOrbit, NavigationScheme::Trackpad, NavigationScheme::TrackpadShift,
          NavigationScheme::Custom, NavigationScheme::PointerMove, NavigationScheme::MiddleOrbitShiftPan,
          NavigationScheme::MiddleRightOrbit, NavigationScheme::MiddleRightTapZoom,
          NavigationScheme::MiddlePanCtrlShiftZoom}) {
      NAV_CHECK(!navigationPansRecognizedTouchpad(other));
    }
    NavigationSettings middlePanF4;
    middlePanF4.scheme = NavigationScheme::MiddlePanF4; // the I preset keeps zooming
    NAV_CHECK(navigationAction(middlePanF4, Input::TrackpadScroll, Qt::NoModifier) == Action::Zoom);
    // What recognizes a touchpad's scroll: a phase, a touchpad device or
    // two fingers on a Windows precision touchpad; nothing else (pixel
    // deltas alone, a wheel's steps) does.
    NAV_CHECK(!recognizedTouchpadScroll(TouchpadScrollEvidence{}));
    NAV_CHECK(recognizedTouchpadScroll(TouchpadScrollEvidence{true, false, false}));
    NAV_CHECK(recognizedTouchpadScroll(TouchpadScrollEvidence{false, true, false}));
    NAV_CHECK(recognizedTouchpadScroll(TouchpadScrollEvidence{false, false, true}));
    NAV_CHECK(QLatin1String(touchpadScrollEvidenceName(TouchpadScrollEvidence{false, true, false})) ==
              QLatin1String("touchpad device"));
  }
  // The named presets' own schemes (mitcad#3138).
  settings.scheme = NavigationScheme::MiddleOrbitShiftPan;
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::NoModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ShiftModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ControlModifier) == Action::Zoom);
  settings.scheme = NavigationScheme::MiddlePanCtrlShiftZoom;
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ShiftModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ControlModifier | Qt::ShiftModifier) == Action::Zoom);
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::ControlModifier) == Action::None);
  settings.scheme = NavigationScheme::MiddleRightTapZoom;
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
  NAV_CHECK(navigationAction(settings, Input::MiddleRightButtons, Qt::NoModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::MiddleRightTap, Qt::NoModifier) == Action::Zoom);
  NAV_CHECK(navigationAction(settings, Input::RightButton, Qt::NoModifier) == Action::None); // the menu's
  NAV_CHECK(navigationAction(settings, Input::MiddleRightButtons, Qt::ShiftModifier) == Action::None);
  settings.scheme = NavigationScheme::MiddleRightOrbit;
  NAV_CHECK(navigationAction(settings, Input::MiddleRightButtons, Qt::NoModifier) == Action::Orbit);
  NAV_CHECK(navigationAction(settings, Input::MiddleRightTap, Qt::NoModifier) == Action::None);
  // The middle and the right button's rows: without keys only; no earlier
  // scheme binds them.
  NAV_CHECK(navigationBindingAllowed({Input::MiddleRightButtons, Qt::NoModifier, false, Action::Orbit}));
  NAV_CHECK(navigationBindingAllowed({Input::MiddleRightTap, Qt::NoModifier, false, Action::Zoom}));
  NAV_CHECK(!navigationBindingAllowed({Input::MiddleRightButtons, Qt::ControlModifier, false, Action::Orbit}));
  NAV_CHECK(!navigationBindingAllowed({Input::MiddleRightTap, Qt::NoModifier, true, Action::Zoom}));
  for (const auto scheme : {NavigationScheme::MiddlePan, NavigationScheme::AltButtons, NavigationScheme::MiddlePanF4,
                            NavigationScheme::MiddleOrbit, NavigationScheme::RightOrbit, NavigationScheme::Trackpad,
                            NavigationScheme::TrackpadShift, NavigationScheme::PointerMove}) {
    for (const NavigationBinding& binding : navigationBindings(scheme)) {
      if (navigationInputIsChord(binding.input)) {
        NAV_CHECK(binding.action == Action::None);
      }
    }
  }
  // The presets: SW and I are earlier schemes, the others their own; only
  // F's double-click fits; the middle click's actions.
  {
    NavigationSettings named;
    for (const NavigationPresetSpec& spec : kNavigationPresets) {
      NAV_CHECK(navigationPresetFromId(QLatin1String(spec.id)) == spec.preset);
      named.scheme = spec.scheme;
      named.preset = spec.preset;
      NAV_CHECK(navigationPresetInEffect(named) == spec.preset);
      NAV_CHECK(navigationMiddleDoubleClickFits(named) == (spec.preset == NavigationPreset::F));
      // Only CA's double-click begun in empty space fits (mitcad#3397); its
      // first click's hit comes from the preset's middle click, so such a
      // preset has one, and it does not fit everywhere as well.
      NAV_CHECK(navigationMiddleDoubleClickFitsOnEmpty(named) == (spec.preset == NavigationPreset::Ca));
      NAV_CHECK(!spec.middleDoubleClickFitsOnEmpty ||
                (spec.middleClick != MiddleClickAction::None && !spec.middleDoubleClickFits));
      NAV_CHECK(navigationAction(named, Input::LeftButton, Qt::NoModifier) == Action::None);
    }
    NAV_CHECK(navigationPresetFromId(QStringLiteral("other")) == NavigationPreset::None);
    named.scheme = NavigationScheme::MiddleOrbit;
    named.preset = NavigationPreset::Sw;
    NAV_CHECK(navigationMiddleClick(named) == MiddleClickAction::OrbitCenter);
    named.preset = NavigationPreset::None; // the same scheme by its own name
    NAV_CHECK(navigationMiddleClick(named) == MiddleClickAction::None && !navigationMiddleDoubleClickFits(named));
    NAV_CHECK(!navigationMiddleDoubleClickFitsOnEmpty(named));
    named.preset = NavigationPreset::Ca; // a preset of another scheme: none
    NAV_CHECK(navigationPresetInEffect(named) == NavigationPreset::None);
    named.scheme = NavigationScheme::MiddleRightTapZoom;
    named.preset = NavigationPreset::None; // a preset's own scheme stands for it
    NAV_CHECK(navigationPresetInEffect(named) == NavigationPreset::Ca);
    NAV_CHECK(navigationMiddleClick(named) == MiddleClickAction::CenterAndOrbitCenter);
    NAV_CHECK(navigationMiddleDoubleClickFitsOnEmpty(named) && !navigationMiddleDoubleClickFits(named));
    named.scheme = NavigationScheme::MiddleRightOrbit;
    NAV_CHECK(navigationMiddleClick(named) == MiddleClickAction::Center);
    NAV_CHECK(!navigationMiddleDoubleClickFitsOnEmpty(named)); // FC: the home view
    named.scheme = NavigationScheme::Custom;
    NAV_CHECK(navigationPresetInEffect(named) == NavigationPreset::None);
  }
  NAV_CHECK(!navigationBindingAllowed({Input::PointerMove, Qt::NoModifier, false, Action::Pan}));
  NAV_CHECK(!navigationBindingAllowed({Input::PointerMove, Qt::ShiftModifier, true, Action::Pan}));
  NAV_CHECK(navigationBindingAllowed({Input::PointerMove, Qt::ControlModifier, false, Action::Orbit}));

  // The editable canonical table is unique and never exposes left selection
  // drags or the orientation cube's private synthetic flags as navigation.
  auto custom = navigationBindings(NavigationScheme::Trackpad);
  // Five inputs with each set of keys, F4 + left, the middle and the right
  // button together twice (mitcad#3138), the left and the right button
  // together (mitcad#3864) and three fingers slid (mitcad#3398).
  NAV_CHECK(custom.size() == 45);
  for (qsizetype i = 0; i < custom.size(); ++i) {
    for (qsizetype j = i + 1; j < custom.size(); ++j) {
      NAV_CHECK(custom[i].input != custom[j].input || custom[i].modifiers != custom[j].modifiers ||
                custom[i].f4 != custom[j].f4);
    }
    if (custom[i].input == Input::MiddleButton && custom[i].modifiers == Qt::NoModifier) {
      custom[i].action = Action::Zoom;
    }
  }
  settings.scheme = NavigationScheme::Custom;
  settings.customBindings = custom;
  NAV_CHECK(navigationAction(settings, Input::MiddleButton, Qt::NoModifier) == Action::Zoom);
  settings.customBindings.prepend({Input::LeftButton, Qt::NoModifier, false, Action::Orbit});
  NAV_CHECK(navigationAction(settings, Input::LeftButton, Qt::NoModifier) == Action::None);
  NAV_CHECK(!navigationBindingAllowed({Input::LeftButton, Qt::ShiftModifier, false, Action::Orbit}));
  NAV_CHECK(!navigationBindingAllowed({Input::LeftButton, Qt::ControlModifier, false, Action::Orbit}));
  NAV_CHECK(!navigationBindingAllowed({Input::LeftButton, Qt::MetaModifier, false, Action::Orbit}));
  NAV_CHECK(!navigationBindingAllowed({Input::MiddleButton, Qt::NoModifier, true, Action::Orbit}));
  NAV_CHECK(navigationBindingAllowed({Input::LeftButton, Qt::NoModifier, true, Action::Pan}));
  NAV_CHECK(sanitizeNavigationSpeed(-1.0) == 0.1);
  NAV_CHECK(sanitizeNavigationSpeed(100.0) == 4.0);
  NAV_CHECK(sanitizeNavigationSpeed(std::numeric_limits<double>::quiet_NaN()) == 1.0);
  NAV_CHECK(sanitizeNavigationSpeed(std::numeric_limits<double>::infinity()) == 1.0);

  // The two-finger scroll's directions (mitcad#1873): off by default; each
  // pan axis reversed on its own, the orbit as a whole, zoom never.
  {
    NavigationSettings scroll;
    NAV_CHECK(!scroll.reversePanHorizontal && !scroll.reversePanVertical && !scroll.reverseScrollOrbit);
    const QPointF delta(3.0, -5.0);
    for (const Action action : {Action::Pan, Action::Orbit, Action::Zoom, Action::None}) {
      NAV_CHECK(scrollDragDelta(scroll, action, delta) == delta);
    }
    scroll.reversePanHorizontal = true;
    NAV_CHECK(scrollDragDelta(scroll, Action::Pan, delta) == QPointF(-3.0, -5.0));
    NAV_CHECK(scrollDragDelta(scroll, Action::Orbit, delta) == delta);
    scroll.reversePanHorizontal = false;
    scroll.reversePanVertical = true;
    NAV_CHECK(scrollDragDelta(scroll, Action::Pan, delta) == QPointF(3.0, 5.0));
    NAV_CHECK(scrollDragDelta(scroll, Action::Orbit, delta) == delta);
    scroll.reversePanHorizontal = true;
    NAV_CHECK(scrollDragDelta(scroll, Action::Pan, delta) == QPointF(-3.0, 5.0));
    NAV_CHECK(scrollDragDelta(scroll, Action::Zoom, delta) == delta);
    scroll.reversePanHorizontal = false;
    scroll.reversePanVertical = false;
    scroll.reverseScrollOrbit = true;
    NAV_CHECK(scrollDragDelta(scroll, Action::Orbit, delta) == QPointF(-3.0, 5.0));
    NAV_CHECK(scrollDragDelta(scroll, Action::Pan, delta) == delta);
    NAV_CHECK(scrollDragDelta(scroll, Action::Zoom, delta) == delta);
  }

  // Three fingers slid on a trackpad (mitcad#3398, GitHub
  // mitcad/Mitcad#1084): one row without keys, unassigned in every scheme
  // (the presets and the two-finger scroll stay as they were); a Custom
  // table binds it to Orbit, and the table keeps it over a restart.
  {
    for (int scheme = 0; scheme <= int(NavigationScheme::MiddlePanCtrlShiftZoom); ++scheme) {
      int rows = 0;
      for (const auto& row : navigationBindings(NavigationScheme(scheme))) {
        if (row.input == Input::ThreeFingerScroll) {
          ++rows;
          NAV_CHECK(row.modifiers == Qt::NoModifier && !row.f4 && row.action == Action::None);
        }
      }
      NAV_CHECK(rows == 1);
      NavigationSettings each;
      each.scheme = NavigationScheme(scheme);
      if (each.scheme == NavigationScheme::Custom) {
        each.customBindings = navigationBindings(NavigationScheme::Custom);
      }
      NAV_CHECK(navigationAction(each, Input::ThreeFingerScroll, Qt::NoModifier) == Action::None);
    }
    NAV_CHECK(navigationBindingAllowed({Input::ThreeFingerScroll, Qt::NoModifier, false, Action::Orbit}));
    NAV_CHECK(!navigationBindingAllowed({Input::ThreeFingerScroll, Qt::ShiftModifier, false, Action::Orbit}));
    NAV_CHECK(!navigationBindingAllowed({Input::ThreeFingerScroll, Qt::NoModifier, true, Action::Orbit}));
    NavigationSettings oneHand;
    oneHand.scheme = NavigationScheme::Custom;
    oneHand.customBindings = navigationBindings(NavigationScheme::Trackpad);
    for (auto& row : oneHand.customBindings) {
      if (row.input == Input::ThreeFingerScroll) {
        row.action = Action::Orbit;
      }
    }
    NAV_CHECK(navigationAction(oneHand, Input::ThreeFingerScroll, Qt::NoModifier) == Action::Orbit);
    NAV_CHECK(navigationAction(oneHand, Input::ThreeFingerScroll, Qt::AltModifier) == Action::None);
    NAV_CHECK(navigationAction(oneHand, Input::TrackpadScroll, Qt::NoModifier) == Action::Pan);
    NAV_CHECK(navigationAction(oneHand, Input::TrackpadScroll, Qt::AltModifier) == Action::Orbit);
    NAV_CHECK(navigationAction(oneHand, Input::RightButton, Qt::NoModifier) == Action::Orbit);
    QTemporaryDir threeDirectory;
    NAV_CHECK(threeDirectory.isValid());
    const auto threePath = threeDirectory.filePath(QStringLiteral("three-finger.ini"));
    {
      QSettings store(threePath, QSettings::IniFormat);
      saveNavigationDetails(store, oneHand);
      store.sync();
    }
    {
      QSettings store(threePath, QSettings::IniFormat);
      NavigationSettings reopened;
      reopened.scheme = NavigationScheme::Custom;
      loadNavigationDetails(store, reopened);
      NAV_CHECK(navigationAction(reopened, Input::ThreeFingerScroll, Qt::NoModifier) == Action::Orbit);
      NAV_CHECK(navigationAction(reopened, Input::TrackpadScroll, Qt::NoModifier) == Action::Pan);
      // A table saved before the row existed loads with it unassigned.
      store.setValue(QStringLiteral("view/navigationBindings"),
                     QByteArrayLiteral("[{\"input\":1,\"modifiers\":0,\"f4\":false,\"action\":3}]"));
      loadNavigationDetails(store, reopened);
      NAV_CHECK(navigationAction(reopened, Input::MiddleButton, Qt::NoModifier) == Action::Zoom);
      NAV_CHECK(navigationAction(reopened, Input::ThreeFingerScroll, Qt::NoModifier) == Action::None);
    }
    // Offered where the platform delivers a three-finger slide as a gesture.
    NAV_CHECK(threeFingerScrollDelivered(QStringLiteral("xcb")));
    NAV_CHECK(threeFingerScrollDelivered(QStringLiteral("wayland")));
    NAV_CHECK(threeFingerScrollDelivered(QStringLiteral("wayland-egl")));
    NAV_CHECK(!threeFingerScrollDelivered(QStringLiteral("cocoa")));
    NAV_CHECK(!threeFingerScrollDelivered(QStringLiteral("windows")));
    NAV_CHECK(!threeFingerScrollDelivered(QStringLiteral("offscreen")));
  }

  QTemporaryDir directory;
  NAV_CHECK(directory.isValid());
  const auto path = directory.filePath(QStringLiteral("navigation.ini"));
  {
    QSettings store(path, QSettings::IniFormat);
    NavigationSettings fresh;
    loadNavigationDetails(store, fresh);
    NAV_CHECK(fresh.customBindings.isEmpty());
    NAV_CHECK(!fresh.reversePanHorizontal && !fresh.reversePanVertical && !fresh.reverseScrollOrbit);
    fresh.scheme = NavigationScheme::MiddleOrbit;
    saveNavigationDetails(store, fresh);
    NAV_CHECK(!store.contains(QStringLiteral("view/navigationBindings")));
    NavigationSettings reopened;
    reopened.scheme = NavigationScheme::MiddleOrbit;
    loadNavigationDetails(store, reopened);
    NAV_CHECK(reopened.customBindings.isEmpty());
    // A damaged Custom id with no table still recovers usable bindings.
    reopened.scheme = NavigationScheme::Custom;
    loadNavigationDetails(store, reopened);
    NAV_CHECK(!reopened.customBindings.isEmpty());
    NAV_CHECK(navigationAction(reopened, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
  }
  // A named preset survives a restart while its scheme is the one chosen
  // (mitcad#3138); its scheme chosen by name forgets it.
  {
    QSettings store(path, QSettings::IniFormat);
    NavigationSettings named;
    named.scheme = NavigationScheme::MiddleOrbit;
    named.preset = NavigationPreset::Sw;
    saveNavigationDetails(store, named);
    NAV_CHECK(store.value(QStringLiteral("view/navigationPreset")).toString() == QStringLiteral("sw"));
    NavigationSettings reopened;
    reopened.scheme = NavigationScheme::MiddleOrbit;
    loadNavigationDetails(store, reopened);
    NAV_CHECK(reopened.preset == NavigationPreset::Sw);
    reopened.scheme = NavigationScheme::MiddlePan; // another scheme saved by a later version's list
    loadNavigationDetails(store, reopened);
    NAV_CHECK(reopened.preset == NavigationPreset::None);
    named.preset = NavigationPreset::None;
    saveNavigationDetails(store, named);
    NAV_CHECK(!store.contains(QStringLiteral("view/navigationPreset")));
  }
  {
    QSettings store(path, QSettings::IniFormat);
    settings.orbitSpeed = 0.5;
    settings.panSpeed = 2.5;
    settings.zoomSpeed = 3.0;
    settings.trackpadSpeed = 0.25;
    settings.turnStep = 30.0;
    settings.orbitCenter = OrbitCenter::Cursor;
    settings.reversePanVertical = true; // mitcad#1873
    settings.reverseScrollOrbit = true;
    settings.keepZoomOnFaces = true; // mitcad#2684
    settings.turntableSpeed = 90.0; // mitcad#3249
    settings.middleClickAccepts = true; // mitcad#4136
    settings.orbitEdgeRoll = true;      // mitcad#5006
    saveNavigationDetails(store, settings);
    store.sync();
    NAV_CHECK(store.status() == QSettings::NoError);
  }
  // A fresh settings object/reader exercises a restart rather than retaining
  // shared table state from the writer.
  {
    QSettings store(path, QSettings::IniFormat);
    NavigationSettings loaded;
    loaded.scheme = NavigationScheme::Custom;
    loadNavigationDetails(store, loaded);
    NAV_CHECK(navigationAction(loaded, Input::MiddleButton, Qt::NoModifier) == Action::Zoom);
    NAV_CHECK(navigationAction(loaded, Input::TrackpadScroll, Qt::AltModifier) == Action::Orbit);
    NAV_CHECK(navigationAction(loaded, Input::LeftButton, Qt::NoModifier) == Action::None);
    NAV_CHECK(loaded.orbitSpeed == 0.5 && loaded.panSpeed == 2.5 && loaded.zoomSpeed == 3.0 &&
              loaded.trackpadSpeed == 0.25);
    NAV_CHECK(loaded.turnStep == 30.0);
    NAV_CHECK(loaded.orbitCenter == OrbitCenter::Cursor);
    NAV_CHECK(store.value(QStringLiteral("view/orbitCenter")).toString() == QStringLiteral("cursor"));
    NAV_CHECK(!loaded.reversePanHorizontal && loaded.reversePanVertical && loaded.reverseScrollOrbit);
    NAV_CHECK(store.value(QStringLiteral("view/reversePanVertical")).toBool() &&
              !store.value(QStringLiteral("view/reversePanHorizontal")).toBool());
    NAV_CHECK(scrollDragDelta(loaded, Action::Pan, QPointF(2.0, 4.0)) == QPointF(2.0, -4.0));
    NAV_CHECK(loaded.keepZoomOnFaces && store.value(QStringLiteral("view/keepZoomOnFaces")).toBool());
    NAV_CHECK(loaded.turntableSpeed == 90.0 && store.value(QStringLiteral("view/turntableSpeed")).toDouble() == 90.0);
    // Middle click accepts is kept across starts (mitcad#4136).
    NAV_CHECK(loaded.middleClickAccepts && store.value(QStringLiteral("view/middleClickAccepts")).toBool());
    // Roll near the edge is kept across starts (mitcad#5006).
    NAV_CHECK(loaded.orbitEdgeRoll && store.value(QStringLiteral("view/orbitEdgeRoll")).toBool());
    store.setValue(QStringLiteral("view/turntableSpeed"), QStringLiteral("invalid"));
    loadNavigationDetails(store, loaded);
    NAV_CHECK(loaded.turntableSpeed == 30.0); // no number: the default
    store.setValue(QStringLiteral("view/turntableSpeed"), 5000.0);
    loadNavigationDetails(store, loaded);
    NAV_CHECK(loaded.turntableSpeed == 360.0); // clamped
    store.setValue(QStringLiteral("view/orbitCenter"), QStringLiteral("invalid"));
    store.setValue(QStringLiteral("view/orbitSpeed"), QStringLiteral("invalid"));
    store.setValue(QStringLiteral("view/panSpeed"), -100.0);
    store.setValue(QStringLiteral("view/turnStep"), QStringLiteral("invalid"));
    store.setValue(QStringLiteral("view/navigationBindings"), QByteArrayLiteral(
        "[{\"input\":0,\"modifiers\":0,\"f4\":false,\"action\":1},"
        "{\"input\":999,\"modifiers\":0,\"f4\":false,\"action\":1},"
        "{\"input\":1,\"modifiers\":0,\"f4\":false,\"action\":999}]"));
    loadNavigationDetails(store, loaded);
    NAV_CHECK(loaded.orbitSpeed == 1.0 && loaded.panSpeed == 0.1 && loaded.turnStep == 15.0);
    NAV_CHECK(loaded.orbitCenter == OrbitCenter::Model); // an unknown id: Model
    NAV_CHECK(navigationAction(loaded, Input::LeftButton, Qt::NoModifier) == Action::None);
    NAV_CHECK(navigationAction(loaded, Input::MiddleButton, Qt::NoModifier) == Action::Pan);
  }
#undef NAV_CHECK
}

} // namespace mitcad::tests
