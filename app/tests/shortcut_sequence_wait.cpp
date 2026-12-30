// SPDX-License-Identifier: MIT
// A configurable two-key shortcut that starts a three-key one (mitcad#2900:
// G, R and G, R, R), from synthetic key events given to the filter as the
// application delivers them (the offer to the shortcuts, then the press and
// the release): the third key runs only the longer command, the pause only
// the shorter one, another key the shorter one and then itself, Esc and
// cancel() nothing. G, R runs at once when G, R, R is not available, and a
// two-key shortcut that starts nothing longer (G, L) runs at once. Keys
// that start no such pair, and keys in a text field or another window, are
// left to Qt. A key that continues no shortcut ends the sequence, as in Qt.
// mitcad#5001: the same keys typed with a Russian layout (Cyrillic letters
// with the native codes of the Latin places) behave as the Latin keys, a
// one-key shortcut by its place included; a text field types the letter, a
// widget that keeps the Latin key from the shortcuts keeps it too, and a
// Latin layout's key is never matched by its place.
// mitcad#6711: a one-key shortcut that starts two-key ones (D and D, F) waits
// the same way; a held key runs its command once, a widget that keeps the key
// from the shortcuts keeps it, and a sequence with such a key further on
// (H, D) still runs.
#include "UnitTests.hpp"
#include "framework/KeyPosition.hpp"
#include "framework/ShortcutSequenceWait.hpp"

#include <cstdio>

#include <QAction>
#include <QCoreApplication>
#include <QEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QStringList>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shortcut_sequence_wait.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QKeySequence keys(const char* text) { return QKeySequence(QString::fromLatin1(text), QKeySequence::PortableText); }

// A window with the commands' actions and what they ran, in order.
struct Window {
  QWidget window;
  QWidget* view = new QWidget(&window);
  QLineEdit* field = new QLineEdit(&window);
  QWidget other; // another window
  QStringList ran;
  QAction* rectangle = add("rectangle", "G, R");
  QAction* rounded = add("rounded", "G, R, R");
  QAction* line = add("line", "G, L");
  QAction* circle = add("circle", "C");

  QAction* add(const char* name, const char* key) {
    auto* action = new QAction(QString::fromLatin1(name), &window);
    action->setShortcut(keys(key));
    action->setShortcutContext(Qt::WindowShortcut);
    window.addAction(action);
    const QString id = QString::fromLatin1(name);
    QObject::connect(action, &QAction::triggered, &window, [this, id] { ran << id; });
    return action;
  }

  mitcad::ShortcutSequenceWait::Hooks hooks() {
    mitcad::ShortcutSequenceWait::Hooks result;
    result.actions = [this] { return window.actions(); };
    result.takesKeysOf = [this](const QWidget* widget) { return widget != nullptr && widget->window() == &window; };
    return result;
  }
};

// A key as the application delivers it: offered to the shortcuts, then
// pressed and released where the offer was not taken by a shortcut of Qt.
// True when the filter took it (its press and release kept too).
// `offeredTwice`: as Qt delivers a press sent by a program (the UI tests'
// driver), offered to the shortcuts once more before the press itself.
bool press(mitcad::ShortcutSequenceWait& wait, QWidget* widget, Qt::Key code,
           Qt::KeyboardModifiers modifiers = Qt::NoModifier, bool offeredTwice = false) {
  QKeyEvent offer(QEvent::ShortcutOverride, code, modifiers);
  offer.ignore();
  const bool taken = wait.handle(widget, &offer);
  const bool accepted = offer.isAccepted();
  if (offeredTwice) {
    QKeyEvent again(QEvent::ShortcutOverride, code, modifiers);
    again.ignore();
    const bool takenAgain = wait.handle(widget, &again);
    CHECK(takenAgain == taken);
    CHECK(again.isAccepted() == taken);
  }
  QKeyEvent down(QEvent::KeyPress, code, modifiers);
  const bool downTaken = wait.handle(widget, &down);
  QKeyEvent up(QEvent::KeyRelease, code, modifiers);
  const bool upTaken = wait.handle(widget, &up);
  CHECK(taken == accepted);
  CHECK(taken == downTaken);
  CHECK(taken == upTaken);
  return taken;
}

