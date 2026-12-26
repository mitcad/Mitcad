// SPDX-License-Identifier: MIT
#pragma once

// Navigation with a 3D mouse (mitcad#951): its settings (Preferences >
// Navigation > 3D mouse, saved in the group "view") and the pure mapping
// from the device's six axes to the camera, with its cross-talk filter,
// the device's reach and Dominant axis only's hold (mitcad#1720), which
// the unit tests check.
//
// The device's axes come in the view's frame (platform/SpaceMouseDevice.hpp).
// Its Navigation mode (mitcad#978) says what follows the cap. Object (the
// default): the model, pushed to the right it moves to the right, lifted
// it moves up, pulled toward the user it comes closer (zooms in), and
// turned it turns the same way about the mouse orbit's centre. Camera:
// the camera, every motion the other way round, still about the orbit's
// centre. Fly: the camera as in Camera, but turning about the eye (in
// perspective; in orthographic as Camera). The 3D mouse's own Lock horizon
// keeps world Z upright and takes no roll, whatever the mouse's
// Constrained orbit. A flat view (sketch mode) takes the pan and the zoom
// only, in the mode's direction, until Lock Rotation frees the rotation
// for that sketch (mitcad#1910, SpaceMouseController).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <initializer_list>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSettings>
#include <QString>
#include <QStringList>

#include "../platform/SpaceMouseDevice.hpp"
#include "SpaceMouseButtons.hpp"

