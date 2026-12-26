// SPDX-License-Identifier: MIT
// The Docked panels' arrangement in Export Settings and Import Settings
// (mitcad#3258, GitHub mitcad/Mitcad#971, framework/DockLayoutTransfer.hpp):
// a customized window's known panels taken with their sides, places and
// visibility (a floating one at a side, a panel hidden by a page as shown,
// a tutorial's pane and unknown panels left out), kept with no screen or
// Qt state, read back with unknown panels and invalid values passed over,
// and given to another window: there each panel at its side in its place,
// shown or hidden, nothing floating, a panel that window has not and its
// own unnamed panels leaving it usable. Qt Widgets on the offscreen
// platform.
#include "UnitTests.hpp"
#include "framework/DockLayoutTransfer.hpp"

#include <cstdio>

#include <QApplication>
#include <QDockWidget>
#include <QHash>
#include <QLabel>
#include <QMainWindow>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "dock_layout_transfer.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString text(const char* value) { return QString::fromUtf8(value); }

QDockWidget* addDock(QMainWindow& window, const char* name, Qt::DockWidgetArea area) {
  auto* dock = new QDockWidget(text(name), &window);
  dock->setObjectName(text(name));
  dock->setWidget(new QLabel(text(name)));
  window.addDockWidget(area, dock);
  return dock;
}

QDockWidget* dockOf(const QMainWindow& window, const char* name) {
  return window.findChild<QDockWidget*>(text(name), Qt::FindDirectChildrenOnly);
}

QHash<QString, Qt::DockWidgetArea> areasOf(const QMainWindow& window) {
  QHash<QString, Qt::DockWidgetArea> areas;
  for (QDockWidget* dock : window.findChildren<QDockWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    areas.insert(dock->objectName(), window.dockWidgetArea(dock));
  }
  return areas;
}

void settle(QMainWindow& window) {
  window.resize(1200, 800);
  window.show();
  QApplication::processEvents();
  QApplication::processEvents();
}

void move(QMainWindow& window, QDockWidget* dock, Qt::DockWidgetArea area) {
  window.removeDockWidget(dock);
  window.addDockWidget(area, dock);
  dock->show();
}

void areaTextTests() {
  using namespace mitcad;
  CHECK(portableDockArea(text("left")) == Qt::LeftDockWidgetArea);
  CHECK(portableDockArea(text(" Right ")) == Qt::RightDockWidgetArea);
  CHECK(portableDockArea(text("top")) == Qt::TopDockWidgetArea);
  CHECK(portableDockArea(text("bottom")) == Qt::BottomDockWidgetArea);
  CHECK(portableDockArea(text("floating")) == Qt::NoDockWidgetArea);
  CHECK(portableDockArea(text("")) == Qt::NoDockWidgetArea);
  CHECK(portableDockAreaText(Qt::NoDockWidgetArea).isEmpty());
  // The panels a file may name: never a tutorial's pane or the Drawings
  // panel, which open at their own places.
  CHECK(portableDockNames().contains(text("browserDock")) && portableDockNames().contains(text("projectsDock")));
  CHECK(!portableDockNames().contains(text("tutorialDock")) && !portableDockNames().contains(text("drawingsDock")));
}

