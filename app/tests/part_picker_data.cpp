// SPDX-License-Identifier: MIT
// The part picker's data (mitcad#418): the order of parts and groups with
// stars (starred first, starred groups first in Favourites, stable within
// each class), the stars of configuration rows (mitcad#491), the stars'
// round trip through the settings (an INI file in a folder of the test's
// own), the groups' tree of two libraries' parts (mitcad#527: shared
// groups by name, a part in two groups listed once, a group's star over
// its subtree; the stars of groups that moved, mitcad#6930) and the
// design's used library parts read from the model's
// `library_usage` answer (core/model-tests/links/src/library_tests.rs and
// build/source_tests.rs check the model's side), the grid's Supplier
// filter (mitcad#949), its Units filter (mitcad#7713) and its Standards
// filter (mitcad#7833), the License list and what an empty list says and
// offers (mitcad#7929), and what a search asks for in the interface's
// language (mitcad#7930; core/vcs/src/tests/library/own_words_7930.rs checks
// what it finds). What Connection's and Connector's pickers list of an answer
// (mitcad#8172), and what they and Connector's panel say where nothing fits or a
// library cannot be read.
#include "UnitTests.hpp"
#include "library/EmptyList.hpp"
#include "library/JunctionParts.hpp"
#include "library/LicenseChoices.hpp"
#include "library/PartFavourites.hpp"
#include "library/PartGroups.hpp"
#include "library/PartRegions.hpp"
#include "library/PartSearch.hpp"
#include "library/PartSuppliers.hpp"
#include "library/PartUnits.hpp"
#include "library/UsedParts.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "part_picker_data.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model that answers `library_usage` with a fixed answer, or refuses it.
class FakeModel : public CommandContext {
public:
  QJsonObject answer;
  bool refuses = false;
  mutable QJsonObject asked;

