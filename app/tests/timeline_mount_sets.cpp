// SPDX-License-Identifier: MIT
// The mounts of one operation in the timeline (mitcad#7328): a Count set, a
// pattern's copies and one panel's series are one cell of the strip and one
// row of the History list, a mount alone a cell as before; opened, a cell
// and a row for each mounted component, whose items open under it; the folds
// kept as the design's others and carried when the first mount is taken out;
// the marker between the mounts; the components a cell marks; and a design
// of 200 mounts in ten sets, by the number of cells and rows made. A
// TimelineWidget built from snapshots made by hand, on Qt's offscreen
// platform.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/MountRows.hpp"
#include "browser/TimelineWidget.hpp"
#include "framework/Command.hpp"
#include "framework/Selection.hpp"

#include <cstdio>
#include <memory>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timeline_mount_sets.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model that answers every query with nothing.
class NoModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject&) const override { return QJsonObject(); }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

DocumentSnapshot emptyDesign() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  snapshot.components.append(root);
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

QString component(int number) { return QStringLiteral("C%1").arg(number); }
QString joint(int number) { return QStringLiteral("F%1").arg(3 * number); }

// One more mount in the timeline, of a component of its own, with its joint,
// a point and a hole; in the operation whose first mount is `first` (0: a
// mount alone).
void addMount(DocumentSnapshot& snapshot, int number, int first, const QString& kind) {
  DocumentSnapshot::Component mounted;
  mounted.uid = component(number);
  mounted.name = QStringLiteral("Bracket%1").arg(number);
  snapshot.components.append(mounted);
  DocumentSnapshot::Occurrence placed;
  placed.uid = QStringLiteral("O%1").arg(number);
  placed.path = placed.uid;
  placed.name = mounted.name + QStringLiteral(":1");
  placed.component = mounted.uid;
  placed.visible = true;
  snapshot.occurrences.append(placed);
  const char* const types[] = {"joint", "construction_point", "hole"};
  const char* const names[] = {"Joint", "Point", "Hole"};
  for (int k = 0; k < 3; ++k) {
    DocumentSnapshot::Feature made;
    made.uid = QStringLiteral("F%1").arg(3 * number + k);
    made.name = QStringLiteral("%1%2").arg(QLatin1String(names[k])).arg(number);
    made.type = QString::fromLatin1(types[k]);
    made.status = QStringLiteral("ok");
    made.component = QStringLiteral("C0");
    made.index = static_cast<int>(snapshot.features.size());
    snapshot.features.append(made);
  }
  snapshot.marker = static_cast<int>(snapshot.features.size());
  QJsonObject mount{{QStringLiteral("component"), mounted.uid},
                    {QStringLiteral("name"), mounted.name},
                    {QStringLiteral("joint"), joint(number)},
                    {QStringLiteral("adds"), QJsonArray{QStringLiteral("F%1").arg(3 * number + 1),
                                                        QStringLiteral("F%1").arg(3 * number + 2)}}};
  if (first > 0) {
    mount.insert(QStringLiteral("operation"), component(first));
    mount.insert(QStringLiteral("operation_kind"), kind);
  }
  snapshot.buildMounts.append(mount);
}

// Mounts 1 to `count` of one operation, then one alone.
DocumentSnapshot oneOperation(int count, const QString& kind) {
  DocumentSnapshot snapshot = emptyDesign();
  for (int number = 1; number <= count; ++number) {
    addMount(snapshot, number, 1, kind);
  }
  addMount(snapshot, count + 1, 0, QString());
  return snapshot;
}

void settle() {
  for (int turn = 0; turn < 3; ++turn) {
    QCoreApplication::processEvents();
  }
}

QTreeWidget* listOf(TimelineWidget& timeline) {
  timeline.setPresentation(TimelineWidget::Presentation::List);
  settle();
  return timeline.findChild<QTreeWidget*>(QStringLiteral("timelineHistoryList"));
}

// The rows at the top of the list, or under one of them.
QStringList topRows(const QTreeWidget* list) {
  QStringList rows;
  for (int t = 0; t < list->topLevelItemCount(); ++t) {
    rows << list->topLevelItem(t)->text(0);
  }
  return rows;
}

