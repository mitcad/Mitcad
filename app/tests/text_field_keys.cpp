// SPDX-License-Identifier: MIT
// AltGr's characters belong to the focused text field, never to a shortcut
// (mitcad#5457): AltGr+E, the euro sign on many layouts, comes on Windows as
// Ctrl+Alt+E, Quick Snapshot's key. Offered to an editable field
// (QEvent::ShortcutOverride) it is taken and its press types the character;
// offered to the view or a read-only field it stays the shortcut's, as does
// Ctrl+Alt+E on a layout without a character there, on Linux and as
// Command+Option+E on macOS.
#include "UnitTests.hpp"
#include "framework/TextFieldKeys.hpp"

#include <cstdio>

#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QSpinBox>
#include <QTextEdit>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "text_field_keys.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::TextFieldKeys;
using mitcad::typesWithAltGr;
using mitcad::TypingPlatform;

const Qt::KeyboardModifiers kControlAlt = Qt::ControlModifier | Qt::AltModifier;

QString euro() { return QString(QChar(0x20AC)); }

void ruleTests() {
  // Windows: AltGr is Ctrl and Alt together, with Shift too on some layouts.
  CHECK(typesWithAltGr(kControlAlt, euro(), TypingPlatform::Windows));
  CHECK(typesWithAltGr(kControlAlt, QStringLiteral("@"), TypingPlatform::Windows));
  CHECK(typesWithAltGr(kControlAlt | Qt::ShiftModifier, euro(), TypingPlatform::Windows));
  // A layout without a character there: no text, or a control character.
  CHECK(!typesWithAltGr(kControlAlt, QString(), TypingPlatform::Windows));
  CHECK(!typesWithAltGr(kControlAlt, QString(QChar(0x05)), TypingPlatform::Windows));
  // Ctrl or Alt alone types nothing, plain keys are Qt's own case.
  CHECK(!typesWithAltGr(Qt::ControlModifier, QStringLiteral("e"), TypingPlatform::Windows));
  CHECK(!typesWithAltGr(Qt::AltModifier, QStringLiteral("e"), TypingPlatform::Windows));
  CHECK(!typesWithAltGr(Qt::NoModifier, QStringLiteral("e"), TypingPlatform::Windows));
  // Linux: AltGr is its own modifier, Ctrl+Alt is always a shortcut.
  CHECK(typesWithAltGr(Qt::GroupSwitchModifier, euro(), TypingPlatform::Other));
  CHECK(!typesWithAltGr(Qt::GroupSwitchModifier | Qt::ControlModifier, euro(), TypingPlatform::Other));
  CHECK(!typesWithAltGr(kControlAlt, QString(QChar(0x05)), TypingPlatform::Other));
  CHECK(!typesWithAltGr(kControlAlt, QStringLiteral("1"), TypingPlatform::Other));
  // macOS: Option types, Command+Option (Quick Snapshot) is a shortcut, an
  // arrow key's private character is none.
  CHECK(typesWithAltGr(Qt::AltModifier, euro(), TypingPlatform::MacOS));
  CHECK(!typesWithAltGr(kControlAlt, euro(), TypingPlatform::MacOS));
  CHECK(!typesWithAltGr(Qt::AltModifier | Qt::MetaModifier, euro(), TypingPlatform::MacOS));
  CHECK(!typesWithAltGr(Qt::AltModifier, QString(QChar(0xF700)), TypingPlatform::MacOS));
}

// AltGr+E as Windows gives it, offered to the shortcuts; true when taken.
bool offered(const TextFieldKeys& keys, QWidget* widget, const QString& text) {
  QKeyEvent offer(QEvent::ShortcutOverride, Qt::Key_E, kControlAlt, text);
  offer.ignore();
  const bool taken = keys.handle(widget, &offer);
  CHECK(taken == offer.isAccepted());
  return taken;
}

void fieldTests() {
  const TextFieldKeys keys(TypingPlatform::Windows);
  QWidget window;
  QLineEdit line(&window);
  QPlainTextEdit plain(&window);
  QTextEdit rich(&window);
  QSpinBox spin(&window);
  QComboBox combo(&window);
  combo.setEditable(true);
  QWidget* const fields[] = {&line, &plain, &rich, &spin, &combo};
  for (QWidget* field : fields) {
    CHECK(offered(keys, field, euro()));
    CHECK(!offered(keys, field, QString())); // no character: the shortcut's
  }
  // No text field, or one that takes no typing: the shortcut's.
  QWidget view(&window);
  CHECK(!offered(keys, &view, euro()));
  QLineEdit shown(&window);
  shown.setReadOnly(true);
  CHECK(!offered(keys, &shown, euro()));
  combo.setEditable(false);
  CHECK(!offered(keys, &combo, euro()));
  // Only the offer: the press goes to the field.
  QKeyEvent press(QEvent::KeyPress, Qt::Key_E, kControlAlt, euro());
  CHECK(!keys.handle(&line, &press));
}

// Through the application, as its events come: the offer kept from the
// shortcuts, then the character typed.
void applicationTests() {
  TextFieldKeys keys(TypingPlatform::Windows);
  QCoreApplication::instance()->installEventFilter(&keys);
  QWidget window;
  QLineEdit line(&window);
  QKeyEvent offer(QEvent::ShortcutOverride, Qt::Key_E, kControlAlt, euro());
  offer.ignore();
  QCoreApplication::sendEvent(&line, &offer);
  CHECK(offer.isAccepted());
  QKeyEvent press(QEvent::KeyPress, Qt::Key_E, kControlAlt, euro());
  QCoreApplication::sendEvent(&line, &press);
  CHECK(line.text() == euro());
  QCoreApplication::instance()->removeEventFilter(&keys);
}

} // namespace

int textFieldKeysTests() {
  failures = 0;
  ruleTests();
  fieldTests();
  applicationTests();
  return failures;
}
MITCAD_UNIT_TEST(textFieldKeysTests);