// The queued runs of whole shortcuts.
void settle() { QCoreApplication::processEvents(); }

void thirdKeyTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(wait.pending() == keys("G"));
  CHECK(!wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(wait.pending() == keys("G, R"));
  CHECK(wait.waiting());
  settle();
  CHECK(w.ran.isEmpty());
  // The third key: only the longer command.
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(wait.pending().isEmpty());
  CHECK(!wait.waiting());
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rounded")});
  // A pause that ends later finds nothing to run.
  wait.pauseElapsed();
  CHECK(w.ran == QStringList{QStringLiteral("rounded")});
}

void pauseTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(wait.waiting());
  // The pause: only the shorter command.
  wait.pauseElapsed();
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rectangle")});
  CHECK(wait.pending().isEmpty());
  // The pause after a command that is no longer available runs nothing.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_R));
  w.rectangle->setEnabled(false);
  wait.pauseElapsed();
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rectangle")});
  CHECK(wait.pending().isEmpty());
}

void otherKeyTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  // Another key: the shorter command runs, and C is left to Qt as a key of
  // its own (Qt's shortcut map runs its command).
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(!press(wait, w.view, Qt::Key_C));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rectangle")});
  CHECK(wait.pending().isEmpty());
  // Another key that starts a waiting pair itself starts a new sequence.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(w.ran == QStringList{QStringLiteral("rectangle")});
  CHECK(wait.pending() == keys("G"));
  // Esc gives the keys up: nothing runs.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_Escape));
  CHECK(wait.pending().isEmpty());
  wait.pauseElapsed();
  settle();
  CHECK(w.ran.isEmpty());
  // cancel() (the sketch left, the keyboard moved) too.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_R));
  wait.cancel(QStringLiteral("the sketch or command changed"));
  CHECK(!wait.waiting());
  wait.pauseElapsed();
  settle();
  CHECK(w.ran.isEmpty());
  // A key that continues no shortcut ends the sequence and does nothing,
  // as in Qt.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_X));
  CHECK(wait.pending().isEmpty());
  settle();
  CHECK(w.ran.isEmpty());
  // A modifier alone adds nothing to the keys so far.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(!press(wait, w.view, Qt::Key_Shift, Qt::ShiftModifier));
  CHECK(wait.pending() == keys("G"));
  wait.cancel(QStringLiteral("done"));
}

void immediateTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  // A two-key shortcut that starts nothing longer runs at once.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_L));
  CHECK(!wait.waiting());
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("line")});
  // G, R, R not available (bound in another context, its action disabled):
  // G starts no waiting pair, and Qt's shortcut map runs G, R at once.
  w.ran.clear();
  w.rounded->setEnabled(false);
  CHECK(!press(wait, w.view, Qt::Key_G));
  CHECK(wait.pending().isEmpty());
  // G, R, R unbound.
  w.rounded->setEnabled(true);
  w.rounded->setShortcut(QKeySequence());
  CHECK(!press(wait, w.view, Qt::Key_G));
  // A one-key shortcut is Qt's.
  CHECK(!press(wait, w.view, Qt::Key_C));
  settle();
  CHECK(w.ran.isEmpty());
}

// Each key offered twice before its press (a press sent by a program, as
// the UI tests' driver sends them): each counts once.
void offeredTwiceTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  CHECK(press(wait, w.view, Qt::Key_G, Qt::NoModifier, true));
  CHECK(wait.pending() == keys("G"));
  CHECK(press(wait, w.view, Qt::Key_R, Qt::NoModifier, true));
  CHECK(wait.pending() == keys("G, R"));
  CHECK(wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_R, Qt::NoModifier, true));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rounded")});
  // A key left to Qt stays left to it when offered again.
  CHECK(!press(wait, w.view, Qt::Key_C, Qt::NoModifier, true));
  CHECK(wait.pending().isEmpty());
}

void placeTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  // A text field keeps its keys.
  CHECK(!press(wait, w.field, Qt::Key_G));
  CHECK(wait.pending().isEmpty());
  // Another window's keys are not these commands'.
  CHECK(!press(wait, &w.other, Qt::Key_G));
  // A started sequence and a key in a text field or another window: given
  // up, the key left to them.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(!press(wait, w.field, Qt::Key_R));
  CHECK(wait.pending().isEmpty());
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(!press(wait, &w.other, Qt::Key_R));
  CHECK(wait.pending().isEmpty());
  wait.pauseElapsed();
  settle();
  CHECK(w.ran.isEmpty());
}

// A key typed with a Russian layout (mitcad#5001): the Cyrillic letter at
// the place of `latin`, with the native codes this platform gives that
// place, as the application delivers it (offered, pressed, released).
bool pressRussian(mitcad::ShortcutSequenceWait& wait, QWidget* widget, Qt::Key latin,
                  Qt::KeyboardModifiers modifiers = Qt::NoModifier, bool offeredTwice = false) {
  const int code = mitcad::russianLetterAt(latin);
  const mitcad::NativeKeyCode native = mitcad::nativeCodeOf(mitcad::platformNativeKeyCodes(), latin);
  const QString typed(QChar(static_cast<char16_t>(code + 0x20))); // lower case
  QKeyEvent offer(QEvent::ShortcutOverride, code, modifiers, native.scanCode, native.virtualKey, 0, typed);
  offer.ignore();
  const bool taken = wait.handle(widget, &offer);
  CHECK(taken == offer.isAccepted());
  if (offeredTwice) {
    QKeyEvent again(QEvent::ShortcutOverride, code, modifiers, native.scanCode, native.virtualKey, 0, typed);
    again.ignore();
    CHECK(wait.handle(widget, &again) == taken);
  }
  QKeyEvent down(QEvent::KeyPress, code, modifiers, native.scanCode, native.virtualKey, 0, typed);
  CHECK(wait.handle(widget, &down) == taken);
  QKeyEvent up(QEvent::KeyRelease, code, modifiers, native.scanCode, native.virtualKey, 0, typed);
  CHECK(wait.handle(widget, &up) == taken);
  return taken;
}

// A widget that keeps C from the window's shortcuts (as a drawing keeps
// the model's keys).
class KeepsC : public QWidget {
public:
  using QWidget::QWidget;

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride && static_cast<QKeyEvent*>(event)->key() == Qt::Key_C) {
      event->accept();
      return true;
    }
    return QWidget::event(event);
  }
};

