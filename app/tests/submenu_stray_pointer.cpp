// SPDX-License-Identifier: MIT
// A submenu kept open while the pointer strays (mitcad#2998, GitHub #997):
// a menu with File and Edit as submenus, as the title row's ☰ menu has the
// menu bar's menus. File opened, the pointer moved from it off every menu:
// under the application's style as Qt makes it (the portable style), the
// menu's timer closes File after the style's close timeout while the menu
// stays (the reported behavior, the control); under MitCad's application
// style (IconSizeStyle, SH_Menu_SubMenuDontStartSloppyOnLeave) File stays
// open past that time, and the pointer goes back into it and chooses a
// command without opening File again. Escape still closes File alone, the
// arrow keys go to Edit and open it, and Edit stays open too when the
// pointer strays from it. The menus are made while the application's style
// is the one tested (a menu reads the hint as it is made); the
// application's style is put back afterwards.
//
// The pointer leaving the menu straight from File's entry (mitcad#3505):
// under MitCad's application style alone the menu's own timer, restarted
// by the moves over File's entry, still closes File (the control); with
// keepSubmenusOpen (SubmenuKeeper, as the ☰ menu has it) File stays open
// past that time and a command is chosen in it, the pointer on Edit's
// entry switches to Edit, and a click outside closes every menu. The kept
// tests above also run with keepSubmenusOpen, unchanged.
#include "UnitTests.hpp"
#include "framework/IconSizeStyle.hpp"
#include "framework/SubmenuKeeper.hpp"

#include <cstdio>
#include <functional>
#include <memory>

#include <QAction>
#include <QApplication>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QKeyEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QTimer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "submenu_stray_pointer.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The key of Qt's own portable style, found by its class (as
// icon_size_style.cpp does), else the first style Qt offers.
QString portableStyleKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QFusionStyle") == 0) {
      return key;
    }
  }
  return keys.isEmpty() ? QString() : keys.constFirst();
}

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

// The ☰ menu's chain: a menu with File and Edit as submenus, made under
// the application's style of the moment; with `keep`, kept by
// keepSubmenusOpen before its entries are added (as the ☰ menu is filled
// as it shows).
struct Menus {
  QMenu top;
  QMenu* file = nullptr;
  QMenu* edit = nullptr;
  QAction* open = nullptr;
  int opened = 0;

  explicit Menus(bool keep = false) {
    if (keep) {
      mitcad::keepSubmenusOpen(top);
    }
    file = top.addMenu(QStringLiteral("&File"));
    file->addAction(QStringLiteral("New"));
    open = file->addAction(QStringLiteral("Open"));
    file->addAction(QStringLiteral("Save"));
    edit = top.addMenu(QStringLiteral("&Edit"));
    edit->addAction(QStringLiteral("Undo"));
    edit->addAction(QStringLiteral("Redo"));
    QObject::connect(open, &QAction::triggered, &top, [this] { ++opened; });
  }

  // The menu's timer that closes a submenu, as the menus' style gives it.
  int closeTimeout() const {
    return top.style()->styleHint(QStyle::SH_Menu_SubMenuSloppyCloseTimeout, nullptr, &top);
  }

  // The delay before the entry under the pointer opens its submenu.
  int popupDelay() const { return top.style()->styleHint(QStyle::SH_Menu_SubMenuPopupDelay, nullptr, &top); }
};

void sendKey(QWidget* widget, Qt::Key key) {
  QKeyEvent press(QEvent::KeyPress, key, Qt::NoModifier);
  QCoreApplication::sendEvent(widget, &press);
  QCoreApplication::processEvents();
}

// The menu shown and File open beside it, as the pointer resting on File
// and the arrow key open it.
void openFile(Menus& menus) {
  if (!menus.top.isVisible()) {
    menus.top.popup(QPoint(40, 40));
    QCoreApplication::processEvents();
  }
  menus.top.setActiveAction(menus.file->menuAction());
  QCoreApplication::processEvents();
  if (!menus.file->isVisible()) {
    sendKey(&menus.top, Qt::Key_Right);
  }
}