namespace mitcad {

// What follows the cap (mitcad#978): the model, the camera turning about
// the orbit's centre, or the camera turning about the eye.
enum class SpaceMouseMode { Object, Camera, Fly };

// The modes' names in the settings and the log.
inline const char* spaceMouseModeId(SpaceMouseMode mode) {
  switch (mode) {
  case SpaceMouseMode::Camera:
    return "camera";
  case SpaceMouseMode::Fly:
    return "fly";
  case SpaceMouseMode::Object:
    break;
  }
  return "object";
}

inline SpaceMouseMode spaceMouseModeFromId(const QString& id) {
  for (const SpaceMouseMode mode : {SpaceMouseMode::Camera, SpaceMouseMode::Fly}) {
    if (id == QLatin1String(spaceMouseModeId(mode))) {
      return mode;
    }
  }
  return SpaceMouseMode::Object;
}

// What Object mode turns the model about (mitcad#4007, GitHub
// mitcad/Mitcad#1359): the middle of what is shown, as before (Model, the
// default), or the selected faces, edges, points, bodies and components
// (Selection: a point itself, otherwise the middle of their combined box,
// view/SpaceMouseOrbitCenter.hpp), the model's middle when nothing
// selected has a place. Camera and Fly keep their own centre.
enum class SpaceMouseOrbitCenter { Model, Selection };

// The orbit centres' names in the settings and the log.
inline const char* spaceMouseOrbitCenterId(SpaceMouseOrbitCenter center) {
  return center == SpaceMouseOrbitCenter::Selection ? "selection" : "model";
}

inline SpaceMouseOrbitCenter spaceMouseOrbitCenterFromId(const QString& id) {
  return id == QLatin1String(spaceMouseOrbitCenterId(SpaceMouseOrbitCenter::Selection))
             ? SpaceMouseOrbitCenter::Selection
             : SpaceMouseOrbitCenter::Model;
}

// The view's six motions, in the order of the cap's axes that drive them
// by default (tx, ty, tz, rx, ry, rz): the two pans, the zoom, and the
// turns about the view's x (tilt), y (spin) and z (roll). Which one an axis
// drives is its Action on the 3D Mouse tab (mitcad#6563).
enum class SpaceMouseMotion { PanX, PanY, Zoom, Tilt, Spin, Roll };

// The motion each of the cap's axes drives, in the axes' order.
using SpaceMouseActions = std::array<SpaceMouseMotion, 6>;
constexpr SpaceMouseActions kSpaceMouseOwnMotions{{SpaceMouseMotion::PanX, SpaceMouseMotion::PanY,
                                                   SpaceMouseMotion::Zoom, SpaceMouseMotion::Tilt,
                                                   SpaceMouseMotion::Spin, SpaceMouseMotion::Roll}};

// The motions' names in the settings and the log.
inline const char* spaceMouseMotionId(SpaceMouseMotion motion) {
  switch (motion) {
  case SpaceMouseMotion::PanX:
    return "pan-x";
  case SpaceMouseMotion::PanY:
    return "pan-y";
  case SpaceMouseMotion::Zoom:
    return "zoom";
  case SpaceMouseMotion::Tilt:
    return "tilt";
  case SpaceMouseMotion::Spin:
    return "spin";
  case SpaceMouseMotion::Roll:
    break;
  }
  return "roll";
}

// The motion of an id; `otherwise` for one of no motion.
inline SpaceMouseMotion spaceMouseMotionFromId(const QString& id, SpaceMouseMotion otherwise) {
  for (const SpaceMouseMotion motion : kSpaceMouseOwnMotions) {
    if (id == QLatin1String(spaceMouseMotionId(motion))) {
      return motion;
    }
  }
  return otherwise;
}

// Whether a motion turns the view (the tilt, the spin and the roll), what
// the rotation locks stop; the others pan and zoom it.
inline bool spaceMouseMotionTurns(SpaceMouseMotion motion) {
  return motion == SpaceMouseMotion::Tilt || motion == SpaceMouseMotion::Spin || motion == SpaceMouseMotion::Roll;
}

struct SpaceMouseSettings {
  bool enabled = true;
  double speed = 1.0;
  SpaceMouseMode mode = SpaceMouseMode::Object;
  // Object mode's orbit centre (mitcad#4007).
  SpaceMouseOrbitCenter orbitCenter = SpaceMouseOrbitCenter::Model;
  // World Z stays upright and the roll axis does nothing (mitcad#978; not
  // the mouse's Constrained orbit, whose value it takes only when the
  // settings have none of their own).
  bool lockHorizon = false;
  // Per axis (tx, ty, tz, rx, ry, rz): whether it moves the view, and
  // whether its direction is reversed.
  std::array<bool, 6> axisOn{{true, true, true, true, true, true}};
  std::array<bool, 6> reversed{{false, false, false, false, false, false}};
  // Per axis: the view's motion it drives (mitcad#6563), by default its
  // own. Several axes may drive one motion, and a motion none drives does
  // not happen.
  SpaceMouseActions actions = kSpaceMouseOwnMotions;
  bool lockRotation = false;
  // A 2D sketch starts with the rotation locked, whatever Lock rotation
  // says (mitcad#1910); off, it starts as Lock rotation says (mitcad#4963).
  bool lockRotationInSketch = true;
  bool lockTranslation = false;
  // Only the axis deflected most moves the view, held until the cap comes
  // to rest (SpaceMouseDominantAxis, mitcad#1720).
  bool dominantAxis = false;
  // The cross-talk filter (mitcad#1720), in percent, 0 off: an axis
  // deflected less than this share of the axis deflected most does nothing
  // in that frame. A cap that couples its axes moves the view along
  // several of them for a motion along one (a device moved along a single
  // axis was seen reporting 30-80 % of it on others), which reads as every
  // axis doing the same. The default, 50 %, drops a weaker axis that is
  // less than half the strongest, the stray part of a mildly coupled cap,
  // and still lets a deliberate motion along two axes (a diagonal pan, a
  // pan while zooming) move both whenever the weaker is at least half the
  // stronger, as a hand moving two ways on purpose gives them. A cap that
  // couples more takes a higher share, up to 90 %, or Dominant axis only.
  int crossTalk = 50;
  // The command each button runs (0 the first), empty for none.
  QStringList buttons{QStringLiteral("view.fit"), QStringLiteral("view.home")};
  // The buttons (bit 0 the first) the user set to None (mitcad#2678). An
  // empty entry of `buttons` without its bit is padding up to a later
  // button's entry: it runs nothing either, but a device's default may
  // still fill it (addSpaceMouseDeviceButtons). A bit counts only while
  // its entry is empty (spaceMouseButtonSetToNone).
  std::uint32_t noneButtons = 0;
};

// The largest number of buttons the settings keep.
constexpr int kSpaceMouseButtonCount = 32;

// Whether the user set `button` (0 the first) to None (mitcad#2678), not
// only left it empty as padding.
inline bool spaceMouseButtonSetToNone(const SpaceMouseSettings& settings, int button) {
  return button >= 0 && button < kSpaceMouseButtonCount && button < int(settings.buttons.size()) &&
         settings.buttons.at(button).isEmpty() && (settings.noneButtons & (std::uint32_t(1) << button)) != 0;
}

// Whether `button` has an entry of the user's or a device's: a command, or
// None chosen (padding has none).
inline bool spaceMouseButtonAssigned(const SpaceMouseSettings& settings, int button) {
  return !settings.buttons.value(button).isEmpty() || spaceMouseButtonSetToNone(settings, button);
}

// The user's choice for `button` (0 the first): a command's id, or empty
// for None, which is kept as the user's (mitcad#2678). The list grows
// with padding up to it.
inline void setSpaceMouseButton(SpaceMouseSettings& settings, int button, const QString& id) {
  if (button < 0 || button >= kSpaceMouseButtonCount) {
    return;
  }
  while (int(settings.buttons.size()) <= button) {
    settings.buttons.append(QString());
  }
  settings.buttons[button] = id;
  const std::uint32_t bit = std::uint32_t(1) << button;
  settings.noneButtons = id.isEmpty() ? (settings.noneButtons | bit) : (settings.noneButtons & ~bit);
}

inline double sanitizeSpaceMouseSpeed(double speed) {
  return std::isfinite(speed) ? std::clamp(speed, 0.1, 4.0) : 1.0;
}

// The cross-talk filter's highest share, in percent: at 100 only axes
// deflected exactly as far as the strongest would move the view.
constexpr int kSpaceMouseCrossTalkMax = 90;

inline int sanitizeSpaceMouseCrossTalk(int percent) { return std::clamp(percent, 0, kSpaceMouseCrossTalkMax); }

// The axes' names in the settings.
inline const char* spaceMouseAxisKey(std::size_t axis) {
  static const char* const keys[6] = {"tx", "ty", "tz", "rx", "ry", "rz"};
  return axis < 6 ? keys[axis] : "";
}

inline void loadSpaceMouseSettings(const QSettings& store, SpaceMouseSettings& settings) {
  const QString prefix = QStringLiteral("view/spaceMouse");
  settings = SpaceMouseSettings();
  settings.enabled = store.value(prefix, true).toBool();
  bool ok = false;
  const double speed = store.value(prefix + QStringLiteral("Speed"), 1.0).toDouble(&ok);
  settings.speed = ok ? sanitizeSpaceMouseSpeed(speed) : 1.0;
  const QStringList off = store.value(prefix + QStringLiteral("AxesOff")).toStringList();
  const QStringList reversed = store.value(prefix + QStringLiteral("AxesReversed")).toStringList();
  // Six motions' ids in the axes' order (mitcad#6563), a text with commas
  // (joined again where the store read it as a list); without the key, or
  // where an entry is missing or names none, the axis drives its own.
  const QStringList actions = store.value(prefix + QStringLiteral("AxesAction"))
                                  .toStringList()
                                  .join(QLatin1Char(','))
                                  .split(QLatin1Char(','));
  for (std::size_t axis = 0; axis < 6; ++axis) {
    const QString key = QLatin1String(spaceMouseAxisKey(axis));
    settings.axisOn[axis] = !off.contains(key);
    settings.reversed[axis] = reversed.contains(key);
    settings.actions[axis] = spaceMouseMotionFromId(actions.value(int(axis)), kSpaceMouseOwnMotions[axis]);
  }
  settings.mode = spaceMouseModeFromId(store.value(prefix + QStringLiteral("Mode")).toString());
  settings.orbitCenter = spaceMouseOrbitCenterFromId(store.value(prefix + QStringLiteral("OrbitCenter")).toString());
  // Before mitcad#978 the 3D mouse kept the horizon with the mouse's
  // Constrained orbit: settings from then keep doing so.
  settings.lockHorizon =
      store.value(prefix + QStringLiteral("LockHorizon"), store.value(QStringLiteral("view/constrainedOrbit"), false))
          .toBool();
  settings.lockRotation = store.value(prefix + QStringLiteral("LockRotation"), false).toBool();
  // Settings without the key keep the lock in sketches (mitcad#4963).
  settings.lockRotationInSketch = store.value(prefix + QStringLiteral("LockRotationInSketch"), true).toBool();
  settings.lockTranslation = store.value(prefix + QStringLiteral("LockTranslation"), false).toBool();
  settings.dominantAxis = store.value(prefix + QStringLiteral("DominantAxis"), false).toBool();
  const int crossTalk = store.value(prefix + QStringLiteral("CrossTalk"), settings.crossTalk).toInt(&ok);
  settings.crossTalk = ok ? sanitizeSpaceMouseCrossTalk(crossTalk) : SpaceMouseSettings().crossTalk;
  // A JSON array, so that an unbound button ("") keeps its place.
  const QString buttonsKey = prefix + QStringLiteral("Buttons");
  if (store.contains(buttonsKey)) {
    const QJsonDocument document = QJsonDocument::fromJson(store.value(buttonsKey).toByteArray());
    if (document.isArray()) {
      settings.buttons.clear();
      for (const auto& value : document.array()) {
        if (settings.buttons.size() >= kSpaceMouseButtonCount) {
          break;
        }
        settings.buttons.append(value.isString() ? value.toString() : QString());
      }
    }
  }
  // The buttons set to None (mitcad#2678): a JSON array of their numbers
  // as Preferences shows them (1 the first). Settings saved before it have
  // no such key and empty entries for both None and padding: there only
  // the rotation lock key's empty entry (button 27) counts as None, since
  // its default (Lock Rotation, mitcad#1910) never left it empty; every
  // other empty entry counts as padding, so that the padding an earlier
  // SpaceMouse Pro's lock key left (buttons 3 to 26) does not keep a
  // SpaceMouse Enterprise's QuickView defaults out.
  settings.noneButtons = 0;
  const QString noneKey = prefix + QStringLiteral("ButtonsNone");
  if (store.contains(noneKey)) {
    const QJsonDocument document = QJsonDocument::fromJson(store.value(noneKey).toByteArray());
    for (const auto& value : document.array()) {
      const int number = value.toInt(0);
      if (number >= 1 && number <= kSpaceMouseButtonCount) {
        settings.noneButtons |= std::uint32_t(1) << (number - 1);
      }
    }
  } else if (settings.buttons.size() > 26 && settings.buttons.at(26).isEmpty()) {
    settings.noneButtons = std::uint32_t(1) << 26;
  }
  for (int button = 0; button < kSpaceMouseButtonCount; ++button) {
    if (!spaceMouseButtonSetToNone(settings, button)) {
      settings.noneButtons &= ~(std::uint32_t(1) << button);
    }
  }
}

inline void saveSpaceMouseSettings(QSettings& store, const SpaceMouseSettings& settings) {
  const QString prefix = QStringLiteral("view/spaceMouse");
  store.setValue(prefix, settings.enabled);
  store.setValue(prefix + QStringLiteral("Speed"), sanitizeSpaceMouseSpeed(settings.speed));
  QStringList off;
  QStringList reversed;
  QStringList actions;
  for (std::size_t axis = 0; axis < 6; ++axis) {
    const QString key = QLatin1String(spaceMouseAxisKey(axis));
    if (!settings.axisOn[axis]) {
      off.append(key);
    }
    if (settings.reversed[axis]) {
      reversed.append(key);
    }
    actions.append(QLatin1String(spaceMouseMotionId(settings.actions[axis])));
  }
  store.setValue(prefix + QStringLiteral("AxesOff"), off);
  store.setValue(prefix + QStringLiteral("AxesReversed"), reversed);
  // One text, as the settings sync's table of defaults has it.
  store.setValue(prefix + QStringLiteral("AxesAction"), actions.join(QLatin1Char(',')));
  store.setValue(prefix + QStringLiteral("Mode"), QLatin1String(spaceMouseModeId(settings.mode)));
  store.setValue(prefix + QStringLiteral("OrbitCenter"), QLatin1String(spaceMouseOrbitCenterId(settings.orbitCenter)));
  store.setValue(prefix + QStringLiteral("LockHorizon"), settings.lockHorizon);
  store.setValue(prefix + QStringLiteral("LockRotation"), settings.lockRotation);
  store.setValue(prefix + QStringLiteral("LockRotationInSketch"), settings.lockRotationInSketch);
  store.setValue(prefix + QStringLiteral("LockTranslation"), settings.lockTranslation);
  store.setValue(prefix + QStringLiteral("DominantAxis"), settings.dominantAxis);
  store.setValue(prefix + QStringLiteral("CrossTalk"), sanitizeSpaceMouseCrossTalk(settings.crossTalk));
  QJsonArray buttons;
  QJsonArray none;
  for (int button = 0; button < int(settings.buttons.size()); ++button) {
    buttons.append(settings.buttons.at(button));
    if (spaceMouseButtonSetToNone(settings, button)) {
      none.append(button + 1);
    }
  }
  store.setValue(prefix + QStringLiteral("Buttons"), QJsonDocument(buttons).toJson(QJsonDocument::Compact));
  store.setValue(prefix + QStringLiteral("ButtonsNone"), QJsonDocument(none).toJson(QJsonDocument::Compact));
}

// Lock Rotation (mitcad#1910): the checkable view command a button can run
// to lock and free the 3D mouse's rotation.
inline QString spaceMouseLockRotationCommand() { return QStringLiteral("view.space_mouse_lock_rotation"); }

// Whether the 3D mouse's rotation is locked (mitcad#1910): outside a flat
// view (a 2D sketch) as the settings' Lock rotation says. A flat view
// starts locked while the settings' Lock rotation in sketches is on
// (the default), whatever Lock rotation says, and as Lock rotation says
// while it is off (mitcad#4963); Lock Rotation toggled in that sketch
// (`toggledInSketch`) turns the start state around for that sketch.
inline bool spaceMouseRotationLocked(const SpaceMouseSettings& settings, bool flat, bool toggledInSketch) {
  if (!flat) {
    return settings.lockRotation;
  }
  const bool startsLocked = settings.lockRotationInSketch || settings.lockRotation;
  return startsLocked != toggledInSketch;
}

// A device's HID vendor and product ids from its name as a backend gives
// it, "SpaceMouse Pro (HID 046d:c62b)" or "HID 046d:c62b" (Raw Input and
// IOKit HID; spacenavd's socket names no device): false when the name has
// none.
inline bool spaceMouseHidIds(const QString& device, int& vendor, int& product) {
  const int at = int(device.lastIndexOf(QStringLiteral("HID ")));
  if (at < 0) {
    return false;
  }
  const QString ids = device.mid(at + 4, 9);
  if (ids.size() != 9 || ids.at(4) != QLatin1Char(':')) {
    return false;
  }
  bool vendorOk = false;
  bool productOk = false;
  const int readVendor = ids.left(4).toInt(&vendorOk, 16);
  const int readProduct = ids.mid(5, 4).toInt(&productOk, 16);
  if (!vendorOk || !productOk) {
    return false;
  }
  vendor = readVendor;
  product = readProduct;
  return true;
}

// The button (0 the first) of a device's rotation lock key, by its HID ids,
// or -1 when its number is not known. Without the vendor's driver the key
// is a plain numbered button of the device's button report. Known: the
// SpaceMouse Pro (product c62b) and the SpaceMouse Pro Wireless (c631 by
// cable, c632 through its receiver, c638), vendor 046d or 256f, whose
// lock key is the report's bit 26, button 27. A universal receiver (c652)
// is left out: the device behind it may have no such key. The SpaceMouse
// Enterprise (c633, mitcad#2642) numbers its keys as the Pro does (its
// Rotation Toggle the same virtual key 27, SpaceMouseButtons.hpp).
inline int spaceMouseLockKeyButton(int vendor, int product) {
  if (vendor != 0x046d && vendor != 0x256f) {
    return -1;
  }
  switch (product) {
  case 0xc62b:
  case 0xc631:
  case 0xc632:
  case 0xc633:
  case 0xc638:
    return 26;
  default:
    return -1;
  }
}

// A button's command that a device brings by default.
struct SpaceMouseDefaultButton {
  int button = -1; // 0 the first
  QString command;
};

// A device's labeled keys' default commands, by its HID ids, lowest button
// first: its rotation lock key's Lock Rotation (mitcad#1910) and, on a
// SpaceMouse Enterprise, its QuickView keys' standard views (mitcad#2642):
// T/B Top (button 3), R/L Right (5), F/BK Front (6), each held the
// opposite view (SpaceMouseButtons.hpp), and the held views' own numbers,
// Left (4), Bottom (7) and Back (8), for a route that sends those instead
// of a hold.
inline std::vector<SpaceMouseDefaultButton> spaceMouseDeviceDefaultButtons(int vendor, int product) {
  std::vector<SpaceMouseDefaultButton> defaults;
  if (isSpaceMouseEnterprise(vendor, product)) {
    defaults = {{2, QStringLiteral("view.top")},   {3, QStringLiteral("view.left")},
                {4, QStringLiteral("view.right")}, {5, QStringLiteral("view.front")},
                {6, QStringLiteral("view.bottom")}, {7, QStringLiteral("view.back")}};
  }
  const int key = spaceMouseLockKeyButton(vendor, product);
  if (key >= 0) {
    defaults.push_back({key, spaceMouseLockRotationCommand()});
  }
  return defaults;
}

// A connected device's default buttons (mitcad#1910, mitcad#2642): each
// of its labeled keys (spaceMouseDeviceDefaultButtons) runs its default
// command where the settings have no entry for that button yet: their
// list ends before it, or has padding there (mitcad#2678: an empty entry
// the user did not set to None, such as the padding an earlier device's
// default left); the list grows with padding up to it. Every other
// button, and a key the user has bound or set to None, stays as it is.
// True when it changed the settings; `added` gets the buttons it bound.
inline bool addSpaceMouseDeviceButtons(SpaceMouseSettings& settings, const QString& device,
                                       std::vector<int>* added = nullptr) {
  int vendor = 0;
  int product = 0;
  if (!spaceMouseHidIds(device, vendor, product)) {
    return false;
  }
  bool changed = false;
  for (const SpaceMouseDefaultButton& entry : spaceMouseDeviceDefaultButtons(vendor, product)) {
    if (entry.button < 0 || entry.button >= kSpaceMouseButtonCount ||
        spaceMouseButtonAssigned(settings, entry.button)) {
      continue;
    }
    while (int(settings.buttons.size()) <= entry.button) {
      settings.buttons.append(QString());
    }
    settings.buttons[entry.button] = entry.command;
    if (added != nullptr) {
      added->push_back(entry.button);
    }
    changed = true;
  }
  return changed;
}

// The key of a known device at a button (0 the first), as Preferences
// names it beside the button's number (mitcad#2678), so that Rotation
// Toggle, Fit and the numbered keys can be told apart; empty where the
// device's numbering is not known. Known: the devices whose rotation lock
// key is known (spaceMouseLockKeyButton: the SpaceMouse Pro family and the
// SpaceMouse Enterprise), by their virtual key numbers (SpaceMouseButtons.hpp:
// Menu 1, Fit 2, Top 3, Left 4, Right 5, Front 6, Bottom 7, Back 8, the
// numbered keys 1 to 10 as 13 to 22, Esc 23, Alt 24, Shift 25, Ctrl 26,
// Rotation 27). A SpaceMouse Pro has the numbered keys 1 to 4; a
// SpaceMouse Enterprise's QuickView keys are T/B, R/L and F/BK, its held
// views' own numbers (Left, Bottom, Back) named after them, and its keys
// 11 and 12 lie beyond the 32 buttons the settings keep.
inline QString spaceMouseKeyName(int vendor, int product, int button) {
  if (spaceMouseLockKeyButton(vendor, product) < 0) {
    return {};
  }
  const bool enterprise = isSpaceMouseEnterprise(vendor, product);
  if (button >= 12 && button <= (enterprise ? 21 : 15)) {
    return QString::number(button - 11);
  }
  switch (button) {
  case 0:
    return QCoreApplication::translate("SpaceMouseKey", "Menu");
  case 1:
    return QCoreApplication::translate("SpaceMouseKey", "Fit");
  case 2:
    return enterprise ? QStringLiteral("T/B") : QStringLiteral("T");
  case 3:
    return enterprise ? QCoreApplication::translate("SpaceMouseKey", "R/L held") : QString();
  case 4:
    return enterprise ? QStringLiteral("R/L") : QStringLiteral("R");
  case 5:
    return enterprise ? QStringLiteral("F/BK") : QStringLiteral("F");
  case 6:
    return enterprise ? QCoreApplication::translate("SpaceMouseKey", "T/B held") : QString();
  case 7:
    return enterprise ? QCoreApplication::translate("SpaceMouseKey", "F/BK held") : QString();
  case 22:
    return QCoreApplication::translate("SpaceMouseKey", "Esc");
  case 23:
    return QCoreApplication::translate("SpaceMouseKey", "Alt");
  case 24:
    return QCoreApplication::translate("SpaceMouseKey", "Shift");
  case 25:
    return QCoreApplication::translate("SpaceMouseKey", "Ctrl");
  case 26:
    return enterprise ? QCoreApplication::translate("SpaceMouseKey", "Rotation Toggle")
                      : QCoreApplication::translate("SpaceMouseKey", "Rotation Lock");
  default:
    return {};
  }
}

// The key name of the connected device (its name as the backend gives
// it) at a button; empty without HID ids or a known numbering.
inline QString spaceMouseKeyName(const QString& device, int button) {
  int vendor = 0;
  int product = 0;
  return spaceMouseHidIds(device, vendor, product) ? spaceMouseKeyName(vendor, product, button) : QString();
}

// The share of a full deflection that does nothing (the cap's rest noise).
constexpr double kSpaceMouseDeadzone = 0.04;
// At full deflection and speed 1: view heights per second, e-folds of the
// view's height per second, radians per second.
constexpr double kSpaceMousePanRate = 1.0;
constexpr double kSpaceMouseZoomRate = 1.2;
constexpr double kSpaceMouseTurnRate = 1.6;

// One axis past the dead zone, rescaled to 0..1, sign kept (beyond a full
// deflection a full one, a value that is no number none).
inline double spaceMousePastDeadzone(double value) {
  if (!std::isfinite(value)) {
    return 0.0;
  }
  const double magnitude = std::min(std::abs(value), 1.0);
  if (magnitude <= kSpaceMouseDeadzone) {
    return 0.0;
  }
  return std::copysign((magnitude - kSpaceMouseDeadzone) / (1.0 - kSpaceMouseDeadzone), value);
}

// The gentle curve's gain at a deflection past the dead zone of
// `magnitude` (0..1; beyond a full one as a full one): a quarter of the
// linear slope near rest, for fine moves, the whole of it at a full
// deflection.
inline double spaceMouseCurveGain(double magnitude) {
  return 0.25 + 0.75 * (std::isfinite(magnitude) ? std::clamp(magnitude, 0.0, 1.0) : 0.0);
}

// One axis moved alone: past the dead zone, rescaled to 0..1 with the
// gentle curve, sign kept.
inline double spaceMouseResponse(double value) {
  const double t = spaceMousePastDeadzone(value);
  return t * spaceMouseCurveGain(std::abs(t));
}

// The curve for the axes moved together (mitcad#5095, GitHub
// mitcad/Mitcad#1689): each kind's axes (those whose `actions` pan or zoom
// the view; those whose actions turn it: by default the translations tx,
// ty, tz and the rotations rx, ry, rz) take one gain, the curve's at the
// kind's whole deflection past the dead zone (the length of its axes'
// deflections), so that a blend keeps its direction. The curve taken axis
// by axis gave a weaker axis a smaller gain than the stronger one beside
// it: a tilt of 0.6 with a spin of 0.2 turned the view 6.4 times as much
// about the one as the other, not 3 times, and the blend read as a tilt
// alone. An axis
// moved alone, or alone of its kind, gets exactly spaceMouseResponse; an
// axis in the dead zone stays at none. `past` holds the axes'
// spaceMousePastDeadzone values (0 for an axis that does not move the
// view, which then adds nothing to the gain).
inline SpaceMouseAxes spaceMouseBlendedResponse(const SpaceMouseAxes& past,
                                                const SpaceMouseActions& actions = kSpaceMouseOwnMotions) {
  std::array<double, 2> squares{};
  const auto kind = [&actions](std::size_t axis) -> std::size_t {
    return spaceMouseMotionTurns(actions[axis]) ? 1 : 0;
  };
  for (std::size_t axis = 0; axis < 6; ++axis) {
    const double value = std::isfinite(past[axis]) ? std::clamp(past[axis], -1.0, 1.0) : 0.0;
    squares[kind(axis)] += value * value;
  }
  SpaceMouseAxes result{};
  for (std::size_t axis = 0; axis < 6; ++axis) {
    const double value = std::isfinite(past[axis]) ? std::clamp(past[axis], -1.0, 1.0) : 0.0;
    result[axis] = value * spaceMouseCurveGain(std::sqrt(squares[kind(axis)]));
  }
  return result;
}

// One axis's deflection, 0 to a full one (beyond a full one counts as a
// full one, as in spaceMouseResponse; a value that is no number as none).
inline double spaceMouseDeflection(double value) {
  return std::isfinite(value) ? std::min(std::abs(value), 1.0) : 0.0;
}

// Whether any axis is deflected past the dead zone (mitcad#1981).
inline bool spaceMouseDeflected(const SpaceMouseAxes& axes) {
  return std::any_of(axes.begin(), axes.end(),
                     [](double value) { return spaceMouseDeflection(value) > kSpaceMouseDeadzone; });
}

// How far a device's cap goes (mitcad#1720): the largest deflection it has
// shown of each kind, translation and rotation, so that axes are compared
// as shares of their own kind's full deflection and one kind does not win
// by its scale. The devices report both kinds on one nominal scale
// (kSpaceMouseFullScale), but caps reach them unevenly: a SpaceMouse
// Compact was seen reaching 350 counts in translation and 280 in rotation,
// a SpaceNavigator 190 in translation and 340 in rotation. A reach starts
// at `start` for both kinds (the same, so that a new device's axes compare
// as they come) and grows with every deflection beyond it, up to a full
// one. The default start, a full deflection, is the nominal scale and
// learns nothing; the controller starts each device at
// kSpaceMouseReachStart.
class SpaceMouseReach {
public:
  explicit SpaceMouseReach(double start = 1.0)
      : m_start(sanitized(start)), m_translation(m_start), m_rotation(m_start) {}