QStringList rowsUnder(const QTreeWidgetItem* row) {
  QStringList rows;
  for (int c = 0; row != nullptr && c < row->childCount(); ++c) {
    rows << row->child(c)->text(0);
  }
  return rows;
}

int rowsIn(const QTreeWidgetItem* row) {
  int rows = 1;
  for (int c = 0; c < row->childCount(); ++c) {
    rows += rowsIn(row->child(c));
  }
  return rows;
}

int rowsIn(const QTreeWidget* list) {
  int rows = 0;
  for (int t = 0; t < list->topLevelItemCount(); ++t) {
    rows += rowsIn(list->topLevelItem(t));
  }
  return rows;
}

// The cells the strip shows for mounts: each joint whose cell stands for one
// or several.
int mountCells(const TimelineWidget& timeline, int mounts) {
  int cells = 0;
  for (int number = 1; number <= mounts; ++number) {
    cells += timeline.mountCellMounts(joint(number)).isEmpty() ? 0 : 1;
  }
  return cells;
}

const QString kThree = QStringLiteral("Mount Bracket1 \u00d7 3");
const QString kAlone = QStringLiteral("Mount Bracket4");

void foldTests() {
  const NoModel model;
  for (const char* const kind : {"repeat", "pattern", "series"}) {
    TimelineWidget timeline(model);
    timeline.resize(900, 60);
    timeline.rebuild(oneOperation(3, QString::fromLatin1(kind)));
    // Folded: the first mount's cell stands for the three, the others have
    // none; the mount alone has its own.
    const QStringList three{component(1), component(2), component(3)};
    CHECK(timeline.mountCellMounts(joint(1)) == three);
    CHECK(timeline.mountCellMounts(joint(2)).isEmpty());
    CHECK(timeline.mountCellMounts(joint(4)) == QStringList{component(4)});
    CHECK(timeline.isMountCell(joint(1)) && !timeline.isMountCell(joint(2)) && timeline.isMountCell(joint(4)));
    CHECK(timeline.featureToolTip(joint(1)).startsWith(QStringLiteral("<b>%1</b>").arg(kThree)));

    // The components its cell marks: all of them, none for the mount alone.
    QStringList marked;
    QObject::connect(&timeline, &TimelineWidget::mountsHovered, &timeline,
                     [&marked](const QStringList& components) { marked = components; });
    timeline.hoverFeature(joint(1));
    CHECK(marked == three);
    timeline.hoverFeature(joint(4));
    CHECK(marked.isEmpty());

    // Open: each its own cell, marking its own component.
    timeline.setMountSetOpen(component(1), true);
    CHECK(timeline.isMountSetOpen(component(1)));
    CHECK(mountCells(timeline, 4) == 4);
    CHECK(timeline.mountCellMounts(joint(1)) == QStringList{component(1)});
    timeline.hoverFeature(joint(2));
    CHECK(marked == QStringList{component(2)});
    timeline.hoverFeature(QString());
    CHECK(marked.isEmpty());
    // Neither an unknown operation nor a mount alone opens.
    timeline.setMountSetOpen(component(4), true);
    CHECK(timeline.openMountSets() == QSet<QString>{component(1)});
    timeline.setMountSetOpen(component(1), false);
    CHECK(mountCells(timeline, 4) == 2);
  }
  // A design of before, whose mounts name no operation: a cell for each.
  TimelineWidget timeline(model);
  DocumentSnapshot before = emptyDesign();
  addMount(before, 1, 0, QString());
  addMount(before, 2, 0, QString());
  timeline.rebuild(before);
  CHECK(mountCells(timeline, 2) == 2);
}

