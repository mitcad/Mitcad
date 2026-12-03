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
  NAV_CHECK(!navigationBindingAllowed({Input::PointerMove, Qt::NoModifier, false, Action::Pan}));
  NAV_CHECK(!navigationBindingAllowed({Input::PointerMove, Qt::ShiftModifier, true, Action::Pan}));
  NAV_CHECK(navigationBindingAllowed({Input::PointerMove, Qt::ControlModifier, false, Action::Orbit}));

  // The editable canonical table is unique and never exposes left selection
  // drags or the orientation cube's private synthetic flags as navigation.
  auto custom = navigationBindings(NavigationScheme::Trackpad);
  NAV_CHECK(custom.size() == 41); // five inputs with each set of keys, and F4 + left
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
