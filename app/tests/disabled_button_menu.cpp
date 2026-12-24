// SPDX-License-Identifier: MIT
// The right-click menu of a disabled toolbar button (mitcad#6386, GitHub
// mitcad/Mitcad#1862), requestDisabledButtonMenu as the toolbar's two button
// classes call it: each kind of toolbar button (a command's own or pinned
// button, a split button, a submenu's menu button) asks for its menu once,
// at the place clicked, enabled and disabled alike; the menu opened on the
// disabled button can be used; a left click on it triggers nothing; a
// button without a menu of its own (the Select group's filters) asks for
// none. Plain Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "framework/DisabledButtonMenu.hpp"

#include <cstdio>

#include <QAction>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QToolButton>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "disabled_button_menu.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A button as the toolbar's classes are (RibbonButton, ClassicRibbonButton).
class MenuButton : public QToolButton {
public:
  using QToolButton::QToolButton;

protected:
  bool event(QEvent* event) override {
    return mitcad::requestDisabledButtonMenu(this, event) || QToolButton::event(event);
  }
};

void rightClick(QWidget* widget, const QPoint& at) {
  QContextMenuEvent event(QContextMenuEvent::Mouse, at, widget->mapToGlobal(at));
  QCoreApplication::sendEvent(widget, &event);
}

void leftClick(QWidget* widget, const QPoint& at) {
  const QPointF global(widget->mapToGlobal(at));
  QMouseEvent press(QEvent::MouseButtonPress, QPointF(at), global, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
  QCoreApplication::sendEvent(widget, &press);
  QMouseEvent release(QEvent::MouseButtonRelease, QPointF(at), global, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(widget, &release);
}

// One kind of toolbar button, by its popup mode; `submenu` its menu or null.
void kindTests(QToolButton::ToolButtonPopupMode mode, bool submenu) {
  QWidget row;
  row.resize(200, 60);
  QAction action(QStringLiteral("Revolve"));
  QMenu entries;
  entries.addAction(QStringLiteral("Entry"));
  MenuButton button(&row);
  button.setDefaultAction(&action);
  button.setPopupMode(mode);
  if (submenu) {
    button.setMenu(&entries);
  }
  button.setGeometry(10, 10, 60, 40);
  button.setContextMenuPolicy(Qt::CustomContextMenu);
  int asked = 0;
  QPoint where;
  QObject::connect(&button, &QWidget::customContextMenuRequested, &button, [&asked, &where](const QPoint& at) {
    ++asked;
    where = at;
  });
  int triggered = 0;
  QObject::connect(&action, &QAction::triggered, &button, [&triggered] { ++triggered; });

  const QPoint at(7, 9);
  rightClick(&button, at);
  CHECK(asked == 1);
  CHECK(where == at);

  // The command unavailable: the same menu, the click still nothing.
  action.setEnabled(false);
  CHECK(!button.isEnabled());
  where = QPoint();
  rightClick(&button, at);
  CHECK(asked == 2);
  CHECK(where == at);
  leftClick(&button, at);
  CHECK(triggered == 0);
  CHECK(!entries.isVisible());
  CHECK(asked == 2);

  // A menu made over the disabled button (Ribbon::showRowMenu) is usable.
  QMenu menu(&button);
  QAction* entry = menu.addAction(QStringLiteral("Reset This Group"));
  CHECK(menu.isEnabled());
  CHECK(entry->isEnabled());

  // Available again: asked for once, not twice.
  action.setEnabled(true);
  rightClick(&button, at);
  CHECK(asked == 3);
}

// No menu of its own, enabled or not.
void withoutMenuTests() {
  QWidget row;
  MenuButton button(&row);
  int asked = 0;
  QObject::connect(&button, &QWidget::customContextMenuRequested, &button, [&asked](const QPoint&) { ++asked; });
  rightClick(&button, QPoint(2, 2));
  button.setEnabled(false);
  rightClick(&button, QPoint(2, 2));
  CHECK(asked == 0);
}

} // namespace

int disabledButtonMenuTests() {
  failures = 0;
  kindTests(QToolButton::DelayedPopup, false);    // a command's own button, a pinned one
  kindTests(QToolButton::MenuButtonPopup, true);  // a split button
  kindTests(QToolButton::InstantPopup, true);     // a submenu's menu button
  withoutMenuTests();
  return failures;
}

MITCAD_UNIT_TEST(disabledButtonMenuTests);