void russianLayoutTests() {
  Window w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  // G, R and the pause: as with the Latin keys, the keys so far Latin.
  CHECK(pressRussian(wait, w.view, Qt::Key_G));
  CHECK(wait.pending() == keys("G"));
  CHECK(pressRussian(wait, w.view, Qt::Key_R, Qt::NoModifier, true));
  CHECK(wait.pending() == keys("G, R"));
  CHECK(wait.waiting());
  settle();
  CHECK(w.ran.isEmpty());
  wait.pauseElapsed();
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rectangle")});
  // G, R, R: only the longer command.
  w.ran.clear();
  CHECK(pressRussian(wait, w.view, Qt::Key_G, Qt::NoModifier, true));
  CHECK(pressRussian(wait, w.view, Qt::Key_R));
  CHECK(pressRussian(wait, w.view, Qt::Key_R));
  CHECK(wait.pending().isEmpty());
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rounded")});
  // Mixed with the Latin keys: Latin G, then the Russian layout's L.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(pressRussian(wait, w.view, Qt::Key_L));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("line")});
  // A one-key shortcut runs at once, taken here (offered twice: once).
  w.ran.clear();
  CHECK(pressRussian(wait, w.view, Qt::Key_C, Qt::NoModifier, true));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("circle")});
  // With Shift it is Shift+C, a key of no command: left to Qt.
  w.ran.clear();
  CHECK(!pressRussian(wait, w.view, Qt::Key_C, Qt::ShiftModifier));
  // A key of no command and a key that continues no shortcut.
  CHECK(!pressRussian(wait, w.view, Qt::Key_Q));
  CHECK(pressRussian(wait, w.view, Qt::Key_G));
  CHECK(pressRussian(wait, w.view, Qt::Key_X));
  CHECK(wait.pending().isEmpty());
  settle();
  CHECK(w.ran.isEmpty());
  // A text field types the letter; another window's keys are not these.
  CHECK(!pressRussian(wait, w.field, Qt::Key_C));
  CHECK(!pressRussian(wait, w.field, Qt::Key_G));
  CHECK(!pressRussian(wait, &w.other, Qt::Key_C));
  settle();
  CHECK(w.ran.isEmpty());
  // A widget that keeps C from the shortcuts keeps the key at its place:
  // nothing runs.
  auto* keeps = new KeepsC(&w.window);
  const mitcad::NativeKeyCode c = mitcad::nativeCodeOf(mitcad::platformNativeKeyCodes(), Qt::Key_C);
  QKeyEvent offer(QEvent::ShortcutOverride, mitcad::russianLetterAt(Qt::Key_C), Qt::NoModifier, c.scanCode,
                  c.virtualKey, 0);
  offer.ignore();
  CHECK(wait.handle(keeps, &offer));
  CHECK(offer.isAccepted());
  QKeyEvent down(QEvent::KeyPress, mitcad::russianLetterAt(Qt::Key_C), Qt::NoModifier);
  CHECK(!wait.handle(keeps, &down));
  settle();
  CHECK(w.ran.isEmpty());
  // A Latin layout's key is never matched by its place: C at V's place
  // (another Latin layout) is C, Qt's.
  const mitcad::NativeKeyCode v = mitcad::nativeCodeOf(mitcad::platformNativeKeyCodes(), Qt::Key_V);
  QKeyEvent latin(QEvent::ShortcutOverride, Qt::Key_C, Qt::NoModifier, v.scanCode, v.virtualKey, 0,
                  QStringLiteral("c"));
  latin.ignore();
  CHECK(!wait.handle(w.view, &latin));
  CHECK(!latin.isAccepted());
}

// The reporter's keys (GitHub mitcad/Mitcad#1935): D for Dimension, D, F for
// Fillet, D, C for Chamfer and D, S for Shell, beside C for Circle.
struct OneKeyWindow : Window {
  QAction* dimension = add("dimension", "D");
  QAction* fillet = add("fillet", "D, F");
  QAction* chamfer = add("chamfer", "D, C");
  QAction* shell = add("shell", "D, S");
};

void oneKeyTests() {
  OneKeyWindow w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  // The second key: only the two-key command.
  const auto second = [&w, &wait](Qt::Key key, const char* ran) {
    w.ran.clear();
    CHECK(press(wait, w.view, Qt::Key_D));
    CHECK(wait.pending() == keys("D"));
    CHECK(wait.waiting());
    settle();
    CHECK(w.ran.isEmpty());
    CHECK(press(wait, w.view, key));
    CHECK(wait.pending().isEmpty());
    CHECK(!wait.waiting());
    settle();
    CHECK(w.ran == QStringList{QString::fromLatin1(ran)});
  };
  second(Qt::Key_F, "fillet");
  second(Qt::Key_C, "chamfer");
  second(Qt::Key_S, "shell");
  // A pause that ends later finds nothing to run.
  wait.pauseElapsed();
  CHECK(w.ran == QStringList{QStringLiteral("shell")});
  // The pause: only the one-key command.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_D, Qt::NoModifier, true));
  CHECK(wait.pending() == keys("D"));
  CHECK(wait.waiting());
  wait.pauseElapsed();
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("dimension")});
  CHECK(wait.pending().isEmpty());
  // Another key: the one-key command, and Q is left to Qt.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_D));
  CHECK(!press(wait, w.view, Qt::Key_Q));
  CHECK(w.ran == QStringList{QStringLiteral("dimension")});
  CHECK(wait.pending().isEmpty());
  // D again: the first D's command, and the second waits.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_D));
  CHECK(press(wait, w.view, Qt::Key_D));
  CHECK(w.ran == QStringList{QStringLiteral("dimension")});
  CHECK(wait.pending() == keys("D"));
  CHECK(wait.waiting());
  // Esc and cancel(): nothing.
  w.ran.clear();
  CHECK(press(wait, w.view, Qt::Key_Escape));
  CHECK(wait.pending().isEmpty());
  CHECK(!wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_D));
  wait.cancel(QStringLiteral("the sketch or command changed"));
  wait.pauseElapsed();
  settle();
  CHECK(w.ran.isEmpty());
  // The two-then-three-key pair beside it, as before.
  CHECK(press(wait, w.view, Qt::Key_G));
  CHECK(!wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_R));
  CHECK(wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_R));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("rounded")});
}

