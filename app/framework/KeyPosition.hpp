// SPDX-License-Identifier: MIT
#pragma once

#include <QKeyCombination>
#include <QKeySequence>
#include <QtGlobal>

class QKeyEvent;

namespace mitcad {

// A key typed with a layout of another script, matched by its place on the
// keyboard (mitcad#5001, GitHub mitcad/Mitcad#1682): with a Russian or
// Ukrainian layout the key printed G types a Cyrillic letter, so the
// shortcut G (stored and shown as the Latin key) did not match it in
// MitCad's own key handlers (ShortcutSequenceWait, DisabledShortcutNotice,
// CommandSession's in-command keys).
//
// The rule, the same everywhere: a key matches by what it types first, as
// before. Only a key that types a letter of a script other than Latin (a
// Cyrillic, Greek, Hebrew, Arabic or other letter) and matches nothing so
// gives the Latin letter or digit at the same place of the US QWERTY layout,
// by the key's native code, and is matched again with the same modifiers.
// The keys of Latin layouts (English, AZERTY, QWERTZ, Dvorak, their accented
// letters and punctuation) are never matched by their place. Text fields
// are not touched: the callers leave a key a text field takes to it.
//
// The native code read: Windows the virtual key (the VK codes of letters
// and digits stay at the US places in non-Latin layouts), macOS the
// virtual key code (kVK_ANSI_*), Linux and other X11 and Wayland systems
// the scan code (the XKB keycode, the evdev code + 8).

// The kind of native code a platform's key events carry.
enum class NativeKeyCodes { WindowsVirtualKey, MacKeyCode, XkbKeycode };

// This platform's kind.
NativeKeyCodes platformNativeKeyCodes();

// Whether `key` (a QKeyEvent::key()) is a letter of a script other than
// Latin.
bool isOtherScriptLetter(int key);

// The Latin letter or digit key (Qt::Key_A … Qt::Key_Z, Qt::Key_0 …
// Qt::Key_9) at a native code's place on the US QWERTY layout; 0 for
// another key.
int latinKeyAt(NativeKeyCodes codes, quint32 nativeScanCode, quint32 nativeVirtualKey);

// The Latin key at the place of `key` when `key` is a letter of another
// script (isOtherScriptLetter); 0 otherwise.
int keyAtPosition(int key, NativeKeyCodes codes, quint32 nativeScanCode, quint32 nativeVirtualKey);
// The same for an event of this platform.
int keyAtPosition(const QKeyEvent& event);

// keyAtPosition with the event's modifiers (without the keypad and group
// switch modifiers), as a key sequence's key; the empty combination
// (toCombined() == 0) when there is none.
QKeyCombination combinationAtPosition(const QKeyEvent& event);

// Whether `event` is the standard key `standard` (QKeyEvent::matches) or a
// key of another script at its place.
bool matchesByPosition(const QKeyEvent& event, QKeySequence::StandardKey standard);

// The native codes this kind gives the Latin letter or digit key
// `latinKey` (Qt::Key_A …, Qt::Key_0 …); both 0 for another key. For the
// UI tests' driver, which types keys as a non-Latin layout does.
struct NativeKeyCode {
  quint32 scanCode = 0;
  quint32 virtualKey = 0;
};
NativeKeyCode nativeCodeOf(NativeKeyCodes codes, int latinKey);

// The letter the Russian layout (JCUKEN) types at the place of the Latin
// letter key `latinKey`, as QKeyEvent::key() gives it (upper case); 0 for
// another key. For the UI tests' driver and the unit tests.
int russianLetterAt(int latinKey);

} // namespace mitcad