  // A frame's axes: a deflection beyond its kind's reach widens it.
  void add(const SpaceMouseAxes& axes) {
    for (std::size_t axis = 0; axis < 6; ++axis) {
      double& reach = axis < 3 ? m_translation : m_rotation;
      reach = std::max(reach, spaceMouseDeflection(axes[axis]));
    }
  }
  // The reach of an axis's kind (tx, ty, tz the translation; rx, ry, rz
  // the rotation).
  double of(std::size_t axis) const { return axis < 3 ? m_translation : m_rotation; }
  // An axis's deflection as a share of its kind's reach, what the
  // comparisons between axes use.
  double share(std::size_t axis, double value) const { return spaceMouseDeflection(value) / of(axis); }
  void reset() { m_translation = m_rotation = m_start; }

private:
  static double sanitized(double start) { return std::isfinite(start) ? std::clamp(start, 0.1, 1.0) : 1.0; }
  double m_start;
  double m_translation;
  double m_rotation;
};

// The reach a device starts with, in both kinds, until it shows more.
constexpr double kSpaceMouseReachStart = 0.5;
// Dominant axis only (mitcad#1720): the deflection the strongest axis must
// reach before it is chosen, and before another axis may take over from
// the held one. Above the dead zone, so that the first stray counts of a
// motion (a cap pushed in was seen moving 0.06-0.09 up first) choose
// nothing, and so that the axes that linger as the cap returns to rest
// (seen up to 0.08 after the held axis was back in the dead zone) do not
// take over.
constexpr double kSpaceMouseDominantChoice = 0.1;
// How many times the held axis's share of its reach another axis's share
// must be before it takes over: a cap pushed left was seen reporting up to
// 1.34 times as much in and out as left during the push.
constexpr double kSpaceMouseDominantMargin = 1.5;

// Dominant axis only with a hold (mitcad#1720, GitHub mitcad/Mitcad#343):
// the one axis that moves the view. The axis is chosen once the strongest
// eligible axis (switched on and not locked) is deflected
// kSpaceMouseDominantChoice, and kept until the cap is back at rest (every
// axis, eligible or not, in the dead zone); before that another axis takes
// over only when it is deflected as far and its share of its reach is
// more than kSpaceMouseDominantMargin times the held one's (a held axis
// switched off or locked meanwhile counts as none). Axes are compared as
// shares of their kind's reach. Choosing again at every frame let a cap
// that couples its axes flip between two of similar size during one
// motion: the view alternated between them, mixed motion and jumps.
class SpaceMouseDominantAxis {
public:
  // The axis (0 tx … 5 rz) that moves the view for the device's `axes` this
  // frame, or -1 for none.
  int update(const SpaceMouseAxes& axes, const std::array<bool, 6>& eligible, const SpaceMouseReach& reach) {
    bool rest = true;
    for (const double value : axes) {
      if (spaceMouseDeflection(value) > kSpaceMouseDeadzone) {
        rest = false;
      }
    }
    if (rest) {
      m_held = -1;
      return m_held;
    }
    std::array<double, 6> shares{};
    int strongest = -1;
    for (std::size_t axis = 0; axis < 6; ++axis) {
      if (eligible[axis] && spaceMouseDeflection(axes[axis]) > kSpaceMouseDeadzone) {
        shares[axis] = reach.share(axis, axes[axis]);
        if (strongest < 0 || shares[axis] > shares[static_cast<std::size_t>(strongest)]) {
          strongest = static_cast<int>(axis);
        }
      }
    }
    if (strongest < 0 || strongest == m_held ||
        spaceMouseDeflection(axes[static_cast<std::size_t>(strongest)]) < kSpaceMouseDominantChoice) {
      return m_held;
    }
    if (m_held < 0 || shares[static_cast<std::size_t>(strongest)] >
                          kSpaceMouseDominantMargin * shares[static_cast<std::size_t>(m_held)]) {
      m_held = strongest;
    }
    return m_held;
  }
  int held() const { return m_held; }
  void reset() { m_held = -1; }

private:
  int m_held = -1;
};

// What the 3D mouse's mapping keeps from one frame to the next
// (mitcad#1720): the device's reach and Dominant axis only's held axis.
// The controller keeps one for its device; without one, every frame is
// taken as a motion's first, on the nominal scale.
struct SpaceMouseMemory {
  SpaceMouseReach reach{kSpaceMouseReachStart};
  SpaceMouseDominantAxis dominant;
};

// The cross-talk filter (mitcad#1720): the device's axes with every axis
// deflected less than `percent` % of the axis deflected most set to zero,
// each deflection a share of its kind's `reach` (SpaceMouseReach; by
// default the nominal scale); 0 keeps them all. It compares the device's
// own values, before the response curve, the axes switched off and the
// locks: the coupling is the cap's, so a motion along an axis switched off
// or locked does not leak into the others either.
inline SpaceMouseAxes spaceMouseWithoutCrossTalk(const SpaceMouseAxes& axes, int percent,
                                                 const SpaceMouseReach& reach = SpaceMouseReach()) {
  SpaceMouseAxes result = axes;
  const int share = sanitizeSpaceMouseCrossTalk(percent);
  if (share == 0) {
    return result;
  }
  double strongest = 0.0;
  for (std::size_t axis = 0; axis < 6; ++axis) {
    strongest = std::max(strongest, reach.share(axis, axes[axis]));
  }
  const double least = strongest * share / 100.0;
  for (std::size_t axis = 0; axis < 6; ++axis) {
    if (!(std::isfinite(result[axis]) && reach.share(axis, result[axis]) >= least)) {
      result[axis] = 0.0;
    }
  }
  return result;
}

// What each of the cap's axes gives the motion it drives, in the axes'
// order (spaceMouseRates adds them to the motions): the cross-talk filter
// (unless the dominant axis alone moves the view), the response curve, the
// axes switched off, the locks (a flat view has its rotation locked), the
// reversed directions and the dominant axis. The filters judge the device,
// so they compare the cap's own axes; the locks and the curve's kinds go by
// the motion an axis drives (mitcad#6563): Lock rotation stops a push set
// to Spin, and a twist set to Pan moves a flat view. `memory` (the
// controller's) learns the device's reach and holds the dominant axis;
// without it the frame stands alone.
inline SpaceMouseAxes spaceMouseFiltered(const SpaceMouseSettings& settings, const SpaceMouseAxes& axes, bool flat,
                                         SpaceMouseMemory* memory = nullptr) {
  SpaceMouseReach nominal;
  SpaceMouseDominantAxis single;
  const SpaceMouseReach* reach = &nominal;
  SpaceMouseDominantAxis* dominant = &single;
  if (memory != nullptr) {
    memory->reach.add(axes);
    reach = &memory->reach;
    dominant = &memory->dominant;
  }
  std::array<bool, 6> eligible{};
  for (std::size_t axis = 0; axis < 6; ++axis) {
    const bool rotation = spaceMouseMotionTurns(settings.actions[axis]);
    eligible[axis] = settings.axisOn[axis] && !(rotation && (settings.lockRotation || flat)) &&
                     !(!rotation && settings.lockTranslation);
  }
  int held = -1;
  if (settings.dominantAxis) {
    held = dominant->update(axes, eligible, *reach);
  } else {
    dominant->reset();
  }
  const SpaceMouseAxes device =
      settings.dominantAxis ? axes : spaceMouseWithoutCrossTalk(axes, settings.crossTalk, *reach);
  // The axes that move the view, past the dead zone; the curve's gain
  // from each kind's as a whole (spaceMouseBlendedResponse, mitcad#5095).
  SpaceMouseAxes past{};
  for (std::size_t axis = 0; axis < 6; ++axis) {
    if (!eligible[axis] || (settings.dominantAxis && static_cast<int>(axis) != held)) {
      continue;
    }
    past[axis] = spaceMousePastDeadzone(device[axis]);
  }
  SpaceMouseAxes result = spaceMouseBlendedResponse(past, settings.actions);
  for (std::size_t axis = 0; axis < 6; ++axis) {
    if (settings.reversed[axis] && result[axis] != 0.0) {
      result[axis] = -result[axis];
    }
  }
  return result;
}

// What the camera does per second, as the cap asks for it in Object mode
// (the model following the cap); spaceMouseMove turns it round for the
// other modes.
struct SpaceMouseRates {
  double panX = 0.0;  // view heights per second, the model moving right
  double panY = 0.0;  // view heights per second, the model moving up
  double zoom = 0.0;  // e-folds of the view's height per second, > 0 closer
  double pitch = 0.0; // radians per second the model turns about the view's x (right)
  double yaw = 0.0;   // ... about the view's y (up)
  double roll = 0.0;  // ... about the view's z (toward the user)
  bool moving() const {
    return panX != 0.0 || panY != 0.0 || zoom != 0.0 || pitch != 0.0 || yaw != 0.0 || roll != 0.0;
  }
  bool turning() const { return pitch != 0.0 || yaw != 0.0 || roll != 0.0; }
};

// How many of the cap's axes move the view (mitcad#5095), from what
// spaceMouseFiltered gives: each not zero, whichever motion it drives.
inline int spaceMouseMovingAxes(const SpaceMouseAxes& moved) {
  return static_cast<int>(std::count_if(moved.begin(), moved.end(), [](double value) { return value != 0.0; }));
}

// The view's rates for the cap's axes: each axis adds to the motion it
// drives (SpaceMouseSettings::actions, mitcad#6563), so the amounts of
// several axes set to one motion add up. `memory` as in spaceMouseFiltered;
// `movingAxes` gets how many axes move the view (spaceMouseMovingAxes).
inline SpaceMouseRates spaceMouseRates(const SpaceMouseSettings& settings, const SpaceMouseAxes& axes, bool flat,
                                       SpaceMouseMemory* memory = nullptr, int* movingAxes = nullptr) {
  if (movingAxes != nullptr) {
    *movingAxes = 0;
  }
  if (!settings.enabled) {
    return {};
  }
  const SpaceMouseAxes moved = spaceMouseFiltered(settings, axes, flat, memory);
  if (movingAxes != nullptr) {
    *movingAxes = spaceMouseMovingAxes(moved);
  }
  const double speed = sanitizeSpaceMouseSpeed(settings.speed);
  SpaceMouseRates rates;
  for (std::size_t axis = 0; axis < 6; ++axis) {
    switch (settings.actions[axis]) {
    case SpaceMouseMotion::PanX:
      rates.panX += moved[axis] * kSpaceMousePanRate * speed;
      break;
    case SpaceMouseMotion::PanY:
      rates.panY += moved[axis] * kSpaceMousePanRate * speed;
      break;
    case SpaceMouseMotion::Zoom:
      rates.zoom += moved[axis] * kSpaceMouseZoomRate * speed;
      break;
    case SpaceMouseMotion::Tilt:
      rates.pitch += moved[axis] * kSpaceMouseTurnRate * speed;
      break;
    case SpaceMouseMotion::Spin:
      rates.yaw += moved[axis] * kSpaceMouseTurnRate * speed;
      break;
    case SpaceMouseMotion::Roll:
      rates.roll += moved[axis] * kSpaceMouseTurnRate * speed;
      break;
    }
  }
  return rates;
}

// A motion's axes for the debug log (mitcad#1720), on every platform: the
// largest deflection of each axis while the cap moved (sign kept, the
// view's frame, before an axis's Reverse), and what the strongest axis
// does to the model in Object mode, so that a check with a device reads
// from the log alone whether each motion of the cap follows it. For
// example "3D mouse axes: tx 0.00, ty 0.00, tz 0.00, rx -0.62, ry 0.03,
// rz 0.00; strongest rx: in Object mode the model tilts its top away from
// the user". An axis set to another motion than its own (mitcad#6563) names
// it, and the model does that one: "…; strongest rz, set to pan-x: in
// Object mode the model moves right".
//
// With how many axes a frame came (mitcad#5095, GitHub
// mitcad/Mitcad#1689), a second line, "3D mouse axes at once: up to 3
// sent, 3 moved the view": the most axes one frame of the motion had (not
// zero) and the most that moved the view in one frame after MitCad's own
// filters. A device read directly sends several axes in a frame of any
// motion along several; a driver that keeps only the axis moved most sends
// one, whatever the 3D Mouse tab says.
class SpaceMouseAxesLog {
public:
  // Axes that moved the view.
  void add(const SpaceMouseAxes& axes) {
    for (std::size_t axis = 0; axis < 6; ++axis) {
      if (std::isfinite(axes[axis]) && std::abs(axes[axis]) > std::abs(m_peak[axis])) {
        m_peak[axis] = axes[axis];
      }
    }
    m_moved = true;
  }
  // The same, with how many axes moved the view in that frame
  // (spaceMouseMovingAxes), for the line of axes at once.
  void add(const SpaceMouseAxes& axes, int moving) {
    add(axes);
    int sent = 0;
    for (const double value : axes) {
      sent += std::isfinite(value) && value != 0.0 ? 1 : 0;
    }
    m_sentTogether = std::max(m_sentTogether, sent);
    m_movingTogether = std::max(m_movingTogether, moving);
    m_counted = true;
  }