// The one-key shortcut left to Qt, a widget or a field.
void oneKeyLeftTests() {
  OneKeyWindow w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  CHECK(!press(wait, w.field, Qt::Key_D));
  CHECK(!press(wait, &w.other, Qt::Key_D));
  CHECK(!press(wait, w.view, Qt::Key_D, Qt::ShiftModifier));
  // A started D and a key in a text field: given up, the key the field's.
  CHECK(press(wait, w.view, Qt::Key_D));
  CHECK(!press(wait, w.field, Qt::Key_F));
  CHECK(wait.pending().isEmpty());
  // Dimension not available: Qt's shortcut map waits after D by itself.
  w.dimension->setEnabled(false);
  CHECK(!press(wait, w.view, Qt::Key_D));
  w.dimension->setEnabled(true);
  // None of the two-key commands available: D is Qt's, at once.
  for (QAction* action : {w.fillet, w.chamfer, w.shell}) action->setEnabled(false);
  CHECK(!press(wait, w.view, Qt::Key_D));
  // A widget that keeps C from the shortcuts keeps it from C and C, X too.
  w.add("cx", "C, X");
  CHECK(press(wait, w.view, Qt::Key_C));
  CHECK(wait.waiting());
  wait.cancel(QStringLiteral("done"));
  auto* keeps = new KeepsC(&w.window);
  CHECK(!press(wait, keeps, Qt::Key_C));
  CHECK(wait.pending().isEmpty());
  // From C, X and C, X, Y as well (mitcad#7747).
  w.add("cxy", "C, X, Y");
  CHECK(!press(wait, keeps, Qt::Key_C));
  CHECK(wait.pending().isEmpty());
  settle();
  CHECK(w.ran.isEmpty());
}

// A drawing open: its commands alone count for a one-key pair, so that D is
// Qt's, at once, beside the model's D, F; closed, D waits again.
void oneKeyActionsTests() {
  OneKeyWindow w;
  bool drawing = true;
  mitcad::ShortcutSequenceWait::Hooks hooks = w.hooks();
  hooks.oneKeyActions = [&w, &drawing] { return drawing ? QList<QAction*>{w.dimension} : w.window.actions(); };
  mitcad::ShortcutSequenceWait wait(hooks, nullptr);
  CHECK(!press(wait, w.view, Qt::Key_D));
  CHECK(wait.pending().isEmpty());
  drawing = false;
  CHECK(press(wait, w.view, Qt::Key_D));
  CHECK(wait.waiting());
  wait.cancel(QStringLiteral("done"));
  settle();
  CHECK(w.ran.isEmpty());
}