  QJsonValue query(const QJsonObject& query) const override {
    asked = query;
    if (refuses) {
      throw std::runtime_error("unknown variant `library_usage`");
    }
    return answer;
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

void usedPartsTests() {
  FakeModel model;
  model.answer = QJsonObject{
      {QStringLiteral("parts"),
       QJsonArray{QJsonObject{{QStringLiteral("library"), QStringLiteral("parts")},
                              {QStringLiteral("url"), QStringLiteral("https://example.org/parts.git")},
                              {QStringLiteral("component"), QStringLiteral("p30")},
                              {QStringLiteral("count"), 4}},
                  QJsonObject{{QStringLiteral("library"), QStringLiteral("parts")},
                              {QStringLiteral("url"), QStringLiteral("")},
                              {QStringLiteral("component"), QStringLiteral("nut-m6")},
                              {QStringLiteral("count"), 1}},
                  // A timber family used in two sizes (mitcad#518): the
                  // component's total and each row's uses; a row with no
                  // name or no uses is left out.
                  QJsonObject{{QStringLiteral("library"), QStringLiteral("timber")},
                              {QStringLiteral("url"), QStringLiteral("")},
                              {QStringLiteral("component"), QStringLiteral("dimensioned-48")},
                              {QStringLiteral("count"), 37},
                              {QStringLiteral("rows"),
                               QJsonArray{QJsonObject{{QStringLiteral("config"), QStringLiteral("48x98")},
                                                      {QStringLiteral("count"), 35}},
                                          QJsonObject{{QStringLiteral("config"), QStringLiteral("48x48")},
                                                      {QStringLiteral("count"), 2}},
                                          QJsonObject{{QStringLiteral("config"), QStringLiteral("")},
                                                      {QStringLiteral("count"), 4}},
                                          QJsonObject{{QStringLiteral("config"), QStringLiteral("48x198")},
                                                      {QStringLiteral("count"), 0}}}}},
                  // Not a part: left out.
                  QJsonObject{{QStringLiteral("library"), QStringLiteral("parts")}}}}};
  const QList<UsedPart> parts = usedLibraryParts(model);
  CHECK(model.asked.value(QStringLiteral("query")).toString() == QStringLiteral("library_usage"));
  CHECK(parts.size() == 3);
  if (parts.size() == 3) {
    CHECK(parts[0].library == QStringLiteral("parts"));
    CHECK(parts[0].url == QStringLiteral("https://example.org/parts.git"));
    CHECK(parts[0].component == QStringLiteral("p30"));
    CHECK(parts[0].count == 4);
    CHECK(parts[0].rows.isEmpty());
    CHECK(parts[1].component == QStringLiteral("nut-m6"));
    CHECK(parts[1].url.isEmpty());
    CHECK(parts[1].count == 1);
    CHECK(parts[2].component == QStringLiteral("dimensioned-48"));
    CHECK(parts[2].count == 37);
    CHECK(parts[2].rows.size() == 2);
    if (parts[2].rows.size() == 2) {
      CHECK(parts[2].rows[0].config == QStringLiteral("48x98"));
      CHECK(parts[2].rows[0].count == 35);
      CHECK(parts[2].rows[1].config == QStringLiteral("48x48"));
      CHECK(parts[2].rows[1].count == 2);
    }
  }
  // The tiles' counts per size (mitcad#518): the size's own uses, none for
  // the sizes the design does not use, the component's total for a part
  // without rows.
  UsedCounts counts;
  counts.set(parts);
  const QString timber = QStringLiteral("timber");
  const QString family = QStringLiteral("dimensioned-48");
  CHECK(counts.of(timber, family, QStringLiteral("48x98")) == 35);
  CHECK(counts.of(timber, family, QStringLiteral("48x48")) == 2);
  CHECK(counts.of(timber, family, QStringLiteral("48x198")) == 0);
  CHECK(counts.of(timber, family) == 37);
  CHECK(counts.of(QStringLiteral("parts"), QStringLiteral("p30")) == 4);
  CHECK(counts.of(QStringLiteral("parts"), QStringLiteral("p40")) == 0);
  // Uses placed without a row are the default row's.
  CHECK(counts.of(timber, family, QStringLiteral("48x98"), true) == 35);
  UsedPart mixed;
  mixed.library = timber;
  mixed.component = QStringLiteral("batten");
  mixed.count = 6;
  mixed.rows.append({QStringLiteral("28x70"), 2});
  counts.set({mixed});
  CHECK(counts.of(timber, QStringLiteral("batten"), QStringLiteral("28x70")) == 2);
  CHECK(counts.of(timber, QStringLiteral("batten"), QStringLiteral("28x95"), true) == 4);
  CHECK(counts.of(timber, QStringLiteral("batten"), QStringLiteral("28x95"), false) == 0);
  CHECK(counts.of(timber, QStringLiteral("batten")) == 6);
  counts.set({});
  CHECK(counts.of(timber, QStringLiteral("batten")) == 0);
  // A design without library parts, and a model that refuses the query.
  model.answer = QJsonObject{{QStringLiteral("parts"), QJsonArray()}};
  CHECK(usedLibraryParts(model).isEmpty());
  model.refuses = true;
  CHECK(usedLibraryParts(model).isEmpty());
}

QList<OrderedPart> sampleParts() {
  return {
      {QStringLiteral("parts"), QStringLiteral("p30"), QStringLiteral("profiles"), QString(), false},   // 0
      {QStringLiteral("parts"), QStringLiteral("m6x12"), QStringLiteral("screws"), QString(), false},   // 1
      {QStringLiteral("parts"), QStringLiteral("p40"), QStringLiteral("profiles"), QString(), false},   // 2
      {QStringLiteral("other"), QStringLiteral("m6x12"), QStringLiteral("screws"), QString(), false},   // 3
      {QStringLiteral("parts"), QStringLiteral("nut-m6"), QStringLiteral("nuts"), QString(), false},    // 4
      {QStringLiteral("parts"), QStringLiteral("m6x16"), QStringLiteral("screws"), QString(), false},   // 5
  };
}

void orderAndSettingsTests() {
  PartFavourites& favourites = PartFavourites::instance();
  const QList<OrderedPart> parts = sampleParts();
  // Nothing starred: the given order.
  CHECK(pickerOrder(parts, false) == (QList<int>{0, 1, 2, 3, 4, 5}));
  CHECK(groupOrder({QStringLiteral("profiles"), QStringLiteral("screws"), QStringLiteral("nuts")}) ==
        (QStringList{QStringLiteral("profiles"), QStringLiteral("screws"), QStringLiteral("nuts")}));

  int changes = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&favourites, &PartFavourites::changed, [&changes] { ++changes; });
  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("nut-m6"), true);
  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("p40"), true);
  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("m6x16"), true);
  // Starring again changes nothing.
  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("p40"), true);
  CHECK(changes == 3);
  QObject::disconnect(counting);
  // Keyed by library and component: the other library's m6x12 is not the
  // starred one.
  CHECK(favourites.starred(QStringLiteral("parts"), QStringLiteral("m6x16")));
  CHECK(!favourites.starred(QStringLiteral("other"), QStringLiteral("m6x16")));
  // Starred first, each class in the given order.
  CHECK(pickerOrder(parts, false) == (QList<int>{2, 4, 5, 0, 1, 3}));

  // A starred group comes first among the groups, and in Favourites its
  // parts first among the starred ones; elsewhere the group changes nothing.
  favourites.setGroupStarred(QStringLiteral("screws"), true);
  CHECK(favourites.groupStarred(QStringLiteral("screws")));
  CHECK(groupOrder({QStringLiteral("profiles"), QStringLiteral("screws"), QStringLiteral("nuts")}) ==
        (QStringList{QStringLiteral("screws"), QStringLiteral("profiles"), QStringLiteral("nuts")}));
  CHECK(pickerOrder(parts, true) == (QList<int>{5, 2, 4, 0, 1, 3}));
  CHECK(pickerOrder(parts, false) == (QList<int>{2, 4, 5, 0, 1, 3}));
  CHECK(pickerOrder({}, true).isEmpty());

  // The stars are in the settings: another reader finds them, in the order
  // they were starred.
  {
    const PartFavourites reread;
    CHECK(reread.starred(QStringLiteral("parts"), QStringLiteral("p40")));
    CHECK(reread.groupStarred(QStringLiteral("screws")));
    CHECK(!reread.groupStarred(QStringLiteral("nuts")));
    const QList<PartStar> expected{{QStringLiteral("parts"), QStringLiteral("nut-m6"), QString()},
                                   {QStringLiteral("parts"), QStringLiteral("p40"), QString()},
                                   {QStringLiteral("parts"), QStringLiteral("m6x16"), QString()}};
    CHECK(reread.starredParts() == expected);
  }
  CHECK(QSettings().value(QStringLiteral("partPicker/starredParts")).isValid());

  // Unstarred, and read back so.
  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("p40"), false);
  favourites.setGroupStarred(QStringLiteral("screws"), false);
  CHECK(!favourites.starred(QStringLiteral("parts"), QStringLiteral("p40")));
  CHECK(pickerOrder(parts, true) == (QList<int>{4, 5, 0, 1, 2, 3}));
  {
    const PartFavourites reread;
    CHECK(!reread.starred(QStringLiteral("parts"), QStringLiteral("p40")));
    CHECK(!reread.groupStarred(QStringLiteral("screws")));
    CHECK(reread.starredParts().size() == 2);
  }
  // Settings written by hand with damage: what can be read is kept.
  QSettings().setValue(QStringLiteral("partPicker/starredParts"),
                       QByteArray(R"([{"library":"parts","component":"p30"},{"library":""},"x",)"
                                  R"({"library":"parts","component":"p30"}])"));
  {
    const PartFavourites reread;
    CHECK(reread.starredParts().size() == 1);
    CHECK(reread.starred(QStringLiteral("parts"), QStringLiteral("p30")));
  }
  QSettings().setValue(QStringLiteral("partPicker/starredParts"), QByteArray("not json"));
  CHECK(PartFavourites().starredParts().isEmpty());

  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("nut-m6"), false);
  favourites.setStarred(QStringLiteral("parts"), QStringLiteral("m6x16"), false);
  CHECK(favourites.starredParts().isEmpty());
}

// A timber family's sizes, each a tile of its own (mitcad#484), its
// default row 48x148, and a part without rows.
QList<OrderedPart> timberTiles() {
  const QString library = QStringLiteral("timber");
  const QString family = QStringLiteral("dimensioned-48");
  const QString group = QStringLiteral("dimensioned-timber");
  return {
      {library, family, group, QStringLiteral("48x98"), false},                // 0
      {library, family, group, QStringLiteral("48x148"), true},                // 1
      {library, family, group, QStringLiteral("48x198"), false},               // 2
      {library, QStringLiteral("batten-28"), group, QString(), false},         // 3
  };
}

// The tiles of `parts` starred.
QList<int> starredOf(const PartFavourites& favourites, const QList<OrderedPart>& parts) {
  QList<int> starred;
  for (int i = 0; i < parts.size(); ++i) {
    const OrderedPart& part = parts.at(i);
    if (favourites.starred(part.library, part.component, part.row, part.defaultRow)) {
      starred << i;
    }
  }
  return starred;
}

