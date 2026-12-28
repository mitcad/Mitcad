// SPDX-License-Identifier: MIT
// A kept arrangement with a floating panel that is a window of the system's
// own (mitcad#4334, GitHub mitcad/Mitcad#1495; framework/DockState.hpp
// restoreDockState, framework/FloatingPanelWindow.hpp prepare): the panel,
// kept with its title bar at the top of its screen's available area, is
// shown once, as the system's window and never as Qt's tool window first,
// at its kept place: after the Start page hid it (a new design), while it is
// shown (Apply on the Preferences page) and while it is docked (a new
// window). Its screen gone it goes back into its dock ("screen gone"); its
// frame off its connected screen too ("off its screen at ..."). A panel
// hidden as MitCad ends is kept at the place it was last shown at, wherever
// the system moved its hidden window (mitcad#6947). Qt Widgets on the
// offscreen platform.
#include "UnitTests.hpp"
#include "framework/DockState.hpp"
#include "framework/FloatingPanelWindow.hpp"

#include <cstdio>
#include <cstdlib>

#include <QCoreApplication>
#include <QDockWidget>
#include <QEvent>
#include <QLabel>
#include <QMainWindow>
#include <QObject>
#include <QRect>
#include <QScreen>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "floating_panel_restore.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::DockRestore;
using mitcad::FloatingPanelWindow;
using mitcad::KeptDockState;

// The posted work done: FloatingPanelWindow's change after a Show comes in
// the event loop.
void settle() {
  for (int i = 0; i < 6; ++i) {
    QCoreApplication::processEvents();
  }
}

bool nearlyAt(const QRect& a, const QRect& b) {
  return a.size() == b.size() && std::abs(a.x() - b.x()) <= 2 && std::abs(a.y() - b.y()) <= 2;
}

// The dock's shows and hides on the screen (not those Qt makes while the
// native window is kept out of sight), and the shows of it as anything but
// the system's window.
class ScreenShows final : public QObject {
public:
  explicit ScreenShows(QDockWidget* dock) : m_dock(dock) { dock->installEventFilter(this); }

  void reset() {
    shows = 0;
    hides = 0;
    toolShows = 0;
  }