  // The motion's most axes in one frame, as sent (0 when no frame was
  // counted).
  int sentTogether() const { return m_counted ? m_sentTogether : 0; }
  // How many axes the motion deflected at least kSpaceMouseDominantChoice
  // (each at its own peak, in any frame).
  int strongAxes() const {
    int count = 0;
    for (const double value : m_peak) {
      count += spaceMouseDeflection(value) >= kSpaceMouseDominantChoice ? 1 : 0;
    }
    return count;
  }
  // The line of axes at once, before take() (empty when nothing moved or
  // no frame was counted).
  QString together() const {
    if (!m_moved || !m_counted) {
      return QString();
    }
    return QStringLiteral("3D mouse axes at once: up to %1 sent, %2 moved the view")
        .arg(m_sentTogether)
        .arg(m_movingTogether);
  }

  // What each motion, positive and negative, does to the model in Object
  // mode.
  static const char* objectMotion(SpaceMouseMotion motion, bool positive) {
    static const char* const motions[6][2] = {
        {"moves left", "moves right"},
        {"moves down", "moves up"},
        {"moves away", "comes closer"},
        {"tilts its top away from the user", "tilts its top toward the user"},
        {"turns clockwise seen from above", "turns counter-clockwise seen from above"},
        {"rolls clockwise as the user sees it", "rolls counter-clockwise as the user sees it"}};
    return motions[static_cast<std::size_t>(motion)][positive ? 1 : 0];
  }