// Stars of configuration rows (mitcad#491): a star stars one size, an old
// star without a row marks only the default row, a part without rows keeps
// its star as it was.
void rowTests() {
  PartFavourites& favourites = PartFavourites::instance();
  const QList<OrderedPart> tiles = timberTiles();
  const QString library = QStringLiteral("timber");
  const QString family = QStringLiteral("dimensioned-48");
  CHECK(favourites.starredParts().isEmpty());

  // One size starred: only its tile, first; the family without a row is not.
  favourites.setStarred(library, family, QStringLiteral("48x198"), false, true);
  CHECK(starredOf(favourites, tiles) == (QList<int>{2}));
  CHECK(!favourites.starred(library, family));
  CHECK(pickerOrder(tiles, false) == (QList<int>{2, 0, 1, 3}));
  CHECK(pickerOrder(tiles, true) == (QList<int>{2, 0, 1, 3}));
  // Kept with its row: another reader finds that size only.
  {
    const PartFavourites reread;
    CHECK(reread.starredParts() == (QList<PartStar>{{library, family, QStringLiteral("48x198")}}));
    CHECK(starredOf(reread, tiles) == (QList<int>{2}));
  }
  CHECK(QSettings().value(QStringLiteral("partPicker/starredParts")).toByteArray().contains("\"row\":\"48x198\""));
  // A second size, then the first one's star off: the second stays.
  favourites.setStarred(library, family, QStringLiteral("48x98"), false, true);
  CHECK(starredOf(favourites, tiles) == (QList<int>{0, 2}));
  favourites.setStarred(library, family, QStringLiteral("48x198"), false, false);
  CHECK(starredOf(favourites, tiles) == (QList<int>{0}));
  favourites.setStarred(library, family, QStringLiteral("48x98"), false, false);
  CHECK(favourites.starredParts().isEmpty());

  // Stars kept before mitcad#491, without rows: the family's marks only its
  // default row; the part without rows is starred as before.
  QSettings().setValue(QStringLiteral("partPicker/starredParts"),
                       QByteArray(R"([{"library":"timber","component":"dimensioned-48"},)"
                                  R"({"library":"timber","component":"batten-28"}])"));
  {
    const PartFavourites reread;
    CHECK(reread.starredParts().size() == 2);
    CHECK(starredOf(reread, tiles) == (QList<int>{1, 3}));
    CHECK(reread.starred(library, QStringLiteral("batten-28")));
    CHECK(reread.starred(library, family, QStringLiteral("48x148"), true));
    CHECK(!reread.starred(library, family, QStringLiteral("48x98"), false));
    CHECK(!reread.starred(library, family, QStringLiteral("48x198"), false));
  }
  // The same in the picker's order (the old stars made here as they were
  // kept: without a row).
  favourites.setStarred(library, family, true);
  favourites.setStarred(library, QStringLiteral("batten-28"), true);
  CHECK(starredOf(favourites, tiles) == (QList<int>{1, 3}));
  CHECK(pickerOrder(tiles, false) == (QList<int>{1, 3, 0, 2}));
  // Starring the default row again changes nothing; its star off turns the
  // old star off too; the part without rows keeps its own.
  int changes = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&favourites, &PartFavourites::changed, [&changes] { ++changes; });
  favourites.setStarred(library, family, QStringLiteral("48x148"), true, true);
  CHECK(changes == 0);
  favourites.setStarred(library, family, QStringLiteral("48x148"), true, false);
  CHECK(changes == 1);
  QObject::disconnect(counting);
  CHECK(starredOf(favourites, tiles) == (QList<int>{3}));
  CHECK(!favourites.starred(library, family));
  CHECK(favourites.starredParts() == (QList<PartStar>{{library, QStringLiteral("batten-28"), QString()}}));
  // Groups' stars as before.
  favourites.setGroupStarred(QStringLiteral("dimensioned-timber"), true);
  CHECK(pickerOrder(tiles, true) == (QList<int>{3, 0, 1, 2}));
  favourites.setGroupStarred(QStringLiteral("dimensioned-timber"), false);
  favourites.setStarred(library, QStringLiteral("batten-28"), false);
  CHECK(favourites.starredParts().isEmpty());
}

PartGroupPath group(const QString& category, const QStringList& names, const QList<int>& order) {
  return PartGroupPath{category, names, order};
}

