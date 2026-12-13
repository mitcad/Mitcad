// SPDX-License-Identifier: MIT
// A selection set's row while its Browser menu is open (mitcad#3262, GitHub
// mitcad/Mitcad#1041): with the body Lid in the set Favourites and the body
// Base selected, a right click on the set's row (the press and the menu's
// request) selects nothing and picks nothing, so the menu's Add Selection
// and Replace with Selection still take Base; BrowserPanel::setMenuRow then
// paints the set's row as the selected Base row is painted, in the Docked,
// the Floating Card and the Floating Rows layout, without selecting it, and
// an invalid node paints it plain again with Base still selected. A click on
// the set's row afterwards still selects its member Lid.
//
// Isolate in the set's menu and on the rows (mitcad#4572, cloud report
// #1722; browser/IsolationTargets): a set of two bodies, a placed component
// and a sketch among other bodies isolates those two bodies and the
// component; a set of sketches only and an empty set isolate nothing (the
// entry is disabled with its reason). A row's Isolate takes the body and
// component rows selected with it, a set's member rows as the items' own,
// and the row alone when it is not selected.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/IsolationTargets.hpp"
#include "framework/ChromeStyle.hpp"

#include <cstdio>

#include <QColor>
#include <QCoreApplication>
#include <QEvent>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_set_menu_row.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kSet = QStringLiteral("Root/Selection Sets/Favourites");
const QString kBase = QStringLiteral("Root/Bodies/Base");

DocumentSnapshot::Body body(const char* uid, const char* name) {
  DocumentSnapshot::Body made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.component = QStringLiteral("C0");
  made.visible = true;
  return made;
}

// Root (C0) with the bodies Lid (F1.b0) and Base (F2.b0); the set
// Favourites holds Lid alone.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0") << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  snapshot.bodies.insert(QStringLiteral("F1.b0"), body("F1.b0", "Lid"));
  snapshot.bodies.insert(QStringLiteral("F2.b0"), body("F2.b0", "Base"));
  snapshot.activeComponent = QStringLiteral("C0");
  const QJsonObject lid{{QStringLiteral("kind"), QStringLiteral("body")},
                        {QStringLiteral("body"), QStringLiteral("F1.b0")},
                        {QStringLiteral("name"), QStringLiteral("Lid")},
                        {QStringLiteral("occurrence"), QString()},
                        {QStringLiteral("component"), QStringLiteral("C0")},
                        {QStringLiteral("exists"), true},
                        {QStringLiteral("active"), true}};
  snapshot.selectionSets = QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                                                  {QStringLiteral("members"), QJsonArray{lid}}}};
  return snapshot;
}

// A row's path as the panel names it: its name after its parents' names.
QString pathOf(const QTreeWidgetItem* item) {
  QString path = item->text(0);
  for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
    path = parent->text(0) + QLatin1Char('/') + path;
  }
  return path;
}

QTreeWidgetItem* rowAt(QTreeWidget* tree, const QString& path) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if (pathOf(*it) == path) {
      return *it;
    }
  }
  return nullptr;
}

// The colour the tree paints at a point of a row where the selection shows
// and no text is: in the band's place (Docked, Floating Card) near the
// viewport's right edge at the row's middle, with the Rows background on
// the row's box above the middle of its name.
QRgb paintedAt(const BrowserPanel& panel, QTreeWidget* tree, const QString& path, bool rows) {
  QTreeWidgetItem* item = rowAt(tree, path);
  if (item == nullptr) {
    return 0;
  }
  tree->scrollToItem(item);
  QCoreApplication::processEvents();
  const QRect row = tree->visualItemRect(item);
  int x = tree->viewport()->width() - 12;
  int y = row.center().y();
  if (rows) {
    const QRect name = panel.rowPlaces(path).name;
    x = name.center().x();
    y = row.top() + 4;
  }
  const QImage image = tree->viewport()->grab().toImage();
  const qreal ratio = image.devicePixelRatio();
  return image.pixel(qRound(x * ratio), qRound(y * ratio));
}

