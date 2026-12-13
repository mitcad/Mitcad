// SPDX-License-Identifier: MIT
// The active component's origin (mitcad#3322, browser/ComponentOrigin):
// where the view draws and picks the origin (the active component's first
// occurrence, a shown one first; none while the root is active, the
// component is placed nowhere or where the root is), whose origin an origin item is, and which
// origin items a command's input refuses (another component's, from its
// Origin folder in the Browser).
#include "UnitTests.hpp"
#include "browser/ComponentOrigin.hpp"

#include <cstdio>

#include <QJsonArray>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "component_origin.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// An occurrence's place in the design: moved by (x, y, z), turned a
// quarter about Z when `turned`.
QJsonArray world(double x, double y, double z, bool turned) {
  return QJsonArray{QJsonArray{turned ? 0.0 : 1.0, turned ? -1.0 : 0.0, 0.0, x},
                    QJsonArray{turned ? 1.0 : 0.0, turned ? 0.0 : 1.0, 0.0, y}, QJsonArray{0.0, 0.0, 1.0, z},
                    QJsonArray{0.0, 0.0, 0.0, 1.0}};
}

DocumentSnapshot::Occurrence occurrence(const QString& uid, const QString& name, const QString& path,
                                        const QString& component, bool visible = true,
                                        const QJsonArray& placed = world(0.0, 0.0, 4.0, true)) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.name = name;
  made.path = path;
  made.component = component;
  made.visible = visible;
  made.world = placed;
  return made;
}

// Root (C0); A:1 (O1, C1), hidden, holding B:1 (O1/O2, C2); A:2 (O3, C1)
// shown; C (C3) placed nowhere; D:1 (O4, C4) where the root is, as a new
// design's Component1. Each other occurrence turned and moved up. A is
// active.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  const auto component = [](const QString& uid, const QString& name) {
    DocumentSnapshot::Component made;
    made.uid = uid;
    made.name = name;
    return made;
  };
  snapshot.components.append(component(QStringLiteral("C0"), QStringLiteral("Root")));
  snapshot.components.append(component(QStringLiteral("C1"), QStringLiteral("A")));
  snapshot.components.append(component(QStringLiteral("C2"), QStringLiteral("B")));
  snapshot.components.append(component(QStringLiteral("C3"), QStringLiteral("C")));
  snapshot.components.append(component(QStringLiteral("C4"), QStringLiteral("D")));
  DocumentSnapshot::Occurrence first =
      occurrence(QStringLiteral("O1"), QStringLiteral("A:1"), QStringLiteral("O1"), QStringLiteral("C1"), false);
  first.children.append(
      occurrence(QStringLiteral("O2"), QStringLiteral("B:1"), QStringLiteral("O1/O2"), QStringLiteral("C2")));
  snapshot.occurrences.append(first);
  snapshot.occurrences.append(
      occurrence(QStringLiteral("O3"), QStringLiteral("A:2"), QStringLiteral("O3"), QStringLiteral("C1")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O4"), QStringLiteral("D:1"), QStringLiteral("O4"),
                                         QStringLiteral("C4"), true, world(0.0, 0.0, 0.0, false)));
  snapshot.activeComponent = QStringLiteral("C1");
  return snapshot;
}

SelectionItem item(SelectKind kind, const QString& uid, const QString& occurrence) {
  SelectionItem made;
  made.kind = kind;
  made.owner = uid;
  made.occurrence = occurrence;
  return made;
}

