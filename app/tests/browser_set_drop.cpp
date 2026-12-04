// SPDX-License-Identifier: MIT
// Browser rows dragged onto a selection set's row (mitcad#3261, GitHub
// mitcad/Mitcad#1003). Root (C0) with the bodies Lid (F1.b0), Base (F2.b0)
// and Rib (F4.b0) and Sketch1 (F3); the set
// Favourites holds Lid, Zeta is empty. What a set takes of dragged rows
// (setDropMembers): the members it lacks, a set's links and rows a set does
// not take left out. A BrowserPanel on the offscreen platform, rows dragged
// with the mouse: Base onto Favourites drops Base on it (rowsDroppedOnSet,
// never rowsDropped); Base and Sketch1 selected and dragged by Base drop
// both; Sketch1 alone (a row that had no drag before) onto Zeta; Lid (a
// member already), Lid's link and Base onto the Selection Sets folder drop
// nothing.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/SelectionSets.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QEvent>
#include <QJsonArray>
#include <QJsonObject>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_set_drop.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Body body(const char* uid, const char* name) {
  DocumentSnapshot::Body made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.component = QStringLiteral("C0");
  made.visible = true;
  return made;
}

DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0") << QStringLiteral("F2.b0") << QStringLiteral("F4.b0");
  snapshot.components.append(root);
  snapshot.bodies.insert(QStringLiteral("F1.b0"), body("F1.b0", "Lid"));
  snapshot.bodies.insert(QStringLiteral("F2.b0"), body("F2.b0", "Base"));
  snapshot.bodies.insert(QStringLiteral("F4.b0"), body("F4.b0", "Rib"));
  DocumentSnapshot::Feature sketch;
  sketch.uid = QStringLiteral("F3");
  sketch.name = QStringLiteral("Sketch1");
  sketch.type = QStringLiteral("sketch");
  sketch.component = QStringLiteral("C0");
  sketch.status = QStringLiteral("ok");
  snapshot.features.append(sketch);
  snapshot.activeComponent = QStringLiteral("C0");
  const QJsonObject lid{{QStringLiteral("kind"), QStringLiteral("body")},
                        {QStringLiteral("body"), QStringLiteral("F1.b0")},
                        {QStringLiteral("name"), QStringLiteral("Lid")},
                        {QStringLiteral("occurrence"), QString()},
                        {QStringLiteral("component"), QStringLiteral("C0")},
                        {QStringLiteral("exists"), true},
                        {QStringLiteral("active"), true}};
  snapshot.selectionSets =
      QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                             {QStringLiteral("members"), QJsonArray{lid}}},
                 QJsonObject{{QStringLiteral("name"), QStringLiteral("Zeta")}, {QStringLiteral("members"), QJsonArray()}}};
  return snapshot;
}

BrowserNode bodyRow(const char* uid, const char* set = "") {
  BrowserNode node;
  node.type = BrowserNode::Type::Body;
  node.uid = QString::fromLatin1(uid);
  node.component = QStringLiteral("C0");
  node.selectionSet = QString::fromLatin1(set);
  return node;
}

QJsonObject bodyMember(const char* uid) { return QJsonObject{{QStringLiteral("body"), QString::fromLatin1(uid)}}; }

