// SPDX-License-Identifier: MIT
// A floated panel whose window the system minimized (mitcad#4555, GitHub
// mitcad/Mitcad#1587; framework/FloatingPanelWindow.hpp hiddenBySystem,
// showAgain). The window manager minimizing the window turns the panel's
// View › Panels entry off while the panel is not hidden; Qt's own entry
// turned on again only shows a hidden panel, so the panel stayed away until
// a restart. Now:
//   - the entry turned on brings the window back, at its place, owned by the
//     main window, the entry on;
//   - a panel hidden (the Start page, its design's tab) while minimized and
//     shown again is on the screen, not minimized, at its place;
//   - a panel the user hid stays hidden until its entry is turned on, and
//     the entry and the window agree through repeated hides and shows.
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
    std::fprintf(stderr, "floating_panel_system_hidden.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::FloatingPanelWindow;

// The posted work done: the panel's change after a Show comes in the event
// loop.
void settle() {
  for (int i = 0; i < 6; ++i) {
    QCoreApplication::processEvents();
  }
}

bool nearlyAt(const QRect& a, const QRect& b) {
  return a.size() == b.size() && std::abs(a.x() - b.x()) <= 2 && std::abs(a.y() - b.y()) <= 2;
}

// As the window manager minimizes the panel's window: Qt's window state,
// which sends the dock a Hide without hiding it.
void minimizeBySystem(QDockWidget* dock) {
  dock->setWindowState(dock->windowState() | Qt::WindowMinimized);
  settle();
}

// On the screen and its entry on: the window and the menu agree.
bool shownAndOn(const QDockWidget* dock) {
  return dock->isVisible() && !dock->isHidden() && !dock->isMinimized() && dock->toggleViewAction()->isChecked() &&
         !FloatingPanelWindow::hiddenBySystem(dock);
}

void systemHiddenTests() {
  // The system's minimizing here comes a while after MitCad's show; one
  // right after a show is undone (floating_panel_minimized_after_show.cpp,
  // mitcad#4889).
  const int afterShow = FloatingPanelWindow::setMinimizedAfterShowWindow(0);
  QMainWindow window;
  window.resize(900, 600);
  window.setCentralWidget(new QLabel(QStringLiteral("view")));
  auto* dock = new QDockWidget(QStringLiteral("Browser"), &window);
  dock->setObjectName(QStringLiteral("browserDock"));
  dock->setWidget(new QLabel(QStringLiteral("rows")));
  window.addDockWidget(Qt::LeftDockWidgetArea, dock);
  FloatingPanelWindow::install(dock);
  QAction* entry = dock->toggleViewAction();
  window.show();
  settle();

  // Docked: nothing for showAgain.
  CHECK(!FloatingPanelWindow::hiddenBySystem(dock));
  CHECK(!FloatingPanelWindow::showAgain(dock));
  CHECK(!FloatingPanelWindow::hiddenBySystem(nullptr));
  CHECK(!FloatingPanelWindow::showAgain(nullptr));

  dock->setFloating(true);
  settle();
  dock->setGeometry(QRect(140, 160, 320, 420));
  settle();
  const QRect place = dock->geometry();
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(shownAndOn(dock));
  // Shown: nothing for showAgain either.
  CHECK(!FloatingPanelWindow::showAgain(dock));

  // The system minimizes it: its entry off, the panel not hidden, which
  // Qt's entry turned on would leave as it is.
  minimizeBySystem(dock);
  CHECK(dock->isMinimized());
  CHECK(!dock->isHidden());
  CHECK(!entry->isChecked());
  CHECK(FloatingPanelWindow::hiddenBySystem(dock));

  // View › Panels › Browser turned on: back on the screen, at its place,
  // owned by the main window, its entry on.
  entry->trigger();
  settle();
  CHECK(shownAndOn(dock));
  CHECK(nearlyAt(dock->geometry(), place));
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(FloatingPanelWindow::isOwnedByMainWindow(dock));

  // Minimized again, then hidden by the Start page (it was not hidden, so
  // the page shows it again) and shown as the design opens again: on the
  // screen, at its place, not minimized again.
  minimizeBySystem(dock);
  CHECK(FloatingPanelWindow::hiddenBySystem(dock));
  dock->hide();
  settle();
  CHECK(dock->isHidden());
  CHECK(!FloatingPanelWindow::hiddenBySystem(dock));
  dock->show();
  settle();
  CHECK(shownAndOn(dock));
  CHECK(nearlyAt(dock->geometry(), place));
  CHECK(FloatingPanelWindow::isOwnedByMainWindow(dock));

  // Hidden by the user (its entry off): stays hidden through a hide and
  // show of the others, until the entry is on again; then shown.
  entry->trigger();
  settle();
  CHECK(dock->isHidden());
  CHECK(!entry->isChecked());
  CHECK(!FloatingPanelWindow::hiddenBySystem(dock));
  CHECK(!FloatingPanelWindow::showAgain(dock));
  CHECK(dock->isHidden());
  entry->trigger();
  settle();
  CHECK(shownAndOn(dock));

  // Repeated: the entry and the window agree each time.
  for (int round = 0; round < 3; ++round) {
    minimizeBySystem(dock);
    CHECK(!entry->isChecked());
    CHECK(!dock->isVisible() || dock->isMinimized());
    entry->trigger();
    settle();
    CHECK(shownAndOn(dock));
    entry->trigger();
    settle();
    CHECK(dock->isHidden());
    CHECK(!entry->isChecked());
    entry->trigger();
    settle();
    CHECK(shownAndOn(dock));
    CHECK(nearlyAt(dock->geometry(), place));
  }

  // Docked again: Qt's, nothing of the system's to undo.
  dock->setFloating(false);
  settle();
  CHECK(!FloatingPanelWindow::hiddenBySystem(dock));
  CHECK(!FloatingPanelWindow::showAgain(dock));
  FloatingPanelWindow::setMinimizedAfterShowWindow(afterShow);
}

} // namespace

int floatingPanelSystemHiddenTests() {
  systemHiddenTests();
  return failures;
}
MITCAD_UNIT_TEST(floatingPanelSystemHiddenTests);
