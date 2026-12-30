// SPDX-License-Identifier: MIT
// The Build tab's Place group (mitcad#4609): the PROFILE group renamed
// PLACE, Mount Component moved into it from CONNECT. The shipped default
// layout has PLACE (Profile, Panel, Casework, Linear Component, Gear Drive,
// Mount Component) and CONNECT without Mount Component; a user's layer
// saved before keeps its changes of the old group (buttons, hides, the
// group's move, its Show tick, its button order) on the new one, and its
// hide or button change of Mount Component in CONNECT follows the command
// into PLACE, once; an upgraded layer is saved and left as it is at the
// next starts.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"

#include <cstdio>
#include <vector>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "build_place_group.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::CommandLayoutStore;
using mitcad::LayoutChange;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;

const QString kBuild = QStringLiteral("BUILD");
const QString kPlace = QStringLiteral("BUILD/PLACE");
const QString kOldPlace = QStringLiteral("BUILD/PROFILE");
const QString kConnect = QStringLiteral("BUILD/CONNECT");
const QString kMount = QStringLiteral("build.mount");
const QString kPanel = QStringLiteral("build.panel");

QStringList logged;
void collect(QtMsgType, const QMessageLogContext&, const QString& message) { logged.append(message); }

// The command ids of a place, in order.
QStringList idsOf(const std::vector<LayoutEntry>* entries) {
  QStringList ids;
  if (entries == nullptr) {
    return ids;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command) {
      ids.append(entry.id);
    }
  }
  return ids;
}

QStringList groupsOf(const CommandLayout& layout, const QString& tab) {
  QStringList keys;
  if (const mitcad::LayoutTab* found = layout.tab(tab)) {
    for (const mitcad::LayoutGroup& group : found->groups) {
      keys << group.key;
    }
  }
  return keys;
}

void defaultTests() {
  CommandLayoutStore store;
  const CommandLayout& defaults = store.defaults();
  CHECK(store.notice().isEmpty());
  const QStringList groups = groupsOf(defaults, kBuild);
  CHECK(groups.contains(QStringLiteral("PLACE")));
  CHECK(!groups.contains(QStringLiteral("PROFILE")));
  CHECK(groups.indexOf(QStringLiteral("PLACE")) == 0);
  CHECK(idsOf(defaults.entries(kPlace)) ==
        (QStringList{QStringLiteral("build.profile"), kPanel, QStringLiteral("build.casework"),
                     QStringLiteral("build.linear"), QStringLiteral("build.gear_drive"), kMount}));
  CHECK(defaults.hasButton(kPlace, kMount));
  CHECK(idsOf(defaults.entries(kConnect)) ==
        (QStringList{QStringLiteral("build.connector"), QStringLiteral("build.fasteners"), QStringLiteral("build.joint"),
                     QStringLiteral("build.weld"), QStringLiteral("build.frame_plate"),
                     QStringLiteral("build.swap_fastener")}));
  CHECK(defaults.home(kMount).group == QStringLiteral("PLACE"));
  CHECK(defaults.entries(kOldPlace) == nullptr);
}