void memberTests() {
  const QVector<BrowserNode> favourites{bodyRow("F1.b0", "Favourites")};
  // A row the set lacks: its member; one it has: none.
  CHECK(setDropMembers({bodyRow("F2.b0")}, favourites) == QJsonArray{bodyMember("F2.b0")});
  CHECK(setDropMembers({bodyRow("F1.b0")}, favourites).isEmpty());
  // Several rows: those it lacks, each once, in their order.
  CHECK(setDropMembers({bodyRow("F1.b0"), bodyRow("F2.b0"), bodyRow("F2.b0"), bodyRow("F4.b0")}, favourites) ==
        QJsonArray({bodyMember("F2.b0"), bodyMember("F4.b0")}));
  // Into an empty set: every member.
  CHECK(setDropMembers({bodyRow("F1.b0"), bodyRow("F2.b0")}, {}) ==
        QJsonArray({bodyMember("F1.b0"), bodyMember("F2.b0")}));
  // A set's link is not dragged into a set; a row a set does not take
  // (a folder) is left out.
  CHECK(setDropMembers({bodyRow("F2.b0", "Zeta")}, favourites).isEmpty());
  BrowserNode views;
  views.type = BrowserNode::Type::NamedViews;
  CHECK(setDropMembers({views}, {}).isEmpty());
  CHECK(setDropMembers({views, bodyRow("F2.b0", "Zeta"), bodyRow("F4.b0")}, favourites) ==
        QJsonArray{bodyMember("F4.b0")});
  // A feature's row with its body's row (selected with it): the feature
  // alone, as Create Selection Set takes it.
  BrowserNode extrude;
  extrude.type = BrowserNode::Type::Feature;
  extrude.uid = QStringLiteral("F4");
  const QJsonObject extrudeMember{{QStringLiteral("feature"), QStringLiteral("F4")}};
  CHECK(setDropMembers({extrude, bodyRow("F4.b0")}, favourites) == QJsonArray{extrudeMember});
  // A component's row: its occurrence; the root's: none.
  BrowserNode rail;
  rail.type = BrowserNode::Type::Component;
  rail.uid = QStringLiteral("C1");
  rail.occurrence = QStringLiteral("O1");
  BrowserNode root;
  root.type = BrowserNode::Type::Component;
  root.uid = QStringLiteral("C0");
  const QJsonObject railMember{{QStringLiteral("occurrence"), QStringLiteral("O1")}};
  CHECK(setDropMembers({rail, root}, favourites) == QJsonArray{railMember});
}

// A row's path as the panel names it: its name after its parents' names.
QString pathOf(const QTreeWidgetItem* item) {
  QString path = item->text(0);
  for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
    path = parent->text(0) + QLatin1Char('/') + path;
  }
  return path;
}

QTreeWidgetItem* rowAt(const BrowserPanel&, QTreeWidget* tree, const QString& path) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if (pathOf(*it) == path) {
      return *it;
    }
  }
  return nullptr;
}

// A point on a row's name, in the viewport's coordinates.
QPoint nameOf(const BrowserPanel& panel, QTreeWidget* tree, const QString& path) {
  const QRect name = panel.rowPlaces(path).name;
  QTreeWidgetItem* item = rowAt(panel, tree, path);
  const QRect row = item != nullptr ? tree->visualItemRect(item) : QRect();
  return QPoint(name.isEmpty() ? row.center().x() : name.left() + 4, row.center().y());
}

void send(QTreeWidget* tree, QEvent::Type type, const QPoint& at, Qt::MouseButtons buttons) {
  const QPoint global = tree->viewport()->mapToGlobal(at);
  QMouseEvent event(type, QPointF(at), QPointF(global), type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton,
                    buttons, Qt::NoModifier);
  QCoreApplication::sendEvent(tree->viewport(), &event);
}

struct Drops {
  int onSet = 0;
  int other = 0;
  QString set;
  QStringList names;
};

// The row at `from` pressed, dragged to the row at `to` and let go there.
void drag(const BrowserPanel& panel, QTreeWidget* tree, Drops& drops, const QString& from, const QString& to) {
  drops = Drops();
  const QPoint start = nameOf(panel, tree, from);
  const QPoint end = nameOf(panel, tree, to);
  send(tree, QEvent::MouseButtonPress, start, Qt::LeftButton);
  // The first move passes the drag distance and aims at the row, the
  // second stays on it.
  send(tree, QEvent::MouseMove, end, Qt::LeftButton);
  send(tree, QEvent::MouseMove, end, Qt::LeftButton);
  send(tree, QEvent::MouseButtonRelease, end, Qt::NoButton);
  QCoreApplication::processEvents();
}

