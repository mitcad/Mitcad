// SPDX-License-Identifier: MIT
// The Browser's Selection Sets folder (mitcad#2192): a BrowserPanel built
// from a snapshot. The folder is there only while the design has a set,
// beside Named Views; the sets by name, each with its members' rows: the
// item's own row type with the set's name, its live name, grayed while its
// item is suppressed, rolled back or gone. A set's row selects its members;
// the item's own rows are what Find in Browser finds, never the links. The
// members a set takes of a selection and of rows (browser/SelectionSets).
// The Delete key on a member row removes the link, not the item
// (mitcad#2219).
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/SelectionSets.hpp"

#include <algorithm>
#include <cstdio>

#include <QCoreApplication>
#include <QHash>
#include <QItemSelectionModel>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QObject>
#include <QSignalBlocker>
#include <QStringList>
#include <QTreeWidget>
#include <QList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_selection_sets.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject member(const char* kind, const char* key, const char* reference, const char* name, bool active,
                   const char* type = "", const char* occurrence = "", const char* component = "C0") {
  QJsonObject made{{QStringLiteral("kind"), QString::fromLatin1(kind)},
                   {QStringLiteral("name"), QString::fromLatin1(name)},
                   {QStringLiteral("occurrence"), QString::fromLatin1(occurrence)},
                   {QStringLiteral("component"), QString::fromLatin1(component)},
                   {QStringLiteral("exists"), true},
                   {QStringLiteral("active"), active}};
  if (key[0] != '\0') {
    made.insert(QString::fromLatin1(key), QString::fromLatin1(reference));
  }
  if (type[0] != '\0') {
    made.insert(QStringLiteral("type"), QString::fromLatin1(type));
  }
  return made;
}

// Root (C0) with Lid (F2.b0, made by Extrude1, F2) on Sketch1 (F1); Rail:1
// (O1, of C1). Favourites links Lid, Sketch1, Extrude2 (F3, suppressed)
// and Rail:1; Zeta is empty.
DocumentSnapshot design(const QString& lidName) {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  DocumentSnapshot::Component rail;
  rail.uid = QStringLiteral("C1");
  rail.name = QStringLiteral("Rail");
  snapshot.components.append(rail);
  DocumentSnapshot::Body lid;
  lid.uid = QStringLiteral("F2.b0");
  lid.name = lidName;
  lid.component = QStringLiteral("C0");
  lid.visible = true;
  snapshot.bodies.insert(lid.uid, lid);
  DocumentSnapshot::Feature sketch;
  sketch.uid = QStringLiteral("F1");
  sketch.name = QStringLiteral("Sketch1");
  sketch.type = QStringLiteral("sketch");
  sketch.component = QStringLiteral("C0");
  sketch.status = QStringLiteral("ok");
  snapshot.features.append(sketch);
  DocumentSnapshot::Occurrence placed;
  placed.uid = QStringLiteral("O1");
  placed.path = QStringLiteral("O1");
  placed.name = QStringLiteral("Rail:1");
  placed.component = QStringLiteral("C1");
  snapshot.occurrences.append(placed);
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

QJsonArray sets(const QString& lidName) {
  const QJsonArray favourites{
      member("body", "body", "F2.b0", lidName.toLatin1().constData(), true),
      member("feature", "feature", "F1", "Sketch1", true, "sketch"),
      member("feature", "feature", "F3", "Extrude2", false, "extrude"),
      member("component", "", "", "Rail:1", true, "", "O1", "C1")};
  // Zeta first: the Browser sorts the sets by name.
  return QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Zeta")},
                                {QStringLiteral("members"), QJsonArray()}},
                    QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                                {QStringLiteral("members"), favourites}}};
}

// The only row with this name, anywhere in the tree.
QTreeWidgetItem* rowNamed(QTreeWidget* tree, const QString& name) {
  const QList<QTreeWidgetItem*> found = tree->findItems(name, Qt::MatchExactly | Qt::MatchRecursive, 0);
  return found.size() == 1 ? found.first() : nullptr;
}

