// SPDX-License-Identifier: MIT
// KeyPosition's native-code tables against the system's own keyboard
// layouts (mitcad#5001, GitHub mitcad/Mitcad#1682;
// platform/KeyboardLayoutInput.hpp): on this platform,
//   - the US English layout's place of each Latin letter and digit has the
//     native code KeyPosition's table gives it (nativeCodeOf), and the US
//     layout's key there is Latin, so it is never matched by its place;
//   - the Russian and the Ukrainian layout type a letter of another script
//     at the place of each Latin letter, and KeyPosition gives back that
//     letter from the native codes the layout's key carries (the keys of
//     the ticket, S, L, E, F, V, G and R, among them).
//   - the German layout types the euro sign with AltGr+E, with the
//     modifiers the platform reports for AltGr (mitcad#5457).
// Windows reads the system's layout files (MapVirtualKeyEx, ToUnicodeEx),
// macOS its layout data (UCKeyTranslate), X11 and Wayland the XKB data
// (xkbcommon). Skipped with a note on X11 and Wayland when the build or the
// system has no XKB data; Windows and macOS always have the layouts.
#include "UnitTests.hpp"
#include "framework/KeyPosition.hpp"
#include "platform/KeyboardLayoutInput.hpp"

#include <cstdio>

#include <QByteArray>
#include <QChar>
#include <QList>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "keyboard_layout_input.cpp:%d: check failed: %s\n", line, what.toUtf8().constData());
    ++failures;
  }
}

#define CHECK_THAT(expr, what) check((expr), (what), __LINE__)

using mitcad::NativeKeyCodes;
namespace layout_input = mitcad::layout_input;

QString keyName(int key) { return QString(QChar(static_cast<char16_t>(key))); }

// Whether the system's layouts can be read here; a note when not.
bool layoutsReadable() {
  layout_input::LayoutKey typed;
  QString error;
  if (layout_input::layoutKeyAt(QStringLiteral("us"), Qt::Key_G, typed, error)) {
    return true;
  }
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
  CHECK_THAT(false, QStringLiteral("the US English layout could not be read: %1").arg(error));
#else
  std::printf("keyboard_layout_input: skipped: %s\n", error.toUtf8().constData());
#endif
  return false;
}

// The US layout's places against the table, for the 26 letters and 10
// digits.
void usTests() {
  const NativeKeyCodes codes = mitcad::platformNativeKeyCodes();
  QList<int> keys;
  for (int key = Qt::Key_A; key <= Qt::Key_Z; ++key) keys << key;
  for (int key = Qt::Key_0; key <= Qt::Key_9; ++key) keys << key;
  for (const int key : keys) {
    layout_input::LayoutKey typed;
    QString error;
    if (!layout_input::layoutKeyAt(QStringLiteral("us"), key, typed, error)) {
      CHECK_THAT(false, QStringLiteral("US English, %1: %2").arg(keyName(key), error));
      continue;
    }
    CHECK_THAT(typed.key == key, QStringLiteral("US English types %1 at the place of %2").arg(typed.text, keyName(key)));
    const mitcad::NativeKeyCode table = mitcad::nativeCodeOf(codes, key);
    if (codes == NativeKeyCodes::XkbKeycode) {
      CHECK_THAT(typed.nativeScanCode == table.scanCode,
                 QStringLiteral("the place of %1: XKB keycode %2, the table's %3")
                     .arg(keyName(key))
                     .arg(typed.nativeScanCode)
                     .arg(table.scanCode));
    } else {
      CHECK_THAT(typed.nativeVirtualKey == table.virtualKey,
                 QStringLiteral("the place of %1: native virtual key %2, the table's %3")
                     .arg(keyName(key))
                     .arg(typed.nativeVirtualKey)
                     .arg(table.virtualKey));
    }
    CHECK_THAT(mitcad::latinKeyAt(codes, typed.nativeScanCode, typed.nativeVirtualKey) == key,
               QStringLiteral("KeyPosition reads %1's place as another key").arg(keyName(key)));
    CHECK_THAT(mitcad::keyAtPosition(typed.key, codes, typed.nativeScanCode, typed.nativeVirtualKey) == 0,
               QStringLiteral("the US layout's %1 is matched by its place").arg(keyName(key)));
  }
}

