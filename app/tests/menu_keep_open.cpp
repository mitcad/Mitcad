// SPDX-License-Identifier: MIT
// Menu rows that leave their menu open (mitcad#5424, Cloud report #2078,
// framework/MenuKeepOpen), on a menu as the Selection Filters menu is made:
// Unrestricted, Only ▸ (Bodies), Bodies and Faces (checkable, marked),
// Select All Filters (marked) and Clear (not marked):
//
// - A click on Bodies ticks it and the menu stays shown, Bodies current;
//   a click on Faces unticks it, still shown; the menu's triggered signal
//   once per click or key, as Qt's own choice sends it (from the row's
//   trigger, never twice).
// - Return, Space and the keypad's Enter on the current marked row toggle
//   it, the menu still shown; the row takes Return before a shortcut does
//   (ShortcutOverride accepted).
// - Unrestricted and Select All Filters keep the menu open too.
// - Clear (not marked) chosen with Return runs and closes the menu; so
//   does Esc; a row of Only ▸ closes the whole menu.
// - A disabled marked row, a separator and a submenu's row are not
//   treated as marked; a second keepMenuOpenOnMarkedRows does nothing.
#include "UnitTests.hpp"
#include "framework/MenuKeepOpen.hpp"

#include <cstdio>
#include <functional>

#include <QAction>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QKeyEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QTimer>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "menu_keep_open.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void checkCount(int actual, int expected, const char* what, int line) {
  if (actual != expected) {
    std::fprintf(stderr, "menu_keep_open.cpp:%d: check failed: %s == %d (got %d)\n", line, what, expected, actual);
    ++failures;
  }
}

#define CHECK_COUNT(actual, expected) checkCount((actual), (expected), #actual, __LINE__)

// The events of `milliseconds`.
void runEvents(int milliseconds) {
  QEventLoop loop;
  QTimer::singleShot(milliseconds, &loop, &QEventLoop::quit);
  loop.exec();
}

// The events until `done` (true) or `milliseconds` have passed (false).
bool waitUntil(const std::function<bool()>& done, int milliseconds) {
  QElapsedTimer elapsed;
  elapsed.start();
  while (!done()) {
    if (elapsed.elapsed() > milliseconds) {
      return false;
    }
    runEvents(20);
  }
  return true;
}

// A mouse event of the left button at the row's centre, given to the menu.
void mouse(QMenu* menu, QEvent::Type type, QAction* row) {
  const QPoint local = menu->actionGeometry(row).center();
  // The button that changed (none for a move) and those held after it.
  const Qt::MouseButton button = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
  const Qt::MouseButtons held =
      type == QEvent::MouseButtonPress ? Qt::MouseButtons(Qt::LeftButton) : Qt::MouseButtons(Qt::NoButton);
  QMouseEvent event(type, QPointF(local), QPointF(menu->mapToGlobal(local)), button, held, Qt::NoModifier);
  QCoreApplication::sendEvent(menu, &event);
}

// A click on the row as a hand makes it: the pointer moved there, pressed
// and let go.
void click(QMenu* menu, QAction* row) {
  mouse(menu, QEvent::MouseMove, row);
  mouse(menu, QEvent::MouseButtonPress, row);
  mouse(menu, QEvent::MouseButtonRelease, row);
}

// A key pressed and let go in the menu, after its ShortcutOverride; whether
// the menu took the key before the shortcuts.
bool key(QMenu* menu, int code, Qt::KeyboardModifiers modifiers = Qt::NoModifier, const QString& text = QString()) {
  QKeyEvent offer(QEvent::ShortcutOverride, code, modifiers, text);
  offer.ignore();
  QCoreApplication::sendEvent(menu, &offer);
  QKeyEvent down(QEvent::KeyPress, code, modifiers, text);
  QCoreApplication::sendEvent(menu, &down);
  QKeyEvent up(QEvent::KeyRelease, code, modifiers, text);
  QCoreApplication::sendEvent(menu, &up);
  return offer.isAccepted();
}

// Shows the menu and waits until it is.
bool open(QMenu* menu) {
  menu->popup(QPoint(100, 100));
  return waitUntil([menu] { return menu->isVisible(); }, 3000);
}

// Waits until the menu has closed.
bool closed(QMenu* menu) {
  return waitUntil([menu] { return !menu->isVisible(); }, 3000);
}

} // namespace