void folderTests() {
  // No set: no folder.
  {
    BrowserPanel panel;
    panel.rebuild(design(QStringLiteral("Lid")), false);
    for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
      CHECK(row.node.type != BrowserNode::Type::SelectionSets && row.node.type != BrowserNode::Type::SelectionSet);
    }
  }
  DocumentSnapshot snapshot = design(QStringLiteral("Lid"));
  snapshot.selectionSets = sets(QStringLiteral("Lid"));
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  QStringList rootRows;
  QStringList setRows;
  QHash<QString, BrowserPanel::PresentationRow> rows;
  QString rootKey;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    rows.insert(row.node.path, row);
    if (row.node.path == QStringLiteral("Root")) {
      rootKey = row.key;
    } else if (row.parent == rootKey) {
      rootRows << row.node.name;
    }
    if (row.node.path.startsWith(QStringLiteral("Root/Selection Sets/"))) {
      setRows << row.node.path;
    }
  }
  // Beside Named Views, before Origin.
  const qsizetype views = rootRows.indexOf(QStringLiteral("Named Views"));
  const qsizetype folder = rootRows.indexOf(QStringLiteral("Selection Sets"));
  CHECK(views >= 0 && folder == views + 1);
  CHECK(rootRows.indexOf(QStringLiteral("Origin")) > folder);
  // The sets by name, each member under its set.
  CHECK(setRows == QStringList({QStringLiteral("Root/Selection Sets/Favourites"),
                                QStringLiteral("Root/Selection Sets/Favourites/Lid"),
                                QStringLiteral("Root/Selection Sets/Favourites/Sketch1"),
                                QStringLiteral("Root/Selection Sets/Favourites/Extrude2"),
                                QStringLiteral("Root/Selection Sets/Favourites/Rail:1"),
                                QStringLiteral("Root/Selection Sets/Zeta")}));
  const BrowserPanel::PresentationRow setRow = rows.value(QStringLiteral("Root/Selection Sets/Favourites"));
  CHECK(setRow.node.type == BrowserNode::Type::SelectionSet && setRow.node.uid == QStringLiteral("Favourites"));
  CHECK(!setRow.node.isSetMember());
  CHECK(!setRow.node.item().isValid());
  // Members: the item's own row type, linked to the set.
  const BrowserNode lid = rows.value(QStringLiteral("Root/Selection Sets/Favourites/Lid")).node;
  CHECK(lid.type == BrowserNode::Type::Body && lid.uid == QStringLiteral("F2.b0"));
  CHECK(lid.selectionSet == QStringLiteral("Favourites") && lid.isSetMember());
  CHECK(lid.item().kind == SelectKind::Body && lid.item().owner == QStringLiteral("F2.b0"));
  CHECK(!lid.hasEye);
  const BrowserNode sketch = rows.value(QStringLiteral("Root/Selection Sets/Favourites/Sketch1")).node;
  CHECK(sketch.type == BrowserNode::Type::Sketch && sketch.uid == QStringLiteral("F1"));
  const BrowserNode extrude = rows.value(QStringLiteral("Root/Selection Sets/Favourites/Extrude2")).node;
  CHECK(extrude.type == BrowserNode::Type::Feature && extrude.uid == QStringLiteral("F3"));
  const BrowserNode railRow = rows.value(QStringLiteral("Root/Selection Sets/Favourites/Rail:1")).node;
  CHECK(railRow.type == BrowserNode::Type::Component && railRow.occurrence == QStringLiteral("O1"));
  CHECK(railRow.item().kind == SelectKind::Component);
  // Gray while its item is suppressed, rolled back or gone; the others plain.
  CHECK(rows.value(QStringLiteral("Root/Selection Sets/Favourites/Extrude2")).tone == QStringLiteral("dimmed"));
  CHECK(rows.value(QStringLiteral("Root/Selection Sets/Favourites/Lid")).tone.isEmpty());
  // Apart from the item's own rows: keys of their own, never what the
  // feature's rows are.
  CHECK(rows.value(QStringLiteral("Root/Selection Sets/Favourites/Lid")).key !=
        rows.value(QStringLiteral("Root/Bodies/Lid")).key);
  const QVector<BrowserNode> own = panel.nodesOfFeature(QStringLiteral("F1"));
  CHECK(own.size() == 1 && !own.first().isSetMember());
  CHECK(panel.setMemberNodes(QStringLiteral("Favourites")).size() == 4);
  CHECK(panel.setMemberNodes(QStringLiteral("Zeta")).isEmpty());

  // A click on the set's row selects every member: the body, the sketch
  // and the occurrence as items, the feature by its uid.
  Selection picked;
  QStringList pickedFeatures;
  QObject::connect(&panel, &BrowserPanel::rowsPicked, &panel,
                   [&picked, &pickedFeatures](const Selection& items, const QStringList& features) {
                     picked = items;
                     pickedFeatures = features;
                   });
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree != nullptr) {
    QTreeWidgetItem* favourites = rowNamed(tree, QStringLiteral("Favourites"));
    CHECK(favourites != nullptr);
    if (favourites != nullptr) {
      favourites->setSelected(true);
      CHECK(picked.size() == 3);
      CHECK(pickedFeatures == QStringList{QStringLiteral("F3")});
      CHECK(picked.contains(lid.item()) && picked.contains(sketch.item()) && picked.contains(railRow.item()));
    }
  }

  // Renamed: the member row shows the item's new name.
  snapshot = design(QStringLiteral("Cover"));
  snapshot.selectionSets = sets(QStringLiteral("Cover"));
  panel.rebuild(snapshot, false);
  bool renamed = false;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    renamed = renamed || row.node.path == QStringLiteral("Root/Selection Sets/Favourites/Cover");
  }
  CHECK(renamed);
}

