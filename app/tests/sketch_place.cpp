// SPDX-License-Identifier: MIT
// Where a component's finished sketch is drawn and picked (mitcad#4455,
// browser/SketchPlace): at the occurrence it was made on while that is
// shown and inside the isolation, else at the first occurrence that is
// both, else nowhere; the root's always; mitcad#1194's hidden first
// occurrence still skipped.
#include "UnitTests.hpp"
#include "browser/SketchPlace.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Occurrence occurrence(const QString& uid, const QString& path, const QString& component,
                                        bool visible = true) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.name = uid;
  made.path = path;
  made.component = component;
  made.visible = visible;
  return made;
}

// Root (C0); Bolt (C1) placed three times at the root: O1, O2, O3;
// Assembly:1 (O4, C2) hidden, holding Plate:1 (O4/O5, C3); Plate:2 (O6,
// C3) at the root, shown (mitcad#1194's case).
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  snapshot.occurrences.append(occurrence(QStringLiteral("O1"), QStringLiteral("O1"), QStringLiteral("C1")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O2"), QStringLiteral("O2"), QStringLiteral("C1")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O3"), QStringLiteral("O3"), QStringLiteral("C1")));
  DocumentSnapshot::Occurrence assembly =
      occurrence(QStringLiteral("O4"), QStringLiteral("O4"), QStringLiteral("C2"), false);
  assembly.children.append(occurrence(QStringLiteral("O5"), QStringLiteral("O4/O5"), QStringLiteral("C3")));
  snapshot.occurrences.append(assembly);
  snapshot.occurrences.append(occurrence(QStringLiteral("O6"), QStringLiteral("O6"), QStringLiteral("C3")));
  return snapshot;
}

SelectionItem isolated(SelectKind kind, const QString& owner, const QString& occurrence) {
  SelectionItem made;
  made.kind = kind;
  made.owner = owner;
  made.occurrence = occurrence;
  return made;
}

