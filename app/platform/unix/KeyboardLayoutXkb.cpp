// SPDX-License-Identifier: MIT
// The system's own keyboard layouts read by the UI tests on X11 and Wayland
// (mitcad#5001, platform/KeyboardLayoutInput.hpp): the key's place is the
// XKB keycode at which the "us" layout gives the letter's keysym, and the
// layout's keysym there comes from the system's XKB data of the named
// layout (xkbcommon, the "evdev" rules that the X server and the Wayland
// compositors use). The events themselves come from the X server or the
// compositor, which the Linux tests drive (ui_keyboard_layout): the driver
// sends the key with these codes (postsNativeKeys false).
#include "../KeyboardLayoutInput.hpp"

#include <QChar>
#include <QWindow>

#include <map>
#include <memory>

#if defined(MITCAD_XKBCOMMON)
#include <xkbcommon/xkbcommon.h>
#endif

namespace mitcad::layout_input {
namespace {

bool latinKey(int key) { return (key >= Qt::Key_A && key <= Qt::Key_Z) || (key >= Qt::Key_0 && key <= Qt::Key_9); }

#if defined(MITCAD_XKBCOMMON)

QString layoutWords(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return QStringLiteral("US English");
  }
  if (layout == QLatin1String("ru")) {
    return QStringLiteral("Russian");
  }
  if (layout == QLatin1String("de")) {
    return QStringLiteral("German");
  }
  return QStringLiteral("Ukrainian");
}

struct ContextDeleter {
  void operator()(xkb_context* context) const { xkb_context_unref(context); }
};
struct KeymapDeleter {
  void operator()(xkb_keymap* keymap) const { xkb_keymap_unref(keymap); }
};

xkb_context* context() {
  static const std::unique_ptr<xkb_context, ContextDeleter> shared(xkb_context_new(XKB_CONTEXT_NO_FLAGS));
  return shared.get();
}

// The layout's keymap, compiled once from the system's XKB data; null when
// the data has no such layout.
xkb_keymap* keymapOf(const QString& layout, QString& error) {
  static std::map<QString, std::unique_ptr<xkb_keymap, KeymapDeleter>> keymaps;
  const auto found = keymaps.find(layout);
  if (found != keymaps.end()) {
    return found->second.get();
  }
  if (context() == nullptr) {
    error = QStringLiteral("the system's keyboard layouts could not be read");
    return nullptr;
  }
  const QByteArray name = layout.toLatin1();
  xkb_rule_names names = {};
  names.rules = "evdev";
  names.model = "pc105";
  names.layout = name.constData();
  names.variant = "";
  names.options = "";
  xkb_keymap* keymap = xkb_keymap_new_from_names(context(), &names, XKB_KEYMAP_COMPILE_NO_FLAGS);
  if (keymap == nullptr) {
    error = QStringLiteral("the %1 keyboard layout is not on this system").arg(layoutWords(layout));
    return nullptr;
  }
  keymaps.emplace(layout, std::unique_ptr<xkb_keymap, KeymapDeleter>(keymap));
  return keymap;
}

// The keysym of a keycode's level in the keymap's first layout (0: without
// modifiers, 2: with AltGr); 0 for none.
constexpr xkb_level_index_t kAltGrLevel = 2;
xkb_keysym_t firstKeysym(xkb_keymap* keymap, xkb_keycode_t keycode, xkb_level_index_t level = 0) {
  const xkb_keysym_t* syms = nullptr;
  const int count = xkb_keymap_key_get_syms_by_level(keymap, keycode, 0, level, &syms);
  return count >= 1 && syms != nullptr ? syms[0] : 0;
}

#endif

} // namespace

bool knownLayout(const QString& layout) {
  return layout == QLatin1String("us") || layout == QLatin1String("ru") || layout == QLatin1String("ua") ||
         layout == QLatin1String("de");
}

bool layoutKeyAt(const QString& layout, int key, LayoutKey& typed, QString& error, bool altGr) {
  typed = LayoutKey();
  if (!latinKey(key)) {
    error = QStringLiteral("the key is no Latin letter or digit");
    return false;
  }
  if (!knownLayout(layout)) {
    error = QStringLiteral("'%1' is no keyboard layout the test knows").arg(layout);
    return false;
  }
#if defined(MITCAD_XKBCOMMON)
  xkb_keymap* us = keymapOf(QStringLiteral("us"), error);
  if (us == nullptr) {
    return false;
  }
  xkb_keymap* target = keymapOf(layout, error);
  if (target == nullptr) {
    return false;
  }
  // The place: the keycode whose keysym in "us" is the letter's lower case
  // or the digit (the Latin-1 keysyms are their characters; the keypad's
  // digits are other keysyms).
  const auto wanted = static_cast<xkb_keysym_t>(QChar::toLower(static_cast<char32_t>(key)));
  xkb_keycode_t place = 0;
  const xkb_keycode_t last = xkb_keymap_max_keycode(us);
  for (xkb_keycode_t keycode = xkb_keymap_min_keycode(us); keycode <= last && place == 0; ++keycode) {
    if (firstKeysym(us, keycode) == wanted) {
      place = keycode;
    }
  }
  if (place == 0) {
    error = QStringLiteral("the US English keyboard layout has no place for the key");
    return false;
  }
  const xkb_keysym_t keysym = firstKeysym(target, place, altGr ? kAltGrLevel : 0);
  const char32_t character = xkb_keysym_to_utf32(keysym);
  if (character == 0) {
    error = (altGr ? QStringLiteral("the %1 keyboard layout types no character with AltGr at that place")
                   : QStringLiteral("the %1 keyboard layout types no letter at that place"))
                .arg(layoutWords(layout));
    return false;
  }
  typed.modifiers = altGr ? Qt::GroupSwitchModifier : Qt::NoModifier;
  typed.text = QString::fromUcs4(&character, 1);
  typed.key = static_cast<int>(QChar::toUpper(character));
  typed.nativeScanCode = place;
  typed.nativeVirtualKey = keysym;
  return true;
#else
  (void)altGr;
  error = QStringLiteral("this build reads no system keyboard layouts (built without xkbcommon)");
  return false;
#endif
}

bool postsNativeKeys() { return false; }

bool postKey(QWindow*, const QString&, int, LayoutKey& typed, QString& error, bool) {
  typed = LayoutKey();
  error = QStringLiteral("the X server or the Wayland compositor delivers the keys here");
  return false;
}

void endKeys(QWindow*) {}

} // namespace mitcad::layout_input
