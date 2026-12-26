// SPDX-License-Identifier: MIT
// The shortcuts the UI test driver's `key` step and a floating panel's
// window take (ShortcutShown.hpp, mitcad#6770): with two pages in one frame,
// as two designs in tabs, those of the shown page only: its actions, its
// QShortcuts and the actions of its button's and menu bar's closed menus. An
// action both pages have is shown on either; a menu whose entry is disabled
// or hidden passes nothing on, and an action no widget has is not shown.
#include "UnitTests.hpp"
#include "framework/ShortcutShown.hpp"

#include <cstdio>

#include <QAction>
#include <QKeySequence>
#include <QMenu>
#include <QMenuBar>
#include <QPushButton>
#include <QShortcut>
#include <QStackedWidget>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shortcut_shown.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A design's page: an action and a QShortcut of its own, one action in a
// button's submenu and one in its menu bar's menu.
struct Page {
  QWidget* page = new QWidget;
  QAction* own = new QAction(page);
  QShortcut* key = new QShortcut(QKeySequence(Qt::Key_F8), page);
  QPushButton* button = new QPushButton(page);
  QMenu* menu = new QMenu(button);
  QMenu* submenu = menu->addMenu(QStringLiteral("Sub"));
  QAction* inSubmenu = submenu->addAction(QStringLiteral("In the submenu"));
  QMenuBar* bar = new QMenuBar(page);
  QMenu* barMenu = nullptr;
  QAction* inBar = nullptr;

  Page() {
    page->addAction(own);
    button->setMenu(menu);
    // In the window on every system, as a document's own bar is.
    bar->setNativeMenuBar(false);
    barMenu = bar->addMenu(QStringLiteral("File"));
    inBar = barMenu->addAction(QStringLiteral("In the menu bar"));
  }

  bool allShown() const {
    return mitcad::shownForShortcuts(own) && mitcad::shownForShortcuts(key) && mitcad::shownForShortcuts(inSubmenu) &&
           mitcad::shownForShortcuts(inBar);
  }
  bool noneShown() const {
    return !mitcad::shownForShortcuts(own) && !mitcad::shownForShortcuts(key) &&
           !mitcad::shownForShortcuts(inSubmenu) && !mitcad::shownForShortcuts(inBar);
  }
};

} // namespace

int shortcutShownTests() {
  failures = 0;
  QStackedWidget frame;
  Page first;
  Page second;
  frame.addWidget(first.page);
  frame.addWidget(second.page);
  QAction both;
  first.page->addAction(&both);
  second.page->addAction(&both);
  QAction nowhere;

  // Nothing before the window is shown.
  CHECK(first.noneShown());
  CHECK(second.noneShown());
  CHECK(!mitcad::shownForShortcuts(&both));

  frame.show();
  CHECK(first.allShown());
  CHECK(second.noneShown());
  CHECK(mitcad::shownForShortcuts(&both));

  frame.setCurrentIndex(1);
  CHECK(first.noneShown());
  CHECK(second.allShown());
  CHECK(mitcad::shownForShortcuts(&both));
  CHECK(!mitcad::shownForShortcuts(&nowhere));

  // A menu's entry disabled or hidden, and its button hidden.
  second.submenu->menuAction()->setEnabled(false);
  CHECK(!mitcad::shownForShortcuts(second.inSubmenu));
  second.submenu->menuAction()->setEnabled(true);
  CHECK(mitcad::shownForShortcuts(second.inSubmenu));
  second.barMenu->menuAction()->setVisible(false);
  CHECK(!mitcad::shownForShortcuts(second.inBar));
  second.button->hide();
  CHECK(!mitcad::shownForShortcuts(second.inSubmenu));
  CHECK(mitcad::shownForShortcuts(second.own));
  return failures;
}
MITCAD_UNIT_TEST(shortcutShownTests);
