// SPDX-License-Identifier: MIT
// The Mesh tab (mitcad#5250, GitHub #1711): a user layer of an earlier
// version keeps its changes of Solid's Mesh menu and of Convert Mesh and has
// them on the Mesh tab too, once (LayoutUserLayer::migrateMeshTab), through
// restarts.
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"

#include <algorithm>
#include <initializer_list>
#include <cstdio>
#include <vector>

#include <QCoreApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mesh_tab.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandLayout;
using mitcad::CommandLayoutStore;
using mitcad::LayoutChange;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;
using Op = mitcad::LayoutChange::Op;

const QString kMesh = QStringLiteral("MESH");
const QString kSolidMenu = QStringLiteral("SOLID/MODIFY/Mesh");
const QString kModify = QStringLiteral("SOLID/MODIFY");
const QString kConvert = QStringLiteral("solid.convert_mesh");

QStringList logged;
void collect(QtMsgType, const QMessageLogContext&, const QString& message) { logged.append(message); }

QStringList ids(std::initializer_list<const char*> list) {
  QStringList out;
  for (const char* id : list) {
    out << QString::fromLatin1(id);
  }
  return out;
}

// The command ids of a place, in order (its submenus' too unless `top`),
// and those with a button.
QStringList idsOf(const std::vector<LayoutEntry>* entries, bool buttons = false, bool top = false) {
  QStringList found;
  if (entries == nullptr) {
    return found;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command && (!buttons || entry.button)) {
      found.append(entry.id);
    } else if (entry.kind == LayoutEntry::Kind::Submenu && !top) {
      found += idsOf(&entry.entries, buttons);
    }
  }
  return found;
}

LayoutChange change(Op op, const QString& place, const char* id, const char* after = "") {
  LayoutChange made;
  made.op = op;
  made.place = place;
  made.id = QString::fromLatin1(id);
  made.after = QString::fromLatin1(after);
  return made;
}

int countOf(const LayoutUserLayer& layer, Op op, const QString& place, const QString& id) {
  return static_cast<int>(std::count_if(layer.changes.begin(), layer.changes.end(), [&](const LayoutChange& each) {
    return each.op == op && each.place == place && each.id == id;
  }));
}

void migrationTests() {
  CommandLayoutStore store;
  const CommandLayout& defaults = store.defaults();
  // A layer of the version before the Mesh tab.
  LayoutUserLayer layer;
  layer.changes.push_back(change(Op::Hide, kSolidMenu, "solid.mesh_decimate"));
  LayoutChange button = change(Op::Button, kModify, "solid.convert_mesh");
  button.on = true;
  layer.changes.push_back(button);
  layer.changes.push_back(change(Op::Add, kModify, "solid.loft", "solid.convert_mesh"));
  LayoutChange order;
  order.op = Op::Order;
  order.place = kSolidMenu;
  order.ids = ids({"solid.mesh_smooth", "solid.mesh_repair", "solid.mesh_section"});
  layer.changes.push_back(order);
  layer.changes.push_back(change(Op::Add, kSolidMenu, "solid.sweep", "solid.mesh_segment"));
  layer.changes.push_back(change(Op::Hide, QStringLiteral("SOLID/CREATE"), "solid.rib"));
  layer.pins.insert(QStringLiteral("SOLID"), ids({"solid.mesh_align", "solid.loft", "solid.mesh_offset@MODIFY"}));

  CHECK(layer.migrateMeshTab(defaults));
  // Convert Mesh's button follows it into Solid's menu, its split button
  // there; Loft, added after it, after Wrap Body (where Convert Mesh was).
  CHECK(countOf(layer, Op::Button, kSolidMenu, kConvert) == 1);
  CHECK(countOf(layer, Op::Button, kModify, kConvert) == 0);
  const auto loft = std::find_if(layer.changes.begin(), layer.changes.end(), [](const LayoutChange& each) {
    return each.op == Op::Add && each.id == QStringLiteral("solid.loft");
  });
  CHECK(loft != layer.changes.end() && loft->place == kModify && loft->after == QStringLiteral("solid.wrap_body"));
  // The menu's changes kept and given to the Mesh tab's groups.
  CHECK(countOf(layer, Op::Hide, kSolidMenu, QStringLiteral("solid.mesh_decimate")) == 1);
  CHECK(countOf(layer, Op::Hide, QStringLiteral("MESH/REPAIR"), QStringLiteral("solid.mesh_decimate")) == 1);
  CHECK(countOf(layer, Op::Hide, QStringLiteral("SOLID/CREATE"), QStringLiteral("solid.rib")) == 1);
  const CommandLayout applied = layer.applied(defaults);
  CHECK(!idsOf(applied.entries(kSolidMenu)).contains(QStringLiteral("solid.mesh_decimate")));
  CHECK(applied.hasButton(kSolidMenu, kConvert));
  CHECK(idsOf(applied.entries(QStringLiteral("MESH/REPAIR"))) ==
        ids({"solid.mesh_smooth", "solid.mesh_repair", "solid.mesh_remove"}));
  const QStringList modify = idsOf(applied.entries(QStringLiteral("MESH/MODIFY")));
  CHECK(modify.size() == 6 && modify.last() == QStringLiteral("solid.sweep") &&
        modify.at(4) == QStringLiteral("solid.mesh_segment"));
  // One command of the order in Convert: no order there.
  CHECK(idsOf(applied.entries(QStringLiteral("MESH/CONVERT"))) ==
        idsOf(defaults.entries(QStringLiteral("MESH/CONVERT"))));
  const QStringList solid = idsOf(applied.entries(kModify), false, true);
  CHECK(solid.indexOf(QStringLiteral("solid.loft")) == solid.indexOf(QStringLiteral("solid.wrap_body")) + 1);
  // A mesh tool pinned to Solid stays in Solid › Modify.
  CHECK(layer.pins.value(QStringLiteral("SOLID")) ==
        ids({"solid.mesh_align@MODIFY", "solid.loft", "solid.mesh_offset@MODIFY"}));

  // Once: a second run changes nothing.
  const std::size_t count = layer.changes.size();
  CHECK(!layer.migrateMeshTab(defaults));
  CHECK(layer.changes.size() == count);

  // A default without the Mesh tab: nothing.
  CommandLayout without = defaults;
  without.tabs.erase(std::remove_if(without.tabs.begin(), without.tabs.end(),
                                    [](const mitcad::LayoutTab& tab) { return tab.key == kMesh; }),
                     without.tabs.end());
  LayoutUserLayer untouched;
  untouched.changes.push_back(change(Op::Hide, kSolidMenu, "solid.mesh_decimate"));
  CHECK(!untouched.migrateMeshTab(without));
  CHECK(untouched.changes.size() == 1);
}

