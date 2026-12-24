// SPDX-License-Identifier: MIT
// The active component's origin (mitcad#3322, browser/ComponentOrigin):
// where the view draws and picks the origin (the active component's first
// occurrence, a shown one first; none while the root is active, the
// component is placed nowhere or where the root is), whose origin an origin item is, and which
// origin items a command's input refuses (another component's, from its
// Origin folder in the Browser), and which the joint family's origins take
// (mitcad#6000).
#include "UnitTests.hpp"
#include "browser/ComponentOrigin.hpp"
#include "framework/Command.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <TopoDS_Shape.hxx>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>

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

// The joint family's origins (mitcad#6000, cloud report #2317): Joint's
// Origin A and B and Direction A and B, As-Built Joint's Motion Origin,
// Constraint's and Constraint Set's Geometry 1 and 2 (their inputs'
// InputDef::takesOtherOrigins) take another component's origin from its
// Origin folder at its occurrence, and the root's own while another
// component's origin is drawn elsewhere; every other input refuses
// another component's origin as before (mitcad#3322), Joint Origin too.
void jointFamilyOriginTests() {
  using namespace component_origin;
  DocumentSnapshot snapshot = design();
  const SelectionItem bYz = item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O1/O2"));
  const SelectionItem aYz = item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O3"));
  const SelectionItem bZ = item(SelectKind::Axis, QStringLiteral("z"), QStringLiteral("O1/O2"));
  const SelectionItem bPoint = item(SelectKind::Point, QStringLiteral("origin"), QStringLiteral("O1/O2"));
  const SelectionItem rootYz = item(SelectKind::Plane, QStringLiteral("yz"), QString());

  // A active, drawn at A:2: B:1's YZ refused by the other inputs, with the
  // same message as foreignOriginRefusal; taken by the joint family's.
  CHECK(originRefusal(snapshot, bYz, false) == foreignOriginRefusal(snapshot, bYz));
  CHECK(originRefusal(snapshot, bYz, false).contains(QStringLiteral("B:1")));
  CHECK(originRefusal(snapshot, bYz, true).isEmpty());
  CHECK(originRefusal(snapshot, bZ, true).isEmpty());
  CHECK(originRefusal(snapshot, bPoint, true).isEmpty());
  // The active component's own: taken by both.
  CHECK(originRefusal(snapshot, aYz, false).isEmpty());
  CHECK(originRefusal(snapshot, aYz, true).isEmpty());
  // The root's own (no occurrence): taken; its Browser rows are set aside
  // for the other inputs (A's origin is drawn at A:2) and selectable for
  // the joint family's.
  CHECK(originRefusal(snapshot, rootYz, true).isEmpty());
  CHECK(rootOriginAside(snapshot));
  CHECK(!rootOriginSelectable(snapshot, false));
  CHECK(rootOriginSelectable(snapshot, true));
  // An occurrence that is gone: refused by both.
  const SelectionItem gone = item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O9"));
  CHECK(!originRefusal(snapshot, gone, true).isEmpty());
  CHECK(!originRefusal(snapshot, gone, false).isEmpty());
  // Not an origin item: never refused here.
  CHECK(originRefusal(snapshot, item(SelectKind::Plane, QStringLiteral("F5"), QStringLiteral("O9")), true).isEmpty());

  // The root active (the reported case: A:1's YZ and B:1's YZ, or A:1's
  // YZ and the assembly's): both components' origins taken by the joint
  // family's inputs, refused by the others; the root's rows selectable
  // for every input.
  for (const QString& root : {QStringLiteral("C0"), QString()}) {
    snapshot.activeComponent = root;
    CHECK(originRefusal(snapshot, bYz, true).isEmpty());
    CHECK(originRefusal(snapshot, aYz, true).isEmpty());
    CHECK(!originRefusal(snapshot, bYz, false).isEmpty());
    CHECK(!originRefusal(snapshot, aYz, false).isEmpty());
    CHECK(originRefusal(snapshot, rootYz, false).isEmpty());
    CHECK(rootOriginSelectable(snapshot, false));
    CHECK(rootOriginSelectable(snapshot, true));
  }

  // D active, where the root is: the root's origin is D's as drawn, its
  // rows selectable for every input, as before.
  snapshot.activeComponent = QStringLiteral("C4");
  CHECK(rootOriginSelectable(snapshot, false));
  CHECK(rootOriginSelectable(snapshot, true));
}