// The groups' tree from two libraries' parts (mitcad#527), as
// `library_search` gives their groups: the first library's Wood (a parent
// by id), a slot screw in two groups (Slot profile and General fasteners),
// a nut, a category of no name; the second library's "wood" (the same
// group by its name, any case) with its sheets, and a Workshop of its own.
void groupTreeTests() {
  CHECK(groupKey({QStringLiteral(" Wood "), QStringLiteral("Dimensioned  timber")}) ==
        QStringLiteral("wood/dimensioned timber"));
  CHECK(groupLabel(QStringLiteral("linear-parts")) == QStringLiteral("Linear parts"));
  CHECK(groupLabel(QStringLiteral("Sheets")) == QStringLiteral("Sheets"));
  CHECK(groupLabel(QStringLiteral("M5 nuts")) == QStringLiteral("M5 nuts"));

  // The parts: their groups, the first their home.
  const QList<QList<PartGroupPath>> parts{
      // 0: a beam of the first library
      {group(QStringLiteral("timber"), {QStringLiteral("Wood"), QStringLiteral("Dimensioned timber")}, {0, 1})},
      // 1: a slot screw in two groups
      {group(QStringLiteral("slot-screws"), {QStringLiteral("Slot profile"), QStringLiteral("Screws")}, {3, 3}),
       group(QStringLiteral("general-screws"), {QStringLiteral("General fasteners"), QStringLiteral("Screws")},
             {4, 4})},
      // 2: a nut
      {group(QStringLiteral("nuts"), {QStringLiteral("General fasteners"), QStringLiteral("Nuts")}, {5, 5})},
      // 3: a category of no name
      {group(QStringLiteral("linear-parts"), {QStringLiteral("linear-parts")}, {9})},
      // 4: the second library's sheets in its "wood"
      {group(QStringLiteral("sheets"), {QStringLiteral("wood"), QStringLiteral("Sheets")}, {0, 1})},
      // 5: its workshop
      {group(QStringLiteral("workshop"), {QStringLiteral("Workshop")}, {2})},
  };
  PartGroupTree tree;
  for (const QList<PartGroupPath>& groups : parts) {
    for (const PartGroupPath& one : groups) {
      tree.add(one);
    }
  }
  tree.finish();
  // The top groups by the libraries' order, then by name; one Wood.
  CHECK(tree.top() == (QStringList{QStringLiteral("wood"), QStringLiteral("workshop"), QStringLiteral("slot profile"),
                                   QStringLiteral("general fasteners"), QStringLiteral("linear-parts")}));
  const PartGroupTree::Node* wood = tree.node(QStringLiteral("wood"));
  CHECK(wood != nullptr);
  if (wood != nullptr) {
    CHECK(wood->name == QStringLiteral("Wood"));
    CHECK(wood->parent.isEmpty());
    CHECK(wood->children ==
          (QStringList{QStringLiteral("wood/dimensioned timber"), QStringLiteral("wood/sheets")}));
  }
  const PartGroupTree::Node* screws = tree.node(QStringLiteral("general fasteners/screws"));
  CHECK(screws != nullptr);
  if (screws != nullptr) {
    CHECK(screws->name == QStringLiteral("Screws"));
    CHECK(screws->path == QStringLiteral("General fasteners/Screws"));
    CHECK(screws->parent == QStringLiteral("general fasteners"));
    CHECK(screws->categories == QStringList{QStringLiteral("general-screws")});
    CHECK(screws->group.names == (QStringList{QStringLiteral("General fasteners"), QStringLiteral("Screws")}));
  }
  const PartGroupTree::Node* linear = tree.node(QStringLiteral("linear-parts"));
  CHECK(linear != nullptr && linear->name == QStringLiteral("Linear parts") && linear->children.isEmpty());
  CHECK(tree.subtree(QStringLiteral("general fasteners")) ==
        (QStringList{QStringLiteral("general fasteners"), QStringLiteral("general fasteners/screws"),
                     QStringLiteral("general fasteners/nuts")}));
  CHECK(tree.subtree(QStringLiteral("no such group")).isEmpty());
  CHECK(!tree.contains(QStringLiteral("screws")));

  // A group lists its own parts and its subgroups', each part once: the
  // slot screw in both of its groups and once in General fasteners.
  const auto members = [&parts](const QString& key) {
    QList<int> in;
    for (int i = 0; i < parts.size(); ++i) {
      if (inGroup(parts.at(i), key)) {
        in << i;
      }
    }
    return in;
  };
  CHECK(members(QStringLiteral("wood")) == (QList<int>{0, 4}));
  CHECK(members(QStringLiteral("wood/sheets")) == QList<int>{4});
  CHECK(members(QStringLiteral("slot profile/screws")) == QList<int>{1});
  CHECK(members(QStringLiteral("general fasteners/screws")) == QList<int>{1});
  CHECK(members(QStringLiteral("general fasteners")) == (QList<int>{1, 2}));
  CHECK(members(QStringLiteral("general")).isEmpty());
  CHECK(members(QString()).isEmpty());

  // Stars: a group's star stars its subtree (one change); in Favourites a
  // part listed once, first when any of its groups is starred.
  PartFavourites& favourites = PartFavourites::instance();
  const QString library = QStringLiteral("parts");
  QList<OrderedPart> order;
  QList<QStringList> groups;
  const QStringList components{QStringLiteral("beam"), QStringLiteral("slot-screw"), QStringLiteral("nut"),
                               QStringLiteral("rail"), QStringLiteral("plywood"), QStringLiteral("clamp")};
  for (int i = 0; i < parts.size(); ++i) {
    QStringList keys;
    for (const PartGroupPath& one : parts.at(i)) {
      keys << groupKey(one.names);
    }
    order.append({library, components.at(i), keys.first(), QString(), false});
    groups.append(keys);
  }
  favourites.setStarred(library, QStringLiteral("nut"), true);
  favourites.setStarred(library, QStringLiteral("slot-screw"), true);
  CHECK(pickerOrder(order, true, groups) == (QList<int>{1, 2, 0, 3, 4, 5}));
  int changes = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&favourites, &PartFavourites::changed, [&changes] { ++changes; });
  favourites.setGroupsStarred(tree.subtree(QStringLiteral("general fasteners")), true);
  CHECK(changes == 1);
  CHECK(favourites.groupStarred(QStringLiteral("general fasteners/nuts")));
  // The nut's group and the screw's second group are starred: both first,
  // the screw once, in the given order.
  CHECK(pickerOrder(order, true, groups) == (QList<int>{1, 2, 0, 3, 4, 5}));
  // Only by its home group the screw would not be first.
  CHECK(pickerOrder(order, true) == (QList<int>{2, 1, 0, 3, 4, 5}));
  favourites.setGroupsStarred(tree.subtree(QStringLiteral("general fasteners")), false);
  favourites.setGroupsStarred(tree.subtree(QStringLiteral("general fasteners")), false);
  CHECK(changes == 2);
  QObject::disconnect(counting);
  CHECK(!favourites.groupStarred(QStringLiteral("general fasteners")));
  {
    const PartFavourites reread;
    CHECK(!reread.groupStarred(QStringLiteral("general fasteners/screws")));
  }
  favourites.setStarred(library, QStringLiteral("nut"), false);
  favourites.setStarred(library, QStringLiteral("slot-screw"), false);
  CHECK(favourites.starredParts().isEmpty());
}

// The stars of groups that the curators moved (mitcad#6930): each goes to
// its group's place now, once, in its order; a star of a group that is gone
// stays stored; kept in the settings, one change.
void movedGroupStarTests() {
  PartFavourites& favourites = PartFavourites::instance();
  CHECK(favourites.starredGroups().isEmpty());
  const QString lite = QStringLiteral("workshop/opengrid/lite");
  favourites.setGroupsStarred({QStringLiteral("opengrid lite"), QStringLiteral("gone"), lite,
                               QStringLiteral("opengrid")},
                              true);
  int changes = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&favourites, &PartFavourites::changed, [&changes] { ++changes; });
  const QHash<QString, QString> moved{
      {QStringLiteral("opengrid lite"), lite},
      {QStringLiteral("opengrid"), QStringLiteral("workshop/opengrid/standard")},
      {QStringLiteral("not starred"), QStringLiteral("elsewhere")}};
  favourites.moveGroups(moved);
  const QStringList now{lite, QStringLiteral("gone"), QStringLiteral("workshop/opengrid/standard")};
  CHECK(favourites.starredGroups() == now);
  CHECK(!favourites.groupStarred(QStringLiteral("opengrid")));
  CHECK(PartFavourites().starredGroups() == now);
  // Again, and without a word of where a group went: nothing changes.
  favourites.moveGroups(moved);
  favourites.moveGroups({});
  CHECK(changes == 1);
  CHECK(favourites.groupStarred(QStringLiteral("gone")));
  QObject::disconnect(counting);
  favourites.setGroupsStarred(now, false);
  CHECK(favourites.starredGroups().isEmpty());
}