// The upgrade itself, on the shipped default.
void layerTests() {
  CommandLayoutStore store;
  const CommandLayout& defaults = store.defaults();

  LayoutUserLayer layer;
  layer.version = 1;
  LayoutChange button;
  button.op = LayoutChange::Op::Button;
  button.place = kOldPlace;
  button.id = kPanel;
  button.on = false;
  layer.changes.push_back(button);
  LayoutChange group;
  group.op = LayoutChange::Op::Group;
  group.place = kBuild;
  group.id = QStringLiteral("PROFILE");
  group.after = QStringLiteral("TIMBER");
  layer.changes.push_back(group);
  LayoutChange after;
  after.op = LayoutChange::Op::Group;
  after.place = kBuild;
  after.id = QStringLiteral("MODIFY");
  after.after = QStringLiteral("PROFILE");
  layer.changes.push_back(after);
  LayoutChange mountOff;
  mountOff.op = LayoutChange::Op::Button;
  mountOff.place = kConnect;
  mountOff.id = kMount;
  mountOff.on = false;
  layer.changes.push_back(mountOff);
  // Another tab's group of the same name is no Build group.
  LayoutChange other;
  other.op = LayoutChange::Op::Button;
  other.place = QStringLiteral("SOLID/PROFILE");
  other.id = kPanel;
  other.on = false;
  layer.changes.push_back(other);
  layer.hiddenGroups = {kOldPlace};
  layer.buttonOrders.insert(kOldPlace, {kPanel, QStringLiteral("build.profile")});

  CHECK(layer.renameGroup(defaults, kBuild, QStringLiteral("PROFILE"), QStringLiteral("PLACE")));
  CHECK(layer.moveCommandChanges(defaults, kMount, kConnect, kPlace));
  CHECK(layer.changes.size() == 5);
  CHECK(layer.changes[0].place == kPlace);
  CHECK(layer.changes[1].place == kBuild && layer.changes[1].id == QStringLiteral("PLACE"));
  CHECK(layer.changes[1].after == QStringLiteral("TIMBER"));
  CHECK(layer.changes[2].id == QStringLiteral("MODIFY") && layer.changes[2].after == QStringLiteral("PLACE"));
  CHECK(layer.changes[3].place == kPlace && layer.changes[3].id == kMount);
  CHECK(layer.changes[4].place == QStringLiteral("SOLID/PROFILE"));
  CHECK(layer.hiddenGroups == QStringList{kPlace});
  CHECK(!layer.buttonOrders.contains(kOldPlace));
  CHECK(layer.buttonOrders.value(kPlace) == (QStringList{kPanel, QStringLiteral("build.profile")}));

  const CommandLayout applied = layer.applied(defaults);
  CHECK(!applied.hasButton(kPlace, kPanel));
  CHECK(!applied.hasButton(kPlace, kMount));
  CHECK(applied.hasButton(kPlace, QStringLiteral("build.profile")));
  const QStringList groups = groupsOf(applied, kBuild);
  CHECK(groups.indexOf(QStringLiteral("PLACE")) == groups.indexOf(QStringLiteral("TIMBER")) + 1);
  CHECK(groups.indexOf(QStringLiteral("MODIFY")) == groups.indexOf(QStringLiteral("PLACE")) + 1);

  // Once: an upgraded layer, or one with nothing of the old group, stays.
  CHECK(!layer.renameGroup(defaults, kBuild, QStringLiteral("PROFILE"), QStringLiteral("PLACE")));
  CHECK(!layer.moveCommandChanges(defaults, kMount, kConnect, kPlace));
  LayoutUserLayer empty;
  CHECK(!empty.renameGroup(defaults, kBuild, QStringLiteral("PROFILE"), QStringLiteral("PLACE")));
  CHECK(!empty.moveCommandChanges(defaults, kMount, kConnect, kPlace));
  CHECK(empty.isEmpty());

  // Not while the default still has the old group, nor for a command the
  // default keeps in its old group.
  LayoutUserLayer kept;
  kept.changes.push_back(button);
  CHECK(!kept.renameGroup(defaults, kBuild, QStringLiteral("CONNECT"), QStringLiteral("PLACE")));
  CHECK(!kept.moveCommandChanges(defaults, QStringLiteral("build.fasteners"), kConnect, kPlace));
  CHECK(kept.changes.front().place == kOldPlace);

  // The user's own move of Mount Component into the old group (a hide in
  // CONNECT and an add there): the hide stays in CONNECT, the command shown
  // in PLACE.
  LayoutUserLayer moved;
  LayoutChange hide;
  hide.op = LayoutChange::Op::Hide;
  hide.place = kConnect;
  hide.id = kMount;
  LayoutChange add;
  add.op = LayoutChange::Op::Add;
  add.place = kOldPlace;
  add.id = kMount;
  moved.changes.push_back(add);
  moved.changes.push_back(hide);
  CHECK(moved.renameGroup(defaults, kBuild, QStringLiteral("PROFILE"), QStringLiteral("PLACE")));
  CHECK(!moved.moveCommandChanges(defaults, kMount, kConnect, kPlace));
  CHECK(moved.changes[1].place == kConnect);
  CHECK(idsOf(moved.applied(defaults).entries(kPlace)).contains(kMount));

  // A hide of Mount Component in CONNECT alone follows it: off the
  // toolbar in PLACE.
  LayoutUserLayer hidden;
  hidden.changes.push_back(hide);
  CHECK(hidden.moveCommandChanges(defaults, kMount, kConnect, kPlace));
  CHECK(!idsOf(hidden.applied(defaults).entries(kPlace)).contains(kMount));

  // Mount Component added to CONNECT by the user after the move: its
  // button change there stays the user's, at every start.
  LayoutUserLayer readded;
  LayoutChange back;
  back.op = LayoutChange::Op::Add;
  back.place = kConnect;
  back.id = kMount;
  readded.changes.push_back(back);
  readded.changes.push_back(mountOff);
  CHECK(!readded.moveCommandChanges(defaults, kMount, kConnect, kPlace));
  CHECK(readded.changes[1].place == kConnect);
  CHECK(!readded.applied(defaults).hasButton(kConnect, kMount));
  CHECK(readded.applied(defaults).hasButton(kPlace, kMount));
}

// A layer of an earlier version in the settings: upgraded at the start,
// saved, and the same through the next starts.
void storeTests() {
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QStringLiteral(R"({"version": 3, "changes": [)"
                                      R"({"op": "button", "place": "BUILD/PROFILE", "id": "build.panel", "on": false},)"
                                      R"({"op": "button", "place": "BUILD/CONNECT", "id": "build.mount", "on": false}]})"));
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  for (int start = 0; start < 2; ++start) {
    CommandLayoutStore store;
    CHECK(store.notice().isEmpty());
    CHECK(!store.layout().hasButton(kPlace, kPanel));
    CHECK(!store.layout().hasButton(kPlace, kMount));
    CHECK(store.layout().hasButton(kPlace, QStringLiteral("build.profile")));
    CHECK(store.userLayer().changes.size() == 2);
    for (const LayoutChange& change : store.userLayer().changes) {
      CHECK(change.place == kPlace);
    }
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("Layout: the user's changes of BUILD/PROFILE applied to BUILD/PLACE")).size() == 1);
  CHECK(!QSettings().value(CommandLayoutStore::settingsKey()).toString().contains(QStringLiteral("PROFILE")));
  QSettings().remove(CommandLayoutStore::settingsKey());
}

int buildPlaceGroupTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("build_place_group"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().remove(CommandLayoutStore::settingsKey());
  defaultTests();
  layerTests();
  storeTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(buildPlaceGroupTests);