void originTests() {
  using namespace component_origin;
  DocumentSnapshot snapshot = design();

  // The origin's ids, as planes, axes and the point only.
  for (const char* uid : {"xy", "xz", "yz", "x", "y", "z", "origin"}) {
    CHECK(isOriginDatum(QString::fromLatin1(uid)));
  }
  CHECK(!isOriginDatum(QStringLiteral("F5")));
  CHECK(isOriginItem(item(SelectKind::Plane, QStringLiteral("xz"), QString())));
  CHECK(isOriginItem(item(SelectKind::Axis, QStringLiteral("z"), QStringLiteral("O3"))));
  CHECK(isOriginItem(item(SelectKind::Point, QStringLiteral("origin"), QString())));
  CHECK(!isOriginItem(item(SelectKind::Face, QStringLiteral("xz"), QString())));
  CHECK(!isOriginItem(item(SelectKind::Plane, QStringLiteral("F5"), QString())));

  // A active: its origin is drawn at its first shown occurrence, A:2,
  // where its sketches are shown (A:1 is hidden).
  CHECK(componentActive(snapshot));
  CHECK(drawnAt(snapshot) == QStringLiteral("O3"));
  CHECK(rootOriginAside(snapshot));
  CHECK(drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O3")));
  CHECK(!drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O1")));
  CHECK(!drawnFor(snapshot, QStringLiteral("C2"), QStringLiteral("O1/O2")));

  // Whose origin an item is: without an occurrence the active component's,
  // with one that occurrence's component's.
  CHECK(originComponent(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QString())) == QStringLiteral("C1"));
  CHECK(originComponent(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O3"))) ==
        QStringLiteral("C1"));
  CHECK(originComponent(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O1/O2"))) ==
        QStringLiteral("C2"));
  CHECK(originComponent(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O9"))).isEmpty());
  CHECK(originComponent(snapshot, item(SelectKind::Plane, QStringLiteral("F5"), QStringLiteral("O3"))).isEmpty());

  // The active component's own at any of its occurrences: taken.
  CHECK(ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O3"))));
  CHECK(ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O1"))));
  CHECK(ownOrigin(snapshot, item(SelectKind::Axis, QStringLiteral("x"), QString())));
  CHECK(foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O3"))).isEmpty());
  CHECK(foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("xy"), QString())).isEmpty());
  // Not an origin item: never refused here.
  CHECK(foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("F5"), QStringLiteral("O1/O2")))
            .isEmpty());

  // B's origin from its Origin folder: refused, naming its occurrence.
  const QString refused =
      foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O1/O2")));
  CHECK(!ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O1/O2"))));
  CHECK(refused.contains(QStringLiteral("B:1")));
  CHECK(refused.contains(QStringLiteral("activate")));
  // A path that leads nowhere.
  CHECK(!foreignOriginRefusal(snapshot, item(SelectKind::Point, QStringLiteral("origin"), QStringLiteral("O9")))
             .isEmpty());

  // The occurrences' names, the root's for none.
  CHECK(occurrenceName(snapshot, QStringLiteral("O1/O2")) == QStringLiteral("B:1"));
  CHECK(occurrenceName(snapshot, QStringLiteral("O3")) == QStringLiteral("A:2"));
  CHECK(occurrenceName(snapshot, QString()) == snapshot.componentName(QStringLiteral("C0")));

  // B active: drawn at its only occurrence, in the hidden A:1; A's origin
  // is now another component's.
  snapshot.activeComponent = QStringLiteral("C2");
  CHECK(drawnAt(snapshot) == QStringLiteral("O1/O2"));
  CHECK(!foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O3"))).isEmpty());
  CHECK(foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("xz"), QStringLiteral("O1/O2"))).isEmpty());

  // C, placed nowhere: drawn at the design's origin.
  snapshot.activeComponent = QStringLiteral("C3");
  CHECK(componentActive(snapshot));
  CHECK(drawnAt(snapshot).isEmpty());
  CHECK(!rootOriginAside(snapshot));

  // D, where the root is: its origin is the design's, drawn and picked as
  // before (no pale root origin), its Origin folder the one drawn.
  snapshot.activeComponent = QStringLiteral("C4");
  CHECK(drawnAt(snapshot).isEmpty());
  CHECK(!rootOriginAside(snapshot));
  CHECK(drawnFor(snapshot, QStringLiteral("C4"), QStringLiteral("O4")));
  CHECK(ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xy"), QString())));
  CHECK(ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xy"), QStringLiteral("O4"))));

  // The root active: the design's origin, as before; an item without an
  // occurrence is the root's, a component's from its Origin folder is
  // refused.
  for (const QString& root : {QStringLiteral("C0"), QString()}) {
    snapshot.activeComponent = root;
    CHECK(!componentActive(snapshot));
    CHECK(drawnAt(snapshot).isEmpty());
    CHECK(!rootOriginAside(snapshot));
    CHECK(!drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O3")));
    CHECK(ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xy"), QString())));
    CHECK(!foreignOriginRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("xy"), QStringLiteral("O3"))).isEmpty());
  }
}

// mitcad#4478: Bolt (C1) placed three times, Bolt:1 (O1) where the root
// is, Bolt:2 (O2) 40 mm and Bolt:3 (O3) 80 mm along x; Bolt active.
DocumentSnapshot bolts() {
  DocumentSnapshot snapshot;
  snapshot.occurrences.append(occurrence(QStringLiteral("O1"), QStringLiteral("Bolt:1"), QStringLiteral("O1"),
                                         QStringLiteral("C1"), true, world(0.0, 0.0, 0.0, false)));
  snapshot.occurrences.append(occurrence(QStringLiteral("O2"), QStringLiteral("Bolt:2"), QStringLiteral("O2"),
                                         QStringLiteral("C1"), true, world(40.0, 0.0, 0.0, false)));
  snapshot.occurrences.append(occurrence(QStringLiteral("O3"), QStringLiteral("Bolt:3"), QStringLiteral("O3"),
                                         QStringLiteral("C1"), true, world(80.0, 0.0, 0.0, false)));
  snapshot.activeComponent = QStringLiteral("C1");
  return snapshot;
}

// The active component's origin under Isolate (mitcad#4478): at the
// occurrence a sketch of it without a place is drawn at
// (sketch_place::drawnAt), so that a sketch on an origin plane is edited
// where it will be drawn.
void isolatedOriginTests() {
  using namespace component_origin;
  DocumentSnapshot snapshot = bolts();
  const auto isolated = [](SelectKind kind, const QString& owner, const QString& occurrence) {
    SelectionItem made;
    made.kind = kind;
    made.owner = owner;
    made.occurrence = occurrence;
    return made;
  };

  // Nothing isolated: Bolt:1, where the root is, as before.
  CHECK(originOccurrence(snapshot) == QStringLiteral("O1"));
  CHECK(drawnAt(snapshot).isEmpty());
  CHECK(!rootOriginAside(snapshot));
  CHECK(drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O1")));

  // Bolt:2 isolated (the reported case): drawn and picked there, not at
  // Bolt:1, which Isolate hides; the root's set aside.
  snapshot.isolation = Selection{isolated(SelectKind::Component, QStringLiteral("C1"), QStringLiteral("O2"))};
  CHECK(originOccurrence(snapshot) == QStringLiteral("O2"));
  CHECK(drawnAt(snapshot) == QStringLiteral("O2"));
  CHECK(rootOriginAside(snapshot));
  CHECK(drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O2")));
  CHECK(!drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O1")));
  CHECK(ownOrigin(snapshot, item(SelectKind::Plane, QStringLiteral("xy"), QStringLiteral("O2"))));

  // A body of Bolt:3 isolated: Bolt:3.
  snapshot.isolation = Selection{isolated(SelectKind::Body, QStringLiteral("F1.b0"), QStringLiteral("O3"))};
  CHECK(drawnAt(snapshot) == QStringLiteral("O3"));

  // Bolt:1 isolated: where the root is, as without an isolation.
  snapshot.isolation = Selection{isolated(SelectKind::Component, QStringLiteral("C1"), QStringLiteral("O1"))};
  CHECK(drawnAt(snapshot).isEmpty());
  CHECK(drawnFor(snapshot, QStringLiteral("C1"), QStringLiteral("O1")));

  // Bolt:2 isolated but its eye off: nothing of Bolt is drawn; its first
  // shown occurrence, as before.
  snapshot.isolation = Selection{isolated(SelectKind::Component, QStringLiteral("C1"), QStringLiteral("O2"))};
  snapshot.occurrences[1].visible = false;
  CHECK(originOccurrence(snapshot) == QStringLiteral("O1"));
  CHECK(drawnAt(snapshot).isEmpty());
  snapshot.occurrences[1].visible = true;

  // The root active: the design's origin under any isolation.
  snapshot.activeComponent = QStringLiteral("C0");
  CHECK(originOccurrence(snapshot).isEmpty());
  CHECK(drawnAt(snapshot).isEmpty());
}

} // namespace

int componentOriginTests() {
  failures = 0;
  originTests();
  isolatedOriginTests();
  return failures;
}
MITCAD_UNIT_TEST(componentOriginTests);