void placeTests() {
  using namespace sketch_place;
  DocumentSnapshot snapshot = design();
  const QString bolt = QStringLiteral("C1");
  const QString plate = QStringLiteral("C3");
  const QStringList onSecond{QStringLiteral("O2")};
  const Selection none;
  const Selection second{isolated(SelectKind::Component, bolt, QStringLiteral("O2"))};

  // Made on the second of three, nothing isolated: drawn there, not at the
  // first (the reporter's first attempt).
  CHECK(drawnAt(snapshot, none, bolt, onSecond) == QStringLiteral("O2"));
  CHECK(drawnHere(snapshot, none, QStringLiteral("O2")));
  // Without where it was made: the first shown, as before.
  CHECK(drawnAt(snapshot, none, bolt, QStringList()) == QStringLiteral("O1"));

  // The second isolated (the reported case): drawn there; the others are
  // isolated out.
  CHECK(drawnAt(snapshot, second, bolt, onSecond) == QStringLiteral("O2"));
  CHECK(drawnHere(snapshot, second, QStringLiteral("O2")));
  CHECK(!drawnHere(snapshot, second, QStringLiteral("O1")));
  CHECK(!drawnHere(snapshot, second, QStringLiteral("O3")));
  // Not known where it was made, or made on the first: the isolated one.
  CHECK(drawnAt(snapshot, second, bolt, QStringList()) == QStringLiteral("O2"));
  CHECK(drawnAt(snapshot, second, bolt, QStringList{QStringLiteral("O1")}) == QStringLiteral("O2"));
  // The first of several made-at places that is drawn.
  CHECK(drawnAt(snapshot, second, bolt, QStringList{QStringLiteral("O3"), QStringLiteral("O2")}) ==
        QStringLiteral("O2"));

  // The second's eye off: drawn on the first shown.
  snapshot.occurrences[1].visible = false;
  CHECK(drawnAt(snapshot, none, bolt, onSecond) == QStringLiteral("O1"));
  CHECK(!drawnHere(snapshot, none, QStringLiteral("O2")));
  // Isolated and hidden by its eye: nowhere shown inside the isolation;
  // the component's first occurrence, which the view leaves out.
  const QString hidden = drawnAt(snapshot, second, bolt, onSecond);
  CHECK(hidden == QStringLiteral("O1"));
  CHECK(!drawnHere(snapshot, second, hidden));
  snapshot.occurrences[1].visible = true;

  // A body of the third isolated: the third is in view.
  const Selection body{isolated(SelectKind::Body, QStringLiteral("F1.b0"), QStringLiteral("O3"))};
  CHECK(inIsolation(body, QStringLiteral("O3")));
  CHECK(!inIsolation(body, QStringLiteral("O2")));
  CHECK(drawnAt(snapshot, body, bolt, onSecond) == QStringLiteral("O3"));
  // A path that only begins like the isolated one is not inside it.
  CHECK(!inIsolation(second, QStringLiteral("O23")));
  CHECK(inIsolation(none, QStringLiteral("O23")));

  // A made-at path of another component, or one that leads nowhere, is
  // passed over.
  CHECK(drawnAt(snapshot, none, bolt, QStringList{QStringLiteral("O6")}) == QStringLiteral("O1"));
  CHECK(drawnAt(snapshot, none, bolt, QStringList{QStringLiteral("O9")}) == QStringLiteral("O1"));

  // mitcad#1194: Plate's first occurrence is in the hidden Assembly:1; its
  // sketch is drawn at the shown Plate:2, also when made at the hidden one.
  CHECK(drawnAt(snapshot, none, plate, QStringList()) == QStringLiteral("O6"));
  CHECK(drawnAt(snapshot, none, plate, QStringList{QStringLiteral("O4/O5")}) == QStringLiteral("O6"));
  CHECK(!drawnHere(snapshot, none, QStringLiteral("O4/O5")));
  // Assembly:1 isolated but hidden: Plate's sketch is drawn nowhere.
  const Selection assembly{isolated(SelectKind::Component, QStringLiteral("C2"), QStringLiteral("O4"))};
  CHECK(inIsolation(assembly, QStringLiteral("O4/O5")));
  CHECK(!drawnHere(snapshot, assembly, drawnAt(snapshot, assembly, plate, QStringList())));

  // The root's sketches: no occurrence, drawn under any isolation.
  CHECK(drawnAt(snapshot, second, QStringLiteral("C0"), onSecond).isEmpty());
  CHECK(drawnHere(snapshot, second, QString()));
  // A component placed nowhere: no occurrence.
  CHECK(drawnAt(snapshot, none, QStringLiteral("C7"), QStringList()).isEmpty());
  // As empty as the root's, but nothing of it is drawn (a component that
  // Remove Component took out, mitcad#8216); a hidden one's is placed.
  for (const QString& component : {QStringLiteral("C0"), QStringLiteral("C2"), QStringLiteral("C7")}) {
    DocumentSnapshot placed = design();
    DocumentSnapshot::Feature plane;
    plane.uid = QStringLiteral("F1");
    plane.type = QStringLiteral("construction_plane");
    plane.component = component;
    placed.features.append(plane);
    placed.featureShown.insert(plane.uid, true);
    DocumentSnapshot::Body made;
    made.component = component;
    placed.bodies.insert(QStringLiteral("F2.b0"), made);
    const bool somewhere = component != QStringLiteral("C7");
    CHECK(placed.isPlaced(QStringLiteral("F1")) == somewhere);
    CHECK(placed.isDrawn(QStringLiteral("F1")) == somewhere);
    CHECK(placed.isPlaced(QStringLiteral("F2.b0")) == somewhere);
  }
}

DocumentSnapshot::Feature sketchOf(const QString& component, const QString& place = QString()) {
  DocumentSnapshot::Feature sketch;
  sketch.uid = QStringLiteral("F2");
  sketch.name = QStringLiteral("Sketch1");
  sketch.type = QStringLiteral("sketch");
  sketch.component = component;
  sketch.place = place;
  return sketch;
}