  // The line once the cap has come to rest after a motion (empty when
  // nothing moved since the last one); starts the next motion afresh.
  // `actions`: the motion each axis drives (SpaceMouseSettings::actions).
  QString take(const SpaceMouseActions& actions = kSpaceMouseOwnMotions) {
    if (!m_moved) {
      return QString();
    }
    QString text = QStringLiteral("3D mouse axes: ");
    std::size_t strongest = 0;
    for (std::size_t axis = 0; axis < 6; ++axis) {
      if (axis > 0) {
        text += QStringLiteral(", ");
      }
      text += QStringLiteral("%1 %2").arg(QLatin1String(spaceMouseAxisKey(axis))).arg(m_peak[axis], 0, 'f', 2);
      if (std::abs(m_peak[axis]) > std::abs(m_peak[strongest])) {
        strongest = axis;
      }
    }
    if (m_peak[strongest] != 0.0) {
      const SpaceMouseMotion motion = actions[strongest];
      const QString set = motion == kSpaceMouseOwnMotions[strongest]
                              ? QString()
                              : QStringLiteral(", set to %1").arg(QLatin1String(spaceMouseMotionId(motion)));
      text += QStringLiteral("; strongest %1%2: in Object mode the model %3")
                  .arg(QLatin1String(spaceMouseAxisKey(strongest)), set,
                       QLatin1String(objectMotion(motion, m_peak[strongest] > 0.0)));
    }
    m_peak = SpaceMouseAxes{};
    m_moved = false;
    m_sentTogether = 0;
    m_movingTogether = 0;
    m_counted = false;
    return text;
  }

private:
  SpaceMouseAxes m_peak{};
  bool m_moved = false;
  int m_sentTogether = 0;
  int m_movingTogether = 0;
  bool m_counted = false;
};

// Whether the device's driver keeps only the axis moved most (mitcad#5095,
// GitHub mitcad/Mitcad#1689), read from the motions themselves: a motion
// that deflected several axes (each at least kSpaceMouseDominantChoice)
// with never more than one in a frame. A device read directly cannot do
// that: within one motion an axis still deflected is not zero while the
// next one starts. kMotions such motions in a row say so; a motion with
// several axes in one frame says the driver sends them all (its Dominant
// turned off meanwhile). The MitCad client asks the driver to turn it off
// (SpaceMouseDriverReports.hpp); this tells when the driver kept it
// anyway, and Preferences' 3D Mouse tab then says to turn it off there.
class SpaceMouseOneAxisEvidence {
public:
  static constexpr int kMotions = 2;

