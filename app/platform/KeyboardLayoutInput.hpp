// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <Qt>
#include <QtGlobal>

class QWindow;

// The system's own keyboard layouts typed by the UI tests (mitcad#5001,
// GitHub mitcad/Mitcad#1682; app/COMMANDS.md "Shortcuts with a non-Latin
// keyboard layout: the system's own layouts"). The driver step key-layout
// types a Latin letter or digit key at its place on the keyboard as a
// layout of the system (Russian, Ukrainian) types it, from the system's own
// layout data, not from MitCad's tables:
//
// - the key's place is where the system's US English layout has that
//   letter: Windows the scan code (MapVirtualKeyEx), macOS the key code
//   whose character the US layout types (UCKeyTranslate), X11 and Wayland
//   the XKB keycode whose keysym the "us" layout gives (xkbcommon);
// - the layout's letter there comes from the same data of the named layout
//   (Windows the virtual key and ToUnicodeEx, macOS UCKeyTranslate, XKB the
//   keysym of the "ru" or "ua" layout).
//
// With AltGr (mitcad#5457, `altGr` below) the German layout's AltGr+E gives
// the euro sign as this platform reports AltGr.
//
// Windows and macOS then deliver the key through the platform's own input
// path, so that Qt's key mapper makes the event as from a person's keyboard
// (postKey): Windows activates the layout for the GUI thread and posts
// WM_KEYDOWN and WM_KEYUP, which Qt's event loop translates (WM_CHAR) with
// that layout; macOS sends key-down and key-up NSEvents with the key code
// and the layout's characters. The X11 and Wayland events come from the X
// server or the compositor, which the Linux tests drive themselves
// (ui_keyboard_layout, tools/ui-key-position-wayland-test.sh): there the
// driver sends the key with the codes read here (postsNativeKeys false).
// So does Windows in a window station without keyboard layouts (the build
// VM's SSH session 0, where no layout can be loaded or activated): the
// codes and the letter then come from the layouts' own files.
//
// So KeyPosition's native-code tables (framework/KeyPosition.cpp) are
// checked against each system's own layouts: a wrong table entry makes the
// key match no shortcut. Test code only; nothing here changes the user's
// layout: Windows gives the GUI thread its earlier layout back (endKeys), a
// layout the step loaded is unloaded again, and macOS reads the layout
// data without selecting an input source.
namespace mitcad::layout_input {

// A key as a layout types it at a place, with the native codes Qt's events
// carry on this platform: Windows the scan code and the virtual key, macOS
// the key code in nativeVirtualKey (scan code 0), X11 and Wayland the XKB
// keycode in nativeScanCode and the keysym in nativeVirtualKey.
struct LayoutKey {
  // QKeyEvent::key(): the letter's upper case (a Latin key's Qt::Key_*).
  int key = 0;
  // What the key types, as the event's text.
  QString text;
  quint32 nativeScanCode = 0;
  quint32 nativeVirtualKey = 0;
  // The modifiers Qt's event carries: none, or with AltGr this platform's
  // (Windows Ctrl and Alt, macOS Option as Alt, X11 and Wayland the group
  // switch).
  Qt::KeyboardModifiers modifiers;
};

// The layouts the step knows by their XKB names: "us" (US English), "ru"
// (Russian), "ua" (Ukrainian), "de" (German, whose AltGr+E is the euro
// sign, mitcad#5457).
bool knownLayout(const QString& layout);

// What the system's layout `layout` types at the place of the Latin letter
// or digit key `latinKey` (Qt::Key_A … Qt::Key_Z, Qt::Key_0 … Qt::Key_9),
// without modifiers. False, with the cause in words in `error`, when the
// system has no such layout or the key has no place in its US layout.
// `altGr` (mitcad#5457): with AltGr held (Option on macOS); `text` and
// `modifiers` are then that key's, `key` stays the key without AltGr on
// Windows and macOS and is the character's on X11 and Wayland, and it is
// false when the layout types no character there.
bool layoutKeyAt(const QString& layout, int latinKey, LayoutKey& key, QString& error, bool altGr = false);

// Whether this platform delivers the keys itself (postKey): Windows (where
// its window station has keyboard layouts) and macOS.
bool postsNativeKeys();

// Delivers a press and a release of the key at `latinKey`'s place, typed
// with `layout`, to the native window of `window` through the platform's
// input path; `typed` gets what was sent. False, with the cause in words,
// when it could not (no such layout, no native window, another platform).
// With `altGr` Windows holds AltGr (Ctrl and the right Alt) in the GUI
// thread's key state until the next postKey or endKeys, which Qt and
// TranslateMessage read when they take the posted key.
bool postKey(QWindow* window, const QString& layout, int latinKey, LayoutKey& typed, QString& error,
             bool altGr = false);

// After the keys of a step have been delivered: Windows lets AltGr go,
// gives the GUI thread its earlier layout back and unloads a layout
// postKey loaded; nothing elsewhere.
void endKeys(QWindow* window);

} // namespace mitcad::layout_input