int menuKeepOpenTests() {
  using namespace mitcad;
  failures = 0;

  QWidget window;
  QMenu menu(QStringLiteral("Selection &Filters"));
  QAction* unrestricted = menu.addAction(QStringLiteral("Unrestricted"));
  unrestricted->setCheckable(true);
  setKeepsMenuOpen(unrestricted);
  QMenu* only = menu.addMenu(QStringLiteral("Only"));
  QAction* onlyBodies = only->addAction(QStringLiteral("Bodies"));
  onlyBodies->setCheckable(true);
  setKeepsMenuOpen(onlyBodies, false);
  QAction* separator = menu.addSeparator();
  QAction* bodies = menu.addAction(QStringLiteral("Bodies"));
  bodies->setCheckable(true);
  QAction* faces = menu.addAction(QStringLiteral("Faces"));
  faces->setCheckable(true);
  faces->setChecked(true);
  setKeepsMenuOpen(bodies);
  setKeepsMenuOpen(faces);
  QAction* selectAll = menu.addAction(QStringLiteral("Select All Filters"));
  setKeepsMenuOpen(selectAll);
  QAction* clear = menu.addAction(QStringLiteral("Clear"));
  int unrestrictedRuns = 0;
  int selectAllRuns = 0;
  int clearRuns = 0;
  int onlyRuns = 0;
  int menuTriggered = 0;
  QObject::connect(unrestricted, &QAction::triggered, &menu, [&unrestrictedRuns] { ++unrestrictedRuns; });
  QObject::connect(selectAll, &QAction::triggered, &menu, [&selectAllRuns] { ++selectAllRuns; });
  QObject::connect(clear, &QAction::triggered, &menu, [&clearRuns] { ++clearRuns; });
  QObject::connect(onlyBodies, &QAction::triggered, &menu, [&onlyRuns] { ++onlyRuns; });
  QObject::connect(&menu, &QMenu::triggered, &menu, [&menuTriggered] { ++menuTriggered; });

  CHECK(!keepsMarkedRowsOpen(&menu));
  keepMenuOpenOnMarkedRows(&menu, &window);
  CHECK(keepsMarkedRowsOpen(&menu));
  keepMenuOpenOnMarkedRows(&menu, &window); // a second call: no second filter
  CHECK(keepsMenuOpen(bodies));
  CHECK(!keepsMenuOpen(clear));
  CHECK(!keepsMenuOpen(separator));
  CHECK(!keepsMenuOpen(onlyBodies));
  CHECK(!keepsMenuOpen(nullptr));
  // A submenu's row is never a marked one.
  setKeepsMenuOpen(only->menuAction());
  CHECK(!keepsMenuOpen(only->menuAction()));

  // Clicks: each toggles its row, the menu stays shown.
  CHECK(open(&menu));
  click(&menu, bodies);
  CHECK(bodies->isChecked());
  CHECK(menu.isVisible());
  CHECK(menu.activeAction() == bodies);
  CHECK_COUNT(menuTriggered, 1);
  click(&menu, faces);
  CHECK(!faces->isChecked());
  CHECK(menu.isVisible());
  CHECK_COUNT(menuTriggered, 2);
  runEvents(50);
  CHECK(menu.isVisible());
  click(&menu, faces);
  CHECK(faces->isChecked());
  CHECK(menu.isVisible());

  // Unrestricted and Select All Filters keep it open too.
  click(&menu, unrestricted);
  CHECK(unrestrictedRuns == 1);
  CHECK(menu.isVisible());
  click(&menu, selectAll);
  CHECK(selectAllRuns == 1);
  CHECK(menu.isVisible());

  // The keyboard on the current marked row.
  menu.setActiveAction(bodies);
  CHECK(key(&menu, Qt::Key_Return, Qt::NoModifier, QStringLiteral("\r")));
  CHECK(!bodies->isChecked());
  CHECK(menu.isVisible());
  key(&menu, Qt::Key_Space, Qt::NoModifier, QStringLiteral(" "));
  CHECK(bodies->isChecked());
  CHECK(menu.isVisible());
  key(&menu, Qt::Key_Enter, Qt::KeypadModifier, QStringLiteral("\r"));
  CHECK(!bodies->isChecked());
  CHECK(menu.isVisible());
  CHECK(menu.activeAction() == bodies);
  // Once per choice: five clicks and three keys.
  CHECK_COUNT(menuTriggered, 8);

  // A disabled marked row is not chosen here.
  faces->setEnabled(false);
  CHECK(!keepsMenuOpen(faces));
  faces->setEnabled(true);

  // A row that is not marked closes the menu as before.
  menu.setActiveAction(clear);
  key(&menu, Qt::Key_Return, Qt::NoModifier, QStringLiteral("\r"));
  CHECK(clearRuns == 1);
  CHECK(closed(&menu));

  // Esc closes it.
  CHECK(open(&menu));
  key(&menu, Qt::Key_Escape);
  CHECK(closed(&menu));
  CHECK(!bodies->isChecked());

  // A row of Only ▸ closes the menu and its submenu.
  CHECK(open(&menu));
  menu.setActiveAction(only->menuAction());
  if (!only->isVisible()) {
    key(&menu, Qt::Key_Right);
  }
  const bool onlyOpened = waitUntil([only] { return only->isVisible(); }, 3000);
  CHECK(onlyOpened);
  if (onlyOpened) {
    only->setActiveAction(onlyBodies);
    key(only, Qt::Key_Return, Qt::NoModifier, QStringLiteral("\r"));
    CHECK(onlyRuns == 1);
    CHECK(closed(only));
    CHECK(closed(&menu));
  }
  menu.hide();
  only->hide();
  return failures;
}

MITCAD_UNIT_TEST(menuKeepOpenTests);