  // A motion came to rest: the most axes one of its frames had and how
  // many it deflected (SpaceMouseAxesLog::sentTogether, strongAxes).
  void motionEnded(int sentTogether, int strongAxes) {
    if (sentTogether >= 2) {
      m_motions = 0;
    } else if (sentTogether == 1 && strongAxes >= 2) {
      m_motions = std::min(m_motions + 1, kMotions);
    }
  }
  bool seen() const { return m_motions >= kMotions; }
  void reset() { m_motions = 0; }

private:
  int m_motions = 0;
};

// A camera as plain numbers: the eye, the target, the up direction, the
// camera's scale (`height`: Graphic3d_Camera::Scale, the view's shorter
// side at the target, which the zoom scales and SetScale takes back) and
// the view's visible height at the target (`panHeight`, what a pan of one
// view height moves; 0: the scale). The scale is not the visible height
// in a view taller than wide (mitcad#951: reading the visible height and
// setting it as the scale grew the view by its aspect at every frame).
using SpaceMouseVec = std::array<double, 3>;
struct SpaceMousePose {
  SpaceMouseVec eye{};
  SpaceMouseVec target{};
  SpaceMouseVec up{{0.0, 0.0, 1.0}};
  double height = 1.0;
  double panHeight = 0.0;
};

namespace spacemouse_detail {
inline SpaceMouseVec add(const SpaceMouseVec& a, const SpaceMouseVec& b) { return {a[0] + b[0], a[1] + b[1], a[2] + b[2]}; }
inline SpaceMouseVec sub(const SpaceMouseVec& a, const SpaceMouseVec& b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }
inline SpaceMouseVec scale(const SpaceMouseVec& a, double s) { return {a[0] * s, a[1] * s, a[2] * s}; }
inline double dot(const SpaceMouseVec& a, const SpaceMouseVec& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
inline SpaceMouseVec cross(const SpaceMouseVec& a, const SpaceMouseVec& b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}
inline double length(const SpaceMouseVec& a) { return std::sqrt(dot(a, a)); }
inline bool finite(const SpaceMouseVec& a) {
  return std::isfinite(a[0]) && std::isfinite(a[1]) && std::isfinite(a[2]);
}
// Rodrigues: `v` turned by `angle` about the unit `axis`.
inline SpaceMouseVec rotated(const SpaceMouseVec& v, const SpaceMouseVec& axis, double angle) {
  const double c = std::cos(angle);
  const double s = std::sin(angle);
  return add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)));
}
// A pose turned by `angle` about the line through `pivot` along `axis`.
inline void turn(SpaceMousePose& pose, const SpaceMouseVec& pivot, const SpaceMouseVec& axis, double angle) {
  pose.eye = add(pivot, rotated(sub(pose.eye, pivot), axis, angle));
  pose.target = add(pivot, rotated(sub(pose.target, pivot), axis, angle));
  pose.up = rotated(pose.up, axis, angle);
}
} // namespace spacemouse_detail

