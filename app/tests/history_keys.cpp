// SPDX-License-Identifier: MIT
// The Undo and Redo keys over a sketch's value field (mitcad#7294, GitHub
// mitcad/Mitcad#2015): the window's while nothing is typed into the field,
// by the commands' own keys (both of Redo's, a user's own) or a Russian
// layout's key at their place; the field's while it has text of its own to
// undo or redo, and while the command cannot run.
#include "UnitTests.hpp"
#include "framework/HistoryKeys.hpp"
#include "framework/KeyPosition.hpp"

#include <cstdio>

#include <QAction>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QList>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "history_keys.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::fieldLeavesHistoryKey;

const Qt::KeyboardModifiers kControlShift = Qt::ControlModifier | Qt::ShiftModifier;

QKeyEvent offered(int key, Qt::KeyboardModifiers modifiers) {
  return QKeyEvent(QEvent::ShortcutOverride, key, modifiers);
}

struct Commands {
  QAction undo;
  QAction redo;

  Commands() {
    undo.setShortcuts(QList<QKeySequence>{QKeySequence(Qt::CTRL | Qt::Key_Z)});
    redo.setShortcuts(
        QList<QKeySequence>{QKeySequence(Qt::CTRL | Qt::Key_Y), QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_Z)});
  }

  bool leaves(const QLineEdit& field, bool typed, const QKeyEvent& key) const {
    return fieldLeavesHistoryKey(field, typed, key, &undo, &redo);
  }
};

// A field that shows a live value: the commands' keys pass it, others do
// not.
void untouchedTests() {
  Commands commands;
  QLineEdit field;
  field.setText(QStringLiteral("20.00 mm"));
  field.selectAll();
  CHECK(commands.leaves(field, false, offered(Qt::Key_Z, Qt::ControlModifier)));
  CHECK(commands.leaves(field, false, offered(Qt::Key_Y, Qt::ControlModifier)));
  CHECK(commands.leaves(field, false, offered(Qt::Key_Z, kControlShift)));
  CHECK(!commands.leaves(field, false, offered(Qt::Key_Z, Qt::NoModifier)));
  CHECK(!commands.leaves(field, false, offered(Qt::Key_C, Qt::ControlModifier)));
  CHECK(!commands.leaves(field, false, offered(Qt::Key_Backspace, Qt::NoModifier)));
  CHECK(!commands.leaves(field, false, offered(Qt::Key_Tab, Qt::NoModifier)));

  // The key at Z's place on a Russian layout.
  const mitcad::NativeKeyCode z = mitcad::nativeCodeOf(mitcad::platformNativeKeyCodes(), Qt::Key_Z);
  const QKeyEvent russian(QEvent::ShortcutOverride, mitcad::russianLetterAt(Qt::Key_Z), Qt::ControlModifier,
                          z.scanCode, z.virtualKey, 0);
  CHECK(commands.leaves(field, false, russian));

  // A command that cannot run now, and none at all.
  commands.redo.setEnabled(false);
  CHECK(!commands.leaves(field, false, offered(Qt::Key_Y, Qt::ControlModifier)));
  CHECK(commands.leaves(field, false, offered(Qt::Key_Z, Qt::ControlModifier)));
  CHECK(!fieldLeavesHistoryKey(field, false, offered(Qt::Key_Z, Qt::ControlModifier), nullptr, nullptr));
}

// Keyboard Shortcuts' own keys count, not the defaults they replaced.
void ownKeyTests() {
  Commands commands;
  commands.undo.setShortcuts(QList<QKeySequence>{QKeySequence(Qt::CTRL | Qt::Key_U)});
  const QLineEdit field;
  CHECK(commands.leaves(field, false, offered(Qt::Key_U, Qt::ControlModifier)));
  CHECK(!commands.leaves(field, false, offered(Qt::Key_Z, Qt::ControlModifier)));
}

// A typed field keeps the keys, as does one emptied by hand, whose text Undo
// brings back; one whose text the tool set again has nothing of its own.
void typedTests() {
  const Commands commands;
  const QKeyEvent undoKey = offered(Qt::Key_Z, Qt::ControlModifier);
  const QKeyEvent redoKey = offered(Qt::Key_Y, Qt::ControlModifier);
  QLineEdit field;
  field.setText(QStringLiteral("20.00 mm"));
  field.selectAll();
  field.insert(QStringLiteral("5"));
  CHECK(!commands.leaves(field, true, undoKey));
  CHECK(!commands.leaves(field, true, redoKey));
  field.backspace();
  CHECK(field.text().isEmpty());
  CHECK(!commands.leaves(field, false, undoKey));
  CHECK(commands.leaves(field, false, redoKey));
  field.setText(QStringLiteral("21.00 mm"));
  CHECK(commands.leaves(field, false, undoKey));

  // Taken back to the empty field it was: Redo brings the text again.
  field.setText(QString());
  field.insert(QStringLiteral("7"));
  field.undo();
  CHECK(field.text().isEmpty());
  CHECK(commands.leaves(field, false, undoKey));
  CHECK(!commands.leaves(field, false, redoKey));
}

} // namespace

int historyKeysTests() {
  failures = 0;
  untouchedTests();
  ownKeyTests();
  typedTests();
  return failures;
}
MITCAD_UNIT_TEST(historyKeysTests);
