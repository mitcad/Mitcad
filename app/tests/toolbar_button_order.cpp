// SPDX-License-Identifier: MIT
// The order of a toolbar group's buttons (mitcad#3396, GitHub #1005), on
// the shipped layout: Move Button Left and Move Button Right as the user
// layer computes them (the first button has no Move Button Left, the last
// no Move Button Right, a folded pin is passed over), the Arcs split button
// of Sketch › Create placed right after Lines, a pin and a command moved or
// copied into the group placed at its end and then anywhere in it, pins
// dragged into a new order keeping the places the order gives them. The
// order is read back after a restart, leaves the group's menu in the
// default's order, and Reset This Group and Reset Toolbar drop it; a moved
// button alone enables Reset Toolbar of its tab (mitcad#6026).
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"

#include <cstdio>
#include <vector>

#include <QCoreApplication>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "toolbar_button_order.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayoutStore;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;

const QString kSketch = QStringLiteral("SKETCH");
const QString kCreate = QStringLiteral("CREATE");
const QString kCreatePlace = QStringLiteral("SKETCH/CREATE");
const QString kModifyPlace = QStringLiteral("SKETCH/MODIFY");
const QString kSolidCreate = QStringLiteral("SOLID/CREATE");

// Sketch › Create's buttons as the Ribbon keys them, in the default's
// order: the Lines, Rectangles, Circles and Arcs split buttons by their
// submenus, Point and Dimension by their commands.
const QString kLines = LayoutUserLayer::submenuButtonKey(QStringLiteral("Lines"));
const QString kPoint = QStringLiteral("sketch.point");
const QString kRectangles = LayoutUserLayer::submenuButtonKey(QStringLiteral("Rectangles"));
const QString kCircles = LayoutUserLayer::submenuButtonKey(QStringLiteral("Circles"));
const QString kArcs = LayoutUserLayer::submenuButtonKey(QStringLiteral("Arcs"));
const QString kDimension = QStringLiteral("sketch.dimension");
const QString kCircle2pt = QStringLiteral("sketch.circle_2pt");
const QString kChamfer = QStringLiteral("sketch.chamfer");

const QStringList kDefaultRow{kLines, kPoint, kRectangles, kCircles, kArcs, kDimension};
const QStringList kArcAfterLine{kLines, kArcs, kPoint, kRectangles, kCircles, kDimension};

// A place's entries as text, submenus with theirs.
QStringList describe(const std::vector<LayoutEntry>* entries) {
  QStringList text;
  if (entries == nullptr) {
    text.append(QStringLiteral("(no place)"));
    return text;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command) {
      text.append(entry.id + (entry.button ? QStringLiteral("*") : QString()));
    } else if (entry.kind == LayoutEntry::Kind::Separator) {
      text.append(QStringLiteral("-"));
    } else if (entry.kind == LayoutEntry::Kind::Extra) {
      text.append(QStringLiteral("extra ") + entry.id);
    } else {
      text.append(QStringLiteral("[") + entry.id);
      text.append(describe(&entry.entries));
      text.append(QStringLiteral("]"));
    }
  }
  return text;
}

void moveTests() {
  // The default's order without one of the user's.
  CHECK(LayoutUserLayer::orderedButtons(kDefaultRow, {}) == kDefaultRow);
  // The listed buttons first, in the list's order, the others after them;
  // a key the row has not (a command unavailable here) is passed over.
  CHECK(LayoutUserLayer::orderedButtons(kDefaultRow, {kArcs, QStringLiteral("sketch.gone"), kLines}) ==
        (QStringList{kArcs, kLines, kPoint, kRectangles, kCircles, kDimension}));
  CHECK(LayoutUserLayer::orderedButtons(kDefaultRow, kArcAfterLine) == kArcAfterLine);

  // The first button has no Move Button Left, the last no Move Button
  // Right; an unknown button or step moves nothing.
  CHECK(LayoutUserLayer::movedButton(kDefaultRow, kDefaultRow, kLines, -1).isEmpty());
  CHECK(!LayoutUserLayer::movedButton(kDefaultRow, kDefaultRow, kLines, 1).isEmpty());
  CHECK(LayoutUserLayer::movedButton(kDefaultRow, kDefaultRow, kDimension, 1).isEmpty());
  CHECK(!LayoutUserLayer::movedButton(kDefaultRow, kDefaultRow, kDimension, -1).isEmpty());
  CHECK(LayoutUserLayer::movedButton(kDefaultRow, kDefaultRow, QStringLiteral("sketch.gone"), -1).isEmpty());
  CHECK(LayoutUserLayer::movedButton(kDefaultRow, kDefaultRow, kArcs, 2).isEmpty());

  // Arc right after Line: Move Button Left three times.
  QStringList order = kDefaultRow;
  order = LayoutUserLayer::movedButton(order, order, kArcs, -1);
  CHECK(order == (QStringList{kLines, kPoint, kRectangles, kArcs, kCircles, kDimension}));
  order = LayoutUserLayer::movedButton(order, order, kArcs, -1);
  order = LayoutUserLayer::movedButton(order, order, kArcs, -1);
  CHECK(order == kArcAfterLine);
  // Now the second, it has both moves; Right takes it back past Point.
  CHECK(LayoutUserLayer::movedButton(order, order, kArcs, 1) ==
        (QStringList{kLines, kPoint, kArcs, kRectangles, kCircles, kDimension}));

  // A folded pin (not in sight) is passed over: Dimension's right neighbour
  // in sight is the second pin.
  const QStringList withPins{kLines, kPoint, kDimension, kCircle2pt, kChamfer};
  const QStringList shown{kLines, kPoint, kDimension, kChamfer};
  CHECK(LayoutUserLayer::movedButton(withPins, shown, kDimension, 1) ==
        (QStringList{kLines, kPoint, kCircle2pt, kChamfer, kDimension}));
  CHECK(LayoutUserLayer::movedButton(withPins, shown, kChamfer, -1) ==
        (QStringList{kLines, kPoint, kChamfer, kDimension, kCircle2pt}));
  CHECK(LayoutUserLayer::movedButton(withPins, shown, kChamfer, 1).isEmpty());
  CHECK(LayoutUserLayer::movedButton(withPins, shown, kCircle2pt, -1).isEmpty());
}