// How spaceMouseMove follows the cap (mitcad#978): the Navigation mode, the
// 3D mouse's Lock horizon, and whether the view is in perspective (Fly
// turns about the eye only then).
struct SpaceMouseStyle {
  SpaceMouseMode mode = SpaceMouseMode::Object;
  bool lockHorizon = false;
  bool perspective = true;
};

// The camera after `seconds` of `rates`: panned across the view, turned
// and zoomed. Object mode moves the camera opposite to the cap, the model
// following it; Camera and Fly move it with the cap. Object and Camera
// turn about `pivot` (the orbit's centre), Fly in perspective about the
// eye. With Lock horizon it turns about Z and across the view only, never
// rolls, and stops a degree short of looking straight along Z. A pose
// that makes no view comes back unchanged.
inline SpaceMousePose spaceMouseMove(const SpaceMousePose& pose, const SpaceMouseVec& pivot,
                                     const SpaceMouseRates& asked, double seconds, const SpaceMouseStyle& style) {
  using namespace spacemouse_detail;
  // The camera with the cap: every rate the other way round. An axis's
  // Reverse (spaceMouseRates) turns it round again.
  SpaceMouseRates rates = asked;
  if (style.mode != SpaceMouseMode::Object) {
    for (double* rate : {&rates.panX, &rates.panY, &rates.zoom, &rates.pitch, &rates.yaw, &rates.roll}) {
      *rate = -*rate;
    }
  }
  const bool aboutEye = style.mode == SpaceMouseMode::Fly && style.perspective;
  const bool zUp = style.lockHorizon;
  const SpaceMouseVec toTarget = sub(pose.target, pose.eye);
  const double distance = length(toTarget);
  if (!(distance > 0.0) || !std::isfinite(distance) || !(pose.height > 0.0) || !std::isfinite(seconds) ||
      seconds < 0.0 || !finite(pivot)) {
    return pose;
  }
  const SpaceMouseVec direction = scale(toTarget, 1.0 / distance);
  SpaceMouseVec up = sub(pose.up, scale(direction, dot(pose.up, direction)));
  const double upLength = length(up);
  if (!(upLength > 1e-12)) {
    return pose;
  }
  up = scale(up, 1.0 / upLength);
  const SpaceMouseVec right = cross(direction, up);
  SpaceMousePose result = pose;
  result.up = up;
  // The model moves with the cap: the camera the other way (in Object
  // mode; the rates are turned round for the others).
  const SpaceMouseVec offset =
      scale(add(scale(right, rates.panX), scale(up, rates.panY)),
            -seconds * (pose.panHeight > 0.0 && std::isfinite(pose.panHeight) ? pose.panHeight : pose.height));
  result.eye = add(result.eye, offset);
  result.target = add(result.target, offset);
  // Fly turns in place: about the eye, which the turns then keep.
  const SpaceMouseVec centre = aboutEye ? result.eye : pivot;
  if (zUp) {
    const SpaceMouseVec z{{0.0, 0.0, dot(up, SpaceMouseVec{{0.0, 0.0, 1.0}}) < 0.0 ? -1.0 : 1.0}};
    turn(result, centre, z, -rates.yaw * seconds);
    SpaceMousePose pitched = result;
    const SpaceMouseVec turnedRight = cross(scale(sub(result.target, result.eye), 1.0 / distance), result.up);
    const double sideways = length(turnedRight);
    if (sideways > 1e-12) {
      turn(pitched, centre, scale(turnedRight, 1.0 / sideways), -rates.pitch * seconds);
      const auto along = [&distance](const SpaceMousePose& p) {
        return std::abs(sub(p.target, p.eye)[2]) / distance;
      };
      // Never over the pole: a pitch toward Z stops a degree short of it.
      const double limit = std::cos(3.14159265358979323846 / 180.0);
      if (along(pitched) <= limit || along(pitched) < along(result)) {
        result = pitched;
      }
    }
  } else {
    // The model turns by (pitch, yaw, roll) about the view's axes; the
    // camera by the opposite about the centre.
    const SpaceMouseVec toward = scale(direction, -1.0);
    const SpaceMouseVec spin =
        add(add(scale(right, rates.pitch), scale(up, rates.yaw)), scale(toward, rates.roll));
    const double rate = length(spin);
    if (rate > 0.0) {
      turn(result, centre, scale(spin, 1.0 / rate), -rate * seconds);
    }
  }
  result.height = pose.height * std::exp(-rates.zoom * seconds);
  result.panHeight = pose.panHeight * std::exp(-rates.zoom * seconds);
  if (!finite(result.eye) || !finite(result.target) || !finite(result.up) || !(result.height > 0.0) ||
      !std::isfinite(result.height)) {
    return pose;
  }
  return result;
}

