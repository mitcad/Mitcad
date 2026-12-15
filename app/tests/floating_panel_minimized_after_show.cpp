// SPDX-License-Identifier: MIT
// A floated panel the system minimizes right after MitCad shows it
// (mitcad#4889, GitHub mitcad/Mitcad#1668; framework/FloatingPanelWindow.hpp).
// GNOME on XWayland minimized the floated Browser 66 ms after a design was
// opened again from the Start page, with no input, and it stayed away. Now:
//   - a panel minimized by the system right after a show by MitCad (the
//     Start page left) is on the screen again, at its place, owned by the
//     main window, its entry on; the other panels are untouched;
//   - once per show: minimized again before MitCad shows it again, it stays
//     minimized (no fight with the window manager);
//   - the main window restored from minimized brings back a panel the
//     system minimized on its own, and those minimized with it;
//   - a panel minimized with the main window is not shown while the main
//     window is minimized;
//   - a panel the user closed stays closed through all of it.
// Qt Widgets on the offscreen platform; the system's minimizing is the
// window state Qt then has.
#include "UnitTests.hpp"
#include "framework/FloatingPanelWindow.hpp"

#include <cstdio>
#include <cstdlib>

#include <QAction>
#include <QCoreApplication>
#include <QDockWidget>
#include <QLabel>
#include <QMainWindow>
#include <QRect>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "floating_panel_minimized_after_show.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::FloatingPanelWindow;

// The posted work done: the panel's change after a Show or a minimize comes
// in the event loop.
void settle() {
  for (int i = 0; i < 6; ++i) {
    QCoreApplication::processEvents();
  }
}

bool nearlyAt(const QRect& a, const QRect& b) {
  return a.size() == b.size() && std::abs(a.x() - b.x()) <= 2 && std::abs(a.y() - b.y()) <= 2;
}

// As the window manager minimizes a window: Qt's window state. Called
// once a show has settled (the platform's events of the show
// processed): the system minimizes a window it has been given, not one a
// show is still under way for (66 ms after the show in the report).
void minimizeBySystem(QWidget* widget) {
  widget->setWindowState(widget->windowState() | Qt::WindowMinimized);
  settle();
}

void restoreBySystem(QWidget* widget) {
  widget->setWindowState(widget->windowState() & ~Qt::WindowMinimized);
  settle();
}

// On the screen and its entry on: the window and the menu agree.
bool shownAndOn(const QDockWidget* dock) {
  return dock->isVisible() && !dock->isHidden() && !dock->isMinimized() && dock->toggleViewAction()->isChecked() &&
         !FloatingPanelWindow::hiddenBySystem(dock);
}

QDockWidget* floatedPanel(QMainWindow& window, const QString& name, const QRect& place) {
  auto* dock = new QDockWidget(name, &window);
  dock->setObjectName(name);
  dock->setWidget(new QLabel(QStringLiteral("rows")));
  window.addDockWidget(Qt::LeftDockWidgetArea, dock);
  FloatingPanelWindow::install(dock);
  dock->setFloating(true);
  settle();
  dock->setGeometry(place);
  settle();
  return dock;
}