// The grid's Supplier filter (mitcad#949): a component's suppliers from
// library_search (its rows' and its own), a tile of one row's, the filter's
// choices, a component no row of which the supplier sells hidden, and the
// choice kept in the settings; the shops chosen in Preferences as the
// filter's default and as one entry of several suppliers (mitcad#950).
void supplierFilterTests() {
  const QJsonObject screw{
      {QStringLiteral("id"), QStringLiteral("iso4762")},
      {QStringLiteral("suppliers"),
       QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("wurth")}, {QStringLiteral("name"), QStringLiteral("Würth")}},
                  QJsonObject{{QStringLiteral("id"), QStringLiteral("etra")}, {QStringLiteral("name"), QStringLiteral("Etra")}}}}};
  QJsonObject nut{{QStringLiteral("id"), QStringLiteral("iso4032")}};
  nut.insert(QStringLiteral("suppliers"),
             QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("etra")}, {QStringLiteral("name"), QStringLiteral("Etra")}}});
  // A BUILD part of a maker of its own, without rows' articles.
  const QJsonObject profile{{QStringLiteral("id"), QStringLiteral("profile-30")},
                            {QStringLiteral("supplier"), QStringLiteral("Profiles Inc")}};
  const QJsonObject washer{{QStringLiteral("id"), QStringLiteral("iso7089")}};
  const QList<PartSupplier> screwSuppliers = componentSuppliers(screw);
  CHECK(screwSuppliers.size() == 2 && screwSuppliers.first().name == QStringLiteral("Würth"));
  const QList<PartSupplier> profileSuppliers = componentSuppliers(profile);
  CHECK(profileSuppliers.size() == 1 && profileSuppliers.first().id == QStringLiteral("Profiles Inc"));
  CHECK(componentSuppliers(washer).isEmpty());
  // The choices: each supplier once, by name.
  const QList<QList<PartSupplier>> lists{screwSuppliers, componentSuppliers(nut), profileSuppliers,
                                         componentSuppliers(washer)};
  const QList<PartSupplier> choices = supplierChoices(lists);
  QStringList names;
  for (const PartSupplier& one : choices) {
    names << one.name;
  }
  CHECK(names == (QStringList{QStringLiteral("Etra"), QStringLiteral("Profiles Inc"), QStringLiteral("Würth")}));
  // Würth chosen: the nut and the washer are hidden, the screw stays.
  const auto shown = [&lists](const QString& supplier) {
    QList<int> kept;
    for (int i = 0; i < lists.size(); ++i) {
      if (soldBy(lists.at(i), supplier)) {
        kept << i;
      }
    }
    return kept;
  };
  CHECK(shown(QStringLiteral("wurth")) == QList<int>{0});
  CHECK(shown(QStringLiteral("etra")) == (QList<int>{0, 1}));
  CHECK(shown(QString()) == (QList<int>{0, 1, 2, 3}));
  CHECK(supplierNames(screwSuppliers) == QStringLiteral("Würth, Etra"));
  // A tile of one row: that row's suppliers, then the component's own.
  const QJsonObject table{
      {QStringLiteral("rows"),
       QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("M6x8")},
                              {QStringLiteral("supplier_parts"),
                               QJsonArray{QJsonObject{{QStringLiteral("supplier"), QStringLiteral("wurth")},
                                                      {QStringLiteral("supplier_name"), QStringLiteral("Würth")},
                                                      {QStringLiteral("part_number"), QStringLiteral("0084 6 8")}}}}},
                  QJsonObject{{QStringLiteral("name"), QStringLiteral("M6x10")}}}}};
  const QList<PartSupplier> row = rowPartSuppliers(table, QStringLiteral("M6x8"), QStringLiteral("Maker"));
  CHECK(row.size() == 2 && row.first().id == QStringLiteral("wurth") && row.last().id == QStringLiteral("Maker"));
  CHECK(!soldBy(rowPartSuppliers(table, QStringLiteral("M6x10"), QString()), QStringLiteral("wurth")));
  // The choice kept in the settings, All when cleared.
  CHECK(savedSupplierFilter().isEmpty());
  saveSupplierFilter(QStringLiteral("wurth"));
  CHECK(savedSupplierFilter() == QStringLiteral("wurth"));
  saveSupplierFilter(QString());
  CHECK(savedSupplierFilter().isEmpty());

  // The shops chosen in Preferences (mitcad#950): several suppliers in one
  // filter hide what none of them sells.
  CHECK(shown(QStringLiteral("wurth|etra")) == (QList<int>{0, 1}));
  CHECK(shown(QStringLiteral("acme|Profiles Inc")) == QList<int>{2});
  // Your shops: an entry only for two or more of them that the list has.
  const PartSupplier yours = yourShopsChoice(choices, {QStringLiteral("etra"), QStringLiteral("acme"),
                                                       QStringLiteral("WURTH")});
  CHECK(yours.id == QStringLiteral("etra|wurth"));
  CHECK(yours.name == QStringLiteral("Your shops (Etra, Würth)"));
  CHECK(yourShopsChoice(choices, {QStringLiteral("wurth"), QStringLiteral("acme")}).id.isEmpty());
  CHECK(yourShopsChoice(choices, {}).id.isEmpty());
  // The entry a filter of several selects: Your shops of those listed, the
  // one listed, else All.
  CHECK(supplierChoiceFor(choices, QStringLiteral("etra|wurth")) == QStringLiteral("etra|wurth"));
  CHECK(supplierChoiceFor(choices, QStringLiteral("acme|wurth")) == QStringLiteral("wurth"));
  CHECK(supplierChoiceFor(choices, QStringLiteral("acme|nobody")).isEmpty());
  CHECK(supplierChoiceFor(choices, QStringLiteral("etra")) == QStringLiteral("etra"));
  // The filters start with the shops until a filter is chosen; All chosen
  // stays All; new shops in Preferences start the filters with them again.
  QSettings().remove(QStringLiteral("partPicker/supplierFilter"));
  CHECK(preferredShops().isEmpty() && savedSupplierFilter().isEmpty());
  savePreferredShops({QStringLiteral("wurth")});
  CHECK(preferredSupplierFilter() == QStringLiteral("wurth"));
  CHECK(savedSupplierFilter() == QStringLiteral("wurth"));
  saveSupplierFilter(QString());
  CHECK(savedSupplierFilter().isEmpty());
  savePreferredShops({QStringLiteral("wurth"), QStringLiteral("etra")});
  CHECK(savedSupplierFilter() == QStringLiteral("wurth|etra"));
  saveSupplierFilter(QStringLiteral("etra"));
  CHECK(savedSupplierFilter() == QStringLiteral("etra"));
  savePreferredShops({});
  CHECK(preferredShops().isEmpty() && savedSupplierFilter().isEmpty());
}

