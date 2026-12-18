// SPDX-License-Identifier: MIT
// The Assemble group on the Solid tab again (mitcad#2859, GitHub #910): on
// by default as in 0.77, the same commands as the Assembly tab's group
// (their homes still there), also with the Assembly tab hidden; the
// Assembly tab's group wider and its Insert group of the commands that put
// components in. Turned off with the group's Show tick (hiddenGroups), the
// choice and the Solid group's own changes survive restarts and a
// Preferences export and import of the pins group; Reset Toolbar of Solid
// brings the default back and leaves Assembly's changes; a layer of 0.78
// (Assemble on Assembly only) has the Solid group back unless the user hid
// it; a layer of an earlier version has its Assemble changes on both tabs,
// once.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QByteArray>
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
    std::fprintf(stderr, "assemble_on_solid.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::CommandLayoutStore;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;

const QString kSolid = QStringLiteral("SOLID");
const QString kAssembly = QStringLiteral("ASSEMBLY");
const QString kOnSolid = QStringLiteral("SOLID/ASSEMBLE");
const QString kOnAssembly = QStringLiteral("ASSEMBLY/ASSEMBLE");
const QString kInsert = QStringLiteral("ASSEMBLY/INSERT");
const QString kJoint = QStringLiteral("assemble.joint");
const QString kConstraint = QStringLiteral("assemble.constraint_one");
const QString kExplode = QStringLiteral("assemble.explode");

QStringList logged;
void collect(QtMsgType, const QMessageLogContext&, const QString& message) { logged.append(message); }

// The command ids of a place, in order, and those with a button.
QStringList idsOf(const std::vector<LayoutEntry>* entries, bool buttons = false) {
  QStringList ids;
  if (entries == nullptr) {
    return ids;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command && (!buttons || entry.button)) {
      ids.append(entry.id);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      ids += idsOf(&entry.entries, buttons);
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

// The Solid tab's groups as in 0.77: Assemble after Modify.
const QStringList& solidGroups() {
  static const QStringList groups = {QStringLiteral("CREATE"),   QStringLiteral("MODIFY"),
                                     QStringLiteral("ASSEMBLE"), QStringLiteral("CONSTRUCT"),
                                     QStringLiteral("INSPECT"),  QStringLiteral("INSERT"),
                                     QStringLiteral("SELECT")};
  return groups;
}

// The Solid group as the default has it: every command of Assembly's group,
// New Component, Joint and Constraint its buttons, each a repeat so that
// the commands' home stays on Assembly.
void checkSolidGroup(const CommandLayout& layout, const char* what) {
  const int before = failures;
  CHECK(groupsOf(layout, kSolid) == solidGroups());
  CHECK(idsOf(layout.entries(kOnSolid)) == idsOf(layout.entries(kOnAssembly)));
  CHECK(layout.home(kJoint).tab == kAssembly);
  CHECK(layout.home(QStringLiteral("solid.new_component")).tab == kAssembly);
  if (failures > before) {
    std::fprintf(stderr, "assemble_on_solid.cpp: after %s\n", what);
  }
}

void defaultTests() {
  CommandLayoutStore store;
  const CommandLayout& defaults = store.defaults();
  CHECK(store.notice().isEmpty());
  // On by default: Solid as in 0.77, Assembly's group too.
  checkSolidGroup(store.layout(), "the start");
  const mitcad::LayoutGroup* solid = defaults.group(kSolid, QStringLiteral("ASSEMBLE"));
  CHECK(solid != nullptr);
  if (solid != nullptr) {
    for (const LayoutEntry& entry : solid->entries) {
      CHECK(entry.kind != LayoutEntry::Kind::Command || entry.repeat);
    }
  }
  CHECK(idsOf(defaults.entries(kOnSolid), true) ==
        (QStringList{QStringLiteral("solid.new_component"), kJoint, kConstraint, QStringLiteral("assemble.mode")}));
  // Assembly: the group wider, more of its commands buttons, every Solid
  // button among them; the Insert group after it.
  const QStringList wide = idsOf(defaults.entries(kOnAssembly), true);
  CHECK(wide.size() > idsOf(defaults.entries(kOnSolid), true).size());
  for (const QString& id : idsOf(defaults.entries(kOnSolid), true)) {
    CHECK(wide.contains(id));
  }
  CHECK(groupsOf(defaults, kAssembly) ==
        (QStringList{QStringLiteral("ASSEMBLE"), QStringLiteral("INSERT"), QStringLiteral("SELECT")}));
  CHECK(idsOf(defaults.entries(kInsert)) ==
        (QStringList{QStringLiteral("insert.library_component"), QStringLiteral("insert.component"),
                     QStringLiteral("insert.mount_part"), QStringLiteral("insert.open_design"),
                     QStringLiteral("insert.component_web"), QStringLiteral("tools.library_parts")}));
  CHECK(idsOf(defaults.entries(kInsert), true) ==
        (QStringList{QStringLiteral("insert.library_component"), QStringLiteral("insert.component")}));
  // The library commands themselves stay in the Tools menu (docs/ui-
  // conventions.md, "The toolbar and the Tools menu").
  CHECK(!idsOf(defaults.entries(kInsert)).contains(QStringLiteral("tools.browse_components")));

  // Hidden with the group's Show tick, and shown again.
  LayoutUserLayer off;
  off.setGroupHidden(kOnSolid, true);
  CHECK(off.hiddenGroups == QStringList{kOnSolid});
  // The Assembly tab hidden from the tabs' menu: the Solid group as it was.
  LayoutUserLayer noTab;
  noTab.setTabHidden(kAssembly, true);
  checkSolidGroup(noTab.applied(defaults), "Assembly hidden");

  // Reset Toolbar of Solid: the group shown again and its changes gone,
  // Assembly's changes and the hidden tab kept.
  LayoutUserLayer reset;
  reset.setGroupHidden(kOnSolid, true);
  reset.setButtonShown(defaults, kOnSolid, kJoint, false);
  reset.setButtonShown(defaults, kOnAssembly, QStringLiteral("assemble.motion_link"), true);
  reset.setTabHidden(kAssembly, true);
  reset.resetTab(kSolid);
  CHECK(reset.hiddenGroups.isEmpty());
  CHECK(reset.changes.size() == 1 && reset.changes.front().place == kOnAssembly);
  CHECK(reset.hiddenTabs == QStringList{kAssembly});
  CHECK(reset.applied(defaults).hasButton(kOnSolid, kJoint));
  CHECK(reset.applied(defaults).hasButton(kOnAssembly, QStringLiteral("assemble.motion_link")));
}

void storeTests(const QString& folder) {
  QSettings().remove(CommandLayoutStore::settingsKey());
  {
    CommandLayoutStore store;
    LayoutUserLayer layer = store.userLayer();
    // A change of the Solid group's own: Constraint's button off there.
    layer.setButtonShown(store.defaults(), kOnSolid, kConstraint, false);
    layer.setTabHidden(kAssembly, true);
    store.setUserLayer(layer);
    checkSolidGroup(store.layout(), "the change");
    CHECK(!store.layout().hasButton(kOnSolid, kConstraint));
    CHECK(store.layout().hasButton(kOnAssembly, kConstraint));
  }
  // Two restarts: the change kept on Solid, nothing given to Assembly.
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  for (int start = 0; start < 2; ++start) {
    CommandLayoutStore again;
    checkSolidGroup(again.layout(), "a restart");
    CHECK(!again.layout().hasButton(kOnSolid, kConstraint));
    CHECK(again.layout().hasButton(kOnAssembly, kConstraint));
    CHECK(again.userLayer().hiddenTabs == QStringList{kAssembly});
    CHECK(again.userLayer().changes.size() == 1);
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("ASSEMBLY/ASSEMBLE")).isEmpty());

  // The group turned off, then Preferences › Export Settings with the pins
  // group (the navigation bar's, the toolbar's and the quick-access pins),
  // the layout restored, then Import Settings: the choice back.
  {
    CommandLayoutStore store;
    LayoutUserLayer layer = store.userLayer();
    layer.setGroupHidden(kOnSolid, true);
    store.setUserLayer(layer);
  }
  const QString path = folder + QStringLiteral("/layout.mitcad-settings");
  QString error;
  {
    QSettings settings;
    settings.sync();
    CHECK(mitcad::writeSettingsFile(settings, {QStringLiteral("pins")}, path, &error));
    CHECK(error.isEmpty());
  }
  CommandLayoutStore store;
  CHECK(store.userLayer().hiddenGroups == QStringList{kOnSolid});
  store.restoreDefault();
  checkSolidGroup(store.layout(), "Restore Default Layout");
  const mitcad::SettingsFileContents contents = mitcad::readSettingsFile(path);
  CHECK(contents.problem == mitcad::SettingsFileContents::Problem::None);
  CHECK(contents.values.contains(CommandLayoutStore::settingsKey()));
  {
    QSettings settings;
    mitcad::applySettingsImport(settings, mitcad::planSettingsImport(contents, {QStringLiteral("pins")}, settings));
    settings.sync();
  }
  CHECK(store.reloadIfChanged());
  CHECK(store.userLayer().hiddenGroups == QStringList{kOnSolid});
  CHECK(!store.layout().hasButton(kOnSolid, kConstraint));
  CHECK(store.userLayer().hiddenTabs == QStringList{kAssembly});
  store.restoreDefault();
}

void upgradeTests() {
  const QString solidOff = QStringLiteral("SOLID/ASSEMBLE");
  // A layer of 0.78 (the first format; Assemble on Assembly only, its
  // changes there): the Solid group back, Assembly's changes kept, nothing
  // copied.
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QStringLiteral(R"({"version": 1, "changes": [{"op": "button", "place": "ASSEMBLY/ASSEMBLE",)"
                                      R"( "id": "assemble.explode", "on": false}]})"));
  {
    CommandLayoutStore store;
    checkSolidGroup(store.layout(), "a layer of 0.78");
    CHECK(!store.layout().hasButton(kOnAssembly, kExplode));
    CHECK(store.userLayer().changes.size() == 1);
  }
  // One that hid the Solid group before 0.78 (its Show tick, kept in the
  // layer since): the group stays off.
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QStringLiteral(R"({"version": 1, "changes": [], "hiddenGroups": ["SOLID/ASSEMBLE"]})"));
  {
    CommandLayoutStore store;
    CHECK(store.userLayer().hiddenGroups == QStringList{solidOff});
  }

  // A layer of an earlier version with the Assemble group's changes under
  // SOLID/ASSEMBLE: given to Assembly once and kept on Solid, saved in the
  // current format; a change of the Solid group made afterwards stays the
  // Solid group's through the next starts.
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QStringLiteral(R"({"version": 1, "changes": [{"op": "button", "place": "SOLID/ASSEMBLE",)"
                                      R"( "id": "assemble.motion_link", "on": true}]})"));
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  {
    CommandLayoutStore store;
    CHECK(store.layout().hasButton(kOnAssembly, QStringLiteral("assemble.motion_link")));
    CHECK(store.layout().hasButton(kOnSolid, QStringLiteral("assemble.motion_link")));
    LayoutUserLayer layer = store.userLayer();
    layer.setButtonShown(store.defaults(), kOnSolid, kConstraint, false);
    store.setUserLayer(layer);
  }
  for (int start = 0; start < 2; ++start) {
    CommandLayoutStore again;
    CHECK(again.layout().hasButton(kOnAssembly, QStringLiteral("assemble.motion_link")));
    CHECK(!again.layout().hasButton(kOnSolid, kConstraint));
    CHECK(again.layout().hasButton(kOnAssembly, kConstraint));
    CHECK(again.userLayer().changes.size() == 3);
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("Layout: the user's changes of SOLID/ASSEMBLE also applied to ASSEMBLY/ASSEMBLE"))
            .size() == 1);
  QSettings().remove(CommandLayoutStore::settingsKey());
}

int assembleOnSolidTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("assemble_on_solid"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().remove(CommandLayoutStore::settingsKey());
  defaultTests();
  storeTests(directory.path());
  upgradeTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(assembleOnSolidTests);