// A design of Root (C0) with A:1 (O1, C1) and B:1 (O2, C2), as the
// `components` query answers it; `active` the active component and
// `drawn` where the window draws its origin (originDrawnAt).
class OriginModel : public CommandContext {
public:
  QString active = QStringLiteral("C0");
  QString drawn;

  QJsonValue query(const QJsonObject& request) const override {
    if (request.value(QStringLiteral("query")).toString() != QLatin1String("components")) {
      throw std::runtime_error("not answered");
    }
    const auto component = [](const char* uid, const char* name) {
      return QJsonObject{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                         {QStringLiteral("name"), QString::fromLatin1(name)}};
    };
    const auto placed = [](const char* uid, const char* name, const char* of) {
      return QJsonObject{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                         {QStringLiteral("name"), QString::fromLatin1(name)},
                         {QStringLiteral("component"), QString::fromLatin1(of)},
                         {QStringLiteral("children"), QJsonArray()}};
    };
    return QJsonObject{
        {QStringLiteral("active"), active},
        {QStringLiteral("components"),
         QJsonArray{component("C0", "Root"), component("C1", "A"), component("C2", "B")}},
        {QStringLiteral("occurrences"), QJsonArray{placed("O1", "A:1", "C1"), placed("O2", "B:1", "C2")}}};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
  QString originDrawnAt() const override { return drawn; }
};

// The picked origin's words in the panel (mitcad#6000, CommandContext::
// itemText): another component's origin with its occurrence ("Origin YZ
// of B:1"), the root's own with the root's name while the active
// component's origin is drawn elsewhere; the active component's own and
// the root's while it is the one drawn as before ("Origin YZ").
void originWordsTests() {
  OriginModel model;
  const auto of = [](const QString& label, const char* name) {
    return QCoreApplication::translate("Selection", "%1 of %2").arg(label, QString::fromLatin1(name));
  };
  // The plain labels, the root active (whatever names Preferences gives
  // the planes).
  const QString yz = model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QString()));
  const QString z = model.itemText(item(SelectKind::Axis, QStringLiteral("z"), QString()));
  const QString point = model.itemText(item(SelectKind::Point, QStringLiteral("origin"), QString()));
  CHECK(!yz.isEmpty() && !z.isEmpty() && !point.isEmpty());

  // The root active (the reported case): A:1's and B:1's from their
  // Origin folders by their occurrences.
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O1"))) == of(yz, "A:1"));
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O2"))) == of(yz, "B:1"));
  CHECK(model.itemText(item(SelectKind::Axis, QStringLiteral("z"), QStringLiteral("O2"))) == of(z, "B:1"));
  CHECK(model.itemText(item(SelectKind::Point, QStringLiteral("origin"), QStringLiteral("O2"))) == of(point, "B:1"));
  // A path that leads nowhere: the label alone.
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O9"))) == yz);

  // A active, drawn at A:1: its own as before, B's by its occurrence, the
  // root's by the root's name.
  model.active = QStringLiteral("C1");
  model.drawn = QStringLiteral("O1");
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O1"))) == yz);
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QStringLiteral("O2"))) == of(yz, "B:1"));
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QString())) == of(yz, "Root"));

  // A active where the root is: one origin, as before.
  model.drawn.clear();
  CHECK(model.itemText(item(SelectKind::Plane, QStringLiteral("yz"), QString())) == yz);

  // Not an origin item: unchanged.
  CHECK(!model.itemText(item(SelectKind::Plane, QStringLiteral("F5"), QStringLiteral("O2"))).contains(
      QStringLiteral("B:1")));
}