// The grid's Units filter (mitcad#7713): metric or inch components by the
// unit of new designs until the user chooses; what gives no system and what
// is of both always there; how many are hidden, and the groups' counts.
// (core/vcs/src/tests/library_units_7713.rs: which component is which.)
void unitsFilterTests() {
  struct Listed {
    QString name;
    QString system;
    QStringList group;
  };
  const QString screws = QStringLiteral("Screws");
  const QList<Listed> list{
      {QStringLiteral("ISO 10642 screw"), QStringLiteral("metric"), {QStringLiteral("Fasteners"), screws}},
      {QStringLiteral("ASME screw"), QStringLiteral("inch"), {QStringLiteral("Fasteners"), screws}},
      {QStringLiteral("ASME nut"), QStringLiteral("inch"), {QStringLiteral("Fasteners"), QStringLiteral("Nuts")}},
      {QStringLiteral("Hinge"), QString(), {QStringLiteral("Hardware")}},
      {QStringLiteral("G 1/2 elbow"), QStringLiteral("both"), {QStringLiteral("Piping")}}};
  QStringList systems;
  for (const Listed& one : list) {
    systems << one.system;
  }
  const auto counts = [&list](const PartsListing& listing) {
    QList<QList<PartGroupPath>> grouped;
    for (const int at : listing.shown) {
      PartGroupPath path;
      path.names = list.at(at).group;
      path.order = QList<int>(path.names.size(), 0);
      grouped.append(QList<PartGroupPath>{path});
    }
    return groupCounts(grouped);
  };
  const QString fasteners = QStringLiteral("fasteners");
  // Millimetres: the metric ones; the inch screw and the inch nut hidden.
  const UnitsShown metric = savedUnits(QStringLiteral("mm"));
  CHECK(metric == UnitsShown::Metric && unitsOfDesigns(QStringLiteral("m")) == UnitsShown::Metric);
  const PartsListing inMetric = underFilters(systems, {}, metric, StandardsShown::All);
  CHECK(inMetric.shown == (QList<int>{0, 3, 4}));
  CHECK(inMetric.hidden == 2);
  CHECK(counts(inMetric).value(fasteners) == 1 && !counts(inMetric).contains(QStringLiteral("fasteners/nuts")));
  CHECK(counts(inMetric).value(QStringLiteral("piping")) == 1);
  // Inches and feet: the other way round.
  const UnitsShown inch = savedUnits(QStringLiteral("in"));
  CHECK(inch == UnitsShown::Inch && savedUnits(QStringLiteral("ft")) == UnitsShown::Inch);
  const PartsListing inInch = underFilters(systems, {}, inch, StandardsShown::All);
  CHECK(inInch.shown == (QList<int>{1, 2, 3, 4}));
  CHECK(inInch.hidden == 1);
  CHECK(counts(inInch).value(fasteners) == 2);
  // Both: all of them.
  const PartsListing inBoth = underFilters(systems, {}, UnitsShown::Both, StandardsShown::All);
  CHECK(inBoth.shown.size() == list.size() && inBoth.hidden == 0);
  CHECK(counts(inBoth).value(fasteners) == 3);
  // The user's choice, both too, wins over the unit from then on.
  saveUnits(UnitsShown::Inch);
  CHECK(savedUnits(QStringLiteral("mm")) == UnitsShown::Inch);
  saveUnits(UnitsShown::Both);
  CHECK(savedUnits(QStringLiteral("mm")) == UnitsShown::Both);
}

// The grid's Standards filter (mitcad#7833): the components of a region's
// standards, by the system's country until the user chooses; beside Units,
// what either hides counted once. And the name a new placement starts with.
// (core/vcs/src/tests/library_regions_7833.rs: which component is which.)
void standardsFilterTests() {
  struct Listed {
    QString name;
    QString system;
    QStringList regions;
    QStringList group;
  };
  const QString europe = QStringLiteral("europe");
  const QString america = QStringLiteral("north_america");
  const QString metric = QStringLiteral("metric");
  const QString inch = QStringLiteral("inch");
  const QString piping = QStringLiteral("Piping");
  const QList<Listed> list{
      {QStringLiteral("EN flange"), QStringLiteral("both"), {europe}, {piping, QStringLiteral("Flanges")}},
      {QStringLiteral("ISO screw"), metric, {QStringLiteral("international")}, {QStringLiteral("Fasteners")}},
      {QStringLiteral("Hinge"), QString(), {}, {QStringLiteral("Hardware")}},
      {QStringLiteral("ASME flange"), QStringLiteral("both"), {america}, {piping, QStringLiteral("Flanges")}},
      {QStringLiteral("NEMA motor"), inch, {america}, {QStringLiteral("Motors"), QStringLiteral("NEMA")}},
      {QStringLiteral("Hub"), inch, {}, {QStringLiteral("Hardware")}}};
  QStringList systems;
  QList<QStringList> regions;
  for (const Listed& one : list) {
    systems << one.system;
    regions << one.regions;
  }
  const auto shown = [&](UnitsShown units, StandardsShown standards) {
    return underFilters(systems, regions, units, standards).shown;
  };
  CHECK(shown(UnitsShown::Both, StandardsShown::Europe) == (QList<int>{0, 1, 2, 5}));
  CHECK(shown(UnitsShown::Both, StandardsShown::NorthAmerica) == (QList<int>{1, 2, 3, 4, 5}));
  CHECK(shown(UnitsShown::Both, StandardsShown::All).size() == list.size());
  // Metric for Europe: the hub by its units, the flange by its region and
  // the motor by both, once.
  const PartsListing both = underFilters(systems, regions, UnitsShown::Metric, StandardsShown::Europe);
  CHECK(both.shown == (QList<int>{0, 1, 2}));
  CHECK(both.hidden == 3 && both.byUnits == 2 && both.byStandards == 2);
  // Units alone hides.
  const PartsListing units = underFilters(systems, regions, UnitsShown::Metric, StandardsShown::All);
  CHECK(units.hidden == 2 && units.byStandards == 0);
  // The groups' numbers under both; Motors has nothing left for Europe.
  QList<QList<PartGroupPath>> grouped;
  for (const int at : both.shown) {
    PartGroupPath path;
    path.names = list.at(at).group;
    path.order = QList<int>(path.names.size(), 0);
    grouped.append(QList<PartGroupPath>{path});
  }
  const QHash<QString, int> counts = groupCounts(grouped);
  CHECK(counts.value(QStringLiteral("piping")) == 1 && counts.value(QStringLiteral("hardware")) == 1);
  CHECK(!counts.contains(QStringLiteral("motors")));
  // Only the regions there are, the one in use and All.
  CHECK(standardsOffered(regions, StandardsShown::Korea) ==
        (QList<StandardsShown>{StandardsShown::Europe, StandardsShown::NorthAmerica, StandardsShown::Korea,
                               StandardsShown::All}));
  // The country's until the user chooses, then theirs, also when it is the
  // one shown already.
  CHECK(standardsOfCountry(QStringLiteral("fi_FI")) == StandardsShown::Europe);
  CHECK(standardsOfCountry(QStringLiteral("sr_Cyrl_RS.UTF-8")) == StandardsShown::Europe);
  CHECK(standardsOfCountry(QStringLiteral("en_US")) == StandardsShown::NorthAmerica);
  CHECK(standardsOfCountry(QStringLiteral("ko_KR")) == StandardsShown::Korea);
  CHECK(standardsOfCountry(QStringLiteral("pt_BR")) == StandardsShown::All);
  CHECK(standardsOfCountry(QStringLiteral("C")) == StandardsShown::All);
  CHECK(savedStandards(StandardsShown::Europe) == StandardsShown::Europe);
  CHECK(saveStandards(StandardsShown::Europe) && !saveStandards(StandardsShown::Europe));
  CHECK(savedStandards(StandardsShown::Korea) == StandardsShown::Europe);
  saveStandards(StandardsShown::All);
  CHECK(savedStandards(StandardsShown::Korea) == StandardsShown::All);
  // A pin's name in each region; a size without one of the region, and
  // Europe and All, keep the component's own order.
  const QJsonObject pin = QJsonDocument::fromJson(R"({
    "configurations": {"rows": [
      {"name": "6x20", "standards": ["ISO 2338", "GB/T 119.1", "JIS B 1354", "IS 2393"]},
      {"name": "7x20", "standards": ["ISO 2338"]}, {"name": "Odd"}]},
    "regions_by_standard": {"ISO 2338": ["international"], "GB/T 119.1": ["china"], "JIS B 1354": ["japan"],
                            "IS 2393": ["india"]}})")
                              .object();
  const QString size = QStringLiteral("6x20");
  CHECK(regionStandardOfRow(pin, size, StandardsShown::Japan) == QStringLiteral("JIS B 1354"));
  CHECK(regionStandardOfRow(pin, size, StandardsShown::China) == QStringLiteral("GB/T 119.1"));
  CHECK(regionStandardOfRow(pin, size, StandardsShown::Korea).isEmpty());
  CHECK(regionStandardOfRow(pin, size, StandardsShown::Europe).isEmpty());
  CHECK(regionStandardOfRow(pin, size, StandardsShown::All).isEmpty());
  CHECK(regionStandardOfRow(pin, QStringLiteral("7x20"), StandardsShown::Japan).isEmpty());
  CHECK(regionStandardOfRow(pin, QStringLiteral("Odd"), StandardsShown::Japan).isEmpty());
}