// mitcad#4478: where a sketch without links was made is saved with the
// design (the timeline's `place`), so that a design opened again draws it
// there; Finish Sketch keeps it for a component placed several times.
void savedPlaceTests() {
  using namespace sketch_place;
  const DocumentSnapshot snapshot = design();
  const QString bolt = QStringLiteral("C1");
  const QString plate = QStringLiteral("C3");
  const Selection none;
  const Selection second{isolated(SelectKind::Component, bolt, QStringLiteral("O2"))};
  const Selection third{isolated(SelectKind::Component, bolt, QStringLiteral("O3"))};

  // An origin-plane sketch made on Bolt:2, the design opened again: its
  // saved place is where it was made, isolated or not.
  const DocumentSnapshot::Feature onSecond = sketchOf(bolt, QStringLiteral("O2"));
  CHECK(madeAt(onSecond) == QStringList{QStringLiteral("O2")});
  CHECK(drawnAt(snapshot, none, bolt, madeAt(onSecond)) == QStringLiteral("O2"));
  CHECK(drawnAt(snapshot, second, bolt, madeAt(onSecond)) == QStringLiteral("O2"));
  // Bolt:3 isolated: drawn there, where the isolation keeps it.
  CHECK(drawnAt(snapshot, third, bolt, madeAt(onSecond)) == QStringLiteral("O3"));
  // A design saved without a place: the first shown, as before.
  const DocumentSnapshot::Feature older = sketchOf(bolt);
  CHECK(madeAt(older).isEmpty());
  CHECK(drawnAt(snapshot, none, bolt, madeAt(older)) == QStringLiteral("O1"));

  // Links come first: their targets, then the saved place.
  DocumentSnapshot::Feature linked = sketchOf(bolt, QStringLiteral("O2"));
  linked.geometryLinks.append({QStringLiteral("F2"), QStringLiteral("O6"), QStringLiteral("O3"), QString()});
  linked.geometryLinks.append({QStringLiteral("F2"), QStringLiteral("O6"), QStringLiteral("O3"), QString()});
  CHECK(madeAt(linked) == (QStringList{QStringLiteral("O3"), QStringLiteral("O2")}));
  CHECK(drawnAt(snapshot, none, bolt, madeAt(linked)) == QStringLiteral("O3"));

  // How often a component is placed: each path, hidden ones too.
  CHECK(placedSeveralTimes(snapshot, bolt));
  CHECK(placedSeveralTimes(snapshot, plate)); // Plate:1 in the hidden Assembly:1, and Plate:2
  CHECK(!placedSeveralTimes(snapshot, QStringLiteral("C2")));
  CHECK(!placedSeveralTimes(snapshot, QStringLiteral("C0")));
  CHECK(!placedSeveralTimes(snapshot, QStringLiteral("C7")));

  // What Finish Sketch keeps: where sketch mode showed a sketch without
  // links of a component placed several times.
  CHECK(placeToKeep(snapshot, older, QStringLiteral("O2")) == QStringLiteral("O2"));
  CHECK(placeToKeep(snapshot, onSecond, QStringLiteral("O3")) == QStringLiteral("O3"));
  // Not one its links place, nor a root's sketch, nor a component placed
  // once, nor an occurrence of another component.
  CHECK(placeToKeep(snapshot, linked, QStringLiteral("O2")).isEmpty());
  CHECK(placeToKeep(snapshot, sketchOf(QStringLiteral("C0")), QString()).isEmpty());
  CHECK(placeToKeep(snapshot, sketchOf(QStringLiteral("C2")), QStringLiteral("O4")).isEmpty());
  CHECK(placeToKeep(snapshot, older, QStringLiteral("O6")).isEmpty());
  CHECK(placeToKeep(snapshot, older, QString()).isEmpty());
}

} // namespace

int sketchPlaceTests() {
  failures = 0;
  placeTests();
  savedPlaceTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchPlaceTests);