// Which commands count for a one-key pair is asked only for a key that can
// start one (mitcad#7101): Enter, left by a drawing's command line to each of
// its parents in turn, asked it of every command each time.
void oneKeyActionsAskedTests() {
  OneKeyWindow w;
  w.add("hide", "H, D");
  int asked = 0;
  mitcad::ShortcutSequenceWait::Hooks hooks = w.hooks();
  hooks.oneKeyActions = [&w, &asked] {
    ++asked;
    return w.window.actions();
  };
  mitcad::ShortcutSequenceWait wait(hooks, nullptr);
  // No command's keys, and a command's whole key that starts no pair.
  for (const Qt::Key key : {Qt::Key_Return, Qt::Key_Q, Qt::Key_C}) {
    CHECK(!press(wait, w.view, key));
    CHECK(!press(wait, &w.window, key));
  }
  CHECK(asked == 0);
  // D of D, F, and H of H, D whose D is one: asked, and taken.
  for (const Qt::Key key : {Qt::Key_D, Qt::Key_H}) {
    asked = 0;
    CHECK(press(wait, w.view, key));
    CHECK(asked == 1);
    wait.cancel(QStringLiteral("done"));
  }
  settle();
  CHECK(w.ran.isEmpty());
}

// D held past the pause: its command once, the repeats nothing.
void heldOneKeyTests() {
  OneKeyWindow w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  const auto repeat = [&w, &wait] {
    QKeyEvent offer(QEvent::ShortcutOverride, Qt::Key_D, Qt::NoModifier, QStringLiteral("d"), true);
    offer.ignore();
    CHECK(wait.handle(w.view, &offer));
    CHECK(offer.isAccepted());
    QKeyEvent down(QEvent::KeyPress, Qt::Key_D, Qt::NoModifier, QStringLiteral("d"), true);
    CHECK(wait.handle(w.view, &down));
  };
  QKeyEvent offer(QEvent::ShortcutOverride, Qt::Key_D, Qt::NoModifier);
  offer.ignore();
  CHECK(wait.handle(w.view, &offer));
  QKeyEvent down(QEvent::KeyPress, Qt::Key_D, Qt::NoModifier);
  CHECK(wait.handle(w.view, &down));
  repeat();
  CHECK(wait.pending() == keys("D"));
  wait.pauseElapsed();
  CHECK(w.ran == QStringList{QStringLiteral("dimension")});
  repeat();
  CHECK(wait.pending().isEmpty());
  CHECK(!wait.waiting());
  QKeyEvent up(QEvent::KeyRelease, Qt::Key_D, Qt::NoModifier);
  CHECK(wait.handle(w.view, &up));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("dimension")});
}

// H, D beside D and D, F: its D is the sequence's, not the start of D, F.
void oneKeyInsideSequenceTests() {
  OneKeyWindow w;
  w.add("hide", "H, D");
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  CHECK(press(wait, w.view, Qt::Key_H));
  CHECK(wait.pending() == keys("H"));
  CHECK(!wait.waiting());
  CHECK(press(wait, w.view, Qt::Key_D));
  CHECK(wait.pending().isEmpty());
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("hide")});
}

void oneKeyRussianTests() {
  OneKeyWindow w;
  mitcad::ShortcutSequenceWait wait(w.hooks(), nullptr);
  CHECK(pressRussian(wait, w.view, Qt::Key_D));
  CHECK(wait.pending() == keys("D"));
  CHECK(wait.waiting());
  CHECK(pressRussian(wait, w.view, Qt::Key_F));
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("fillet")});
  w.ran.clear();
  CHECK(pressRussian(wait, w.view, Qt::Key_D));
  wait.pauseElapsed();
  settle();
  CHECK(w.ran == QStringList{QStringLiteral("dimension")});
}

} // namespace

int shortcutSequenceWaitTests() {
  failures = 0;
  thirdKeyTests();
  pauseTests();
  otherKeyTests();
  immediateTests();
  offeredTwiceTests();
  placeTests();
  russianLayoutTests();
  oneKeyTests();
  oneKeyLeftTests();
  oneKeyActionsTests();
  oneKeyActionsAskedTests();
  heldOneKeyTests();
  oneKeyInsideSequenceTests();
  oneKeyRussianTests();
  return failures;
}
MITCAD_UNIT_TEST(shortcutSequenceWaitTests);