// A non-Latin layout at the places of the 26 letters.
void otherScriptTests(const QString& layout) {
  const NativeKeyCodes codes = mitcad::platformNativeKeyCodes();
  for (int key = Qt::Key_A; key <= Qt::Key_Z; ++key) {
    layout_input::LayoutKey typed;
    QString error;
    if (!layout_input::layoutKeyAt(layout, key, typed, error)) {
      CHECK_THAT(false, QStringLiteral("%1, %2: %3").arg(layout, keyName(key), error));
      continue;
    }
    CHECK_THAT(mitcad::isOtherScriptLetter(typed.key),
               QStringLiteral("%1 types U+%2 (%3) at the place of %4, no letter of another script")
                   .arg(layout, QString::number(typed.key, 16).toUpper(), typed.text, keyName(key)));
    const int placed = mitcad::keyAtPosition(typed.key, codes, typed.nativeScanCode, typed.nativeVirtualKey);
    CHECK_THAT(placed == key, QStringLiteral("%1's %2 at the place of %3 (native scan code %4, native virtual key "
                                             "%5) is matched as %6")
                                  .arg(layout, typed.text, keyName(key))
                                  .arg(typed.nativeScanCode)
                                  .arg(typed.nativeVirtualKey)
                                  .arg(placed != 0 ? keyName(placed) : QStringLiteral("nothing")));
  }
}

// AltGr+E on the German layout (mitcad#5457): the euro sign, with the
// modifiers this platform reports for AltGr; the US layout has none there.
void altGrTests() {
  layout_input::LayoutKey typed;
  QString error;
  if (!layout_input::layoutKeyAt(QStringLiteral("de"), Qt::Key_E, typed, error, true)) {
    CHECK_THAT(false, QStringLiteral("German, AltGr+E: %1").arg(error));
    return;
  }
  CHECK_THAT(typed.text == QString(QChar(0x20AC)), QStringLiteral("German types %1 with AltGr+E").arg(typed.text));
#if defined(Q_OS_WIN)
  const Qt::KeyboardModifiers modifiers = Qt::ControlModifier | Qt::AltModifier;
#elif defined(Q_OS_MACOS)
  const Qt::KeyboardModifiers modifiers = Qt::AltModifier;
#else
  const Qt::KeyboardModifiers modifiers = Qt::GroupSwitchModifier;
#endif
  CHECK_THAT(typed.modifiers == modifiers, QStringLiteral("German AltGr+E has other modifiers"));
  CHECK_THAT(layout_input::layoutKeyAt(QStringLiteral("de"), Qt::Key_E, typed, error) &&
                 typed.text == QStringLiteral("e") && typed.modifiers == Qt::NoModifier,
             QStringLiteral("German types %1 at the place of E").arg(typed.text));
#if !defined(Q_OS_MACOS)
  CHECK_THAT(!layout_input::layoutKeyAt(QStringLiteral("us"), Qt::Key_E, typed, error, true),
             QStringLiteral("US English types %1 with AltGr+E").arg(typed.text));
#endif
}

} // namespace

int keyboardLayoutInputTests() {
  failures = 0;
  if (layoutsReadable()) {
    usTests();
    otherScriptTests(QStringLiteral("ru"));
    otherScriptTests(QStringLiteral("ua"));
    altGrTests();
  }
  // Windows: the layouts the test loaded are unloaded again.
  layout_input::endKeys(nullptr);
  return failures;
}
MITCAD_UNIT_TEST(keyboardLayoutInputTests);