void placeTests() {
  // An order set and dropped: an empty one, the default's again.
  LayoutUserLayer layer;
  layer.setButtonOrder(kCreatePlace, {kArcs, kArcs, QString(), kLines});
  CHECK(layer.buttonOrder(kCreatePlace) == (QStringList{kArcs, kLines}));
  CHECK(!layer.isEmpty());
  layer.setButtonOrder(kCreatePlace, {});
  CHECK(layer.buttonOrders.isEmpty());
  CHECK(layer.isEmpty());

  // Moved or copied into a group without an order or pins: its button is
  // the group's last already, nothing is recorded.
  layer.placeButtonLast(kCreatePlace, kChamfer, kDefaultRow, false);
  CHECK(layer.buttonOrders.isEmpty());
  // Into a group with pins and no order: after the pins, the row recorded.
  const QStringList pinned{kLines, kPoint, kDimension, kCircle2pt};
  layer.placeButtonLast(kCreatePlace, kChamfer, pinned, true);
  CHECK(layer.buttonOrder(kCreatePlace) == (QStringList{kLines, kPoint, kDimension, kCircle2pt, kChamfer}));
  // Into a group with an order (one that named it before, too): last.
  layer.setButtonOrder(kCreatePlace, {kLines, kChamfer, kArcs, kPoint});
  layer.placeButtonLast(kCreatePlace, kChamfer, kArcAfterLine, false);
  CHECK(layer.buttonOrder(kCreatePlace) == (QStringList{kLines, kArcs, kPoint, kChamfer}));
  // A group this window does not show: nothing to record.
  LayoutUserLayer other;
  other.placeButtonLast(kModifyPlace, kChamfer, {}, true);
  CHECK(other.buttonOrders.isEmpty());

  // Pins dragged into a new order: they take the places the order gives
  // the pins, the other buttons stay.
  layer.setButtonOrder(kCreatePlace, {kLines, kCircle2pt, kArcs, kChamfer, kDimension});
  layer.reorderPins(kCreatePlace, {kChamfer, kCircle2pt});
  CHECK(layer.buttonOrder(kCreatePlace) == (QStringList{kLines, kChamfer, kArcs, kCircle2pt, kDimension}));
  // A group without an order keeps none.
  layer.reorderPins(kModifyPlace, {kChamfer});
  CHECK(!layer.buttonOrders.contains(kModifyPlace));
}