void roundTripTests(const QString& folder) {
  using namespace mitcad;
  // The source window as it was made: Browser, Command and Projects at the
  // left, Chat and a tutorial's pane at the right, Timeline at the bottom,
  // and a panel no MitCad knows.
  QMainWindow source;
  source.setCentralWidget(new QLabel(text("view")));
  QDockWidget* browser = addDock(source, "browserDock", Qt::LeftDockWidgetArea);
  QDockWidget* command = addDock(source, "commandDock", Qt::LeftDockWidgetArea);
  QDockWidget* projects = addDock(source, "projectsDock", Qt::LeftDockWidgetArea);
  addDock(source, "chatDock", Qt::RightDockWidgetArea);
  addDock(source, "tutorialDock", Qt::RightDockWidgetArea);
  QDockWidget* timeline = addDock(source, "timelineDock", Qt::BottomDockWidgetArea);
  addDock(source, "someoneElsesDock", Qt::LeftDockWidgetArea);
  const QHash<QString, Qt::DockWidgetArea> defaults = areasOf(source);
  settle(source);

  // Customized: the Browser moved under the Chat panel at the right, the
  // Timeline hidden, Projects floating on this computer's screen, Command
  // hidden by the Start page only.
  move(source, browser, Qt::RightDockWidgetArea);
  timeline->hide();
  projects->setFloating(true);
  projects->move(2500, 300);
  command->hide();
  QApplication::processEvents();
  QApplication::processEvents();

  const QStringList leftOut{text("tutorialDock")};
  const PortableDockLayout layout = portableDockLayoutOf(source, leftOut, {text("commandDock")}, defaults);
  const PortableDock* chatEntry = layout.find(text("chatDock"));
  const PortableDock* browserEntry = layout.find(text("browserDock"));
  const PortableDock* commandEntry = layout.find(text("commandDock"));
  const PortableDock* projectsEntry = layout.find(text("projectsDock"));
  const PortableDock* timelineEntry = layout.find(text("timelineDock"));
  CHECK(chatEntry != nullptr && browserEntry != nullptr && commandEntry != nullptr && projectsEntry != nullptr &&
        timelineEntry != nullptr);
  CHECK(layout.find(text("tutorialDock")) == nullptr);
  CHECK(layout.find(text("someoneElsesDock")) == nullptr);
  CHECK(layout.docks.size() == 5);
  if (chatEntry == nullptr || browserEntry == nullptr || commandEntry == nullptr || projectsEntry == nullptr ||
      timelineEntry == nullptr) {
    return;
  }
  // The right side: the Chat panel above the Browser.
  CHECK(chatEntry->area == Qt::RightDockWidgetArea && chatEntry->position == 0 && chatEntry->shown);
  CHECK(browserEntry->area == Qt::RightDockWidgetArea && browserEntry->position == 1 && browserEntry->shown);
  // Hidden by the Start page only: kept as shown.
  CHECK(commandEntry->area == Qt::LeftDockWidgetArea && commandEntry->shown);
  // Floating: carried as docked at its side, after the docked panels there.
  CHECK(projectsEntry->area == Qt::LeftDockWidgetArea && projectsEntry->shown);
  CHECK(projectsEntry->position > commandEntry->position);
  CHECK(timelineEntry->area == Qt::BottomDockWidgetArea && !timelineEntry->shown);

  // Kept: only sides, places and visibility, nothing of the screen.
  QSettings kept(folder + text("/kept.ini"), QSettings::IniFormat);
  kept.setValue(text("dockLayout/oldDock/area"), text("left")); // replaced
  savePortableDockLayout(kept, layout);
  kept.sync();
  for (const QString& key : kept.allKeys()) {
    CHECK(key.startsWith(text("dockLayout/")));
    CHECK(key.endsWith(text("/area")) || key.endsWith(text("/position")) || key.endsWith(text("/shown")));
  }
  CHECK(!kept.contains(text("dockLayout/oldDock/area")));
  CHECK(kept.value(text("dockLayout/browserDock/area")).toString() == text("right"));
  CHECK(kept.value(text("dockLayout/projectsDock/area")).toString() == text("left"));
  const PortableDockLayout readBack = savedPortableDockLayout(kept);
  CHECK(readBack.docks.size() == layout.docks.size());
  for (const PortableDock& entry : layout.docks) {
    const PortableDock* again = readBack.find(entry.name);
    CHECK(again != nullptr && again->area == entry.area && again->position == entry.position &&
          again->shown == entry.shown);
  }

  // Another computer's window, as it was made, without a Chat panel, with
  // a panel of its own the arrangement does not name.
  QMainWindow destination;
  destination.setCentralWidget(new QLabel(text("view")));
  addDock(destination, "browserDock", Qt::LeftDockWidgetArea);
  addDock(destination, "commandDock", Qt::LeftDockWidgetArea);
  addDock(destination, "projectsDock", Qt::LeftDockWidgetArea);
  addDock(destination, "timelineDock", Qt::BottomDockWidgetArea);
  QDockWidget* own = addDock(destination, "localDock", Qt::RightDockWidgetArea);
  const QHash<QString, Qt::DockWidgetArea> destinationDefaults = areasOf(destination);
  const PortableDockRestore restored = applyPortableDockLayout(destination, readBack, {});
  CHECK(restored.absent == QStringList{text("chatDock")});
  CHECK(restored.placed.size() == 4);
  settle(destination);
  CHECK(destination.dockWidgetArea(dockOf(destination, "browserDock")) == Qt::RightDockWidgetArea);
  CHECK(destination.dockWidgetArea(dockOf(destination, "commandDock")) == Qt::LeftDockWidgetArea);
  CHECK(destination.dockWidgetArea(dockOf(destination, "projectsDock")) == Qt::LeftDockWidgetArea);
  CHECK(destination.dockWidgetArea(dockOf(destination, "timelineDock")) == Qt::BottomDockWidgetArea);
  // Nothing floats; shown and hidden as in the file.
  CHECK(!dockOf(destination, "projectsDock")->isFloating());
  CHECK(!dockOf(destination, "browserDock")->isHidden());
  CHECK(!dockOf(destination, "commandDock")->isHidden());
  CHECK(!dockOf(destination, "projectsDock")->isHidden());
  CHECK(dockOf(destination, "timelineDock")->isHidden());
  // Command above Projects at the left, in the file's order.
  CHECK(dockOf(destination, "commandDock")->geometry().y() < dockOf(destination, "projectsDock")->geometry().y());
  // Its own panel where it was, shown.
  CHECK(destination.dockWidgetArea(own) == Qt::RightDockWidgetArea && !own->isHidden());

  // Taken again from there: the same sides and visibility.
  const PortableDockLayout again = portableDockLayoutOf(destination, {}, {}, destinationDefaults);
  CHECK(again.docks.size() == 4);
  for (const PortableDock& entry : again.docks) {
    const PortableDock* original = layout.find(entry.name);
    CHECK(original != nullptr && original->area == entry.area && original->shown == entry.shown);
  }
}

