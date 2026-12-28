// SPDX-License-Identifier: MIT
// A window closed while a menu of it is open (mitcad#6568, GitHub
// mitcad/Mitcad#1923: "pointer being freed was not allocated" in
// ~MainWindow, run by the event loop of the Browser's context menu). As a
// document window closes: releaseMenusOf, then deleteAfterMenus for the
// frame and for the window in it, called in the menu's own event loop.
//
// - The menu, a stack object and the window's child as the presenters have
//   it, closes, execMenu returns nullptr and menuReleased is true. The frame
//   and the window are still there then, with another stack object of the
//   caller that is the window's child, and go once the caller has returned
//   (deleteLater alone deleted them in the menu's loop, and the stack
//   object with them). With a submenu open, and with Sort menus on (the
//   sorted copy shown).
// - A menu opened over another menu's loop: the window waits for both.
#include "UnitTests.hpp"
#include "framework/Dialogs.hpp"
#include "framework/MenuSort.hpp"

#include <cstdio>
#include <functional>

#include <QAction>
#include <QApplication>
#include <QCoreApplication>
#include <QEventLoop>
#include <QKeyEvent>
#include <QMenu>
#include <QPoint>
#include <QPointer>
#include <QString>
#include <QTimer>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "menu_window_close.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The events of `milliseconds`, in a loop of their own.
void runEvents(int milliseconds) {
  QEventLoop loop;
  QTimer::singleShot(milliseconds, &loop, &QEventLoop::quit);
  loop.exec();
}

// A document window in its frame.
struct Scene {
  QPointer<QWidget> frame = new QWidget;
  QPointer<QWidget> window = new QWidget(frame);

  Scene() = default;
  Scene(const Scene&) = delete;
  Scene& operator=(const Scene&) = delete;
  ~Scene() { delete frame.data(); }

  // As WindowManager::windowClosed: the empty frame first, then the window.
  void close() const {
    mitcad::releaseMenusOf(window, QStringLiteral("its design closed"), true);
    mitcad::deleteAfterMenus(frame);
    mitcad::deleteAfterMenus(window);
  }
};

// Runs in the event loop of the menu that execMenu shows next.
void inMenu(const std::function<void()>& call) { QTimer::singleShot(0, qApp, call); }

void closedTests(bool sorted) {
  mitcad::saveSortMenus(sorted);
  const Scene scene;
  bool closed = false;
  {
    // A stack object of the caller, as a dialog or a menu whose choice runs.
    const QWidget own(scene.window);
    QMenu menu(scene.window);
    mitcad::setMenuSortable(&menu);
    menu.addAction(QStringLiteral("Rename"));
    QMenu* pose = menu.addMenu(QStringLiteral("Pose"));
    pose->addAction(QStringLiteral("Assembly Pose"));
    menu.addAction(QStringLiteral("Delete"));
    inMenu([&] {
      auto* shown = qobject_cast<QMenu*>(QApplication::activePopupWidget());
      CHECK(shown != nullptr && (shown == &menu) == !sorted);
      if (shown != nullptr) {
        for (QAction* action : shown->actions()) {
          if (action->menu() == nullptr) continue;
          // As the keyboard opens it, so that it belongs to the open menu.
          shown->setActiveAction(action);
          if (!action->menu()->isVisible()) {
            QKeyEvent right(QEvent::KeyPress, Qt::Key_Right, Qt::NoModifier);
            QCoreApplication::sendEvent(shown, &right);
          }
          CHECK(action->menu()->isVisible());
        }
      }
      scene.close();
      closed = true;
      CHECK(QApplication::activePopupWidget() == nullptr);
      // More events in the menu's loop, where the window went before.
      QCoreApplication::processEvents();
    });
    CHECK(mitcad::execMenu(&menu, QPoint(40, 40)) == nullptr);
    CHECK(closed);
    CHECK(mitcad::menuReleased(&menu));
    CHECK(!scene.frame.isNull());
    CHECK(!scene.window.isNull());
    CHECK(own.parentWidget() != nullptr && own.parentWidget() == scene.window.data());
  }
  runEvents(20);
  CHECK(scene.window.isNull());
  CHECK(scene.frame.isNull());
}

void nestedTests() {
  mitcad::saveSortMenus(false);
  const Scene scene;
  bool inner = false;
  {
    QMenu outer(scene.window);
    outer.addAction(QStringLiteral("Outer"));
    inMenu([&] {
      {
        QMenu menu(scene.window);
        menu.addAction(QStringLiteral("Inner"));
        inMenu([&] { scene.close(); });
        CHECK(mitcad::execMenu(&menu, QPoint(60, 60)) == nullptr);
      }
      inner = true;
      // The outer menu's caller still runs.
      runEvents(20);
      CHECK(!scene.window.isNull());
      CHECK(!scene.frame.isNull());
    });
    CHECK(mitcad::execMenu(&outer, QPoint(40, 40)) == nullptr);
    CHECK(inner);
    CHECK(!scene.window.isNull());
  }
  runEvents(20);
  CHECK(scene.window.isNull());
  CHECK(scene.frame.isNull());
}

} // namespace

int menuWindowCloseTests() {
  const bool kept = mitcad::sortMenus();
  closedTests(false);
  closedTests(true);
  nestedTests();
  mitcad::saveSortMenus(kept);
  return failures;
}
MITCAD_UNIT_TEST(menuWindowCloseTests);
