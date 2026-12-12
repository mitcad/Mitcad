// SPDX-License-Identifier: MIT
// A kept arrangement with a floating panel that is a window of the system's
// own (mitcad#4334, GitHub mitcad/Mitcad#1495; framework/DockState.hpp
// restoreDockState, framework/FloatingPanelWindow.hpp prepare): the panel,
// kept with its title bar at the top of its screen's available area, is
// shown once, as the system's window and never as Qt's tool window first,
// at its kept place: after the Start page hid it (a new design), while it is
// shown (Apply on the Preferences page) and while it is docked (a new
// window). Its screen gone it goes back into its dock ("screen gone"); its
// frame off its connected screen too ("off its screen at ..."). Qt Widgets
// on the offscreen platform.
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

} // namespace

int floatingPanelRestoreTests() {
  restoreTests();
  return failures;
}
MITCAD_UNIT_TEST(floatingPanelRestoreTests);