// mitcad#6001: the eye of an occurrence's Origin folder draws its
// component's origin where the occurrence places it, with Root (or another
// component) active, while every other gate shows it; the active
// component's origin is drawn as before whatever its eye says.
void eyeOriginTests() {
  using namespace component_origin;
  const QString a = QStringLiteral("C1");
  const QString b = QStringLiteral("C2");
  const QString a1 = QStringLiteral("O1");
  const QString b1 = QStringLiteral("O1/O2");
  const QString a2 = QStringLiteral("O3");
  DocumentSnapshot snapshot = design();
  snapshot.activeComponent = QStringLiteral("C0");
  snapshot.originShown = true;

  // Off by default: a design saved before draws nothing new.
  CHECK(!drawnByEye(snapshot, a, a2));
  CHECK(eyeDrawnOccurrences(snapshot).isEmpty());

  // A:2's eye on with Root active: A's origin drawn at A:2 alone; the
  // design's own origin is drawn and picked as before.
  snapshot.occurrenceOrigins.insert(a2);
  CHECK(drawnByEye(snapshot, a, a2));
  CHECK(!drawnByEye(snapshot, a, a1));
  CHECK(!drawnByEye(snapshot, b, a2)); // the path leads to A, not B
  CHECK(eyeDrawnOccurrences(snapshot) == QStringList{a2});
  CHECK(drawnAt(snapshot).isEmpty());
  CHECK(!rootOriginAside(snapshot));
  CHECK(!drawnFor(snapshot, a, a2));
  // The root's origin has the Origin folder's light bulb, no such eye.
  CHECK(!drawnByEye(snapshot, QStringLiteral("C0"), QString()));

  // Every gate still applies. View › Show › Origins, in the whole design
  // and in an occurrence on the path.
  snapshot.showOrigins = false;
  CHECK(!drawnByEye(snapshot, a, a2));
  snapshot.showOrigins = true;
  snapshot.hiddenKinds.insert(QStringLiteral("origins"));
  CHECK(!drawnByEye(snapshot, a, a2));
  snapshot.hiddenKinds.clear();
  snapshot.scopedKinds.insert(a2, QSet<QString>{QStringLiteral("origins")});
  CHECK(!drawnByEye(snapshot, a, a2));
  snapshot.scopedKinds.clear();
  // The root's Origin folder's light bulb.
  snapshot.originShown = false;
  CHECK(!drawnByEye(snapshot, a, a2));
  CHECK(eyeDrawnOccurrences(snapshot).isEmpty());
  snapshot.originShown = true;
  // The component's own Hide Origins (mitcad#3997).
  snapshot.hiddenFolders.insert(a, QVector<DocumentSnapshot::Folder>{DocumentSnapshot::Folder::Origins});
  CHECK(!drawnByEye(snapshot, a, a2));
  snapshot.hiddenFolders.clear();
  // The occurrence's own light bulb.
  snapshot.occurrences[1].visible = false;
  CHECK(!drawnByEye(snapshot, a, a2));
  snapshot.occurrences[1].visible = true;
  // Isolate: another occurrence isolated hides it, its own keeps it.
  snapshot.isolation = Selection{item(SelectKind::Component, QStringLiteral("C4"), QStringLiteral("O4"))};
  CHECK(!drawnByEye(snapshot, a, a2));
  snapshot.isolation = Selection{item(SelectKind::Component, a, a2)};
  CHECK(drawnByEye(snapshot, a, a2));
  snapshot.isolation = Selection();
  CHECK(drawnByEye(snapshot, a, a2));

  // B:1's eye, inside the hidden A:1: drawn once A:1 is shown, in the
  // Browser's order.
  snapshot.occurrenceOrigins.insert(b1);
  CHECK(!drawnByEye(snapshot, b, b1));
  snapshot.occurrences[0].visible = true;
  CHECK(drawnByEye(snapshot, b, b1));
  CHECK((eyeDrawnOccurrences(snapshot) == QStringList{b1, a2}));

  // A active: its origin drawn as before (at its first shown occurrence,
  // A:1, now shown), whatever A:2's eye says; B's still by its eye.
  snapshot.activeComponent = a;
  CHECK(!drawnByEye(snapshot, a, a2));
  CHECK(drawnFor(snapshot, a, a1));
  CHECK(drawnByEye(snapshot, b, b1));
  CHECK(eyeDrawnOccurrences(snapshot) == QStringList{b1});

  // The eye turned off: nothing drawn by it.
  snapshot.activeComponent = QStringLiteral("C0");
  snapshot.occurrenceOrigins.clear();
  CHECK(!drawnByEye(snapshot, a, a2));
  CHECK(eyeDrawnOccurrences(snapshot).isEmpty());
}

} // namespace

int componentOriginTests() {
  failures = 0;
  originTests();
  isolatedOriginTests();
  jointFamilyOriginTests();
  originWordsTests();
  eyeOriginTests();
  return failures;
}
MITCAD_UNIT_TEST(componentOriginTests);