void send(QTreeWidget* tree, QEvent::Type type, const QPoint& at) {
  const QPoint global = tree->viewport()->mapToGlobal(at);
  QMouseEvent event(type, QPointF(at), QPointF(global), Qt::RightButton,
                    type == QEvent::MouseButtonPress ? Qt::RightButton : Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(tree->viewport(), &event);
}

void layoutTests(ChromeStyle style, bool rows, const char* name) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    BrowserPanel panel;
    panel.resize(360, 720);
    panel.setRowsBackground(rows);
    panel.rebuild(design(), false);
    panel.show();
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      setChromeStyle(was);
      return;
    }
    tree->expandAll();
    QCoreApplication::processEvents();
    QTreeWidgetItem* set = rowAt(tree, kSet);
    QTreeWidgetItem* base = rowAt(tree, kBase);
    if (set == nullptr || base == nullptr) {
      std::fprintf(stderr, "browser_set_menu_row.cpp: %s: the set's or Base's row is missing\n", name);
      ++failures;
      setChromeStyle(was);
      return;
    }
    const QRgb plain = paintedAt(panel, tree, kSet, rows);

    // Base selected, as a click selects it.
    tree->setCurrentItem(base);
    QCoreApplication::processEvents();
    CHECK(base->isSelected() && !set->isSelected());
    const QRgb selected = paintedAt(panel, tree, kBase, rows);
    if (selected == plain) {
      std::fprintf(stderr, "browser_set_menu_row.cpp: %s: a selected row looks plain\n", name);
      ++failures;
    }

    // The right click on the set's row: its press and the menu's request
    // select nothing and pick nothing; the menu is asked for the set.
    int picks = 0;
    Selection picked;
    const QMetaObject::Connection pickedOnce =
        QObject::connect(&panel, &BrowserPanel::rowsPicked, &panel, [&picks, &picked](const Selection& items) {
          ++picks;
          picked = items;
        });
    BrowserNode asked;
    const QMetaObject::Connection menuOnce = QObject::connect(
        &panel, &BrowserPanel::contextMenuRequested, &panel,
        [&asked](const BrowserNode& node, const QPoint&) { asked = node; });
    tree->scrollToItem(set);
    QCoreApplication::processEvents();
    const QPoint at = tree->visualItemRect(set).center();
    send(tree, QEvent::MouseButtonPress, at);
    send(tree, QEvent::MouseButtonRelease, at);
    emit tree->customContextMenuRequested(at);
    QCoreApplication::processEvents();
    CHECK(asked.type == BrowserNode::Type::SelectionSet && asked.uid == QStringLiteral("Favourites"));
    CHECK(base->isSelected() && !set->isSelected());
    CHECK(picks == 0);

    // While its menu is open the set's row shows as the selected Base row,
    // and is not selected: Base stays the selection.
    CHECK(!panel.rowShownSelected(kSet));
    panel.setMenuRow(asked);
    QCoreApplication::processEvents();
    CHECK(panel.rowShownSelected(kSet));
    CHECK(panel.rowShownSelected(kBase));
    CHECK(!panel.rowShownSelected(QStringLiteral("Root/Bodies/Lid")));
    CHECK(base->isSelected() && !set->isSelected());
    const QRgb shown = paintedAt(panel, tree, kSet, rows);
    if (shown != selected) {
      std::fprintf(stderr, "browser_set_menu_row.cpp: %s: the menu's row does not look selected\n", name);
      ++failures;
    }
    CHECK(picks == 0);

    // The menu closed: plain again, Base still selected.
    panel.setMenuRow(BrowserNode());
    QCoreApplication::processEvents();
    CHECK(!panel.rowShownSelected(kSet));
    CHECK(base->isSelected() && !set->isSelected());
    CHECK(paintedAt(panel, tree, kSet, rows) == plain);
    CHECK(picks == 0);
    QObject::disconnect(menuOnce);

    // A node without a row takes nothing to highlight.
    BrowserNode gone = asked;
    gone.uid = QStringLiteral("Nowhere");
    gone.name = gone.uid;
    gone.path = QStringLiteral("Root/Selection Sets/Nowhere");
    panel.setMenuRow(gone);
    CHECK(!panel.rowShownSelected(kSet));

    // A click on the set's row still selects its member Lid.
    tree->setCurrentItem(set);
    QCoreApplication::processEvents();
    CHECK(picks > 0);
    CHECK(picked.size() == 1 && picked.first().kind == SelectKind::Body &&
          picked.first().owner == QStringLiteral("F1.b0"));
    QObject::disconnect(pickedOnce);
  }
  setChromeStyle(was);
}