  int shows = 0;
  int hides = 0;
  int toolShows = 0;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_dock && !event->spontaneous()) {
      if (event->type() == QEvent::Show && !m_dock->testAttribute(Qt::WA_DontShowOnScreen)) {
        ++shows;
        m_onScreen = true;
        if (!FloatingPanelWindow::isSystemWindow(m_dock)) {
          ++toolShows;
        }
      } else if (event->type() == QEvent::Hide && m_onScreen) {
        ++hides;
        m_onScreen = false;
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QDockWidget* m_dock;
  bool m_onScreen = false;
};

void restoreTests() {
  QMainWindow window;
  window.resize(700, 500);
  window.setCentralWidget(new QLabel(QStringLiteral("view")));
  auto* browser = new QDockWidget(QStringLiteral("Browser"), &window);
  browser->setObjectName(QStringLiteral("browserDock"));
  browser->setWidget(new QLabel(QStringLiteral("rows")));
  // A title row of its own, as the panels have: Qt floats such a dock as a
  // frameless tool window.
  browser->setTitleBarWidget(new QLabel(QStringLiteral("Browser")));
  window.addDockWidget(Qt::LeftDockWidgetArea, browser);
  auto* timeline = new QDockWidget(QStringLiteral("Timeline"), &window);
  timeline->setObjectName(QStringLiteral("timelineDock"));
  timeline->setWidget(new QLabel(QStringLiteral("steps")));
  window.addDockWidget(Qt::BottomDockWidgetArea, timeline);
  FloatingPanelWindow::install(browser);
  window.show();
  settle();

  // Floated, a system window, its title bar at the top of the screen's
  // available area (below a top bar where the screen has one).
  browser->setFloating(true);
  settle();
  CHECK(FloatingPanelWindow::isSystemWindow(browser));
  const QScreen* screen = browser->screen();
  CHECK(screen != nullptr);
  if (screen == nullptr) {
    return;
  }
  const QRect area = screen->availableGeometry();
  const QRect place(area.x() + 40, area.y() + 30, 300, 360);
  browser->setGeometry(place);
  settle();
  KeptDockState kept = mitcad::dockStateOf(window, {}, {});
  CHECK(kept.valid());
  CHECK(kept.floating.contains(QStringLiteral("browserDock")));
  KeptDockState::Floating& floating = kept.floating[QStringLiteral("browserDock")];
  floating.frame = QRect(area.x() + 40, area.y(), 300, 390);
  floating.geometry = place;
  floating.screen = screen->name();

  ScreenShows counted(browser);

  // A new design after the Start page hid it: shown once, as the system's
  // window, at its place.
  browser->hide();
  settle();
  counted.reset();
  DockRestore result = mitcad::restoreDockState(window, kept, {}, {}, true);
  settle();
  CHECK(result.restored);
  CHECK(result.docked.isEmpty());
  CHECK(browser->isFloating());
  CHECK(browser->isVisible());
  CHECK(FloatingPanelWindow::isSystemWindow(browser));
  CHECK(!browser->testAttribute(Qt::WA_DontShowOnScreen));
  CHECK(counted.shows == 1);
  CHECK(counted.toolShows == 0);
  CHECK(counted.hides == 0);
  CHECK(nearlyAt(browser->geometry(), place));
  CHECK(!timeline->isFloating());
  CHECK(timeline->isVisible());

  // Applied again while it is shown: hidden and shown once, never as a tool
  // window, at the same place.
  counted.reset();
  result = mitcad::restoreDockState(window, kept, {}, {}, true);
  settle();
  CHECK(result.restored);
  CHECK(browser->isVisible());
  CHECK(FloatingPanelWindow::isSystemWindow(browser));
  CHECK(counted.shows == 1);
  CHECK(counted.toolShows == 0);
  CHECK(counted.hides == 1);
  CHECK(nearlyAt(browser->geometry(), place));

  // Its screen gone: back into its dock, shown there.
  KeptDockState gone = kept;
  gone.floating[QStringLiteral("browserDock")].screen = QStringLiteral("gone-monitor");
  result = mitcad::restoreDockState(window, gone, {}, {}, true);
  settle();
  CHECK(result.restored);
  CHECK(!browser->isFloating());
  CHECK(browser->isVisible());
  CHECK(!browser->testAttribute(Qt::WA_DontShowOnScreen));
  CHECK(result.docked == QStringList{QStringLiteral("browserDock docked: screen gone")});

  // A new window, the panel docked: floated by the arrangement and shown
  // once, as the system's window, at its place.
  counted.reset();
  result = mitcad::restoreDockState(window, kept, {}, {}, true);
  settle();
  CHECK(result.restored);
  CHECK(browser->isFloating());
  CHECK(browser->isVisible());
  CHECK(FloatingPanelWindow::isSystemWindow(browser));
  CHECK(counted.toolShows == 0);
  CHECK(counted.shows == 1);
  CHECK(nearlyAt(browser->geometry(), place));

  // Its frame past the bottom of its screen, which is connected: docked, and
  // the log says why.
  KeptDockState off = kept;
  KeptDockState::Floating& below = off.floating[QStringLiteral("browserDock")];
  below.frame = QRect(area.x() + 40, area.y() + area.height() - 100, 300, 390);
  below.geometry = below.frame.adjusted(0, 30, 0, 0);
  result = mitcad::restoreDockState(window, off, {}, {}, true);
  settle();
  CHECK(!browser->isFloating());
  CHECK(browser->isVisible());
  CHECK(result.docked.size() == 1);
  CHECK(result.docked.value(0).startsWith(QStringLiteral("browserDock docked: off its screen at ")));
}

// A floating panel hidden by the Start page as MitCad ends (mitcad#6947,
// GitHub mitcad/Mitcad#1972: an update installed from that page): the window
// manager took its title bar off and moved the hidden window up to its
// frame's corner. The arrangement kept has the place it was last shown at,
// and the next start floats it there.
void hiddenPlaceTests() {
  QMainWindow window;
  window.resize(700, 500);
  window.setCentralWidget(new QLabel(QStringLiteral("view")));
  auto* browser = new QDockWidget(QStringLiteral("Browser"), &window);
  browser->setObjectName(QStringLiteral("browserDock"));
  browser->setWidget(new QLabel(QStringLiteral("rows")));
  browser->setTitleBarWidget(new QLabel(QStringLiteral("Browser")));
  window.addDockWidget(Qt::LeftDockWidgetArea, browser);
  // A panel of Qt's own kind, as the Chat panel and the Favorite parameters.
  auto* chat = new QDockWidget(QStringLiteral("Chat"), &window);
  chat->setObjectName(QStringLiteral("chatDock"));
  chat->setWidget(new QLabel(QStringLiteral("lines")));
  window.addDockWidget(Qt::RightDockWidgetArea, chat);
  FloatingPanelWindow::install(browser);
  for (QDockWidget* dock : {browser, chat}) {
    mitcad::rememberPlaceWhileHidden(dock);
    mitcad::rememberPlaceWhileHidden(dock); // once per dock
    CHECK(dock->findChildren<QObject*>(QStringLiteral("hiddenDockPlace"), Qt::FindDirectChildrenOnly).size() == 1);
  }
  window.show();
  settle();
  browser->setFloating(true);
  chat->setFloating(true);
  settle();
  const QScreen* screen = browser->screen();
  CHECK(screen != nullptr);
  if (screen == nullptr) {
    return;
  }
  // The Browser's frame at the available area's top.
  const QRect area = screen->availableGeometry();
  browser->resize(300, 360);
  browser->move(area.topLeft() + QPoint(40, 0));
  chat->resize(200, 200);
  chat->move(area.topLeft() + QPoint(400, 20));
  settle();
  const QStringList both{QStringLiteral("browserDock"), QStringLiteral("chatDock")};
  const KeptDockState shown = mitcad::dockStateOf(window, {}, {});
  CHECK(shown.floating.size() == 2);
  const QString shownText = mitcad::dockArrangementDescription(window, both);

  // Hidden by the page, then moved by the system: the place last shown at is
  // kept, in the arrangement and in the log.
  const auto hideAndMove = [&] {
    for (QDockWidget* dock : {browser, chat}) {
      dock->hide();
    }
    settle();
    browser->move(browser->pos() - QPoint(0, 37));
    chat->move(0, 0);
    settle();
  };
  const auto same = [](const KeptDockState& a, const KeptDockState& b, const QString& name) {
    return a.floating[name].frame == b.floating[name].frame && a.floating[name].geometry == b.floating[name].geometry &&
           a.floating[name].screen == b.floating[name].screen;
  };
  hideAndMove();
  CHECK(browser->geometry() != shown.floating[both.at(0)].geometry);
  const KeptDockState kept = mitcad::dockStateOf(window, {}, both);
  CHECK(kept.shown == both);
  for (const QString& name : both) {
    CHECK(same(kept, shown, name));
  }
  CHECK(mitcad::dockArrangementDescription(window, both).remove(QStringLiteral(" hidden")) == shownText);

  // The page left: back at that place.
  for (QDockWidget* dock : {browser, chat}) {
    mitcad::placeWhereLastShown(dock);
    dock->show();
  }
  settle();
  CHECK(nearlyAt(browser->geometry(), shown.floating[both.at(0)].geometry));
  CHECK(nearlyAt(chat->geometry(), shown.floating[both.at(1)].geometry));

  // The next start: both float there, none docked.
  hideAndMove();
  DockRestore result = mitcad::restoreDockState(window, kept, {}, {}, true);
  settle();
  CHECK(result.restored);
  CHECK(result.docked.isEmpty());
  CHECK(browser->isFloating() && browser->isVisible());
  CHECK(chat->isFloating() && chat->isVisible());
  CHECK(nearlyAt(browser->geometry(), shown.floating[both.at(0)].geometry));
  CHECK(nearlyAt(chat->geometry(), shown.floating[both.at(1)].geometry));

  // Moved while shown, then hidden: the new place, not the one before.
  browser->move(area.topLeft() + QPoint(60, 30));
  settle();
  const KeptDockState moved = mitcad::dockStateOf(window, {}, {});
  CHECK(moved.floating[both.at(0)].geometry != shown.floating[both.at(0)].geometry);
  hideAndMove();
  CHECK(same(mitcad::dockStateOf(window, {}, both), moved, both.at(0)));

  // Docked while hidden: nothing floats any more.
  browser->setFloating(false);
  settle();
  CHECK(!mitcad::dockStateOf(window, {}, both).floating.contains(both.at(0)));
}

} // namespace

int floatingPanelRestoreTests() {
  restoreTests();
  hiddenPlaceTests();
  return failures;
}
MITCAD_UNIT_TEST(floatingPanelRestoreTests);