void listTests() {
  const NoModel model;
  TimelineWidget timeline(model);
  timeline.resize(300, 600);
  DocumentSnapshot snapshot = oneOperation(3, QStringLiteral("repeat"));
  timeline.rebuild(snapshot);
  QTreeWidget* list = listOf(timeline);
  CHECK(list != nullptr);
  if (list == nullptr) {
    return;
  }
  CHECK(topRows(list) == QStringList({kThree, kAlone}));
  CHECK(list->topLevelItem(0)->childIndicatorPolicy() == QTreeWidgetItem::ShowIndicator);
  CHECK(!list->topLevelItem(0)->isExpanded());

  // Open: a row per mounted component by its occurrence, closed.
  timeline.setMountSetOpen(component(1), true);
  settle();
  CHECK(topRows(list) == QStringList({kThree, kAlone}));
  CHECK(list->topLevelItem(0)->isExpanded());
  CHECK(rowsUnder(list->topLevelItem(0)) ==
        QStringList({QStringLiteral("Bracket1:1"), QStringLiteral("Bracket2:1"), QStringLiteral("Bracket3:1")}));
  CHECK(rowsUnder(list->topLevelItem(0)->child(1)).isEmpty());

  // One component opened: its items in words.
  timeline.setMountOpen(component(2), true);
  settle();
  CHECK(rowsUnder(list->topLevelItem(0)->child(1)) ==
        QStringList({QStringLiteral("Joint: Joint2"), QStringLiteral("Point: Point2"), QStringLiteral("Hole: Hole2"),
                     QStringLiteral("Component: Bracket2")}));
  CHECK(rowsUnder(list->topLevelItem(0)->child(0)).isEmpty());

  // The marker between the mounts: a folded one says how many are after it,
  // one and two of them in words that read right (mitcad#7457).
  timeline.setMountSetOpen(component(1), false);
  for (const int after : {1, 2}) {
    snapshot.marker = 3 * (3 - after); // each mount has three features
    timeline.rebuild(snapshot);
    settle();
    CHECK(topRows(list).first() == QStringLiteral("%1 (%2 rolled back)").arg(kThree).arg(after));
    CHECK(timeline.featureToolTip(joint(1)).contains(QStringLiteral("<br>%1 of its 3 mounts rolled back").arg(after)));
  }
}

void keptFoldTests() {
  const NoModel model;
  const DocumentSnapshot snapshot = oneOperation(3, QStringLiteral("repeat"));
  TimelineWidget timeline(model);
  // Opened as it was left; what is gone meanwhile is forgotten.
  timeline.designOpened({}, {component(1), component(9)}, {component(2), component(9)});
  timeline.rebuild(snapshot);
  CHECK(timeline.openMountSets() == QSet<QString>{component(1)});
  CHECK(timeline.openMounts() == QSet<QString>{component(2)});
  CHECK(mountCells(timeline, 4) == 4);

  // The first mount taken out: the others stay shown, under their new first.
  DocumentSnapshot taken = emptyDesign();
  addMount(taken, 1, 0, QString());
  addMount(taken, 2, 2, QStringLiteral("repeat"));
  addMount(taken, 3, 2, QStringLiteral("repeat"));
  timeline.rebuild(taken);
  CHECK(timeline.openMountSets() == QSet<QString>{component(2)});
  CHECK(mountCells(timeline, 3) == 3);
  timeline.setMountSetOpen(component(2), false);
  CHECK(timeline.mountCellMounts(joint(2)) == QStringList({component(2), component(3)}));

  // Another design: closed at first.
  timeline.designOpened({});
  timeline.rebuild(snapshot);
  CHECK(timeline.openMountSets().isEmpty() && timeline.openMounts().isEmpty());
  CHECK(mountCells(timeline, 4) == 2);
}

// 200 mounts in ten sets: ten cells and ten rows are made, where each mount
// was one before; a set opened makes its twenty alone, and the items of a
// mount only when it is opened.
void manyTests() {
  const NoModel model;
  constexpr int kSets = 10;
  constexpr int kEach = 20;
  constexpr int kMounts = kSets * kEach;
  DocumentSnapshot sets = emptyDesign();
  DocumentSnapshot alone = emptyDesign();
  for (int number = 1; number <= kMounts; ++number) {
    addMount(sets, number, (number - 1) / kEach * kEach + 1, QStringLiteral("pattern"));
    addMount(alone, number, 0, QString());
  }
  TimelineWidget timeline(model);
  timeline.resize(300, 600);
  QTreeWidget* list = listOf(timeline);
  CHECK(list != nullptr);
  if (list == nullptr) {
    return;
  }
  timeline.rebuild(alone);
  settle();
  CHECK(mountCells(timeline, kMounts) == kMounts);
  CHECK(rowsIn(list) == kMounts);
  timeline.rebuild(sets);
  settle();
  CHECK(mountCells(timeline, kMounts) == kSets);
  CHECK(rowsIn(list) == kSets);
  timeline.setMountSetOpen(component(1), true);
  settle();
  CHECK(mountCells(timeline, kMounts) == kSets - 1 + kEach);
  CHECK(rowsIn(list) == kSets + kEach);
  timeline.setMountOpen(component(3), true);
  settle();
  CHECK(rowsIn(list) == kSets + kEach + 4);
}