void minimizedAfterShowTests() {
  // The default: a minimize within a second of MitCad's show is undone.
  const int afterShow = FloatingPanelWindow::setMinimizedAfterShowWindow(1000);
  QMainWindow window;
  window.resize(900, 600);
  window.setCentralWidget(new QLabel(QStringLiteral("view")));
  window.show();
  settle();
  QDockWidget* browser = floatedPanel(window, QStringLiteral("browserDock"), QRect(140, 160, 320, 420));
  QDockWidget* command = floatedPanel(window, QStringLiteral("commandDock"), QRect(520, 160, 300, 420));
  const QRect browserPlace = browser->geometry();
  const QRect commandPlace = command->geometry();
  CHECK(FloatingPanelWindow::isSystemWindow(browser));
  CHECK(FloatingPanelWindow::isSystemWindow(command));
  CHECK(shownAndOn(browser));
  CHECK(shownAndOn(command));

  // The Start page hides the panels; the design opened again shows them,
  // and the system minimizes the Browser at once: on the screen again, at
  // its place, owned by the main window, its entry on. The Command panel
  // is as it was.
  browser->hide();
  command->hide();
  settle();
  browser->show();
  command->show();
  settle();
  minimizeBySystem(browser);
  settle();
  CHECK(shownAndOn(browser));
  CHECK(nearlyAt(browser->geometry(), browserPlace));
  CHECK(FloatingPanelWindow::isOwnedByMainWindow(browser));
  CHECK(shownAndOn(command));
  CHECK(nearlyAt(command->geometry(), commandPlace));

  // Once per show: minimized again before MitCad shows it again, it stays
  // minimized; its entry is off.
  minimizeBySystem(browser);
  settle();
  CHECK(FloatingPanelWindow::hiddenBySystem(browser));
  CHECK(!browser->toggleViewAction()->isChecked());

  // The main window minimized and restored: the Browser the system
  // minimized on its own comes back with it, at its place; the Command
  // panel stays shown.
  minimizeBySystem(&window);
  CHECK(FloatingPanelWindow::hiddenBySystem(browser));
  restoreBySystem(&window);
  CHECK(shownAndOn(browser));
  CHECK(nearlyAt(browser->geometry(), browserPlace));
  CHECK(FloatingPanelWindow::isOwnedByMainWindow(browser));
  CHECK(shownAndOn(command));

  // Shown by MitCad, then the main window minimized and its panels with
  // it, within the moment after the show: not shown while the main window
  // is minimized; all back when it is restored.
  browser->hide();
  command->hide();
  settle();
  browser->show();
  command->show();
  settle();
  minimizeBySystem(&window);
  minimizeBySystem(browser);
  minimizeBySystem(command);
  settle();
  CHECK(FloatingPanelWindow::hiddenBySystem(browser));
  CHECK(FloatingPanelWindow::hiddenBySystem(command));
  restoreBySystem(&window);
  CHECK(shownAndOn(browser));
  CHECK(shownAndOn(command));
  CHECK(nearlyAt(browser->geometry(), browserPlace));
  CHECK(nearlyAt(command->geometry(), commandPlace));

  // A panel the user closed (its entry off) stays closed through a show of
  // the others, the main window minimized and restored.
  command->toggleViewAction()->trigger();
  settle();
  CHECK(command->isHidden());
  browser->hide();
  settle();
  browser->show();
  settle();
  minimizeBySystem(browser);
  settle();
  CHECK(shownAndOn(browser));
  minimizeBySystem(&window);
  restoreBySystem(&window);
  CHECK(command->isHidden());
  CHECK(!command->toggleViewAction()->isChecked());
  CHECK(!FloatingPanelWindow::hiddenBySystem(command));
  CHECK(shownAndOn(browser));

  // A minimize a while after the show (none here) is left to the user's
  // entry, as before (mitcad#4555).
  FloatingPanelWindow::setMinimizedAfterShowWindow(0);
  browser->hide();
  settle();
  browser->show();
  settle();
  minimizeBySystem(browser);
  settle();
  CHECK(FloatingPanelWindow::hiddenBySystem(browser));
  CHECK(!browser->toggleViewAction()->isChecked());
  browser->toggleViewAction()->trigger();
  settle();
  CHECK(shownAndOn(browser));
  CHECK(nearlyAt(browser->geometry(), browserPlace));

  // Repeated closes and reopens: shown each time.
  FloatingPanelWindow::setMinimizedAfterShowWindow(1000);
  for (int round = 0; round < 5; ++round) {
    browser->hide();
    settle();
    browser->show();
    settle();
    minimizeBySystem(browser);
    settle();
    CHECK(shownAndOn(browser));
    CHECK(nearlyAt(browser->geometry(), browserPlace));
  }
  FloatingPanelWindow::setMinimizedAfterShowWindow(afterShow);
}

} // namespace

int floatingPanelMinimizedAfterShowTests() {
  minimizedAfterShowTests();
  return failures;
}
MITCAD_UNIT_TEST(floatingPanelMinimizedAfterShowTests);
