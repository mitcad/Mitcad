// SPDX-License-Identifier: MIT
// Ctrl-click on a command (mitcad#7828, GitHub mitcad/Mitcad#2076): on its
// button, also one that is off, and on its row of a menu, Keyboard Shortcuts
// is asked for at the command, which does not run; a plain click runs it as
// before; a split button's arrow and a submenu's row keep their click. And
// what a command hears of its start: its key, from Qt's shortcut map or from
// the wait for a sequence, or anything else.
#include "UnitTests.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ShortcutClick.hpp"

#include <cstdio>

#include <QAction>
#include <QCoreApplication>
#include <QKeySequence>
#include <QMenu>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QShortcutEvent>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shortcut_click.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kFillet = QStringLiteral("solid.fillet");

// A window with one command, F its key, and the clicks watched.
struct Window {
  QWidget window;
  mitcad::CommandRegistry registry;
  QStringList ran;   // "key" or "other", in order
  QStringList asked; // the commands Keyboard Shortcuts was asked for at
  mitcad::ShortcutClick clicks{mitcad::ShortcutClick::Hooks{
                                   [this](const QAction* action) {
                                     return registry.action(kFillet) == action ? kFillet : QString();
                                   },
                                   [this](const QString& id) { asked << id; }},
                               nullptr};

  Window() {
    mitcad::CommandDef def;
    def.id = kFillet;
    def.name = QStringLiteral("Fillet");
    def.kind = mitcad::CommandDef::Kind::Action;
    def.mode = mitcad::CommandDef::Mode::Any;
    def.icon = QStringLiteral("extrude");
    def.shortcut = QKeySequence(Qt::Key_F);
    registry.add(def);
    registry.createActions(&window, [this](const QString&, mitcad::CommandOrigin origin) {
      ran << (origin == mitcad::CommandOrigin::Key ? QStringLiteral("key") : QStringLiteral("other"));
    });
    clicks.install();
  }
  QAction* fillet() const { return registry.action(kFillet); }
};

void click(QWidget* widget, const QPoint& at, Qt::KeyboardModifiers modifiers) {
  const QPointF place(at);
  const QPointF global = widget->mapToGlobal(place);
  QMouseEvent press(QEvent::MouseButtonPress, place, global, Qt::LeftButton, Qt::LeftButton, modifiers);
  QCoreApplication::sendEvent(widget, &press);
  QMouseEvent release(QEvent::MouseButtonRelease, place, global, Qt::LeftButton, Qt::NoButton, modifiers);
  QCoreApplication::sendEvent(widget, &release);
  QCoreApplication::processEvents(); // asked for once the click is over
}

void buttonTests() {
  Window w;
  QToolButton button(&w.window);
  button.setDefaultAction(w.fillet());
  button.resize(40, 40);
  w.window.show();
  QCoreApplication::processEvents();
  const QPoint middle(20, 20);
  click(&button, middle, Qt::NoModifier);
  CHECK(w.ran == QStringList{QStringLiteral("other")} && w.asked.isEmpty());
  click(&button, middle, Qt::ControlModifier);
  CHECK(w.ran.size() == 1 && w.asked == QStringList{kFillet} && !button.isDown());
  // A command that is off can be given a key too.
  w.fillet()->setEnabled(false);
  click(&button, middle, Qt::ControlModifier);
  CHECK(w.ran.size() == 1 && w.asked.size() == 2);
  w.fillet()->setEnabled(true);
  // A split button's arrow opens its menu, as without Ctrl.
  QMenu variants;
  button.setMenu(&variants);
  button.setPopupMode(QToolButton::MenuButtonPopup);
  button.setProperty(mitcad::kMenuArrowWidthProperty, 12);
  QMouseEvent arrow(QEvent::MouseButtonPress, QPointF(34, 20), button.mapToGlobal(QPointF(34, 20)), Qt::LeftButton,
                    Qt::LeftButton, Qt::ControlModifier);
  CHECK(!w.clicks.handle(&button, &arrow));
  button.setMenu(nullptr);
}

void menuTests() {
  Window w;
  QMenu menu(&w.window);
  menu.addAction(w.fillet());
  const QMenu* more = menu.addMenu(QStringLiteral("More"));
  menu.popup(QPoint(10, 10));
  QCoreApplication::processEvents();
  const QPointF submenu = menu.actionGeometry(more->menuAction()).center();
  QMouseEvent onSubmenu(QEvent::MouseButtonPress, submenu, menu.mapToGlobal(submenu), Qt::LeftButton, Qt::LeftButton,
                        Qt::ControlModifier);
  CHECK(!w.clicks.handle(&menu, &onSubmenu));
  click(&menu, menu.actionGeometry(w.fillet()).center(), Qt::ControlModifier);
  CHECK(w.ran.isEmpty() && w.asked == QStringList{kFillet} && !menu.isVisible());
}

void originTests() {
  Window w;
  QShortcutEvent pressed(QKeySequence(Qt::Key_F), 0); // as Qt's shortcut map sends it
  QCoreApplication::sendEvent(w.fillet(), &pressed);
  w.registry.triggerByKey(w.fillet());
  w.fillet()->trigger();
  CHECK(w.ran == (QStringList{QStringLiteral("key"), QStringLiteral("key"), QStringLiteral("other")}));
  // A key of a command that is off runs nothing, and the click after it is
  // a click.
  w.ran.clear();
  w.fillet()->setEnabled(false);
  w.registry.triggerByKey(w.fillet());
  w.fillet()->setEnabled(true);
  w.fillet()->trigger();
  CHECK(w.ran == QStringList{QStringLiteral("other")});
}

} // namespace

int shortcutClickTests() {
  failures = 0;
  buttonTests();
  menuTests();
  originTests();
  return failures;
}
MITCAD_UNIT_TEST(shortcutClickTests);