void storeTests() {
  // A layer of version 3, the one before the Mesh tab: Smooth Mesh hidden
  // in Solid's Mesh menu, Convert Mesh in Modify.
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QStringLiteral(R"({"version": 3, "changes": [)"
                                      R"({"op": "hide", "place": "SOLID/MODIFY/Mesh", "id": "solid.mesh_smooth"},)"
                                      R"({"op": "hide", "place": "SOLID/MODIFY", "id": "solid.convert_mesh"}]})"));
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  {
    CommandLayoutStore store;
    const CommandLayout& layout = store.layout();
    CHECK(!idsOf(layout.entries(kSolidMenu)).contains(QStringLiteral("solid.mesh_smooth")));
    CHECK(!idsOf(layout.entries(kSolidMenu)).contains(kConvert));
    CHECK(!idsOf(layout.entries(QStringLiteral("MESH/REPAIR"))).contains(QStringLiteral("solid.mesh_smooth")));
    CHECK(!idsOf(layout.entries(QStringLiteral("MESH/CONVERT"))).contains(kConvert));
    CHECK(store.userLayer().changes.size() == 4);
    const QJsonObject saved =
        QJsonDocument::fromJson(QSettings().value(CommandLayoutStore::settingsKey()).toString().toUtf8()).object();
    CHECK(saved.value(QStringLiteral("version")).toInt() == LayoutUserLayer::kVersion);
    // The user shows Convert Mesh on the Mesh tab again.
    LayoutUserLayer layer = store.userLayer();
    layer.changes.erase(std::remove_if(layer.changes.begin(), layer.changes.end(),
                                       [](const LayoutChange& each) {
                                         return each.place == QStringLiteral("MESH/CONVERT");
                                       }),
                        layer.changes.end());
    store.setUserLayer(layer);
  }
  // Two restarts: given once, the user's later change kept.
  for (int start = 0; start < 2; ++start) {
    CommandLayoutStore again;
    CHECK(idsOf(again.layout().entries(QStringLiteral("MESH/CONVERT"))).contains(kConvert));
    CHECK(!idsOf(again.layout().entries(kSolidMenu)).contains(kConvert));
    CHECK(again.userLayer().changes.size() == 3);
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("Layout: the user's changes of SOLID/MODIFY/Mesh also applied to the MESH tab"))
            .size() == 1);
  // Version 3 already has the File menu of mitcad#2628: not moved again.
  CHECK(logged.filter(QStringLiteral("moved to the File menu")).isEmpty());

  // A layer of this version: a change of Solid's menu is the menu's own.
  QSettings().setValue(
      CommandLayoutStore::settingsKey(),
      QStringLiteral(R"({"version": %1, "changes": [)"
                     R"({"op": "hide", "place": "SOLID/MODIFY/Mesh", "id": "solid.mesh_smooth"}]})")
          .arg(LayoutUserLayer::kVersion));
  {
    CommandLayoutStore store;
    CHECK(store.userLayer().changes.size() == 1);
    CHECK(idsOf(store.layout().entries(QStringLiteral("MESH/REPAIR"))).contains(QStringLiteral("solid.mesh_smooth")));
  }
  QSettings().remove(CommandLayoutStore::settingsKey());
}

int meshTabTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("mesh_tab"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  QSettings().remove(CommandLayoutStore::settingsKey());
  migrationTests();
  storeTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(meshTabTests);