// The 3D mouse as Preferences shows it (set by SpaceMouseController): what
// is connected, and how many buttons the device has used so far; whether
// the vendor's driver runs (set as Preferences opens, mitcad#1981: its
// tab then says to turn off the driver's emulated input).
struct SpaceMouseStatus {
  QString text;
  int buttonsSeen = 0;
  bool vendorDriver = false;
  // Whether the vendor's driver may still send only the axis moved most
  // (mitcad#5095): its own Dominant could not be turned off for MitCad
  // (set as Preferences opens). The tab then says to turn it off there.
  bool driverDominant = false;
  // Whether the device's axes came one at a time in motions along several
  // (mitcad#5095, SpaceMouseOneAxisEvidence; set by SpaceMouseController
  // as each motion ends): the driver keeps its Dominant although asked to
  // turn it off. Preferences then sets driverDominant too.
  bool driverOneAxis = false;
  // The connected device's name as the backend gives it (empty: none),
  // for its keys' names (spaceMouseKeyName), and the buttons it pressed
  // so far (bit 0 the first), whose rows Preferences shows (mitcad#2678).
  QString device;
  std::uint32_t buttonsPressed = 0;
  // Preferences' 3D Mouse tab (mitcad#2678): whether it takes a button's
  // press now (shown in the active window), and the press it takes, which
  // then shows the button's row and runs nothing; `captureOwner` is the
  // page that set them.
  std::function<bool()> capturing;
  std::function<void(int button)> capture;
  const void* captureOwner = nullptr;
};

inline SpaceMouseStatus& spaceMouseStatus() {
  static SpaceMouseStatus status;
  return status;
}

// Whether Preferences' 3D Mouse tab takes the 3D mouse's button presses
// now (mitcad#2678): the window's acceptsInput lets them in then.
inline bool spaceMouseButtonsCaptured() {
  const SpaceMouseStatus& status = spaceMouseStatus();
  return status.capturing && status.capture && status.capturing();
}

// A button's press for Preferences' 3D Mouse tab (mitcad#2678): true when
// the tab took it (its row shown), so that it runs nothing.
inline bool spaceMouseCaptureButton(int button) {
  if (!spaceMouseButtonsCaptured()) {
    return false;
  }
  // A copy: the page may set the hooks again while it takes the press.
  const std::function<void(int)> take = spaceMouseStatus().capture;
  take(button);
  return true;
}

} // namespace mitcad