QJsonObject setMember(const char* kind, const char* key, const char* reference, const char* name,
                      const char* type = "", const char* occurrence = "", const char* component = "C0") {
  QJsonObject made{{QStringLiteral("kind"), QString::fromLatin1(kind)},
                   {QStringLiteral("name"), QString::fromLatin1(name)},
                   {QStringLiteral("occurrence"), QString::fromLatin1(occurrence)},
                   {QStringLiteral("component"), QString::fromLatin1(component)},
                   {QStringLiteral("exists"), true},
                   {QStringLiteral("active"), true}};
  if (key[0] != '\0') {
    made.insert(QString::fromLatin1(key), QString::fromLatin1(reference));
  }
  if (type[0] != '\0') {
    made.insert(QStringLiteral("type"), QString::fromLatin1(type));
  }
  return made;
}

// Root (C0) with the bodies Lid (F1.b0), Base (F2.b0) and Cover (F3.b0)
// and Sketch1 (F4); Rail:1 (O1) places C1. Parts holds Lid, Base, Rail:1
// and Sketch1; Profiles holds Sketch1 alone; Zeta is empty.
DocumentSnapshot isolationDesign() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0") << QStringLiteral("F2.b0") << QStringLiteral("F3.b0");
  snapshot.components.append(root);
  DocumentSnapshot::Component rail;
  rail.uid = QStringLiteral("C1");
  rail.name = QStringLiteral("Rail");
  snapshot.components.append(rail);
  snapshot.bodies.insert(QStringLiteral("F1.b0"), body("F1.b0", "Lid"));
  snapshot.bodies.insert(QStringLiteral("F2.b0"), body("F2.b0", "Base"));
  snapshot.bodies.insert(QStringLiteral("F3.b0"), body("F3.b0", "Cover"));
  DocumentSnapshot::Feature sketch;
  sketch.uid = QStringLiteral("F4");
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
  const QJsonArray parts{setMember("body", "body", "F1.b0", "Lid"), setMember("body", "body", "F2.b0", "Base"),
                         setMember("component", "", "", "Rail:1", "", "O1", "C1"),
                         setMember("feature", "feature", "F4", "Sketch1", "sketch")};
  const QJsonArray profiles{setMember("feature", "feature", "F4", "Sketch1", "sketch")};
  snapshot.selectionSets =
      QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Parts")}, {QStringLiteral("members"), parts}},
                 QJsonObject{{QStringLiteral("name"), QStringLiteral("Profiles")},
                             {QStringLiteral("members"), profiles}},
                 QJsonObject{{QStringLiteral("name"), QStringLiteral("Zeta")},
                             {QStringLiteral("members"), QJsonArray()}}};
  return snapshot;
}

SelectionItem bodyItem(const char* uid) {
  SelectionItem item;
  item.kind = SelectKind::Body;
  item.owner = QString::fromLatin1(uid);
  return item;
}

bool hasBody(const Selection& items, const char* uid) {
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Body && item.owner == QString::fromLatin1(uid) && item.occurrence.isEmpty()) {
      return true;
    }
  }
  return false;
}

bool hasOccurrence(const Selection& items, const char* path) {
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Component && item.occurrence == QString::fromLatin1(path)) {
      return true;
    }
  }
  return false;
}

// The member row of `set` named `name`.
BrowserNode memberNamed(const BrowserPanel& panel, const QString& set, const QString& name) {
  for (const BrowserNode& node : panel.setMemberNodes(set)) {
    if (node.name == name) {
      return node;
    }
  }
  return BrowserNode();
}