// The pointer moved to `global`, as the window system gives it to the open
// submenu (the popup the pointer's events go to).
void moveTo(QMenu* menu, const QPoint& global) {
  QMouseEvent move(QEvent::MouseMove, QPointF(menu->mapFromGlobal(global)), QPointF(global), Qt::NoButton,
                   Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(menu, &move);
}

// A place below and right of the menu and `submenu`, on neither.
QPoint offTheMenus(const Menus& menus, const QMenu* submenu) {
  const QRect both = menus.top.frameGeometry().united(submenu->frameGeometry());
  return both.bottomRight() + QPoint(60, 60);
}

// The pointer back on `action` of `menu` (a few moves, as a hand makes
// them), then a click on it.
void clickEntry(QMenu* menu, QAction* action) {
  const QPoint local = menu->actionGeometry(action).center();
  for (int step = 0; step < 8; ++step) {
    moveTo(menu, menu->mapToGlobal(local + QPoint(step % 2, 0)));
  }
  const QPoint global = menu->mapToGlobal(local);
  QMouseEvent press(QEvent::MouseButtonPress, QPointF(local), QPointF(global), Qt::LeftButton, Qt::LeftButton,
                    Qt::NoModifier);
  QCoreApplication::sendEvent(menu, &press);
  QMouseEvent release(QEvent::MouseButtonRelease, QPointF(local), QPointF(global), Qt::LeftButton, Qt::NoButton,
                      Qt::NoModifier);
  QCoreApplication::sendEvent(menu, &release);
  QCoreApplication::processEvents();
}

// Under the portable style as Qt makes it: the stray pointer closes File
// after the close timeout, the menu stays (as GitHub #997 reported).
void controlTests(const QString& key) {
  QApplication::setStyle(key);
  CHECK(QApplication::style()->styleHint(QStyle::SH_Menu_SubMenuDontStartSloppyOnLeave) == 0);
  Menus menus;
  openFile(menus);
  CHECK(menus.top.isVisible());
  CHECK(menus.file->isVisible());
  moveTo(menus.file, offTheMenus(menus, menus.file));
  CHECK(waitUntil([&menus] { return !menus.file->isVisible(); }, menus.closeTimeout() + 1500));
  CHECK(menus.top.isVisible());
  menus.top.hide();
  QCoreApplication::processEvents();
}

// Under MitCad's application style: File and Edit stay open while the
// pointer is off the menus; the same with `keep` (keepSubmenusOpen).
void keptTests(const QString& key, bool keep) {
  CHECK(mitcad::setApplicationStyle(key));
  CHECK(mitcad::applicationStyleWrapped());
  CHECK(QApplication::style()->styleHint(QStyle::SH_Menu_SubMenuDontStartSloppyOnLeave) == 1);
  Menus menus(keep);
  const int timeout = menus.closeTimeout();

  // Off every menu past the close timeout: File and the menu still open.
  openFile(menus);
  CHECK(menus.file->isVisible());
  moveTo(menus.file, offTheMenus(menus, menus.file));
  runEvents(timeout + 500);
  CHECK(menus.top.isVisible());
  CHECK(menus.file->isVisible());

  // Back into File: its command chosen without opening File again, and
  // the menus closed as a command closes them.
  clickEntry(menus.file, menus.open);
  CHECK(menus.opened == 1);
  CHECK(waitUntil([&menus] { return !menus.top.isVisible() && !menus.file->isVisible(); }, 2000));

  // Escape closes File alone; Down and Right go to Edit and open it.
  openFile(menus);
  CHECK(menus.file->isVisible());
  sendKey(menus.file, Qt::Key_Escape);
  CHECK(waitUntil([&menus] { return !menus.file->isVisible(); }, 2000));
  CHECK(menus.top.isVisible());
  sendKey(&menus.top, Qt::Key_Down);
  CHECK(menus.top.activeAction() == menus.edit->menuAction());
  sendKey(&menus.top, Qt::Key_Right);
  CHECK(menus.edit->isVisible());
  CHECK(!menus.file->isVisible());

  // Another submenu: Edit stays open as well.
  moveTo(menus.edit, offTheMenus(menus, menus.edit));
  runEvents(timeout + 500);
  CHECK(menus.top.isVisible());
  CHECK(menus.edit->isVisible());
  CHECK(menus.opened == 1);
  menus.top.hide();
  QCoreApplication::processEvents();
}

// The pointer on `action` of the menu (a few moves, as a hand makes them),
// given to `popup`, the open submenu the pointer's events go to (it passes
// those on the menu to the menu).
void hoverEntry(Menus& menus, QMenu* popup, QAction* action) {
  const QPoint local = menus.top.actionGeometry(action).center();
  for (int step = 0; step < 8; ++step) {
    moveTo(popup, menus.top.mapToGlobal(local + QPoint(step % 2, 0)));
  }
}

// A left press at `global`, given to `popup`.
void pressAt(QMenu* popup, const QPoint& global) {
  QMouseEvent press(QEvent::MouseButtonPress, QPointF(popup->mapFromGlobal(global)), QPointF(global),
                    Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
  QCoreApplication::sendEvent(popup, &press);
  QCoreApplication::processEvents();
}

// The pointer leaving the menu straight from File's entry (mitcad#3505).
void entryTests(const QString& key) {
  CHECK(mitcad::setApplicationStyle(key));
  CHECK(mitcad::applicationStyleWrapped());

  // The control: under MitCad's application style alone, the menu's timer
  // (restarted by the moves over File's entry) closes File after the close
  // timeout while the menu stays.
  {
    Menus menus;
    openFile(menus);
    CHECK(menus.file->isVisible());
    hoverEntry(menus, menus.file, menus.file->menuAction());
    CHECK(menus.top.activeAction() == menus.file->menuAction());
    moveTo(menus.file, offTheMenus(menus, menus.file));
    CHECK(waitUntil([&menus] { return !menus.file->isVisible(); }, menus.closeTimeout() + 1500));
    CHECK(menus.top.isVisible());
    menus.top.hide();
    QCoreApplication::processEvents();
  }

  // With keepSubmenusOpen: File and the menu open past twice the close
  // timeout, and a command chosen in File without opening it again.
  Menus menus(true);
  const int timeout = menus.closeTimeout();
  openFile(menus);
  CHECK(menus.file->isVisible());
  hoverEntry(menus, menus.file, menus.file->menuAction());
  CHECK(menus.top.activeAction() == menus.file->menuAction());
  moveTo(menus.file, offTheMenus(menus, menus.file));
  runEvents(2 * timeout + 500);
  CHECK(menus.top.isVisible());
  CHECK(menus.file->isVisible());
  clickEntry(menus.file, menus.open);
  CHECK(menus.opened == 1);
  CHECK(waitUntil([&menus] { return !menus.top.isVisible() && !menus.file->isVisible(); }, 2000));

  // After the same leaving, the pointer on Edit's entry: File closes and
  // Edit opens. (On the offscreen platform the menu is not told that the
  // pointer is on it, so Qt's timer may close File without making Edit the
  // current entry; the next moves over Edit's entry open it then.)
  openFile(menus);
  CHECK(menus.file->isVisible());
  hoverEntry(menus, menus.file, menus.file->menuAction());
  moveTo(menus.file, offTheMenus(menus, menus.file));
  runEvents(timeout + 500);
  CHECK(menus.file->isVisible());
  hoverEntry(menus, menus.file, menus.edit->menuAction());
  CHECK(waitUntil([&menus] { return !menus.file->isVisible(); }, timeout + menus.popupDelay() + 1500));
  if (!menus.edit->isVisible()) {
    hoverEntry(menus, &menus.top, menus.edit->menuAction());
  }
  CHECK(waitUntil([&menus] { return menus.edit->isVisible(); }, menus.popupDelay() + 1500));
  CHECK(!menus.file->isVisible());
  CHECK(menus.top.isVisible());

  // Edit left from its entry stays open too, and a click outside closes
  // every menu.
  hoverEntry(menus, menus.edit, menus.edit->menuAction());
  CHECK(menus.top.activeAction() == menus.edit->menuAction());
  const QPoint outside = offTheMenus(menus, menus.edit);
  moveTo(menus.edit, outside);
  runEvents(timeout + 500);
  CHECK(menus.top.isVisible());
  CHECK(menus.edit->isVisible());
  pressAt(menus.edit, outside);
  CHECK(waitUntil([&menus] { return !menus.top.isVisible() && !menus.edit->isVisible(); }, 2000));
  CHECK(menus.opened == 1);
}

} // namespace

int submenuStrayPointerTests() {
  const QString kept = mitcad::applicationStyleKey();
  const bool keptWrapped = mitcad::applicationStyleWrapped();
  const QString key = portableStyleKey();
  CHECK(!key.isEmpty());
  if (!key.isEmpty()) {
    controlTests(key);
    keptTests(key, false);
    keptTests(key, true);
    entryTests(key);
  }
  // Back as it was.
  if (keptWrapped) {
    mitcad::setApplicationStyle(kept);
  } else {
    QApplication::setStyle(kept);
  }
  return failures;
}
MITCAD_UNIT_TEST(submenuStrayPointerTests);