void rowTests() {
  const DocumentSnapshot snapshot = oneOperation(3, QStringLiteral("repeat"));
  const MountOperation operation = mountOperation(snapshot, component(2));
  CHECK(operation.isValid() && operation.edited());
  CHECK(operation.key == component(1) && operation.name == QStringLiteral("Bracket1"));
  CHECK(operation.mounts == QStringList({component(1), component(2), component(3)}));
  CHECK(!mountOperation(snapshot, component(4)).isValid());
  CHECK(!mountOperation(oneOperation(2, QStringLiteral("series")), component(1)).edited());
  CHECK(mountCellText(QStringLiteral("Bracket"), 1) == QStringLiteral("Mount Bracket"));
  CHECK(mountCellText(QStringLiteral("Bracket"), 5) == QStringLiteral("Mount Bracket \u00d7 5"));
  CHECK(mountCellLogName(QStringLiteral("Bracket"), 5) == QStringLiteral("Bracket x5"));
  // A mount's row stands for the component and all its mount made.
  const MountItem row = mountRow(snapshot, mountOfComponent(snapshot, component(2)), QStringLiteral("Bracket2:1"));
  CHECK(row.kind == MountItem::Kind::Mount && row.mountJoint == joint(2));
  CHECK(row.occurrence == QStringLiteral("O2"));
  CHECK(row.features == QStringList({QStringLiteral("F6"), QStringLiteral("F7"), QStringLiteral("F8")}));
}

// A placed piping component's cell: the strip's own words, all that it holds
// in it, and nothing that takes it for a mounted component's.
void pipingTests() {
  DocumentSnapshot snapshot = emptyDesign();
  addMount(snapshot, 1, 0, QString());
  addMount(snapshot, 2, 0, QString());
  snapshot.buildMounts = QJsonArray{
      snapshot.buildMounts.at(0),
      pipingCell({{QStringLiteral("occurrence"), QStringLiteral("O2")},
                  {QStringLiteral("path"), QStringLiteral("O2")},
                  {QStringLiteral("component"), component(2)},
                  {QStringLiteral("name"), QStringLiteral("Elbow")},
                  {QStringLiteral("head"), joint(2)},
                  {QStringLiteral("joint"), joint(2)},
                  {QStringLiteral("bound_length"), QStringLiteral("F7")},
                  {QStringLiteral("component_features"), QJsonArray{QStringLiteral("F8")}}})};
  const NoModel model;
  TimelineWidget timeline(model);
  timeline.resize(900, 60);
  timeline.rebuild(snapshot);
  CHECK(timeline.isMountCell(joint(1)) && timeline.isMountCell(joint(2)));
  CHECK(timeline.featureToolTip(joint(2)).startsWith(QStringLiteral("<b>Piping Elbow</b>")));
  CHECK(mountOfComponent(snapshot, component(2)).isEmpty());
  const QJsonObject cell = pipingCellOf(snapshot, QStringLiteral("F7"));
  CHECK(isPipingCell(cell) && pipingCellPath(cell) == QStringLiteral("O2"));
  CHECK(mountFeatures(cell) == QStringList({QStringLiteral("F6"), QStringLiteral("F7"), QStringLiteral("F8")}));
  const QStringList rows = topRows(listOf(timeline));
  CHECK(rows.contains(QStringLiteral("Piping Elbow")) && rows.contains(QStringLiteral("Mount Bracket1")));
}

} // namespace

int timelineMountSetsTests() {
  failures = 0;
  rowTests();
  foldTests();
  listTests();
  keptFoldTests();
  manyTests();
  pipingTests();
  return failures;
}
MITCAD_UNIT_TEST(timelineMountSetsTests);
