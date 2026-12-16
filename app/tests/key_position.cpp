// SPDX-License-Identifier: MIT
// A key of a non-Latin layout by its place on the keyboard (mitcad#5001,
// GitHub mitcad/Mitcad#1682): the native codes of the 26 Latin letters and
// the 10 digits on Windows, macOS and X11/Wayland, there and back; only a
// letter of another script (Cyrillic, Greek, Hebrew) is matched by its
// place, never a Latin layout's key (A, an accented Latin letter, a digit,
// punctuation, Esc) or a key without a letter or digit place; the Undo key
// at its place.
#include "UnitTests.hpp"
#include "framework/KeyPosition.hpp"

#include <cstdio>

#include <QKeyEvent>
#include <QKeySequence>
#include <QList>
#include <QSet>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "key_position.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::NativeKeyCodes;

QList<int> latinKeys() {
  QList<int> keys;
  for (int key = Qt::Key_A; key <= Qt::Key_Z; ++key) keys << key;
  for (int key = Qt::Key_0; key <= Qt::Key_9; ++key) keys << key;
  return keys;
}

// Each Latin letter and digit has a native code of its own on each kind,
// which gives it back.
void tableTests() {
  for (const NativeKeyCodes codes :
       {NativeKeyCodes::WindowsVirtualKey, NativeKeyCodes::MacKeyCode, NativeKeyCodes::XkbKeycode}) {
    QSet<quint64> seen;
    for (const int key : latinKeys()) {
      const mitcad::NativeKeyCode code = mitcad::nativeCodeOf(codes, key);
      CHECK(mitcad::latinKeyAt(codes, code.scanCode, code.virtualKey) == key);
      seen.insert((quint64(code.scanCode) << 32) | code.virtualKey);
    }
    CHECK(seen.size() == latinKeys().size());
  }
  // Some places, as the platforms give them: G is VK 0x47 on Windows,
  // kVK_ANSI_G (5) on macOS, keycode 42 (KEY_G 34 + 8) on X11 and Wayland.
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::WindowsVirtualKey, 0x22, 0x47) == Qt::Key_G);
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::MacKeyCode, 0, 0x05) == Qt::Key_G);
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::XkbKeycode, 42, 0x6D0) == Qt::Key_G);
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::XkbKeycode, 27, 0) == Qt::Key_R);
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::MacKeyCode, 0, 0x0F) == Qt::Key_R);
  // Keys without a letter or digit place: none.
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::WindowsVirtualKey, 0, 0xBA) == 0); // VK_OEM_1
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::XkbKeycode, 9, 0) == 0);           // Esc
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::XkbKeycode, 0, 0) == 0);
  CHECK(mitcad::latinKeyAt(NativeKeyCodes::MacKeyCode, 0, 0x24) == 0); // Return
  CHECK(mitcad::nativeCodeOf(NativeKeyCodes::XkbKeycode, Qt::Key_Escape).scanCode == 0);
  // The Russian layout's letters at the Latin places.
  CHECK(mitcad::russianLetterAt(Qt::Key_G) == 0x041F);
  CHECK(mitcad::russianLetterAt(Qt::Key_R) == 0x041A);
  CHECK(mitcad::russianLetterAt(Qt::Key_F) == 0x0410);
  CHECK(mitcad::russianLetterAt(Qt::Key_Z) == 0x042F);
  CHECK(mitcad::russianLetterAt(Qt::Key_1) == 0);
}

