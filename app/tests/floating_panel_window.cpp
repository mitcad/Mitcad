// SPDX-License-Identifier: MIT
// The Docked layout's floating Browser and Command panels as windows the
// system can tile and resize (mitcad#3259, GitHub mitcad/Mitcad#999,
// framework/FloatingPanelWindow): a floated dock becomes a normal window
// with the system's title bar, maximizable, closable as its features say,
// at the place it had; not while Qt drags it out of its dock; docked again
// it is Qt's. While its window is active it carries the main window's
// window shortcuts (those of its tool bar and its menu bar's menus, not a
// context menu's nor a widget's own), each once, given back when it docks.
// After each way it floats (its Float button, the drop after a drag, shown
// again, a restored arrangement, one restored before the main window has a
// native window) its window is owned by the main window's: no task bar
// entry of its own (mitcad#4326, GitHub mitcad/Mitcad#1488).
#include "UnitTests.hpp"
#include "framework/FloatingPanelWindow.hpp"

#include <cstdio>
#include <cstdlib>

#include <QAction>
#include <QByteArray>
#include <QCoreApplication>
#include <QDockWidget>
#include <QEvent>
#include <QGuiApplication>
#include <QKeySequence>
#include <QLabel>
#include <QList>
#include <QMainWindow>
#include <QMenu>
#include <QMenuBar>
#include <QRect>
#include <QToolBar>
#include <QWindow>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "floating_panel_window.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::FloatingPanelWindow;

// The posted work done: the panel's change comes after Qt's own, and its
// Show schedules once more.
void settle() {
  for (int i = 0; i < 6; ++i) {
    QCoreApplication::processEvents();
  }
}

void activate(QDockWidget* dock) {
  QEvent event(QEvent::WindowActivate);
  QCoreApplication::sendEvent(dock, &event);
}

bool nearlyAt(const QRect& a, const QRect& b) {
  return a.size() == b.size() && std::abs(a.x() - b.x()) <= 2 && std::abs(a.y() - b.y()) <= 2;
}

// The panel's window has the main window's window as its transient parent:
// owned by it, no task bar entry of its own (mitcad#4326).
bool ownedBy(const QDockWidget* dock, const QMainWindow* window) {
  return dock->windowHandle() != nullptr && window->windowHandle() != nullptr &&
         dock->windowHandle()->transientParent() == window->windowHandle() &&
         FloatingPanelWindow::isOwnedByMainWindow(dock);
}

void flagsTests() {
  const Qt::WindowFlags closable = FloatingPanelWindow::windowFlags(true);
  CHECK((closable & Qt::WindowType_Mask).toInt() == Qt::Window);
  CHECK(closable.testFlag(Qt::WindowTitleHint));
  CHECK(closable.testFlag(Qt::WindowMaximizeButtonHint));
  CHECK(closable.testFlag(Qt::WindowCloseButtonHint));
  CHECK(!closable.testFlag(Qt::WindowMinimizeButtonHint));
  CHECK(!closable.testFlag(Qt::FramelessWindowHint));
  CHECK(!closable.testFlag(Qt::X11BypassWindowManagerHint));
  const Qt::WindowFlags fixed = FloatingPanelWindow::windowFlags(false);
  CHECK((fixed & Qt::WindowType_Mask).toInt() == Qt::Window);
  CHECK(!fixed.testFlag(Qt::WindowCloseButtonHint));
  CHECK(fixed.testFlag(Qt::WindowMaximizeButtonHint));
}