void storeTests() {
  QSettings().remove(CommandLayoutStore::settingsKey());
  QStringList createEntries;
  {
    CommandLayoutStore first;
    CHECK(first.notice().isEmpty());
    createEntries = describe(first.defaults().entries(kCreatePlace));
    CHECK(!first.userLayer().groupChanged(kSketch, kCreate));
    LayoutUserLayer layer = first.userLayer();
    layer.setButtonOrder(kCreatePlace, kArcAfterLine);
    layer.setButtonOrder(kSolidCreate, {QStringLiteral("solid.revolve"), QStringLiteral("solid.extrude")});
    first.setUserLayer(layer);
    CHECK(first.userLayer().buttonOrder(kCreatePlace) == kArcAfterLine);
    CHECK(first.userLayer().groupChanged(kSketch, kCreate));
    // The group's menu keeps the default's order.
    CHECK(describe(first.layout().entries(kCreatePlace)) == createEntries);
    const QJsonObject json = first.userLayer().toJson();
    CHECK(json.value(QStringLiteral("buttonOrder")).toObject().contains(kCreatePlace));
  }
  {
    // A restart: the order kept, the menu still the default's.
    CommandLayoutStore second;
    CHECK(second.notice().isEmpty());
    CHECK(second.userLayer().buttonOrder(kCreatePlace) == kArcAfterLine);
    CHECK(describe(second.layout().entries(kCreatePlace)) == createEntries);
    CHECK(LayoutUserLayer::orderedButtons(kDefaultRow, second.userLayer().buttonOrder(kCreatePlace)) ==
          kArcAfterLine);

    // Reset This Group drops the group's order alone.
    LayoutUserLayer layer = second.userLayer();
    layer.resetGroup(kSketch, kCreate);
    CHECK(layer.buttonOrder(kCreatePlace).isEmpty());
    CHECK(!layer.groupChanged(kSketch, kCreate));
    CHECK(!layer.buttonOrder(kSolidCreate).isEmpty());
    // Reset Toolbar of a tab drops its groups' orders, not another tab's.
    LayoutUserLayer tab = second.userLayer();
    tab.resetTab(kSketch);
    CHECK(tab.buttonOrder(kCreatePlace).isEmpty());
    CHECK(!tab.buttonOrder(kSolidCreate).isEmpty());
    tab.resetTab(QStringLiteral("SOLID"));
    CHECK(tab.isEmpty());
    // Restore Default Layout: none left after a restart.
    second.restoreDefault();
    CHECK(second.userLayer().buttonOrders.isEmpty());
  }
  {
    CommandLayoutStore third;
    CHECK(third.userLayer().buttonOrders.isEmpty());
  }
  QSettings().remove(CommandLayoutStore::settingsKey());
}

// Reset Toolbar's enabled state (mitcad#6026, GitHub #1860): a button
// moved alone counts as a change of its tab, not of another tab; moved back
// into the default's order (no order kept) or reset, it does not.
void tabChangedTests() {
  const QString kSolid = QStringLiteral("SOLID");
  LayoutUserLayer layer;
  CHECK(!layer.tabChanged(kSketch));
  layer.setButtonOrder(kCreatePlace, kArcAfterLine);
  CHECK(layer.tabChanged(kSketch));
  CHECK(!layer.tabChanged(kSolid));
  // Back in the default's order: Move Button Left/Right keeps no order.
  layer.setButtonOrder(kCreatePlace, QStringList());
  CHECK(!layer.tabChanged(kSketch));
  layer.setButtonOrder(kCreatePlace, kArcAfterLine);
  layer.resetTab(kSketch);
  CHECK(!layer.tabChanged(kSketch));
  CHECK(layer.isEmpty());

  // tabChanged agrees with resetTab changing the layer, field by field, so
  // that the two cannot drift apart again: each layer below holds one kind
  // of change, of the Sketch tab, of another tab or of no tab at all.
  std::vector<LayoutUserLayer> layers(1); // the empty layer
  {
    LayoutUserLayer one;
    one.setButtonOrder(kCreatePlace, kArcAfterLine);
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.setButtonOrder(kSolidCreate, {QStringLiteral("solid.revolve"), QStringLiteral("solid.extrude")});
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.pins.insert(kSketch, {kChamfer});
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.setGroupHidden(kModifyPlace, true);
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.setSubmenuButton(kCreatePlace + QStringLiteral("/Lines"), LayoutUserLayer::SubmenuButton::Menu);
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.hide(kCreatePlace, kPoint);
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.hide(kSolidCreate, QStringLiteral("solid.revolve"));
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.hide(QStringLiteral("menu/FILE"), QStringLiteral("file.open"));
    layers.push_back(one);
  }
  {
    // A move of one of the tab's groups: its place is the tab itself.
    LayoutUserLayer one;
    mitcad::LayoutChange change;
    change.op = mitcad::LayoutChange::Op::Group;
    change.place = kSketch;
    change.id = QStringLiteral("MODIFY");
    one.changes.push_back(change);
    layers.push_back(one);
  }
  {
    LayoutUserLayer one;
    one.setTabHidden(kSolid, true);
    layers.push_back(one);
  }
  int changedLayers = 0;
  for (const LayoutUserLayer& one : layers) {
    for (const QString& tab : {kSketch, kSolid}) {
      LayoutUserLayer reset = one;
      reset.resetTab(tab);
      const bool dropped = reset.toJson() != one.toJson();
      CHECK(one.tabChanged(tab) == dropped);
      CHECK(!reset.tabChanged(tab));
      changedLayers += dropped && tab == kSketch ? 1 : 0;
    }
  }
  // The button order, pin, hidden group, submenu choice, Sketch change and
  // group move of the Sketch tab.
  CHECK(changedLayers == 6);
}

int toolbarButtonOrderTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("toolbar_button_order"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  moveTests();
  placeTests();
  storeTests();
  tabChangedTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(toolbarButtonOrderTests);