void isolationTests() {
  BrowserPanel panel;
  panel.rebuild(isolationDesign(), false);

  // The set's Isolate: Lid, Base and Rail:1, not Cover nor the sketch.
  const Selection parts = isolationTargetsOf(setMemberItems(panel.setMemberNodes(QStringLiteral("Parts"))));
  CHECK(parts.size() == 3);
  CHECK(hasBody(parts, "F1.b0"));
  CHECK(hasBody(parts, "F2.b0"));
  CHECK(hasOccurrence(parts, "O1"));
  CHECK(!hasBody(parts, "F3.b0"));

  // A set of sketches only has members but nothing to isolate (Isolate
  // disabled, "The set has no bodies or components"); an empty set has no
  // members ("The set is empty").
  const Selection profiles = setMemberItems(panel.setMemberNodes(QStringLiteral("Profiles")));
  CHECK(profiles.size() == 1 && profiles.first().kind == SelectKind::Sketch);
  CHECK(isolationTargetsOf(profiles).isEmpty());
  CHECK(panel.setMemberNodes(QStringLiteral("Zeta")).isEmpty());
  CHECK(isolationTargetsOf(setMemberItems(panel.setMemberNodes(QStringLiteral("Zeta")))).isEmpty());

  // Two member rows of Parts selected (their items, as a click on them
  // picks them): Isolate on one of them takes both, also on the items' own
  // rows, which have the same items.
  const SelectionItem lid = memberNamed(panel, QStringLiteral("Parts"), QStringLiteral("Lid")).item();
  const SelectionItem base = memberNamed(panel, QStringLiteral("Parts"), QStringLiteral("Base")).item();
  CHECK(lid.kind == SelectKind::Body && lid.owner == QStringLiteral("F1.b0"));
  CHECK(base.kind == SelectKind::Body && base.owner == QStringLiteral("F2.b0"));
  const Selection selected{lid, base};
  const Selection onMember = isolationTargetsOf(menuRowItems(selected, lid));
  CHECK(onMember.size() == 2 && hasBody(onMember, "F1.b0") && hasBody(onMember, "F2.b0"));
  const Selection onOwnRow = isolationTargetsOf(menuRowItems(selected, bodyItem("F2.b0")));
  CHECK(onOwnRow.size() == 2 && hasBody(onOwnRow, "F1.b0") && hasBody(onOwnRow, "F2.b0"));

  // A selected component row goes with them; a selected sketch is left out.
  const SelectionItem rail = memberNamed(panel, QStringLiteral("Parts"), QStringLiteral("Rail:1")).item();
  const SelectionItem sketch = memberNamed(panel, QStringLiteral("Parts"), QStringLiteral("Sketch1")).item();
  CHECK(rail.kind == SelectKind::Component && rail.occurrence == QStringLiteral("O1"));
  const Selection mixed = isolationTargetsOf(menuRowItems({lid, rail, sketch}, rail));
  CHECK(mixed.size() == 2 && hasBody(mixed, "F1.b0") && hasOccurrence(mixed, "O1"));

  // A row that is not selected: the row alone, as before.
  const Selection alone = isolationTargetsOf(menuRowItems(selected, bodyItem("F3.b0")));
  CHECK(alone.size() == 1 && hasBody(alone, "F3.b0"));
  const Selection nothingSelected = isolationTargetsOf(menuRowItems(Selection(), bodyItem("F1.b0")));
  CHECK(nothingSelected.size() == 1 && hasBody(nothingSelected, "F1.b0"));
}

} // namespace

int browserSetMenuRowTests() {
  failures = 0;
  layoutTests(ChromeStyle::Docked, false, "Docked");
  layoutTests(ChromeStyle::Floating, false, "Floating Card");
  layoutTests(ChromeStyle::Floating, true, "Floating Rows");
  isolationTests();
  return failures;
}
MITCAD_UNIT_TEST(browserSetMenuRowTests);