// The License list (mitcad#7929): All first and showing everything, No
// license last and showing only components without one.
void licenseListTests() {
  const QString mit = QStringLiteral("MIT");
  const QString own = QStringLiteral("My-License");
  CHECK(licenseChoices({QStringLiteral("CC0-1.0"), mit}, {QString(), own, QStringLiteral("mit"), own}, QString()) ==
        (QStringList{QString(), QStringLiteral("CC0-1.0"), mit, own, noLicense()}));
  // The one chosen stays, though no component listed has it.
  CHECK(licenseChoices({mit}, {}, own).contains(own));
  CHECK(licenseShows(QString(), mit) && licenseShows(QString(), QString()));
  CHECK(licenseShows(mit, QStringLiteral("mit")) && !licenseShows(mit, own) && !licenseShows(mit, QString()));
  CHECK(licenseShows(noLicense(), QString()) && !licenseShows(noLicense(), mit));
}

// What an empty list says and which button helps (mitcad#7929).
void emptyListTests() {
  const auto said = [](const EmptyFacts& facts, EmptyAction action, const char* words) {
    const EmptyText text = emptyList(facts);
    return text.action == action && text.button.isEmpty() == (action == EmptyAction::None) &&
           text.text.contains(QString::fromUtf8(words));
  };
  EmptyFacts wood;
  wood.search = QStringLiteral("M5x20");
  wood.group = QStringLiteral("Wood");
  wood.all = false;
  CHECK(said(wood, EmptyAction::None, "“M5x20”"));
  wood.elsewhere = 12;
  CHECK(said(wood, EmptyAction::AllComponents, "Nothing in Wood. 12 in all components"));
  // Its own hidden ones before those elsewhere.
  wood.hiddenHere = 3;
  CHECK(said(wood, EmptyAction::ShowAll, "3 hidden"));
  wood.hiddenHere = 0;
  wood.elsewhere = 0;
  wood.hiddenElsewhere = 4;
  CHECK(said(wood, EmptyAction::ShowAll, "4 in all components"));
  EmptyFacts all;
  all.group = QStringLiteral("All components");
  CHECK(said(all, EmptyAction::None, "No components"));
  all.notReached = true;
  CHECK(said(all, EmptyAction::TryAgain, "could not be reached"));
  // The installed ones that Source hides say nothing of MitCad Cloud's.
  all.communityOnly = true;
  all.hiddenHere = 200;
  CHECK(said(all, EmptyAction::TryAgain, "could not be reached"));
  all.reading = true;
  CHECK(said(all, EmptyAction::None, "Reading"));
  // Without a library Update is what helps, whatever the search.
  EmptyFacts fresh;
  fresh.group = all.group;
  fresh.noLibrary = true;
  CHECK(said(fresh, EmptyAction::Update, "No component library"));
  fresh.search = QStringLiteral("hinge");
  CHECK(said(fresh, EmptyAction::Update, "No component library"));
  EmptyFacts stars;
  stars.favorites = true;
  stars.all = false;
  CHECK(said(stars, EmptyAction::None, "Star a component"));
  // Nothing fits where the profiles meet: said in any group; without a
  // library Update still helps.
  stars.nothing = QStringLiteral("No connector fits");
  CHECK(said(stars, EmptyAction::None, "No connector fits"));
  fresh.nothing = stars.nothing;
  CHECK(said(fresh, EmptyAction::Update, "No component library"));
  // Libraries that could not be read: their error, not that nothing fits.
  stars.problem = QStringLiteral("The library is damaged");
  CHECK(said(stars, EmptyAction::None, "The library is damaged"));
}