void windowTests() {
  QMainWindow window;
  window.resize(900, 600);
  window.setCentralWidget(new QLabel(QStringLiteral("view")));
  QToolBar* bar = window.addToolBar(QStringLiteral("Tools"));
  QAction* save = bar->addAction(QStringLiteral("Save"));
  save->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_S));
  QAction* plain = bar->addAction(QStringLiteral("Plain"));
  QAction* local = bar->addAction(QStringLiteral("Local"));
  local->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_K));
  local->setShortcutContext(Qt::WidgetShortcut);
  QMenu* file = window.menuBar()->addMenu(QStringLiteral("File"));
  QAction* open = file->addAction(QStringLiteral("Open"));
  open->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_O));
  QMenu* recent = file->addMenu(QStringLiteral("Recent"));
  QAction* last = recent->addAction(QStringLiteral("Last"));
  last->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_L));
  // A context menu, no menu of the bar: its shortcuts are not the window's.
  auto* context = new QMenu(&window);
  QAction* copy = context->addAction(QStringLiteral("Copy"));
  copy->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_C));
  auto* dock = new QDockWidget(QStringLiteral("Browser"), &window);
  dock->setObjectName(QStringLiteral("browserDock"));
  auto* rows = new QLabel(QStringLiteral("rows"));
  dock->setWidget(rows);
  auto* rename = new QAction(QStringLiteral("Rename"), rows);
  rename->setShortcut(QKeySequence(Qt::Key_F2));
  rows->addAction(rename);
  window.addDockWidget(Qt::LeftDockWidgetArea, dock);
  FloatingPanelWindow::install(dock);
  FloatingPanelWindow::install(dock);
  CHECK(dock->findChildren<QObject*>(QStringLiteral("floatingPanelWindow"), Qt::FindDirectChildrenOnly).size() == 1);
  window.show();
  settle();

  // Docked: Qt's, inside the window; its own shortcut is the window's.
  CHECK(!dock->isWindow());
  CHECK(!FloatingPanelWindow::isSystemWindow(dock));
  const QList<QAction*> docked = FloatingPanelWindow::windowShortcuts(&window);
  CHECK(docked.contains(save));
  CHECK(docked.contains(open));
  CHECK(docked.contains(last));
  CHECK(docked.contains(rename));
  CHECK(!docked.contains(copy));
  CHECK(!docked.contains(plain));
  CHECK(!docked.contains(local));
  CHECK(docked.count(save) == 1);

  // Floated (its Float button): a system window, shown, at Qt's place.
  dock->setFloating(true);
  settle();
  CHECK(dock->isFloating());
  CHECK(dock->isVisible());
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(dock->windowFlags() == FloatingPanelWindow::windowFlags(true));
  CHECK(ownedBy(dock, &window));
  // The offscreen platform has no native window properties: nothing read
  // (mitcad#4368; the UI tests read them on X11 and Windows).
  if (QGuiApplication::platformName() == QStringLiteral("offscreen")) {
    CHECK(!FloatingPanelWindow::systemOwnershipReadable());
    const FloatingPanelWindow::SystemOwnership held = FloatingPanelWindow::systemOwnership(dock);
    CHECK(!held.readable);
    CHECK(!held.owned);
    CHECK(!held.detail.isEmpty());
  }
  CHECK(!FloatingPanelWindow::systemOwnership(nullptr).readable);
  // Its own shortcut is its window's now, not the main window's.
  CHECK(!FloatingPanelWindow::windowShortcuts(&window).contains(rename));

  // Active: the main window's shortcuts lent to it, each once, also when
  // activated again.
  activate(dock);
  activate(dock);
  QList<QAction*> lent = dock->actions();
  CHECK(lent.count(save) == 1);
  CHECK(lent.count(open) == 1);
  CHECK(lent.count(last) == 1);
  CHECK(!lent.contains(copy));
  CHECK(!lent.contains(local));
  CHECK(!lent.contains(rename));

  // Docked again: Qt's, the shortcuts given back.
  dock->setFloating(false);
  settle();
  CHECK(!dock->isWindow());
  CHECK(!FloatingPanelWindow::isSystemWindow(dock));
  lent = dock->actions();
  CHECK(!lent.contains(save));
  CHECK(!lent.contains(open));
  CHECK(!lent.contains(last));

  // Dragged out of its dock: Qt's drag window until the drop, then a
  // system window where it was dropped.
  dock->setWindowFlags(Qt::Tool | Qt::FramelessWindowHint | Qt::X11BypassWindowManagerHint);
  dock->setGeometry(QRect(300, 200, 320, 400));
  dock->show();
  settle();
  CHECK(dock->isFloating());
  CHECK(!FloatingPanelWindow::isSystemWindow(dock));
  dock->setWindowFlags(Qt::Tool | Qt::FramelessWindowHint);
  dock->show();
  settle();
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(dock->isVisible());
  CHECK(nearlyAt(dock->geometry(), QRect(300, 200, 320, 400)));
  CHECK(ownedBy(dock, &window));

  // Closed while floating (its Close button, the system's close button),
  // shown again (View › Panels): still a system window, still owned.
  dock->close();
  settle();
  CHECK(dock->isHidden());
  dock->show();
  settle();
  CHECK(dock->isVisible());
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(ownedBy(dock, &window));

  // A restored arrangement that floats it: owned again.
  const QByteArray floating = window.saveState();
  dock->setFloating(false);
  settle();
  CHECK(!dock->isWindow());
  CHECK(window.restoreState(floating));
  settle();
  CHECK(dock->isFloating());
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(ownedBy(dock, &window));

  // Without its close button (not closable): no system close button.
  dock->setFloating(false);
  settle();
  dock->setFeatures(QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
  dock->setFloating(true);
  settle();
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(dock->windowFlags() == FloatingPanelWindow::windowFlags(false));
  CHECK(ownedBy(dock, &window));
}

// A panel restored floating before the main window is shown (and has no
// native window): no system window of its own until the main window has
// one; then a system window owned by it (mitcad#4326).
void restoredBeforeShownTests() {
  QByteArray state;
  {
    QMainWindow first;
    first.resize(900, 600);
    first.setCentralWidget(new QLabel(QStringLiteral("view")));
    auto* dock = new QDockWidget(QStringLiteral("Timeline"), &first);
    dock->setObjectName(QStringLiteral("timelineDock"));
    dock->setWidget(new QLabel(QStringLiteral("rows")));
    first.addDockWidget(Qt::BottomDockWidgetArea, dock);
    first.show();
    settle();
    dock->setFloating(true);
    settle();
    state = first.saveState();
  }
  settle();

  QMainWindow window;
  window.resize(900, 600);
  window.setCentralWidget(new QLabel(QStringLiteral("view")));
  auto* dock = new QDockWidget(QStringLiteral("Timeline"), &window);
  dock->setObjectName(QStringLiteral("timelineDock"));
  dock->setWidget(new QLabel(QStringLiteral("rows")));
  window.addDockWidget(Qt::BottomDockWidgetArea, dock);
  FloatingPanelWindow::install(dock);
  CHECK(window.restoreState(state));
  settle();
  CHECK(dock->isFloating());
  if (window.windowHandle() == nullptr) {
    // Qt's tool window (or not shown yet) while there is nothing to own it.
    CHECK(!FloatingPanelWindow::isSystemWindow(dock));
    CHECK(!FloatingPanelWindow::isOwnedByMainWindow(dock));
  }

  window.show();
  settle();
  settle();
  CHECK(dock->isFloating());
  CHECK(dock->isVisible());
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(ownedBy(dock, &window));
}

} // namespace

int floatingPanelWindowTests() {
  flagsTests();
  windowTests();
  restoredBeforeShownTests();
  return failures;
}
MITCAD_UNIT_TEST(floatingPanelWindowTests);