void memberTests() {
  // What a set takes of a selection: bodies, components, sketches,
  // construction features, joints and features, with their occurrence.
  const SelectionItem body{SelectKind::Body, QStringLiteral("F2.b0"), QString(), QString(), QStringLiteral("O1")};
  CHECK(setMemberOf(body) ==
        QJsonObject({{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("occurrence"), QStringLiteral("O1")}}));
  const SelectionItem rail{SelectKind::Component, QStringLiteral("C1"), QString(), QString(), QStringLiteral("O1")};
  CHECK(setMemberOf(rail) == QJsonObject({{QStringLiteral("occurrence"), QStringLiteral("O1")}}));
  const SelectionItem sketch{SelectKind::Sketch, QStringLiteral("F1"), QString(), QString()};
  CHECK(setMemberOf(sketch) == QJsonObject({{QStringLiteral("feature"), QStringLiteral("F1")}}));
  const SelectionItem plane{SelectKind::Plane, QStringLiteral("F4"), QString(), QStringLiteral("plane")};
  CHECK(setMemberOf(plane) == QJsonObject({{QStringLiteral("feature"), QStringLiteral("F4")}}));
  // Not taken: faces, edges, the origin's planes, the root.
  const SelectionItem face{SelectKind::Face, QStringLiteral("F2.b0"), QStringLiteral("F2:end"), QStringLiteral("plane")};
  CHECK(setMemberOf(face).isEmpty());
  const SelectionItem origin{SelectKind::Plane, QStringLiteral("xy"), QString(), QStringLiteral("plane")};
  CHECK(setMemberOf(origin).isEmpty());
  CHECK(setMemberOf(SelectionItem{SelectKind::Component, QStringLiteral("C0"), QString(), QString()}).isEmpty());
  // A selection with a face offers no set; one without takes each once.
  CHECK(setMembersOf(Selection{body, face}).isEmpty());
  CHECK(setMembersOf(Selection{body, sketch, body}).size() == 2);
  // Rows: a feature's row as the feature, a member's row as its item.
  BrowserNode feature;
  feature.type = BrowserNode::Type::Feature;
  feature.uid = QStringLiteral("F3");
  CHECK(setMemberOf(feature) == QJsonObject({{QStringLiteral("feature"), QStringLiteral("F3")}}));
  BrowserNode linked = feature;
  linked.selectionSet = QStringLiteral("Favourites");
  CHECK(setMemberOf(linked) == setMemberOf(feature));
  BrowserNode views;
  views.type = BrowserNode::Type::NamedViews;
  CHECK(setMemberOf(views).isEmpty());
  CHECK(setMembersOf(QVector<BrowserNode>{feature, views, linked}).size() == 1);
  // The feature's row selected selects its body's row too: the feature
  // alone; another body stays.
  BrowserNode made;
  made.type = BrowserNode::Type::Body;
  made.uid = QStringLiteral("F3.b0");
  BrowserNode other = made;
  other.uid = QStringLiteral("F2.b0");
  CHECK(setMembersOf(QVector<BrowserNode>{other, feature, made}) ==
        QJsonArray({QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}},
                    QJsonObject{{QStringLiteral("feature"), QStringLiteral("F3")}}}));
  CHECK(setMemberText(setMemberOf(body)) == QStringLiteral("body F2.b0 in O1"));
}