void dragTests() {
  BrowserPanel panel;
  panel.resize(360, 720);
  panel.rebuild(design(), false);
  panel.show();
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  tree->expandAll();
  QCoreApplication::processEvents();
  const QString favourites = QStringLiteral("Root/Selection Sets/Favourites");
  const QString zeta = QStringLiteral("Root/Selection Sets/Zeta");
  const QString base = QStringLiteral("Root/Bodies/Base");
  const QString sketch = QStringLiteral("Root/Sketches/Sketch1");
  for (const QString& path : {favourites, zeta, base, sketch, QStringLiteral("Root/Bodies/Lid"),
                              QStringLiteral("Root/Selection Sets/Favourites/Lid")}) {
    if (rowAt(panel, tree, path) == nullptr) {
      std::fprintf(stderr, "browser_set_drop.cpp: no row %s\n", qPrintable(path));
      ++failures;
      return;
    }
  }
  Drops drops;
  QObject::connect(&panel, &BrowserPanel::rowsDroppedOnSet, &panel,
                   [&drops](const QVector<BrowserNode>& sources, const QString& set) {
                     ++drops.onSet;
                     drops.set = set;
                     for (const BrowserNode& source : sources) {
                       drops.names << source.name;
                     }
                   });
  QObject::connect(&panel, &BrowserPanel::rowsDropped, &panel,
                   [&drops](const QVector<BrowserNode>&, const BrowserNode&, BrowserDrop) { ++drops.other; });

  // Base, not selected, onto Favourites: Base alone.
  drag(panel, tree, drops, base, favourites);
  CHECK(drops.onSet == 1 && drops.other == 0);
  CHECK(drops.set == QStringLiteral("Favourites"));
  CHECK(drops.names == QStringList{QStringLiteral("Base")});

  // Base and Sketch1 selected, dragged by Base: both, rows of two kinds.
  tree->clearSelection();
  rowAt(panel, tree, base)->setSelected(true);
  rowAt(panel, tree, sketch)->setSelected(true);
  QCoreApplication::processEvents();
  drag(panel, tree, drops, base, favourites);
  CHECK(drops.onSet == 1 && drops.other == 0);
  CHECK(drops.names.size() == 2 && drops.names.contains(QStringLiteral("Base")) &&
        drops.names.contains(QStringLiteral("Sketch1")));

  // Sketch1 alone onto the empty Zeta.
  tree->clearSelection();
  QCoreApplication::processEvents();
  drag(panel, tree, drops, sketch, zeta);
  CHECK(drops.onSet == 1 && drops.other == 0);
  CHECK(drops.set == QStringLiteral("Zeta") && drops.names == QStringList{QStringLiteral("Sketch1")});

  // Lid onto Favourites, which has it: refused.
  tree->clearSelection();
  QCoreApplication::processEvents();
  drag(panel, tree, drops, QStringLiteral("Root/Bodies/Lid"), favourites);
  CHECK(drops.onSet == 0 && drops.other == 0);

  // Lid's link onto Zeta: a link is not dragged into a set.
  tree->clearSelection();
  QCoreApplication::processEvents();
  drag(panel, tree, drops, QStringLiteral("Root/Selection Sets/Favourites/Lid"), zeta);
  CHECK(drops.onSet == 0 && drops.other == 0);

  // Base onto the Selection Sets folder: no set, nothing dropped.
  tree->clearSelection();
  QCoreApplication::processEvents();
  drag(panel, tree, drops, base, QStringLiteral("Root/Selection Sets"));
  CHECK(drops.onSet == 0 && drops.other == 0);
}

} // namespace

int browserSetDropTests() {
  failures = 0;
  memberTests();
  dragTests();
  return failures;
}
MITCAD_UNIT_TEST(browserSetDropTests);
