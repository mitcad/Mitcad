// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <cmath>
#include <optional>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPointF>
#include <QSettings>
#include <QString>
#include <QVector>
#include <Qt>

#include "MouseGestures.hpp"
#include "SpaceMouseNavigation.hpp"

namespace mitcad {

// Preset indices remain stable for settings written before named schemes;
// a new preset is appended (the settings keep the scheme's id, not its
// index). PointerMove (mitcad#2784, GitHub mitcad/Mitcad#737): the Alt-orbit
// Trackpad preset, and with every pointer button up Shift + a pointer move
// pans, Alt + a move orbits and Ctrl + Shift + a move zooms.
// The schemes of the named presets (mitcad#3138, NavigationPreset below)
// that no earlier scheme gives: MiddleOrbitShiftPan (middle orbits, Shift +
// middle pans, Ctrl + middle zooms), MiddleRightOrbit (middle pans, the
// middle and the right button together orbit), MiddleRightTapZoom (the same,
// and a right tap with the middle held zooms) and MiddlePanCtrlShiftZoom
// (middle pans, Shift + middle orbits, Ctrl + Shift + middle zooms). Only
// their presets show them in Preferences.
enum class NavigationScheme {
  MiddlePan, AltButtons, MiddlePanF4, MiddleOrbit, RightOrbit, Trackpad, TrackpadShift, Custom, PointerMove,
  MiddleOrbitShiftPan, MiddleRightOrbit, MiddleRightTapZoom, MiddlePanCtrlShiftZoom,
};

enum class NavigationAction { None, Orbit, Pan, Zoom };
// PointerMove (mitcad#2784): the pointer moved with every button up (a
// mouse, one finger on a trackpad), with the keys of its row held; the rows
// without a key are reserved for the hover.
// MiddleRightButtons (mitcad#3138): the middle and the right button held
// together and dragged. MiddleRightTap: the middle button dragged after a
// tap of the right one while it was held (view/MiddleRightChord.hpp). Both
// without keys only.
// ThreeFingerScroll (mitcad#3398, GitHub mitcad/Mitcad#1084): three fingers
// slid on a trackpad, as the platform hands the view a continuous swipe of
// three fingers (threeFingerScrollDelivered), or as MitCad reads them from
// raw macOS contacts (mitcad#3622) or a Windows precision touchpad
// (mitcad#3624); without keys only, and no scheme binds it: a Custom table may.
// LeftRightButtons (mitcad#3864): the left and the right button held
// together and dragged (view/LeftRightChord.hpp); without keys only, and
// no scheme binds it: a Custom table may. Its number comes after every
// earlier input's, so that saved tables keep theirs; the table lists it
// before the three-finger row.
enum class NavigationInput {
  LeftButton, MiddleButton, RightButton, TrackpadScroll, PointerMove, MiddleRightButtons, MiddleRightTap,
  ThreeFingerScroll, LeftRightButtons,
};

// Whether a row is one of two buttons held together: the middle and the
// right button's (mitcad#3138), the left and the right button's
// (mitcad#3864).
inline bool navigationInputIsChord(NavigationInput input) {
  return input == NavigationInput::MiddleRightButtons || input == NavigationInput::MiddleRightTap ||
         input == NavigationInput::LeftRightButtons;
}

// Whether the platform's windowing hands the view a three-finger slide as a
// gesture of its own (mitcad#3398), so that Preferences offers its row:
// - Linux, xcb (X input 2.4 gestures) and Wayland (the pointer gestures
//   protocol): Qt gives a swipe of three or more fingers as pan gestures
//   with their finger count (QNativeGestureEvent::fingerCount), a
//   two-finger slide stays a scroll. A desktop that keeps three-finger
//   swipes for itself (its workspace switch or overview) gets them, and the
//   view nothing.
// - macOS: Qt gives no continuous gesture of three fingers, but Cocoa
//   forwards the touchpad contacts to the view (OcctViewer::macTrackpadTouch).
// - Windows: a precision touchpad's three-finger gestures go to the system,
//   and set to do nothing there, they reach no application as gestures;
//   MitCad reads the touchpad's own reports instead (mitcad#3624,
//   threeFingerScrollOffer).
// Other platforms (the tests' offscreen one included) do not offer it.
inline bool threeFingerScrollDelivered(const QString& platform) {
  return platform == QLatin1String("xcb") || platform.startsWith(QLatin1String("wayland"));
}

// How Preferences offers the Three-finger scroll row (mitcad#3624):
// Hidden, Offered (the row's action is what three fingers do), or
// SystemKeepsIt (shown, its action disabled: the system uses three-finger
// swipes itself, so they never reach MitCad).
enum class ThreeFingerOffer { Hidden, Offered, SystemKeepsIt };

// The offer on `platform`: where Qt delivers the slide as a gesture
// (threeFingerScrollDelivered) or where it delivers raw Cocoa touchpad
// contacts, Offered; on Windows ("windows"), where
// MitCad reads a precision touchpad's contacts itself
// (platform/PrecisionTouchpad.hpp), Hidden without such a touchpad,
// SystemKeepsIt while Windows' own three-finger swipes are not set to
// Nothing (`systemSwipesOff`), else Offered; elsewhere Hidden.
inline ThreeFingerOffer threeFingerScrollOffer(const QString& platform, bool precisionTouchpad,
                                               bool systemSwipesOff) {
  if (threeFingerScrollDelivered(platform) || platform == QLatin1String("cocoa")) {
    return ThreeFingerOffer::Offered;
  }
  if (platform == QLatin1String("windows") && precisionTouchpad) {
    return systemSwipesOff ? ThreeFingerOffer::Offered : ThreeFingerOffer::SystemKeepsIt;
  }
  return ThreeFingerOffer::Hidden;
}

// Whether a two-finger trackpad scroll follows the scheme's table (pans,
// orbits or zooms as its rows say); in the other schemes every scroll zooms
// (but see navigationPansRecognizedTouchpad).
inline bool navigationScrollFollowsTable(NavigationScheme scheme) {
  return scheme == NavigationScheme::Trackpad || scheme == NavigationScheme::TrackpadShift ||
         scheme == NavigationScheme::PointerMove || scheme == NavigationScheme::Custom;
}

// The default mapping's two-finger pan (mitcad#3794, GitHub
// mitcad/Mitcad#1312): on Windows and Linux, whose default is Middle pan,
// a two-finger scroll without keys that the view recognizes as a
// touchpad's (recognizedTouchpadScroll) pans, as in the Trackpad schemes;
// a scroll with keys, a mouse wheel's, and one that cannot be told from a
// wheel's zoom as the wheel does. Its table's Two-finger scroll row without
// keys says Pan. On macOS, whose default is Trackpad, Middle pan is a
// choice the user made, and every scroll zooms in it as before.
inline bool navigationPansRecognizedTouchpad(NavigationScheme scheme) {
#ifdef Q_OS_MACOS
  (void)scheme;
  return false;
#else
  return scheme == NavigationScheme::MiddlePan;
#endif
}

// What tells a touchpad's two-finger scroll from a mouse wheel's
// (mitcad#3794) where a scheme pans only a recognized one: a scroll phase
// (Wayland gives one to a finger scroll, never to a wheel), the event's
// device being a touchpad (xcb's XInput 2 names it, GitHub
// mitcad/Mitcad#381), or two fingers on a Windows precision touchpad as
// the wheel message comes (TwoFingerScrollWatch,
// platform/PrecisionTouchpadReports.hpp). Pixel deltas alone are not
// enough: a smooth-scrolling wheel sends them too.
struct TouchpadScrollEvidence {
  bool phase = false;
  bool touchpadDevice = false;
  bool twoFingers = false;
};

inline bool recognizedTouchpadScroll(const TouchpadScrollEvidence& evidence) {
  return evidence.phase || evidence.touchpadDevice || evidence.twoFingers;
}

// The evidence as the log names it: "scroll phase", "touchpad device" or
// "two fingers on the precision touchpad" (the first that holds).
inline const char* touchpadScrollEvidenceName(const TouchpadScrollEvidence& evidence) {
  return evidence.phase            ? "scroll phase"
         : evidence.touchpadDevice ? "touchpad device"
         : evidence.twoFingers     ? "two fingers on the precision touchpad"
                                   : "none";
}

// Where the view sends a scroll (mitcad#4327, OcctViewer::wheelEvent):
// - Table: a trackpad's two-finger scroll in a scheme whose scroll follows
//   the table (navigationScrollFollowsTable) pans, orbits or zooms as the
//   Two-finger scroll row of its keys says;
// - DefaultPan: the default mapping's recognized two-finger scroll without
//   keys pans (navigationPansRecognizedTouchpad, mitcad#3794);
// - WheelZoom: everything else zooms as a mouse wheel does.
// A trackpad's scroll is one with a phase or pixel deltas, or from a
// touchpad on xcb (`trackpadScroll`, OcctViewer's isTrackpadScroll), or
// one the view recognizes (recognizedTouchpadScroll): on Windows a
// precision touchpad's two-finger scroll comes as wheel messages without a
// phase or pixel deltas, and only two fingers on the pad tell it from a
// mouse wheel's, with any keys held.
enum class ScrollRoute { Table, DefaultPan, WheelZoom };

// Whether the route needs the scroll's evidence (touchpadScrollEvidence),
// asked at most once per scroll event as the precision touchpad's watch
// counts the answers: in a table scheme for a scroll that is not plainly a
// trackpad's, in the default mapping for one without keys.
inline bool navigationScrollNeedsEvidence(NavigationScheme scheme, bool trackpadScroll, bool anyKey) {
  if (navigationScrollFollowsTable(scheme)) {
    return !trackpadScroll;
  }
  return navigationPansRecognizedTouchpad(scheme) && !anyKey;
}

inline ScrollRoute navigationScrollRoute(NavigationScheme scheme, bool trackpadScroll, bool anyKey,
                                         const TouchpadScrollEvidence& evidence) {
  if (navigationScrollFollowsTable(scheme)) {
    return trackpadScroll || recognizedTouchpadScroll(evidence) ? ScrollRoute::Table : ScrollRoute::WheelZoom;
  }
  if (navigationPansRecognizedTouchpad(scheme) && !anyKey && recognizedTouchpadScroll(evidence)) {
    return ScrollRoute::DefaultPan;
  }
  return ScrollRoute::WheelZoom;
}

// What a mouse orbit turns about (mitcad#1791, `view/orbitCenter`): the
// middle of what is shown, or the model point under the cursor where the
// orbit starts (the middle when the cursor is over empty space). A fixed
// center set from the view's context menu comes before either.
enum class OrbitCenter { Model, Cursor };

inline const char* orbitCenterId(OrbitCenter center) {
  return center == OrbitCenter::Cursor ? "cursor" : "model";
}

inline OrbitCenter orbitCenterFromId(const QString& id) {
  return id == QLatin1String("cursor") ? OrbitCenter::Cursor : OrbitCenter::Model;
}

// How a mouse orbit drag and the trackpad's scroll orbit turn the view
// (mitcad#5956, GitHub mitcad/Mitcad#1845; `view/orbitStyle`), in the
// order Preferences lists them. Free and Turntable are OCCT's orbits
// (unlocked, and Z up locked); the other three are view/OrbitTurn.hpp's,
// turned by OcctViewer::styledOrbit. The orientation cube's drag and the
// 3D mouse keep their own behaviour.
//   - Free (the default): the view at the press turned by the pointer's
//     offset from the press, about the screen's vertical and horizontal
//     axes as they were at the press; the pointer back at the press point
//     gives the view back as it was.
//   - Turntable (Z stays up): left and right turn about Z, up and down tilt.
//   - Trackball Classic: each move turns the view about the screen's
//     horizontal and vertical axes as they are then; a circle rolls it.
//   - Trackball: the model point under the pointer follows the pointer on a
//     virtual ball in the middle of the view; outside the ball the view
//     rolls about its line of sight.
//   - Rounded Arcball: the same ball, eased into a smooth sheet past its
//     rim instead of rolling there.
enum class OrbitStyle { Free, Turntable, TrackballClassic, Trackball, RoundedArcball };

inline constexpr OrbitStyle kOrbitStyles[] = {OrbitStyle::Free, OrbitStyle::Turntable, OrbitStyle::TrackballClassic,
                                              OrbitStyle::Trackball, OrbitStyle::RoundedArcball};

inline const char* orbitStyleId(OrbitStyle style) {
  switch (style) {
  case OrbitStyle::Free: return "free";
  case OrbitStyle::Turntable: return "turntable";
  case OrbitStyle::TrackballClassic: return "trackballClassic";
  case OrbitStyle::Trackball: return "trackball";
  case OrbitStyle::RoundedArcball: return "roundedArcball";
  }
  return "free";
}

// The style of an id; `fallback` for an unknown one.
inline OrbitStyle orbitStyleFromId(const QString& id, OrbitStyle fallback = OrbitStyle::Free) {
  for (const OrbitStyle style : kOrbitStyles) {
    if (id == QLatin1String(orbitStyleId(style))) {
      return style;
    }
  }
  return fallback;
}

// The named presets (mitcad#3138, GitHub mitcad/Mitcad#987 and #1061): the
// default mouse navigation of six programs, named by their abbreviation
// only, each as that program's public documentation describes it (the
// pages below). A preset is a scheme and what a middle click does: one that
// equals an earlier scheme uses it (SW, I), the others have schemes of
// their own. None binds a left drag without a key: where a program
// navigates with the left button, the preset takes its documented
// alternative or leaves the gesture out, and its tooltip says so
// (navigationPresetTip in NavigationPreferences.hpp). No page states which
// way the wheel zooms by default, so every preset keeps the wheel as
// Reverse the zoom direction sets it; a drag zoom comes closer as it goes
// up, as the pages that say it describe it.
//
// SW: the vendor's help page r_Middle_Mouse_Button.htm (2021, English),
//   its pages t_roll_view.htm and t_zoom_in_out.htm: middle drag orbits,
//   Ctrl + middle pans, Shift + middle zooms; a middle click on a vertex, an
//   edge or a face, then a middle drag, turns about it. The roll with Alt +
//   middle is left out: MitCad has no roll drag.
// I: the vendor's help pages GUID-5D371AC3-EBC4-4B8D-9A9B-4B9B2B290D8B,
//   GUID-08AFE9FE-E8BD-4648-B52C-F25CEE881FB6 and
//   GUID-DEEB0723-DFC7-4B28-95F4-099CC1E1EBF8 (2025, 2026): middle pans,
//   Shift + middle orbits, F4 orbits (with the left button). F2 and F3 with
//   the left button (pan, zoom) are left out: MitCad's bindings have F4
//   only.
// F: the vendor's preferences reference
//   GUID-878489CD-3A23-4303-8450-C2F4F8E410B1 and its step-by-step guide
//   211004_SBS_M4-01_Navigation-and-display-settings.pdf: middle pans,
//   Shift + middle orbits, Ctrl + Shift + middle zooms; a middle
//   double-click fits everything ("Zoom Extents").
// FC: https://wiki.freecad.org/Mouse_navigation (the default style):
//   middle pans; middle and then left or right held orbit (the left one
//   left out: it selects); a middle click re-centers the view on the
//   pointer. Its one-click modes with Ctrl, Shift and the right button are
//   left out.
// BL: https://docs.blender.org/manual/en/latest/editors/3dview/navigate/navigation.html:
//   middle orbits, Shift + middle pans, Ctrl + middle zooms. Shift + the
//   wheel's pan is left out: the wheel zooms in every scheme.
// CA: http://catiadoc.free.fr/online/basug_C2/basugbt1201.htm and
//   basugbt1802.htm (a copy of the vendor's user's guide), the drag direction from
//   https://www.3ds.com/fileadmin/3dxml/dircopy_official/PlrUserMap/plr-t-Player-CurrentViewTransform.htm:
//   middle pans; middle and then right held orbit (the left one left out);
//   with the middle held, a click of the right one and a drag up zooms in,
//   down out; a middle click centers the view there and sets the center of
//   rotation. The guide says the wheel does not zoom; here it still does.
//   A middle double-click begun on empty space fits everything, one begun
//   on the model shows the home view (a user's request, mitcad#3397).
enum class NavigationPreset { None, Sw, I, F, Fc, Bl, Ca };

// What a still click of the middle button alone does in a preset
// (mitcad#3138): nothing; the fixed orbit center at the model point
// clicked (as Set Orbit Center Here); the view slid so that the point
// clicked comes to its middle; or both.
enum class MiddleClickAction { None, OrbitCenter, Center, CenterAndOrbitCenter };

struct NavigationPresetSpec {
  NavigationPreset preset;
  const char* id;    // in the settings (`view/navigationPreset`)
  const char* label; // the list's name: the abbreviation only
  NavigationScheme scheme;
  MiddleClickAction middleClick;
  // A middle double-click fits everything instead of showing the home
  // view (mitcad#2663).
  bool middleDoubleClickFits;
  // A middle double-click whose first click was on empty space fits
  // everything; on the model it still shows the home view (mitcad#3397).
  // Whether the first click hit the model is taken as it is released, by
  // the preset's middle click action (OcctViewer::middleClicked), so a
  // preset with this has a MiddleClickAction other than None.
  bool middleDoubleClickFitsOnEmpty;
};

inline constexpr NavigationPresetSpec kNavigationPresets[] = {
    {NavigationPreset::Sw, "sw", "SW", NavigationScheme::MiddleOrbit, MiddleClickAction::OrbitCenter, false, false},
    {NavigationPreset::I, "i", "I", NavigationScheme::MiddlePanF4, MiddleClickAction::None, false, false},
    {NavigationPreset::F, "f", "F", NavigationScheme::MiddlePanCtrlShiftZoom, MiddleClickAction::None, true, false},
    {NavigationPreset::Fc, "fc", "FC", NavigationScheme::MiddleRightOrbit, MiddleClickAction::Center, false, false},
    {NavigationPreset::Bl, "bl", "BL", NavigationScheme::MiddleOrbitShiftPan, MiddleClickAction::None, false, false},
    {NavigationPreset::Ca, "ca", "CA", NavigationScheme::MiddleRightTapZoom,
     MiddleClickAction::CenterAndOrbitCenter, false, true},
};

// A preset's entry; null for None.
inline const NavigationPresetSpec* navigationPresetSpec(NavigationPreset preset) {
  for (const NavigationPresetSpec& spec : kNavigationPresets) {
    if (spec.preset == preset) {
      return &spec;
    }
  }
  return nullptr;
}

inline NavigationPreset navigationPresetFromId(const QString& id) {
  for (const NavigationPresetSpec& spec : kNavigationPresets) {
    if (id == QLatin1String(spec.id)) {
      return spec.preset;
    }
  }
  return NavigationPreset::None;
}

// Whether only a preset gives the scheme (the schemes made for them).
inline bool navigationSchemeOfPresetOnly(NavigationScheme scheme) {
  return int(scheme) > int(NavigationScheme::PointerMove);
}

// The preset a scheme stands for when the settings name none: the one
// whose own scheme it is, None for the schemes the list shows by name.
inline NavigationPreset navigationPresetOfScheme(NavigationScheme scheme) {
  if (navigationSchemeOfPresetOnly(scheme)) {
    for (const NavigationPresetSpec& spec : kNavigationPresets) {
      if (spec.scheme == scheme) {
        return spec.preset;
      }
    }
  }
  return NavigationPreset::None;
}

struct NavigationBinding {
  NavigationInput input = NavigationInput::MiddleButton;
  Qt::KeyboardModifiers modifiers = Qt::NoModifier;
  bool f4 = false;
  NavigationAction action = NavigationAction::None;
};

struct NavigationSettings {
  NavigationScheme scheme = NavigationScheme::MiddlePan;
  bool zoomToCursor = true;
  bool reverseZoom = false;
  // The orbit style (mitcad#5956, `view/orbitStyle`), Free by default.
  OrbitStyle orbitStyle = OrbitStyle::Free;
  // Constrained orbit (Z stays up, `view/constrainedOrbit`): the Turntable
  // style, read by Roll near the edge, rollView, the guide and the 3D
  // mouse's Lock horizon default.
  bool constrainedOrbit() const { return orbitStyle == OrbitStyle::Turntable; }
  bool animate = true;
  QVector<NavigationBinding> customBindings;
  double orbitSpeed = 1.0;
  double panSpeed = 1.0;
  double zoomSpeed = 1.0;
  double trackpadSpeed = 1.0;
  // The 3D mouse (mitcad#951, SpaceMouseNavigation.hpp).
  SpaceMouseSettings spaceMouse;
  // The arrow keys' turn of the view (mitcad#1211, `view/turnStep`), in
  // degrees, 1 to 90.
  double turnStep = 15.0;
  // What an orbit turns about (mitcad#1791).
  OrbitCenter orbitCenter = OrbitCenter::Model;
  // The two-finger trackpad scroll's pan, each axis on its own, and its
  // orbit the other way (mitcad#1873, GitHub mitcad/Mitcad#340;
  // `view/reversePanHorizontal`, `view/reversePanVertical`,
  // `view/reverseScrollOrbit`): mouse drags keep their direction.
  bool reversePanHorizontal = false;
  bool reversePanVertical = false;
  bool reverseScrollOrbit = false;
  // Keep zoom on cube turns and face views (mitcad#2684, GitHub
  // mitcad/Mitcad#794; `view/keepZoomOnFaces`, the key kept so that earlier
  // choices carry over): a face, an edge or a corner of the orientation
  // cube (edges and corners since mitcad#3096, GitHub mitcad/Mitcad#945),
  // the six standard face views and Look At fit the view (off, the default)
  // or keep the height it shows at the target (on). Isometric and Home
  // always fit.
  bool keepZoomOnFaces = false;
  // The named preset chosen (mitcad#3138, `view/navigationPreset`): its
  // scheme is `scheme`; None for a scheme chosen by its own name and for
  // Custom.
  NavigationPreset preset = NavigationPreset::None;
  // View › Turntable's speed (mitcad#3249, `view/turntableSpeed`), degrees
  // a second, 1 to 360 (sanitizeTurntableSpeed): a turn in 12 s by default.
  double turntableSpeed = 30.0;
  // Mouse gestures (mitcad#3225, MouseGestures.hpp, `mouseGestures/…`):
  // off, no direction assigned, by default.
  MouseGestureSettings gestures;
  // Middle click accepts (mitcad#4136, GitHub mitcad/Mitcad#1374;
  // `view/middleClickAccepts`), off by default: a still middle click in
  // the 3D view is a command panel's OK and Enter in a 2D or 3D sketch
  // tool (OcctViewer::setMiddleClickAccepts); outside them the mapping's
  // own middle click (navigationMiddleClick) as before.
  bool middleClickAccepts = false;
  // Roll near the edge (mitcad#5006, GitHub mitcad/Mitcad#1650;
  // `view/orbitEdgeRoll`), off by default: a mouse orbit drag pressed in the
  // band along the 3D view's edges (view/OrbitRoll.hpp) rolls the view about
  // its centre instead; nothing with the Turntable orbit style.
  bool orbitEdgeRoll = false;
};

// The preset in effect: the settings' one while its scheme is chosen, and
// for a scheme only a preset gives, that preset.
inline NavigationPreset navigationPresetInEffect(const NavigationSettings& settings) {
  const NavigationPresetSpec* spec = navigationPresetSpec(settings.preset);
  if (spec != nullptr && spec->scheme == settings.scheme) {
    return settings.preset;
  }
  return navigationPresetOfScheme(settings.scheme);
}

// What a still middle click does (mitcad#3138): nothing outside the presets
// that give it an action.
inline MiddleClickAction navigationMiddleClick(const NavigationSettings& settings) {
  const NavigationPresetSpec* spec = navigationPresetSpec(navigationPresetInEffect(settings));
  return spec != nullptr ? spec->middleClick : MiddleClickAction::None;
}

// Whether a middle double-click fits everything (mitcad#3138) rather than
// showing the home view (mitcad#2663).
inline bool navigationMiddleDoubleClickFits(const NavigationSettings& settings) {
  const NavigationPresetSpec* spec = navigationPresetSpec(navigationPresetInEffect(settings));
  return spec != nullptr && spec->middleDoubleClickFits;
}

// Whether a middle double-click begun on empty space fits everything
// (mitcad#3397, the CA preset); begun on the model it shows the home view.
inline bool navigationMiddleDoubleClickFitsOnEmpty(const NavigationSettings& settings) {
  const NavigationPresetSpec* spec = navigationPresetSpec(navigationPresetInEffect(settings));
  return spec != nullptr && spec->middleDoubleClickFitsOnEmpty;
}

// How far a two-finger scroll moves the view's pan or orbit drag, from the
// scroll's delta in pixels (mitcad#1873): a pan's horizontal and vertical
// parts reversed on their own, an orbit reversed as a whole, as the
// settings say. Zoom and other actions keep the delta.
inline QPointF scrollDragDelta(const NavigationSettings& settings, NavigationAction action, QPointF delta) {
  if (action == NavigationAction::Pan) {
    if (settings.reversePanHorizontal) {
      delta.setX(-delta.x());
    }
    if (settings.reversePanVertical) {
      delta.setY(-delta.y());
    }
  } else if (action == NavigationAction::Orbit && settings.reverseScrollOrbit) {
    delta = -delta;
  }
  return delta;
}

// Whether Qt's platform plugin swapped a trackpad scroll's axes because Alt
// is held, so the view swaps them back (a trackpad's two fingers keep their
// own directions under Alt, and Alt + scroll orbits the way they move). Qt
// swaps the axes of every scroll while Alt is held, so that Alt + a wheel
// scrolls sideways:
// - xcb (GitHub mitcad/Mitcad#381): a touchpad's scroll arrives as wheel
//   steps, without phase or pixel deltas, so only its touchpad device tells
//   it from a wheel;
// - Wayland (GitHub mitcad/Mitcad#662): Qt gives pixel deltas only for a
//   finger or continuous scroll, never for a wheel, so they tell a
//   trackpad's scroll; its device is no help there.
// Other platforms do not swap. A wheel keeps Qt's swap everywhere.
inline bool trackpadScrollAxesSwapped(const QString& platform, Qt::KeyboardModifiers keys, bool touchpadDevice,
                                      bool hasPixelDelta) {
  if (!keys.testFlag(Qt::AltModifier)) {
    return false;
  }
  if (platform == QLatin1String("xcb")) {
    return touchpadDevice;
  }
  // "wayland", "wayland-egl" and the other Wayland plugins.
  if (platform.startsWith(QLatin1String("wayland"))) {
    return hasPixelDelta;
  }
  return false;
}

// The arrow keys' step: 1 to 90 degrees, 15 when it is no number.
inline double sanitizeTurnStep(double degrees) {
  return std::isfinite(degrees) ? std::clamp(degrees, 1.0, 90.0) : 15.0;
}

// View › Turntable's speed (mitcad#3249), degrees a second: 1 to 360, 30
// (a turn in 12 s) by default and when it is no number.
constexpr double kTurntableDefaultSpeed = 30.0;
constexpr double kTurntableMinSpeed = 1.0;
constexpr double kTurntableMaxSpeed = 360.0;
inline double sanitizeTurntableSpeed(double degreesPerSecond) {
  return std::isfinite(degreesPerSecond) ? std::clamp(degreesPerSecond, kTurntableMinSpeed, kTurntableMaxSpeed)
                                         : kTurntableDefaultSpeed;
}

inline double sanitizeNavigationSpeed(double speed) {
  return std::isfinite(speed) ? std::clamp(speed, 0.1, 4.0) : 1.0;
}

inline bool navigationBindingAllowed(const NavigationBinding& binding) {
  const auto keys = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier;
  if ((binding.modifiers & ~keys) != Qt::NoModifier ||
      int(binding.input) < 0 || int(binding.input) > int(NavigationInput::LeftRightButtons) ||
      int(binding.action) < 0 || int(binding.action) > int(NavigationAction::Zoom)) {
    return false;
  }
  // The middle and the right button together (mitcad#3138), the left and
  // the right one (mitcad#3864) and the three-finger slide (mitcad#3398):
  // without keys.
  if (navigationInputIsChord(binding.input) || binding.input == NavigationInput::ThreeFingerScroll) {
    return !binding.f4 && binding.modifiers == Qt::NoModifier;
  }
  if (binding.f4) {
    return binding.input == NavigationInput::LeftButton && binding.modifiers == Qt::NoModifier;
  }
  // A pointer move without a key is the hover, which finds what a click
  // would pick (mitcad#2784).
  if (binding.input == NavigationInput::PointerMove) {
    return binding.modifiers != Qt::NoModifier;
  }
  // Left drag without Alt belongs to selection and component dragging. The
  // orientation cube always keeps its own gesture, regardless of this table.
  return binding.input != NavigationInput::LeftButton || binding.modifiers.testFlag(Qt::AltModifier);
}

inline QVector<NavigationBinding> navigationBindings(NavigationScheme scheme) {
  using Action = NavigationAction;
  using Input = NavigationInput;
  QVector<NavigationBinding> bindings;
  for (int input = 0; input <= int(Input::PointerMove); ++input) {
    for (int mask = 0; mask < 8; ++mask) {
      const auto keys = (mask & 1 ? Qt::ShiftModifier : Qt::NoModifier) |
                        (mask & 2 ? Qt::ControlModifier : Qt::NoModifier) |
                        (mask & 4 ? Qt::AltModifier : Qt::NoModifier);
      bindings.push_back({Input(input), keys, false, Action::None});
    }
  }
  bindings.push_back({Input::LeftButton, Qt::NoModifier, true, Action::None});
  // The middle and the right button together, without keys (mitcad#3138).
  bindings.push_back({Input::MiddleRightButtons, Qt::NoModifier, false, Action::None});
  bindings.push_back({Input::MiddleRightTap, Qt::NoModifier, false, Action::None});
  // The left and the right button together, without keys (mitcad#3864):
  // unassigned in every scheme, so that the schemes and the presets stay as
  // they were.
  bindings.push_back({Input::LeftRightButtons, Qt::NoModifier, false, Action::None});
  // Three fingers slid, without keys (mitcad#3398): unassigned in every
  // scheme, so that the presets stay as they were.
  bindings.push_back({Input::ThreeFingerScroll, Qt::NoModifier, false, Action::None});
  const auto bind = [&](Input input, Qt::KeyboardModifiers keys, Action action, bool f4 = false) {
    for (auto& binding : bindings) {
      if (binding.input == input && binding.modifiers == keys && binding.f4 == f4) {
        binding.action = action;
        return;
      }
    }
  };
  const bool trackpad = scheme == NavigationScheme::Trackpad || scheme == NavigationScheme::TrackpadShift ||
                        scheme == NavigationScheme::PointerMove;
  for (auto& binding : bindings) {
    if (binding.input == Input::TrackpadScroll) {
      const bool shiftOrbit = scheme == NavigationScheme::TrackpadShift;
      const auto orbitKey = shiftOrbit ? Qt::ShiftModifier : Qt::AltModifier;
      const auto zoomKey = shiftOrbit ? Qt::AltModifier : Qt::ShiftModifier;
      binding.action = !trackpad || (binding.modifiers & (zoomKey | Qt::ControlModifier)) ? Action::Zoom
                       : binding.modifiers.testFlag(orbitKey) ? Action::Orbit : Action::Pan;
    }
  }
  // The default mapping's recognized two-finger scroll pans (mitcad#3794).
  if (navigationPansRecognizedTouchpad(scheme)) {
    bind(Input::TrackpadScroll, Qt::NoModifier, Action::Pan);
  }
  switch (scheme) {
  case NavigationScheme::MiddlePan:
  case NavigationScheme::MiddlePanF4:
    bind(Input::MiddleButton, Qt::NoModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::ShiftModifier, Action::Orbit);
    if (scheme == NavigationScheme::MiddlePanF4) {
      bind(Input::LeftButton, Qt::NoModifier, Action::Orbit, true);
    }
    break;
  case NavigationScheme::AltButtons:
    bind(Input::LeftButton, Qt::AltModifier, Action::Orbit);
    bind(Input::MiddleButton, Qt::AltModifier, Action::Pan);
    bind(Input::RightButton, Qt::AltModifier, Action::Zoom);
    bind(Input::MiddleButton, Qt::NoModifier, Action::Pan);
    break;
  case NavigationScheme::MiddleOrbit:
    bind(Input::MiddleButton, Qt::NoModifier, Action::Orbit);
    bind(Input::MiddleButton, Qt::ControlModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::ShiftModifier, Action::Zoom);
    break;
  case NavigationScheme::RightOrbit:
    bind(Input::RightButton, Qt::NoModifier, Action::Orbit);
    bind(Input::RightButton, Qt::ShiftModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::NoModifier, Action::Pan);
    break;
  case NavigationScheme::Trackpad:
  case NavigationScheme::TrackpadShift:
  case NavigationScheme::PointerMove:
    bind(Input::LeftButton, Qt::AltModifier, Action::Orbit);
    bind(Input::LeftButton, Qt::AltModifier | Qt::ShiftModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::NoModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::ShiftModifier, Action::Orbit);
    bind(Input::RightButton, Qt::NoModifier, Action::Orbit);
    bind(Input::RightButton, Qt::ShiftModifier, Action::Pan);
    if (scheme == NavigationScheme::PointerMove) {
      // With every button up (mitcad#2784); Option and Command on macOS.
      bind(Input::PointerMove, Qt::ShiftModifier, Action::Pan);
      bind(Input::PointerMove, Qt::AltModifier, Action::Orbit);
      bind(Input::PointerMove, Qt::ControlModifier | Qt::ShiftModifier, Action::Zoom);
    }
    break;
  case NavigationScheme::MiddleOrbitShiftPan: // mitcad#3138
    bind(Input::MiddleButton, Qt::NoModifier, Action::Orbit);
    bind(Input::MiddleButton, Qt::ShiftModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::ControlModifier, Action::Zoom);
    break;
  case NavigationScheme::MiddleRightOrbit: // mitcad#3138
  case NavigationScheme::MiddleRightTapZoom:
    bind(Input::MiddleButton, Qt::NoModifier, Action::Pan);
    bind(Input::MiddleRightButtons, Qt::NoModifier, Action::Orbit);
    if (scheme == NavigationScheme::MiddleRightTapZoom) {
      bind(Input::MiddleRightTap, Qt::NoModifier, Action::Zoom);
    }
    break;
  case NavigationScheme::MiddlePanCtrlShiftZoom: // mitcad#3138
    bind(Input::MiddleButton, Qt::NoModifier, Action::Pan);
    bind(Input::MiddleButton, Qt::ShiftModifier, Action::Orbit);
    bind(Input::MiddleButton, Qt::ControlModifier | Qt::ShiftModifier, Action::Zoom);
    break;
  case NavigationScheme::Custom:
    break;
  }
  return bindings;
}

inline NavigationAction navigationAction(const NavigationSettings& settings, NavigationInput input,
                                         Qt::KeyboardModifiers modifiers, bool f4 = false) {
  if (settings.scheme == NavigationScheme::MiddlePanF4 && input == NavigationInput::LeftButton && f4) {
    return NavigationAction::Orbit; // the legacy F4 gesture ignores modifiers
  }
  modifiers &= Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier;
  const auto bindings = settings.scheme == NavigationScheme::Custom ? settings.customBindings
                                                                   : navigationBindings(settings.scheme);
  for (const auto& binding : bindings) {
    if (binding.input == input && binding.modifiers == modifiers && binding.f4 == f4 &&
        navigationBindingAllowed(binding)) {
      return binding.action;
    }
  }
  return NavigationAction::None;
}

// The keys of the mouse gestures' right drag in a navigation (mitcad#3225,
// MouseGestures.hpp): none where the scheme leaves the plain right drag free
// (Middle Pan and the others that bind no right drag); Ctrl where the right
// drag moves the camera (Right Orbit, the trackpad schemes) and Ctrl + right
// drag does not; no gesture at all where the scheme binds both (a Custom
// table): the camera's drags come first. Ctrl is Command on macOS, as Qt
// names the keys. Also none while gestures are off or no direction runs a
// command.
inline std::optional<Qt::KeyboardModifiers> mouseGestureKeys(const NavigationSettings& settings) {
  if (!settings.gestures.active()) {
    return std::nullopt;
  }
  for (const Qt::KeyboardModifiers keys : {Qt::KeyboardModifiers(Qt::NoModifier),
                                           Qt::KeyboardModifiers(Qt::ControlModifier)}) {
    if (navigationAction(settings, NavigationInput::RightButton, keys) == NavigationAction::None) {
      return keys;
    }
  }
  return std::nullopt;
}

// Store only recognized table rows. Loading a duplicate, reserved gesture or
// unknown enum never installs an extra OCCT gesture from hand-edited settings.
inline QVector<NavigationBinding> normalizedNavigationBindings(const QVector<NavigationBinding>& source,
                                                               NavigationScheme fallback) {
  auto result = navigationBindings(fallback);
  for (auto& row : result) {
    for (const auto& candidate : source) {
      if (row.input == candidate.input && row.modifiers == candidate.modifiers && row.f4 == candidate.f4 &&
          navigationBindingAllowed(candidate)) {
        row.action = candidate.action;
        break;
      }
    }
  }
  return result;
}

inline void loadNavigationDetails(const QSettings& store, NavigationSettings& settings) {
#ifdef Q_OS_MACOS
  constexpr auto fallback = NavigationScheme::Trackpad;
#else
  constexpr auto fallback = NavigationScheme::MiddlePan;
#endif
  const QString prefix = QStringLiteral("view/");
  const auto speed = [&](const char* name) {
    bool ok = false;
    const double value = store.value(prefix + QLatin1String(name), 1.0).toDouble(&ok);
    return ok ? sanitizeNavigationSpeed(value) : 1.0;
  };
  settings.orbitSpeed = speed("orbitSpeed");
  settings.panSpeed = speed("panSpeed");
  settings.zoomSpeed = speed("zoomSpeed");
  settings.trackpadSpeed = speed("trackpadSpeed");
  bool stepOk = false;
  const double step = store.value(prefix + QStringLiteral("turnStep"), 15.0).toDouble(&stepOk);
  settings.turnStep = stepOk ? sanitizeTurnStep(step) : 15.0;
  settings.orbitCenter = orbitCenterFromId(store.value(prefix + QStringLiteral("orbitCenter")).toString());
  // The trackpad scroll's directions (mitcad#1873), off unless saved on.
  settings.reversePanHorizontal = store.value(prefix + QStringLiteral("reversePanHorizontal"), false).toBool();
  settings.reversePanVertical = store.value(prefix + QStringLiteral("reversePanVertical"), false).toBool();
  settings.reverseScrollOrbit = store.value(prefix + QStringLiteral("reverseScrollOrbit"), false).toBool();
  // Face turns keep the zoom (mitcad#2684), off unless saved on.
  settings.keepZoomOnFaces = store.value(prefix + QStringLiteral("keepZoomOnFaces"), false).toBool();
  // Middle click accepts (mitcad#4136), off unless saved on.
  settings.middleClickAccepts = store.value(prefix + QStringLiteral("middleClickAccepts"), false).toBool();
  // Roll near the edge (mitcad#5006), off unless saved on.
  settings.orbitEdgeRoll = store.value(prefix + QStringLiteral("orbitEdgeRoll"), false).toBool();
  // The orbit style (mitcad#5956) by its id; without one, from Constrained
  // orbit as earlier versions saved it: on Turntable, off Free.
  const bool constrained = store.value(prefix + QStringLiteral("constrainedOrbit"), false).toBool();
  const OrbitStyle earlier = constrained ? OrbitStyle::Turntable : OrbitStyle::Free;
  settings.orbitStyle = store.contains(prefix + QStringLiteral("orbitStyle"))
                            ? orbitStyleFromId(store.value(prefix + QStringLiteral("orbitStyle")).toString(), earlier)
                            : earlier;
  // View › Turntable's speed (mitcad#3249), 30 degrees a second unless saved.
  bool turntableOk = false;
  const double turntable =
      store.value(prefix + QStringLiteral("turntableSpeed"), kTurntableDefaultSpeed).toDouble(&turntableOk);
  settings.turntableSpeed = turntableOk ? sanitizeTurntableSpeed(turntable) : kTurntableDefaultSpeed;
  // The named preset (mitcad#3138), read after the scheme: kept only while
  // its scheme is the one chosen, so that a scheme chosen by its own name
  // shows by that name.
  settings.preset = navigationPresetFromId(store.value(prefix + QStringLiteral("navigationPreset")).toString());
  settings.preset = navigationPresetInEffect(settings);
  loadSpaceMouseSettings(store, settings.spaceMouse);
  loadMouseGestureSettings(store, settings.gestures); // mitcad#3225
  QVector<NavigationBinding> bindings;
  const QJsonDocument document = QJsonDocument::fromJson(
      store.value(prefix + QStringLiteral("navigationBindings")).toByteArray());
  if (document.isArray()) {
    for (const auto& value : document.array()) {
      if (!value.isObject()) {
        continue;
      }
      const auto row = value.toObject();
      if (!row.value(QStringLiteral("input")).isDouble() ||
          !row.value(QStringLiteral("modifiers")).isDouble() ||
          !row.value(QStringLiteral("f4")).isBool() || !row.value(QStringLiteral("action")).isDouble()) {
        continue;
      }
      const NavigationBinding binding{
          NavigationInput(row.value(QStringLiteral("input")).toInt(-1)),
          Qt::KeyboardModifiers(row.value(QStringLiteral("modifiers")).toInt(-1)),
          row.value(QStringLiteral("f4")).toBool(),
          NavigationAction(row.value(QStringLiteral("action")).toInt(-1))};
      if (navigationBindingAllowed(binding)) {
        bindings.push_back(binding);
      }
    }
  }
  if (!store.contains(prefix + QStringLiteral("navigationBindings")) &&
      settings.scheme != NavigationScheme::Custom) {
    // An untouched Custom table must stay absent: choosing Custom can then
    // start from the preset currently selected in Preferences.
    settings.customBindings.clear();
  } else {
    settings.customBindings = normalizedNavigationBindings(bindings, fallback);
  }
}

inline void saveNavigationDetails(QSettings& store, const NavigationSettings& settings) {
  const QString prefix = QStringLiteral("view/");
  store.setValue(prefix + QStringLiteral("orbitSpeed"), sanitizeNavigationSpeed(settings.orbitSpeed));
  store.setValue(prefix + QStringLiteral("panSpeed"), sanitizeNavigationSpeed(settings.panSpeed));
  store.setValue(prefix + QStringLiteral("zoomSpeed"), sanitizeNavigationSpeed(settings.zoomSpeed));
  store.setValue(prefix + QStringLiteral("trackpadSpeed"), sanitizeNavigationSpeed(settings.trackpadSpeed));
  store.setValue(prefix + QStringLiteral("turnStep"), sanitizeTurnStep(settings.turnStep));
  store.setValue(prefix + QStringLiteral("orbitCenter"), QLatin1String(orbitCenterId(settings.orbitCenter)));
  store.setValue(prefix + QStringLiteral("reversePanHorizontal"), settings.reversePanHorizontal);
  store.setValue(prefix + QStringLiteral("reversePanVertical"), settings.reversePanVertical);
  store.setValue(prefix + QStringLiteral("reverseScrollOrbit"), settings.reverseScrollOrbit);
  store.setValue(prefix + QStringLiteral("keepZoomOnFaces"), settings.keepZoomOnFaces);
  store.setValue(prefix + QStringLiteral("middleClickAccepts"), settings.middleClickAccepts); // mitcad#4136
  store.setValue(prefix + QStringLiteral("orbitEdgeRoll"), settings.orbitEdgeRoll);           // mitcad#5006
  // The orbit style (mitcad#5956), and Constrained orbit beside it for
  // earlier versions and the 3D mouse's Lock horizon default.
  store.setValue(prefix + QStringLiteral("orbitStyle"), QLatin1String(orbitStyleId(settings.orbitStyle)));
  store.setValue(prefix + QStringLiteral("constrainedOrbit"), settings.constrainedOrbit());
  store.setValue(prefix + QStringLiteral("turntableSpeed"), sanitizeTurntableSpeed(settings.turntableSpeed));
  if (const NavigationPresetSpec* preset = navigationPresetSpec(navigationPresetInEffect(settings))) {
    store.setValue(prefix + QStringLiteral("navigationPreset"), QLatin1String(preset->id)); // mitcad#3138
  } else {
    store.remove(prefix + QStringLiteral("navigationPreset"));
  }
  saveSpaceMouseSettings(store, settings.spaceMouse);
  saveMouseGestureSettings(store, settings.gestures); // mitcad#3225
  if (settings.customBindings.isEmpty()) {
    store.remove(prefix + QStringLiteral("navigationBindings"));
    return;
  }
  QJsonArray bindings;
  for (const auto& binding : normalizedNavigationBindings(settings.customBindings, NavigationScheme::Custom)) {
    if (navigationBindingAllowed(binding)) {
      bindings.push_back(QJsonObject{{QStringLiteral("input"), int(binding.input)},
                                    {QStringLiteral("modifiers"), int(binding.modifiers)},
                                    {QStringLiteral("f4"), binding.f4},
                                    {QStringLiteral("action"), int(binding.action)}});
    }
  }
  store.setValue(prefix + QStringLiteral("navigationBindings"), QJsonDocument(bindings).toJson(QJsonDocument::Compact));
}

} // namespace mitcad
