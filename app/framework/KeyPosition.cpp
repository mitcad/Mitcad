// SPDX-License-Identifier: MIT
#include "KeyPosition.hpp"

#include <QChar>
#include <QKeyEvent>

namespace mitcad {
namespace {

// A Latin letter or digit key of the US QWERTY layout and its native codes:
// the XKB keycode (the evdev code + 8) and the macOS virtual key code
// (kVK_ANSI_*). Windows' virtual key of a letter or digit is its character.
struct Place {
  char key;
  quint8 xkb;
  quint8 mac;
};

constexpr Place kPlaces[] = {
    {'1', 10, 0x12}, {'2', 11, 0x13}, {'3', 12, 0x14}, {'4', 13, 0x15}, {'5', 14, 0x17}, {'6', 15, 0x16},
    {'7', 16, 0x1A}, {'8', 17, 0x1C}, {'9', 18, 0x19}, {'0', 19, 0x1D}, {'Q', 24, 0x0C}, {'W', 25, 0x0D},
    {'E', 26, 0x0E}, {'R', 27, 0x0F}, {'T', 28, 0x11}, {'Y', 29, 0x10}, {'U', 30, 0x20}, {'I', 31, 0x22},
    {'O', 32, 0x1F}, {'P', 33, 0x23}, {'A', 38, 0x00}, {'S', 39, 0x01}, {'D', 40, 0x02}, {'F', 41, 0x03},
    {'G', 42, 0x05}, {'H', 43, 0x04}, {'J', 44, 0x26}, {'K', 45, 0x28}, {'L', 46, 0x25}, {'Z', 52, 0x06},
    {'X', 53, 0x07}, {'C', 54, 0x08}, {'V', 55, 0x09}, {'B', 56, 0x0B}, {'N', 57, 0x2D}, {'M', 58, 0x2E},
};

// The Russian layout's upper-case letters at the places of A … Z.
constexpr char16_t kRussian[26] = {
    0x0424, 0x0418, 0x0421, 0x0412, 0x0423, 0x0410, 0x041F, 0x0420, 0x0428, 0x041E, 0x041B, 0x0414, 0x042C,
    0x0422, 0x0429, 0x0417, 0x0419, 0x041A, 0x042B, 0x0415, 0x0413, 0x041C, 0x0426, 0x0427, 0x041D, 0x042F,
};

bool isLatinLetterOrDigit(int key) {
  return (key >= Qt::Key_A && key <= Qt::Key_Z) || (key >= Qt::Key_0 && key <= Qt::Key_9);
}

} // namespace

NativeKeyCodes platformNativeKeyCodes() {
#if defined(Q_OS_WIN)
  return NativeKeyCodes::WindowsVirtualKey;
#elif defined(Q_OS_MACOS)
  return NativeKeyCodes::MacKeyCode;
#else
  return NativeKeyCodes::XkbKeycode;
#endif
}

bool isOtherScriptLetter(int key) {
  // ASCII, and Qt's keys that are no character (Qt::Key_Escape and on).
  if (key <= 0x7F || key > 0x10FFFF) {
    return false;
  }
  const auto code = static_cast<char32_t>(key);
  if (!QChar::isLetter(code)) {
    return false;
  }
  const QChar::Script script = QChar::script(code);
  return script != QChar::Script_Latin && script != QChar::Script_Common && script != QChar::Script_Inherited &&
         script != QChar::Script_Unknown;
}

int latinKeyAt(NativeKeyCodes codes, quint32 nativeScanCode, quint32 nativeVirtualKey) {
  switch (codes) {
  case NativeKeyCodes::WindowsVirtualKey: {
    const int key = static_cast<int>(nativeVirtualKey);
    return isLatinLetterOrDigit(key) ? key : 0;
  }
  case NativeKeyCodes::MacKeyCode:
    for (const Place& place : kPlaces) {
      if (static_cast<quint32>(place.mac) == nativeVirtualKey) {
        return place.key;
      }
    }
    return 0;
  case NativeKeyCodes::XkbKeycode:
    for (const Place& place : kPlaces) {
      if (static_cast<quint32>(place.xkb) == nativeScanCode) {
        return place.key;
      }
    }
    return 0;
  }
  return 0;
}

int keyAtPosition(int key, NativeKeyCodes codes, quint32 nativeScanCode, quint32 nativeVirtualKey) {
  if (!isOtherScriptLetter(key)) {
    return 0;
  }
  return latinKeyAt(codes, nativeScanCode, nativeVirtualKey);
}

int keyAtPosition(const QKeyEvent& event) {
  return keyAtPosition(event.key(), platformNativeKeyCodes(), event.nativeScanCode(), event.nativeVirtualKey());
}

QKeyCombination combinationAtPosition(const QKeyEvent& event) {
  const int key = keyAtPosition(event);
  if (key == 0) {
    return QKeyCombination::fromCombined(0);
  }
  const Qt::KeyboardModifiers modifiers =
      event.modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier | Qt::GroupSwitchModifier);
  return QKeyCombination(modifiers, static_cast<Qt::Key>(key));
}

bool matchesByPosition(const QKeyEvent& event, QKeySequence::StandardKey standard) {
  if (event.matches(standard)) {
    return true;
  }
  const QKeyCombination placed = combinationAtPosition(event);
  return placed.toCombined() != 0 && QKeySequence::keyBindings(standard).contains(QKeySequence(placed));
}

NativeKeyCode nativeCodeOf(NativeKeyCodes codes, int latinKey) {
  NativeKeyCode result;
  if (!isLatinLetterOrDigit(latinKey)) {
    return result;
  }
  if (codes == NativeKeyCodes::WindowsVirtualKey) {
    result.virtualKey = static_cast<quint32>(latinKey);
    return result;
  }
  for (const Place& place : kPlaces) {
    if (static_cast<int>(place.key) == latinKey) {
      if (codes == NativeKeyCodes::MacKeyCode) {
        result.virtualKey = place.mac;
      } else {
        result.scanCode = place.xkb;
      }
      return result;
    }
  }
  return result;
}

int russianLetterAt(int latinKey) {
  if (latinKey < Qt::Key_A || latinKey > Qt::Key_Z) {
    return 0;
  }
  return static_cast<int>(kRussian[latinKey - Qt::Key_A]);
}

} // namespace mitcad