void validationTests(const QString& folder) {
  using namespace mitcad;
  // A file edited by hand, or written by a later MitCad with panels this
  // one has not.
  QSettings odd(folder + text("/odd.ini"), QSettings::IniFormat);
  odd.setValue(text("dockLayout/futureDock/area"), text("left"));
  odd.setValue(text("dockLayout/chatDock/area"), text("middle"));
  odd.setValue(text("dockLayout/browserDock/area"), text("Right"));
  odd.setValue(text("dockLayout/browserDock/position"), text("first"));
  odd.setValue(text("dockLayout/browserDock/shown"), text("maybe"));
  odd.setValue(text("dockLayout/commandDock/area"), text("right"));
  odd.setValue(text("dockLayout/commandDock/position"), text("0"));
  odd.setValue(text("dockLayout/timelineDock/area"), text("top"));
  odd.setValue(text("dockLayout/timelineDock/position"), -3);
  odd.setValue(text("dockLayout/timelineDock/shown"), text("false"));
  odd.setValue(text("dockLayout/projectsDock/shown"), true); // no side: passed over
  odd.sync();
  const PortableDockLayout layout = savedPortableDockLayout(odd);
  CHECK(layout.docks.size() == 3);
  CHECK(layout.find(text("futureDock")) == nullptr);
  CHECK(layout.find(text("chatDock")) == nullptr);
  CHECK(layout.find(text("projectsDock")) == nullptr);
  const PortableDock* browser = layout.find(text("browserDock"));
  const PortableDock* command = layout.find(text("commandDock"));
  const PortableDock* timeline = layout.find(text("timelineDock"));
  CHECK(browser != nullptr && command != nullptr && timeline != nullptr);
  if (browser == nullptr || command == nullptr || timeline == nullptr) {
    return;
  }
  // A place that is no number: after the others of its side; a visibility
  // that is no flag: shown.
  CHECK(browser->area == Qt::RightDockWidgetArea && browser->shown);
  CHECK(command->position < browser->position);
  CHECK(timeline->area == Qt::TopDockWidgetArea && !timeline->shown);
  // In the order they are placed: the right side's Command before the
  // Browser, then the top.
  CHECK(layout.docks.at(0).name == text("commandDock") && layout.docks.at(1).name == text("browserDock"));

  // Nothing kept: no arrangement.
  QSettings none(folder + text("/none.ini"), QSettings::IniFormat);
  CHECK(!savedPortableDockLayout(none).valid());
}

} // namespace

int dockLayoutTransferTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  areaTextTests();
  roundTripTests(folder.path());
  validationTests(folder.path());
  return failures;
}
MITCAD_UNIT_TEST(dockLayoutTransferTests);