void scriptTests() {
  CHECK(mitcad::isOtherScriptLetter(0x041F)); // Cyrillic Pe
  CHECK(mitcad::isOtherScriptLetter(0x0406)); // Ukrainian I
  CHECK(mitcad::isOtherScriptLetter(0x03A3)); // Greek Sigma
  CHECK(mitcad::isOtherScriptLetter(0x05D0)); // Hebrew Alef
  CHECK(!mitcad::isOtherScriptLetter(Qt::Key_G));
  CHECK(!mitcad::isOtherScriptLetter(Qt::Key_1));
  CHECK(!mitcad::isOtherScriptLetter(0x00C9)); // E acute (AZERTY)
  CHECK(!mitcad::isOtherScriptLetter(0x00DC)); // U umlaut (QWERTZ)
  CHECK(!mitcad::isOtherScriptLetter(Qt::Key_Semicolon));
  CHECK(!mitcad::isOtherScriptLetter(0x00A7)); // section sign
  CHECK(!mitcad::isOtherScriptLetter(Qt::Key_Escape));
  CHECK(!mitcad::isOtherScriptLetter(Qt::Key_unknown));
  CHECK(!mitcad::isOtherScriptLetter(0));

  // By its place only when it types another script's letter.
  CHECK(mitcad::keyAtPosition(0x041F, NativeKeyCodes::XkbKeycode, 42, 0) == Qt::Key_G);
  CHECK(mitcad::keyAtPosition(0x041F, NativeKeyCodes::WindowsVirtualKey, 0x22, 0x47) == Qt::Key_G);
  CHECK(mitcad::keyAtPosition(0x041F, NativeKeyCodes::MacKeyCode, 0, 0x05) == Qt::Key_G);
  // AZERTY: A at Q's place stays A; its digit row's letters stay theirs.
  CHECK(mitcad::keyAtPosition(Qt::Key_A, NativeKeyCodes::XkbKeycode, 24, 0) == 0);
  CHECK(mitcad::keyAtPosition(0x00C9, NativeKeyCodes::XkbKeycode, 11, 0) == 0);
  // A Cyrillic letter at a punctuation place (the Russian layout's Zhe).
  CHECK(mitcad::keyAtPosition(0x0416, NativeKeyCodes::XkbKeycode, 47, 0) == 0);
}

// Events of this platform: a Cyrillic letter at G's place with Shift and
// Ctrl, the Undo key at its place.
void eventTests() {
  const NativeKeyCodes codes = mitcad::platformNativeKeyCodes();
  const mitcad::NativeKeyCode g = mitcad::nativeCodeOf(codes, Qt::Key_G);
  const QKeyEvent typed(QEvent::KeyPress, mitcad::russianLetterAt(Qt::Key_G), Qt::ShiftModifier | Qt::KeypadModifier,
                        g.scanCode, g.virtualKey, 0, QString(QChar(0x041F)));
  CHECK(mitcad::keyAtPosition(typed) == Qt::Key_G);
  CHECK(mitcad::combinationAtPosition(typed) == QKeyCombination(Qt::ShiftModifier, Qt::Key_G));
  const QKeyEvent latin(QEvent::KeyPress, Qt::Key_G, Qt::NoModifier, g.scanCode, g.virtualKey, 0,
                        QStringLiteral("g"));
  CHECK(mitcad::keyAtPosition(latin) == 0);
  CHECK(mitcad::combinationAtPosition(latin).toCombined() == 0);

  const mitcad::NativeKeyCode z = mitcad::nativeCodeOf(codes, Qt::Key_Z);
  const QKeyEvent undo(QEvent::KeyPress, mitcad::russianLetterAt(Qt::Key_Z), Qt::ControlModifier, z.scanCode,
                       z.virtualKey, 0);
  CHECK(!undo.matches(QKeySequence::Undo));
  CHECK(mitcad::matchesByPosition(undo, QKeySequence::Undo));
  CHECK(!mitcad::matchesByPosition(undo, QKeySequence::Copy));
  const QKeyEvent latinUndo(QEvent::KeyPress, Qt::Key_Z, Qt::ControlModifier);
  CHECK(mitcad::matchesByPosition(latinUndo, QKeySequence::Undo));
}

} // namespace

int keyPositionTests() {
  failures = 0;
  tableTests();
  scriptTests();
  eventTests();
  return failures;
}
MITCAD_UNIT_TEST(keyPositionTests);
