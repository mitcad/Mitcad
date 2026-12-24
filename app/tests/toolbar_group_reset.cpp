// SPDX-License-Identifier: MIT
// Reset This Group of a toolbar group's caption menu (mitcad#3291, GitHub
// #1006), on the shipped layout: Sketch › Create and Sketch › Constraints
// both customized (buttons switched off and on, a submenu's button hidden,
// an order, commands moved and copied between the two groups both ways,
// pins in each, Create moved among the tab's groups); Create reset gives
// Create the default's entries, buttons and submenu buttons and clears its
// pins, while Create keeps its place among the groups and Constraints keeps
// every entry, button and pin it had, the other end of each move and copy
// included (a pin in Constraints of a command moved there from Create stays
// in Constraints although Create holds the command again). The result is
// read back after a restart, a group without changes or pins has nothing
// to reset (ToolbarPins::groupResettable, the entry's enabled state in the
// caption's and the buttons' menus, mitcad#6257: a change or a pin alone
// enables it), and Reset Toolbar still resets the whole tab.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/ToolbarPins.hpp"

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
    std::fprintf(stderr, "toolbar_group_reset.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::CommandLayoutStore;
using mitcad::LayoutEntry;
using mitcad::LayoutPlace;
using mitcad::LayoutUserLayer;
using mitcad::ToolbarPins;
using Choice = mitcad::LayoutUserLayer::SubmenuButton;

const QString kSketch = QStringLiteral("SKETCH");
const QString kCreate = QStringLiteral("CREATE");
const QString kConstraints = QStringLiteral("CONSTRAINTS");
const QString kCreatePlace = QStringLiteral("SKETCH/CREATE");
const QString kConstraintsPlace = QStringLiteral("SKETCH/CONSTRAINTS");
const QString kLines = QStringLiteral("SKETCH/CREATE/Lines");
const QString kInsertPlace = QStringLiteral("SKETCH/INSERT");
const QString kSolidCreate = QStringLiteral("SOLID/CREATE");
// Create's own: buttons of the group, Line the Lines submenu's split
// button, Two-Point Circle in the Circles submenu.
const QString kPoint = QStringLiteral("sketch.point");
const QString kDimension = QStringLiteral("sketch.dimension");
const QString kLine = QStringLiteral("sketch.line");
const QString kCircle2pt = QStringLiteral("sketch.circle_2pt");
// Constraints' own.
const QString kHorizontal = QStringLiteral("sketch.constraint.horizontal_vertical");
const QString kCoincident = QStringLiteral("sketch.constraint.coincident");
const QString kTangent = QStringLiteral("sketch.constraint.tangent");
const QString kFix = QStringLiteral("sketch.constraint.fix");
const QString kMidpoint = QStringLiteral("sketch.constraint.midpoint");
const QString kConcentric = QStringLiteral("sketch.constraint.concentric");
const QString kRevolve = QStringLiteral("solid.revolve");

// The store the pins and the layout are read from (the test's settings).
CommandLayoutStore* store = nullptr;

// A command as the Ribbon places it for its pins (Ribbon::pinCommand): its
// home and every toolbar group that holds it, from the store's layout.
ToolbarPins::Command placed(const QString& id) {
  const CommandLayout& layout = store->layout();
  const LayoutPlace home = layout.home(id);
  if (home.isEmpty()) {
    return {};
  }
  QStringList places;
  for (const QString& place : layout.placesOf(id)) {
    const QString group = place.section(QLatin1Char('/'), 0, 1);
    if (!place.startsWith(QLatin1String("menu/")) && !places.contains(group)) {
      places.append(group);
    }
  }
  return {id, home.tab, home.group, places};
}

// A place's entries as text, submenus with theirs: "sketch.point*" a
// command with its button, "[Lines" … "]" a submenu.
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

QStringList groupOrder(const CommandLayout& layout, const QString& tab) {
  QStringList order;
  if (const mitcad::LayoutTab* found = layout.tab(tab)) {
    for (const mitcad::LayoutGroup& group : found->groups) {
      order.append(group.key);
    }
  }
  return order;
}

// The ticket's customizations of Create and Constraints, and one of
// another tab's group of the same key.
LayoutUserLayer customized(const CommandLayout& defaults) {
  LayoutUserLayer layer;
  // Create: Point's button off, Line's button off and the Lines submenu's
  // button hidden, Dimension moved to Constraints, Midpoint moved in from
  // Constraints, Fix also shown in Create (a copy), and an order.
  layer.setButtonShown(defaults, kCreatePlace, kPoint, false);
  layer.setButtonShown(defaults, kLines, kLine, false);
  layer.setSubmenuButton(kLines, Choice::Hidden);
  layer.move(kCreatePlace, kConstraintsPlace, kDimension);
  layer.move(kConstraintsPlace, kCreatePlace, kMidpoint);
  layer.add(kCreatePlace, kFix);
  layer.setOrder(kCreatePlace, QStringList{kFix, kPoint});
  // Constraints: Coincident's button off, Point copied in from Create with
  // a button of its own there, and an order.
  layer.setButtonShown(defaults, kConstraintsPlace, kCoincident, false);
  layer.add(kConstraintsPlace, kPoint);
  layer.setButtonShown(defaults, kConstraintsPlace, kPoint, true);
  layer.setOrder(kConstraintsPlace, QStringList{kTangent, kHorizontal});
  // Create moved one place to the right, Insert hidden, and Solid's Create
  // group (the same key on another tab) changed.
  const QStringList order = groupOrder(defaults, kSketch);
  const QStringList moved = LayoutUserLayer::movedGroup(order, order, kCreate, 1);
  CHECK(!moved.isEmpty());
  layer.setGroupOrder(kSketch, moved, order, kCreate);
  layer.setGroupHidden(kInsertPlace, true);
  layer.setButtonShown(defaults, kSolidCreate, kRevolve, false);
  return layer;
}

// The expectations after Create's reset (also after a restart): Create as
// the default has it, Constraints, the groups' order and the rest as they
// were before the reset.
void checkReset(const CommandLayout& defaults, const CommandLayout& layout, const LayoutUserLayer& layer,
                const QStringList& constraintsBefore, const QStringList& orderBefore) {
  CHECK(describe(layout.entries(kCreatePlace)) == describe(defaults.entries(kCreatePlace)));
  CHECK(layer.submenuButton(kLines) == Choice::Default);
  CHECK(!layer.buttonRemoved(defaults, kLines, kLine));
  CHECK(!layer.buttonRemoved(defaults, kCreatePlace, kPoint));
  CHECK(!layer.groupChanged(kSketch, kCreate));
  // Constraints unchanged, both ends of the moves and copies included:
  // Dimension (moved there from Create) and Point (copied there) still
  // in it, Midpoint (moved from it to Create) still out of it.
  CHECK(describe(layout.entries(kConstraintsPlace)) == constraintsBefore);
  CHECK(layout.commandPlace(kConstraintsPlace, kDimension) == kConstraintsPlace);
  CHECK(layout.hasButton(kConstraintsPlace, kPoint));
  CHECK(layout.commandPlace(kConstraintsPlace, kMidpoint).isEmpty());
  CHECK(layout.commandPlace(kCreatePlace, kMidpoint).isEmpty());
  CHECK(layer.buttonRemoved(defaults, kConstraintsPlace, kCoincident));
  CHECK(layer.groupChanged(kSketch, kConstraints));
  // Create keeps its place; Insert stays hidden; Solid's Create keeps its
  // change.
  CHECK(groupOrder(layout, kSketch) == orderBefore);
  CHECK(layer.hiddenGroups.contains(kInsertPlace));
  CHECK(layer.buttonRemoved(defaults, kSolidCreate, kRevolve));
  // The pins: none in Create, Constraints' all kept, Dimension's too
  // although Create, the first group, holds Dimension again.
  const ToolbarPins pins = ToolbarPins::load(placed, store);
  CHECK(pins.pins(kSketch, kCreate).isEmpty());
  CHECK(!pins.groupResettable(layer, kSketch, kCreate));
  CHECK(pins.groupResettable(layer, kSketch, kConstraints));
  CHECK(pins.pins(kSketch, kConstraints) == (QStringList{kDimension, kConcentric, kFix}));
  CHECK(placed(kDimension).group == kCreate);
}

void groupResetTests() {
  QSettings().remove(CommandLayoutStore::settingsKey());
  QStringList constraintsBefore;
  QStringList orderBefore;
  {
    CommandLayoutStore first;
    store = &first;
    CHECK(first.notice().isEmpty());
    const CommandLayout& defaults = first.defaults();
    // Nothing to reset in the default.
    CHECK(!LayoutUserLayer().groupChanged(kSketch, kCreate));
    {
      // A pin alone, or a change alone, is something to reset.
      ToolbarPins alone = ToolbarPins::load(placed, store);
      CHECK(!alone.groupResettable(first.userLayer(), kSketch, kCreate));
      CHECK(alone.pin(kSketch, kCreate, kCircle2pt));
      CHECK(!first.userLayer().groupChanged(kSketch, kCreate));
      CHECK(alone.groupResettable(first.userLayer(), kSketch, kCreate));
      CHECK(!alone.groupResettable(first.userLayer(), kSketch, kConstraints));
      LayoutUserLayer unpinned = first.userLayer();
      CHECK(alone.clearGroup(&unpinned, kSketch, kCreate) == 1);
      first.setUserLayer(unpinned);
      const ToolbarPins none = ToolbarPins::load(placed, store);
      CHECK(!none.groupResettable(first.userLayer(), kSketch, kCreate));
      CHECK(none.groupResettable(customized(defaults), kSketch, kCreate));
    }

    first.setUserLayer(customized(defaults));
    CHECK(first.userLayer().groupChanged(kSketch, kCreate));
    CHECK(describe(first.layout().entries(kCreatePlace)) != describe(defaults.entries(kCreatePlace)));
    // Pins in each group: Two-Point Circle and Midpoint in Create, Fix in
    // both (its copy in Create), Dimension and Concentric in Constraints.
    ToolbarPins pins = ToolbarPins::load(placed, store);
    CHECK(pins.pin(kSketch, kCreate, kCircle2pt));
    CHECK(pins.pin(kSketch, kCreate, kMidpoint));
    CHECK(pins.pin(kSketch, kConstraints, kDimension));
    CHECK(pins.pin(kSketch, kCreate, kFix));
    CHECK(pins.pin(kSketch, kConstraints, kConcentric));
    CHECK(pins.pin(kSketch, kConstraints, kFix));
    CHECK(pins.pins(kSketch, kCreate) == (QStringList{kCircle2pt, kMidpoint, kFix}));
    constraintsBefore = describe(first.layout().entries(kConstraintsPlace));
    orderBefore = groupOrder(first.layout(), kSketch);
    CHECK(orderBefore.indexOf(kCreate) == 1);

    // Reset This Group of Create, as the Ribbon does it.
    LayoutUserLayer layer = first.userLayer();
    layer.resetGroup(kSketch, kCreate);
    CHECK(pins.clearGroup(&layer, kSketch, kCreate) == 3);
    first.setUserLayer(layer);
    checkReset(defaults, first.layout(), first.userLayer(), constraintsBefore, orderBefore);
    // A second reset has nothing left to do.
    LayoutUserLayer again = first.userLayer();
    const QJsonObject before = again.toJson();
    again.resetGroup(kSketch, kCreate);
    CHECK(again.toJson() == before);
    store = nullptr;
  }
  {
    // A restart: the reset kept.
    CommandLayoutStore second;
    store = &second;
    CHECK(second.notice().isEmpty());
    checkReset(second.defaults(), second.layout(), second.userLayer(), constraintsBefore, orderBefore);

    // Reset Toolbar still resets the whole tab: Constraints, the groups'
    // order, the hidden group and the tab's pins; Solid keeps its change.
    LayoutUserLayer layer = second.userLayer();
    layer.resetTab(kSketch);
    second.setUserLayer(layer);
    const CommandLayout& defaults = second.defaults();
    CHECK(describe(second.layout().entries(kConstraintsPlace)) == describe(defaults.entries(kConstraintsPlace)));
    CHECK(groupOrder(second.layout(), kSketch) == groupOrder(defaults, kSketch));
    CHECK(second.userLayer().hiddenGroups.isEmpty());
    CHECK(second.pins(kSketch).isEmpty());
    CHECK(second.userLayer().buttonRemoved(defaults, kSolidCreate, kRevolve));
    store = nullptr;
  }
  QSettings().remove(CommandLayoutStore::settingsKey());
}

int toolbarGroupResetTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("toolbar_group_reset"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  groupResetTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(toolbarGroupResetTests);