// The row named `name` under the row named `parent`.
QTreeWidgetItem* rowUnder(QTreeWidget* tree, const QString& parent, const QString& name) {
  for (QTreeWidgetItem* row : tree->findItems(name, Qt::MatchExactly | Qt::MatchRecursive, 0)) {
    if (row->parent() != nullptr && row->parent()->text(0) == parent) {
      return row;
    }
  }
  return nullptr;
}

// The Delete key on a member row (mitcad#2219): the link leaves its set
// (set_selection_set_members with `remove`), the item is not deleted, also
// when the item's own row is selected with it (a click on a member row
// selects the item's rows too); on the item's own row the item goes, not
// its links.
void deleteTests() {
  DocumentSnapshot snapshot = design(QStringLiteral("Lid"));
  QJsonArray both = sets(QStringLiteral("Lid"));
  // Zeta links Lid too.
  QJsonObject zeta = both.at(0).toObject();
  zeta.insert(QStringLiteral("members"), QJsonArray{member("body", "body", "F2.b0", "Lid", true)});
  both.replace(0, zeta);
  snapshot.selectionSets = both;
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  QVector<BrowserNode> requested;
  int requests = 0;
  QObject::connect(&panel, &BrowserPanel::deleteRequested, &panel,
                   [&requested, &requests](const QVector<BrowserNode>& nodes) {
                     requested = nodes;
                     ++requests;
                   });
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  QTreeWidgetItem* link = rowUnder(tree, QStringLiteral("Favourites"), QStringLiteral("Lid"));
  QTreeWidgetItem* otherLink = rowUnder(tree, QStringLiteral("Zeta"), QStringLiteral("Lid"));
  QTreeWidgetItem* own = rowUnder(tree, QStringLiteral("Bodies"), QStringLiteral("Lid"));
  CHECK(link != nullptr && otherLink != nullptr && own != nullptr);
  if (link == nullptr || otherLink == nullptr || own == nullptr) {
    return;
  }
  // The rows a click on the member row selects: the link, the item's own
  // row and its link in Zeta; the key pressed on the link.
  const auto pressDelete = [tree](QTreeWidgetItem* current, const QList<QTreeWidgetItem*>& rows) {
    {
      const QSignalBlocker blocker(tree);
      tree->clearSelection();
      tree->setCurrentItem(current, 0, QItemSelectionModel::NoUpdate);
      for (QTreeWidgetItem* row : rows) {
        row->setSelected(true);
      }
    }
    QKeyEvent press(QEvent::KeyPress, Qt::Key_Delete, Qt::NoModifier);
    QCoreApplication::sendEvent(tree, &press);
  };
  pressDelete(link, {link, own, otherLink});
  CHECK(requests == 1);
  CHECK(requested.size() == 1);
  if (requested.size() == 1) {
    CHECK(requested.first().isSetMember() && requested.first().selectionSet == QStringLiteral("Favourites"));
    CHECK(requested.first().type == BrowserNode::Type::Body && requested.first().uid == QStringLiteral("F2.b0"));
  }
  // What the controller sends: the member removed from Favourites alone.
  const QJsonArray commands = setMemberRemovals(requested);
  CHECK(commands ==
        QJsonArray({QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_selection_set_members")},
                                {QStringLiteral("name"), QStringLiteral("Favourites")},
                                {QStringLiteral("remove"),
                                 QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}}}}}}));
  // On the item's own row: the item, not its links.
  pressDelete(own, {link, own, otherLink});
  CHECK(requests == 2);
  CHECK(requested.size() == 1 && !requested.first().isSetMember() &&
        requested.first().type == BrowserNode::Type::Body);
  CHECK(setMemberRemovals(requested).isEmpty());
  // On a set's own row, selected as a click selects it with its members'
  // own rows and links (mitcad#3030): the set alone, not the item.
  QTreeWidgetItem* setRow = rowUnder(tree, QStringLiteral("Selection Sets"), QStringLiteral("Favourites"));
  CHECK(setRow != nullptr);
  if (setRow != nullptr) {
    pressDelete(setRow, {setRow, link, own, otherLink});
    CHECK(requests == 3);
    CHECK(requested.size() == 1 && requested.first().type == BrowserNode::Type::SelectionSet &&
          requested.first().uid == QStringLiteral("Favourites"));
  }
  // Several member rows of one set, and the menu's row given: one command
  // per set, each member once.
  BrowserNode lid;
  lid.type = BrowserNode::Type::Body;
  lid.uid = QStringLiteral("F2.b0");
  lid.selectionSet = QStringLiteral("Favourites");
  BrowserNode sketch;
  sketch.type = BrowserNode::Type::Sketch;
  sketch.uid = QStringLiteral("F1");
  sketch.selectionSet = QStringLiteral("Favourites");
  BrowserNode rail;
  rail.type = BrowserNode::Type::Component;
  rail.uid = QStringLiteral("C1");
  rail.occurrence = QStringLiteral("O1");
  rail.selectionSet = QStringLiteral("Zeta");
  BrowserNode plain = lid;
  plain.selectionSet.clear();
  CHECK(BrowserPanel::rowsToDelete({lid, plain, sketch, rail}, sketch).size() == 2);
  CHECK(BrowserPanel::rowsToDelete({lid, plain, sketch, rail}, plain).size() == 1);
  // On a set's own row (mitcad#3030): the selected sets alone, never the
  // items' own rows nor the links selected with it.
  BrowserNode favourites;
  favourites.type = BrowserNode::Type::SelectionSet;
  favourites.uid = QStringLiteral("Favourites");
  favourites.name = favourites.uid;
  BrowserNode zetaSet = favourites;
  zetaSet.uid = QStringLiteral("Zeta");
  zetaSet.name = zetaSet.uid;
  const QVector<BrowserNode> headers =
      BrowserPanel::rowsToDelete({favourites, lid, plain, sketch, zetaSet}, favourites);
  CHECK(headers.size() == 2);
  CHECK(std::all_of(headers.begin(), headers.end(),
                    [](const BrowserNode& node) { return node.type == BrowserNode::Type::SelectionSet; }));
  CHECK(BrowserPanel::rowsToDelete({plain, lid}, favourites).isEmpty());
  const QJsonArray removals = setMemberRemovals({lid, plain, sketch, lid, rail});
  CHECK(removals.size() == 2);
  if (removals.size() == 2) {
    CHECK(removals.at(0).toObject().value(QStringLiteral("name")) == QStringLiteral("Favourites"));
    CHECK(removals.at(0).toObject().value(QStringLiteral("remove")).toArray() ==
          QJsonArray({QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}},
                      QJsonObject{{QStringLiteral("feature"), QStringLiteral("F1")}}}));
    CHECK(removals.at(1).toObject().value(QStringLiteral("name")) == QStringLiteral("Zeta"));
    CHECK(removals.at(1).toObject().value(QStringLiteral("remove")).toArray() ==
          QJsonArray({QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O1")}}}));
  }
}

// The item's own row named `name`: not a selection set's link to it.
QTreeWidgetItem* ownRow(QTreeWidget* tree, const QString& name) {
  for (QTreeWidgetItem* row : tree->findItems(name, Qt::MatchExactly | Qt::MatchRecursive, 0)) {
    const QTreeWidgetItem* parent = row->parent();
    if (parent == nullptr || parent->parent() == nullptr ||
        parent->parent()->text(0) != QStringLiteral("Selection Sets")) {
      return row;
    }
  }
  return nullptr;
}

// Every folded parent of the row is open.
bool inSight(const QTreeWidgetItem* row) {
  for (const QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
    if (!parent->isExpanded()) {
      return false;
    }
  }
  return true;
}

// Find All in Browser on a set's row (mitcad#3102): from a collapsed
// Browser, the own rows of the set's items opened to and selected, never
// its links; nothing that was open is folded; an empty set finds nothing.
void revealTests() {
  DocumentSnapshot snapshot = design(QStringLiteral("Lid"));
  snapshot.selectionSets = sets(QStringLiteral("Lid"));
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  panel.collapseAll();
  QTreeWidgetItem* folder = rowUnder(tree, QStringLiteral("Root"), QStringLiteral("Selection Sets"));
  QTreeWidgetItem* lid = ownRow(tree, QStringLiteral("Lid"));
  QTreeWidgetItem* sketch = ownRow(tree, QStringLiteral("Sketch1"));
  QTreeWidgetItem* rail = ownRow(tree, QStringLiteral("Rail:1"));
  QTreeWidgetItem* link = rowUnder(tree, QStringLiteral("Favourites"), QStringLiteral("Lid"));
  CHECK(folder != nullptr && lid != nullptr && sketch != nullptr && rail != nullptr && link != nullptr);
  if (folder == nullptr || lid == nullptr || sketch == nullptr || rail == nullptr || link == nullptr) {
    return;
  }
  folder->setExpanded(true);
  // Collapsed: the body's and the sketch's own rows are folded away.
  CHECK(!inSight(lid) && !inSight(sketch));
  CHECK(panel.revealSetMembers(QStringLiteral("Favourites")));
  CHECK(lid->isSelected() && sketch->isSelected() && rail->isSelected());
  CHECK(inSight(lid) && inSight(sketch) && inSight(rail));
  // The own rows, not the set's links (the controller's showSelection adds
  // those as for any pick); its folder stays open, its own row folded.
  CHECK(!link->isSelected());
  CHECK(folder->isExpanded());
  QTreeWidgetItem* favourites = rowUnder(tree, QStringLiteral("Selection Sets"), QStringLiteral("Favourites"));
  CHECK(favourites != nullptr && !favourites->isSelected() && !favourites->isExpanded());
  CHECK(!panel.revealSetMembers(QStringLiteral("Zeta")));
}

} // namespace

int browserSelectionSetsTests() {
  failures = 0;
  folderTests();
  memberTests();
  deleteTests();
  revealTests();
  return failures;
}
MITCAD_UNIT_TEST(browserSelectionSetsTests);