// The window's search and the grid's own ask in the interface's language;
// MitCad Cloud is asked for the user's words and for their English ones.
void searchLanguageTests() {
  const QString text = QStringLiteral("kuusiomutteri M8");
  const QJsonObject question = searchQuestion("library_match", text, QStringLiteral("fi"));
  CHECK(question.value(QStringLiteral("cmd")).toString() == QStringLiteral("library_match"));
  CHECK(question.value(QStringLiteral("text")).toString() == text);
  CHECK(question.value(QStringLiteral("language")).toString() == QStringLiteral("fi"));
  // Without one said, the interface's own.
  CHECK(!interfaceLanguage().isEmpty());
  CHECK(searchQuestion("library_search", text).value(QStringLiteral("language")).toString() == interfaceLanguage());

  const auto searchesOf = [](const char* answer) {
    return cloudSearches(QJsonDocument::fromJson(QByteArray(answer)).object());
  };
  const CloudSearches finnish = searchesOf(
      R"({"cloud_text": "kuusiomutteri m8", "corrected": null, "cloud_texts": ["kuusiomutteri m8", "hex nut m8"]})");
  CHECK(finnish.text == QStringLiteral("kuusiomutteri m8"));
  CHECK(finnish.english == QStringList{QStringLiteral("hex nut m8")});
  const CloudSearches corrected = searchesOf(
      R"({"cloud_text": "muteri", "corrected": {"text": "mutteri", "cloud_text": "mutteri"},
          "cloud_texts": ["mutteri", "nut"]})");
  CHECK(corrected.text == QStringLiteral("mutteri"));
  CHECK(corrected.english == QStringList{QStringLiteral("nut")});
  // English words are English already.
  const CloudSearches english = searchesOf(R"({"cloud_text": "hex nut", "corrected": null})");
  CHECK(english.text == QStringLiteral("hex nut"));
  CHECK(english.english.isEmpty());
  CHECK(cloudSearches({}).text.isEmpty());
}

// What Connection's and Connector's pickers list of an answer (mitcad#8172):
// what fits, and what would but for a library that needs a newer MitCad.
void junctionPartsTests() {
  const QJsonObject answer = QJsonDocument::fromJson(QByteArray(R"json({
      "components": [{"id": "bracket"}],
      "refused": [{"id": "bracket-b8", "reason": "it is made for B-type slot 8 (30), not I-type slot 5 (20)"},
                  {"id": "bracket-new", "reason": "Brackets needs MitCad 999.0.0 or newer.",
                   "needs_mitcad": {"library": "Brackets", "mitcad": "999.0.0"}}],
      "connections": [{"id": "direct"}],
      "refused_connections": [{"id": "direct-new", "reason": "Brackets needs MitCad 999.0.0 or newer.",
                               "needs_mitcad": {"library": "Brackets", "mitcad": "999.0.0"}},
                              {"id": "cross", "reason": "it goes on cross junctions, not on T"}]})json"))
                                 .object();
  const QJsonObject listed = fittingAnswer(answer);
  const auto ids = [&listed](const char* key) {
    QStringList out;
    for (const QJsonValue& value : listed.value(QLatin1String(key)).toArray()) {
      out << value.toObject().value(QStringLiteral("id")).toString();
    }
    return out;
  };
  CHECK(ids("components") == QStringList{QStringLiteral("bracket")});
  CHECK(ids("refused") == QStringList{QStringLiteral("bracket-new")});
  CHECK(ids("connections") == QStringList{QStringLiteral("direct")});
  CHECK(ids("refused_connections") == QStringList{QStringLiteral("direct-new")});
}

// What the picker and Connector's panel say where profiles meet and no
// connector is offered: that nothing fits, unless a library could not be read.
void junctionNotesTests() {
  const QString nothing = QStringLiteral("No connector fits");
  const auto notesOf = [](const char* answer) {
    return junctionNotes(QJsonDocument::fromJson(QByteArray(answer)).object());
  };
  // As the commands ask the picker: the first note in place of `nothing`.
  const auto pickerSays = [&nothing](const QStringList& notes) {
    EmptyFacts facts;
    facts.nothing = nothing;
    facts.problem = notes.value(0);
    return emptyList(facts).text;
  };
  const QStringList none =
      notesOf(R"({"components": [], "refused": [{"id": "cross", "reason": "not on T"}], "unread": []})");
  CHECK(none.isEmpty());
  CHECK(pickerSays(none) == nothing);
  // The whole command failed.
  CHECK(pickerSays(notesOf(R"({"error": {"class": "other", "message": "The clone is damaged"}})")) ==
        QStringLiteral("The clone is damaged"));
  // One clone could not be read: which and why, before what waits for a newer
  // MitCad.
  const QStringList unread = notesOf(R"json({"components": [],
      "refused": [{"id": "new", "name": "New bracket", "needs_mitcad": {"library": "Brackets", "mitcad": "999.0.0"}}],
      "unread": [{"url": "https://example.org/parts.git", "dir": "/cache/parts.git", "reason": "The clone is damaged"},
                 {"url": "", "dir": "/cache/other.git", "reason": "Newer needs MitCad 998.0.0 or newer.",
                  "needs_mitcad": {"library": "Newer", "mitcad": "998.0.0"}}]})json");
  CHECK(unread.size() == 3);
  CHECK(pickerSays(unread).contains(QStringLiteral("https://example.org/parts.git")));
  CHECK(pickerSays(unread).contains(QStringLiteral("The clone is damaged")));
  CHECK(unread.value(1).contains(QStringLiteral("998.0.0")));
  CHECK(unread.value(2).startsWith(QStringLiteral("New bracket: ")));

  // The panel at a junction not connected yet: its message, and no line again.
  const JunctionSays open = junctionSays(none, false, false, nothing);
  CHECK(open.error == nothing);
  CHECK(open.quiet.isEmpty());
  // At a connected one, whose message asks for a change: a quiet line, once.
  const JunctionSays connected = junctionSays(none, false, true, nothing);
  CHECK(connected.error.isEmpty());
  CHECK(connected.quiet == QStringList{nothing});
  // With an error nobody knows that nothing fits.
  CHECK(junctionSays(unread, false, false, nothing).error == unread.value(0));
  CHECK(junctionSays(unread, false, true, nothing).quiet == unread);
  // Where something is offered only the notes are lines.
  CHECK(junctionSays(none, true, false, nothing).quiet.isEmpty());
  CHECK(junctionSays(unread, true, false, nothing).error.isEmpty());
}

} // namespace

int partPickerDataTests() {
  usedPartsTests();
  // The stars in a settings folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("part_picker_data"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  orderAndSettingsTests();
  rowTests();
  groupTreeTests();
  movedGroupStarTests();
  supplierFilterTests();
  unitsFilterTests();
  standardsFilterTests();
  licenseListTests();
  emptyListTests();
  searchLanguageTests();
  junctionPartsTests();
  junctionNotesTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(partPickerDataTests);
