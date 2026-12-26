// SPDX-License-Identifier: MIT
// Owner and frame resolution for Move/Copy of placed components
// (mitcad#2302, mitcad#2724), a parent in another branch than the active
// component (mitcad#3196), including picks with different owners; an
// imported plate placed against another component's body (mitcad#3409).
#include "UnitTests.hpp"
#include "commands/MoveTarget.hpp"

#include <cstdio>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "move_target.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::cmd;

QJsonObject node(const char* uid, const char* component, double x, const QJsonArray& children = QJsonArray()) {
  const QJsonArray world{QJsonArray{1, 0, 0, x}, QJsonArray{0, 1, 0, 0}, QJsonArray{0, 0, 1, 0}};
  return {{QStringLiteral("uid"), QLatin1String(uid)},
          {QStringLiteral("component"), QLatin1String(component)},
          {QStringLiteral("world"), world},
          {QStringLiteral("children"), children}};
}

// The `components` query's tree: the root places Component1 (C1, O1) and
// Other (C6, O7, with Pin C7 at O8). Component1 places Downdraft (C2, O2)
// and Bracket (C5, O6); Downdraft places Common (C3) twice, O3 and O5,
// each with Logo (C4, its own occurrence O4, seen once per Common).
QJsonArray tree() {
  const QJsonArray logo{node("O4", "C4", 0)};
  const QJsonArray common{node("O3", "C3", 30, logo), node("O5", "C3", 50, logo)};
  const QJsonArray component1{node("O2", "C2", 20, common), node("O6", "C5", 60)};
  return {node("O1", "C1", 10, component1), node("O7", "C6", 70, QJsonArray{node("O8", "C7", 80)})};
}

void treeTests() {
  const QJsonArray occurrences = tree();
  CHECK(componentAtPath(occurrences, QString()) == QStringLiteral("C0"));
  CHECK(componentAtPath(occurrences, QStringLiteral("O1/O2/O5/O4")) == QStringLiteral("C4"));
  CHECK(componentAtPath(occurrences, QStringLiteral("O1/O9")).isEmpty());
  CHECK(occurrenceNodeAt(occurrences, QStringLiteral("O1/O2/O5")).value(QStringLiteral("component")).toString() ==
        QStringLiteral("C3"));
  CHECK(occurrenceNodeAt(occurrences, QString()).isEmpty());
  CHECK(parentPathOf(QStringLiteral("O1/O2/O3/O4")) == QStringLiteral("O1/O2/O3"));
  CHECK(parentPathOf(QStringLiteral("O7")).isEmpty());
  CHECK(occurrenceCountOf(occurrences, QStringLiteral("C3")) == 2);
  CHECK(occurrenceCountOf(occurrences, QStringLiteral("C4")) == 2);
  CHECK(occurrenceCountOf(occurrences, QStringLiteral("C1")) == 1);
}

void targetTests() {
  const QJsonArray occurrences = tree();
  const QString active = QStringLiteral("C1");
  // The reported case: Logo picked by its row three levels under the active
  // Component1 moves in Common, its parent, at the Common it was picked in.
  MoveTarget target = moveTargetOf({QStringLiteral("O1/O2/O3/O4")}, active, occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.parentPath == QStringLiteral("O1/O2/O3"));
  CHECK(!target.mixed);
  target = moveTargetOf({QStringLiteral("O1/O2/O5/O4")}, active, occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.parentPath == QStringLiteral("O1/O2/O5"));
  // Logo in both Commons: one component, one feature.
  target = moveTargetOf({QStringLiteral("O1/O2/O3/O4"), QStringLiteral("O1/O2/O5/O4")}, active, occurrences);
  CHECK(target.component == QStringLiteral("C3") && !target.mixed);
  // Placed in the active component: moves there, as before.
  target = moveTargetOf({QStringLiteral("O1/O6")}, active, occurrences);
  CHECK(target.component == active);
  CHECK(target.parentPath == QStringLiteral("O1"));
  CHECK(!target.mixed);
  // Bracket (in Component1) beside Logo (in Common): two components.
  target = moveTargetOf({QStringLiteral("O1/O6"), QStringLiteral("O1/O2/O3/O4")}, active, occurrences);
  CHECK(target.component == active);
  CHECK(target.mixed);
  target = moveTargetOf({QStringLiteral("O1/O2/O3/O4"), QStringLiteral("O1/O2/O3")}, active, occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.mixed);
  // Not under the active component at all (another branch, mitcad#3196):
  // moves in Other, its parent, at Other's occurrence on the picked path.
  target = moveTargetOf({QStringLiteral("O7/O8")}, active, occurrences);
  CHECK(target.component == QStringLiteral("C6"));
  CHECK(target.parentPath == QStringLiteral("O7"));
  CHECK(!target.mixed);
  // The root active: a component deep inside moves in its parent; one in
  // the root in the root.
  target = moveTargetOf({QStringLiteral("O1/O2/O3/O4")}, QStringLiteral("C0"), occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.parentPath == QStringLiteral("O1/O2/O3"));
  target = moveTargetOf({QStringLiteral("O7")}, QStringLiteral("C0"), occurrences);
  CHECK(target.component == QStringLiteral("C0"));
  CHECK(target.parentPath.isEmpty());
  // Nothing picked: the active component.
  target = moveTargetOf({}, active, occurrences);
  CHECK(target.component == active && !target.mixed);
}

void ancestorTargetTests() {
  const QJsonArray occurrences = tree();
  // Like an imported component picked while it is active: its occurrence
  // belongs to Root.
  MoveTarget target = moveTargetOf({QStringLiteral("O1")}, QStringLiteral("C1"), occurrences);
  CHECK(target.component == QStringLiteral("C0"));
  CHECK(target.parentPath.isEmpty());
  CHECK(!target.mixed);

  // The active Logo (C4) can be picked through either Common. Keep the
  // picked parent frame and the parent's occurrence in the definition.
  const QString logo = QStringLiteral("O1/O2/O5/O4");
  target = moveTargetOf({logo}, QStringLiteral("C4"), occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.parentPath == QStringLiteral("O1/O2/O5"));
  CHECK(frameOccurrenceOf({logo}, target.component, occurrences) == target.parentPath);
  CHECK(parentOccurrenceToWrite({logo}, target.component, occurrences) == target.parentPath);
  CHECK(!target.mixed);

  // Pick an ancestor's occurrence. Its parent owns the move.
  target = moveTargetOf({QStringLiteral("O1/O2")}, QStringLiteral("C4"), occurrences);
  CHECK(target.component == QStringLiteral("C1"));
  CHECK(target.parentPath == QStringLiteral("O1"));

  // A sibling under a known ancestor has the same owner as the active
  // component's occurrence. A child of the active one has another owner.
  target = moveTargetOf({QStringLiteral("O1/O2"), QStringLiteral("O1/O6")}, QStringLiteral("C2"), occurrences);
  CHECK(target.component == QStringLiteral("C1") && !target.mixed);
  target = moveTargetOf({QStringLiteral("O1/O2"), QStringLiteral("O1/O2/O5")}, QStringLiteral("C2"), occurrences);
  CHECK(target.component == QStringLiteral("C1") && target.mixed);

  // A missing picked occurrence must not route through its real parent.
  target = moveTargetOf({QStringLiteral("O9")}, QStringLiteral("C1"), occurrences);
  CHECK(target.component == QStringLiteral("C1"));
  target = moveTargetOf({QStringLiteral("O1/O9")}, QStringLiteral("C2"), occurrences);
  CHECK(target.component == QStringLiteral("C2") && target.parentPath.isEmpty());
  target = moveTargetOf({QStringLiteral("O1/O2/O9/O4")}, QStringLiteral("C1"), occurrences);
  CHECK(target.component == QStringLiteral("C1") && target.parentPath.isEmpty());
}

// The reported case of mitcad#3196, two branches of the root: Base (C1,
// O1) places Cradle (C2, O2), the active component; Holder (C3) is placed
// twice in the root, O3 along X and O5 turned a quarter about Z, each
// with Pin (C4, its own occurrence O4, seen once per Holder).
QJsonArray branchTree() {
  const QJsonArray pin{node("O4", "C4", 10)};
  const QJsonArray turned{QJsonArray{0, -1, 0, 0}, QJsonArray{1, 0, 0, 100}, QJsonArray{0, 0, 1, 0}};
  QJsonObject holder2 = node("O5", "C3", 0, pin);
  holder2.insert(QStringLiteral("world"), turned);
  return {node("O1", "C1", 0, QJsonArray{node("O2", "C2", 0)}), node("O3", "C3", 100, pin), holder2};
}

void otherBranchTargetTests() {
  const QJsonArray occurrences = branchTree();
  const QString cradle = QStringLiteral("C2");
  // Pin picked through the turned Holder while Cradle stays active: the
  // move goes into Holder, Pin's parent, drawn at that Holder, and the
  // definition records it (Holder is used twice).
  const QString turnedPin = QStringLiteral("O5/O4");
  MoveTarget target = moveTargetOf({turnedPin}, cradle, occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.parentPath == QStringLiteral("O5"));
  CHECK(!target.mixed);
  CHECK(frameOccurrenceOf({turnedPin}, target.component, occurrences) == QStringLiteral("O5"));
  CHECK(parentOccurrenceToWrite({turnedPin}, target.component, occurrences) == QStringLiteral("O5"));
  const QJsonArray world =
      occurrenceNodeAt(occurrences, frameOccurrenceOf({turnedPin}, target.component, occurrences))
          .value(QStringLiteral("world"))
          .toArray();
  CHECK(world.size() == 3 && world.at(0).toArray().at(1).toDouble() == -1.0 &&
        world.at(1).toArray().at(3).toDouble() == 100.0);
  // An edit loads Pin under the recorded Holder.
  CHECK(loadedOccurrencePath(QStringLiteral("O4"), QStringLiteral("O5"), QStringLiteral("O3/O4"), occurrences) ==
        turnedPin);
  // The same Pin through the first Holder: the same component, that frame.
  target = moveTargetOf({QStringLiteral("O3/O4")}, cradle, occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.parentPath == QStringLiteral("O3"));
  CHECK(parentOccurrenceToWrite({QStringLiteral("O3/O4")}, target.component, occurrences) == QStringLiteral("O3"));
  // Both Pins: one component, one feature.
  target = moveTargetOf({QStringLiteral("O3/O4"), turnedPin}, cradle, occurrences);
  CHECK(target.component == QStringLiteral("C3") && !target.mixed);
  // Pin beside Cradle (placed in Base): two parents, refused as before.
  target = moveTargetOf({turnedPin, QStringLiteral("O1/O2")}, cradle, occurrences);
  CHECK(target.component == QStringLiteral("C3"));
  CHECK(target.mixed);
  // Holder itself, placed in the root.
  target = moveTargetOf({QStringLiteral("O5")}, cradle, occurrences);
  CHECK(target.component == QStringLiteral("C0"));
  CHECK(target.parentPath.isEmpty());
  // The active branch as before: Cradle's own occurrence moves in Base.
  target = moveTargetOf({QStringLiteral("O1/O2")}, cradle, occurrences);
  CHECK(target.component == QStringLiteral("C1"));
  CHECK(target.parentPath == QStringLiteral("O1"));
  target = moveTargetOf({QStringLiteral("O1/O2")}, QStringLiteral("C1"), occurrences);
  CHECK(target.component == QStringLiteral("C1"));
  // A path that leads nowhere in the other branch stays with Cradle.
  target = moveTargetOf({QStringLiteral("O5/O9")}, cradle, occurrences);
  CHECK(target.component == cradle && target.parentPath.isEmpty());
  // A point picked on Cradle for the move in Holder: written with its path.
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O1/O2"), QStringLiteral("C3"), QString(), occurrences) ==
        QStringLiteral("O1/O2"));
}

// The reported case of mitcad#3409 (GitHub #1144), as
// tools/ui-scripts/move-imported-p2p.mitcad-ui builds it: the root places
// Stand (C1) twice, O1 and O2; Base (C2, O3) places Cradle (C3, O4); Bay
// (C4, O5) places the imported plate (C5, O6). With `copy`, the plate is
// also placed in the root (O7).
QJsonArray importedPlateTree(bool copy) {
  QJsonArray tree{node("O1", "C1", 60), node("O2", "C1", 0), node("O3", "C2", 60, QJsonArray{node("O4", "C3", 0)}),
                  node("O5", "C4", 0, QJsonArray{node("O6", "C5", 0)})};
  if (copy) {
    tree.append(node("O7", "C5", 200));
  }
  return tree;
}

void importedPlateTests() {
  const QJsonArray occurrences = importedPlateTree(false);
  const QString plate = QStringLiteral("O5/O6");
  // Components, Bay active: the plate's Browser row moves it in Bay, drawn
  // at Bay's occurrence; both points keep their occurrences (the plate's
  // vertex, the vertex of the second Stand), Bay is placed once.
  MoveTarget target = moveTargetOf({plate}, QStringLiteral("C4"), occurrences);
  CHECK(target.component == QStringLiteral("C4"));
  CHECK(target.parentPath == QStringLiteral("O5"));
  CHECK(!target.mixed);
  CHECK(frameOccurrenceOf({plate}, target.component, occurrences) == QStringLiteral("O5"));
  CHECK(pickedOccurrenceToWrite(plate, target.component, QString(), occurrences) == plate);
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O2"), target.component, QString(), occurrences) ==
        QStringLiteral("O2"));
  CHECK(parentOccurrenceToWrite({plate}, target.component, occurrences).isEmpty());
  // Cradle, in another branch, active: the same move, in Bay.
  target = moveTargetOf({plate}, QStringLiteral("C3"), occurrences);
  CHECK(target.component == QStringLiteral("C4"));
  CHECK(target.parentPath == QStringLiteral("O5"));
  CHECK(!target.mixed);
  CHECK(pickedOccurrenceToWrite(plate, target.component, QString(), occurrences) == plate);
  // Bodies with the plate active: its vertex is its own geometry where the
  // move is drawn, the target another component's.
  const QString frame = frameOccurrenceOf({}, QStringLiteral("C5"), occurrences);
  CHECK(frame == plate);
  CHECK(!pickedOccurrenceToWrite(plate, QStringLiteral("C5"), frame, occurrences));
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O1"), QStringLiteral("C5"), frame, occurrences) ==
        QStringLiteral("O1"));
  // The plate placed twice: the vertex picked on the copy in the root keeps
  // that copy, the first one (the frame) still goes without a path.
  const QJsonArray twice = importedPlateTree(true);
  CHECK(frameOccurrenceOf({}, QStringLiteral("C5"), twice) == plate);
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O7"), QStringLiteral("C5"), plate, twice) == QStringLiteral("O7"));
  CHECK(!pickedOccurrenceToWrite(plate, QStringLiteral("C5"), plate, twice));
}

void frameTests() {
  const QJsonArray occurrences = tree();
  // The parent's occurrence on the picked path, the second Common here, not
  // Common's first occurrence.
  CHECK(frameOccurrenceOf({QStringLiteral("O1/O2/O5/O4")}, QStringLiteral("C3"), occurrences) ==
        QStringLiteral("O1/O2/O5"));
  CHECK(frameOccurrenceOf({QStringLiteral("O1/O2/O3/O4")}, QStringLiteral("C3"), occurrences) ==
        QStringLiteral("O1/O2/O3"));
  // Nothing picked under it (Bodies, Move Face): its first occurrence.
  CHECK(frameOccurrenceOf({}, QStringLiteral("C3"), occurrences) == QStringLiteral("O1/O2/O3"));
  CHECK(frameOccurrenceOf({QStringLiteral("O7/O8")}, QStringLiteral("C1"), occurrences) == QStringLiteral("O1"));
  // Hidden or not (mitcad#6471): the model takes the move's points without
  // a path through the component's first occurrence, so the panel does too.
  QJsonObject hidden = node("O1", "C1", 10);
  hidden.insert(QStringLiteral("visible"), false);
  const QJsonArray firstHidden{hidden, node("O2", "C1", 90), node("O3", "C2", 0)};
  CHECK(frameOccurrenceOf({}, QStringLiteral("C1"), firstHidden) == QStringLiteral("O1"));
  // The occurrence the definition says the move is seen at (mitcad#6481),
  // while it places the component; a picked path goes before it.
  CHECK(frameOccurrenceOf({}, QStringLiteral("C1"), firstHidden, QStringLiteral("O2")) == QStringLiteral("O2"));
  CHECK(frameOccurrenceOf({}, QStringLiteral("C1"), firstHidden, QStringLiteral("O3")) == QStringLiteral("O1"));
  CHECK(frameOccurrenceOf({}, QStringLiteral("C1"), firstHidden, QStringLiteral("O9")) == QStringLiteral("O1"));
  CHECK(frameOccurrenceOf({}, QStringLiteral("C0"), firstHidden, QStringLiteral("O2")).isEmpty());
  CHECK(frameOccurrenceOf({QStringLiteral("O1/O4")}, QStringLiteral("C1"), firstHidden, QStringLiteral("O2")) ==
        QStringLiteral("O1"));
  // The root has no occurrence: the identity.
  CHECK(frameOccurrenceOf({QStringLiteral("O7")}, QStringLiteral("C0"), occurrences).isEmpty());
  CHECK(frameOccurrenceOf({}, QString(), occurrences).isEmpty());
  // The frame's placement is that occurrence's `world`.
  const QJsonArray world =
      occurrenceNodeAt(occurrences, frameOccurrenceOf({QStringLiteral("O1/O2/O5/O4")}, QStringLiteral("C3"), occurrences))
          .value(QStringLiteral("world"))
          .toArray();
  CHECK(world.size() == 3 && world.at(0).toArray().at(3).toDouble() == 50.0);
}

// The paths a move's definition records (mitcad#2307).
void writtenPathTests() {
  const QJsonArray occurrences = tree();
  // A root-level pick (an empty path) of a move in Common, a component
  // placed deeper than the active root: written with the root path "", so
  // that the model reads it in the design's coordinates.
  const std::optional<QString> root = pickedOccurrenceToWrite(QString(), QStringLiteral("C3"), QString(), occurrences);
  CHECK(root.has_value() && root->isEmpty());
  const std::optional<QString> rootOfBodies =
      pickedOccurrenceToWrite(QString(), QStringLiteral("C3"), QStringLiteral("O1/O2/O3"), occurrences);
  CHECK(rootOfBodies.has_value() && rootOfBodies->isEmpty());
  // In the root, root-level geometry is the move's own: no path.
  CHECK(!pickedOccurrenceToWrite(QString(), QStringLiteral("C0"), QString(), occurrences));
  CHECK(!pickedOccurrenceToWrite(QString(), QString(), QString(), occurrences));
  // A move of components in Common: Common's own geometry at either of its
  // occurrences goes without a path (the moved parts' parent is the frame).
  CHECK(!pickedOccurrenceToWrite(QStringLiteral("O1/O2/O5"), QStringLiteral("C3"), QString(), occurrences));
  CHECK(!pickedOccurrenceToWrite(QStringLiteral("O1/O2/O3"), QStringLiteral("C3"), QString(), occurrences));
  // Bodies of Common, drawn at its first occurrence (mitcad#3409): its own
  // geometry there without a path, at the second Common with that path, so
  // that the other points are taken through the copy the pick was shown in.
  const QString frame = frameOccurrenceOf({}, QStringLiteral("C3"), occurrences);
  CHECK(frame == QStringLiteral("O1/O2/O3"));
  CHECK(!pickedOccurrenceToWrite(QStringLiteral("O1/O2/O3"), QStringLiteral("C3"), frame, occurrences));
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O1/O2/O5"), QStringLiteral("C3"), frame, occurrences) ==
        QStringLiteral("O1/O2/O5"));
  // Another component's geometry: its path.
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O7/O8"), QStringLiteral("C3"), QString(), occurrences) ==
        QStringLiteral("O7/O8"));
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O7/O8"), QStringLiteral("C3"), frame, occurrences) ==
        QStringLiteral("O7/O8"));
  CHECK(pickedOccurrenceToWrite(QStringLiteral("O7"), QStringLiteral("C0"), QString(), occurrences) ==
        QStringLiteral("O7"));

  // Logo picked through the second Common, used twice: the move records
  // that Common.
  CHECK(parentOccurrenceToWrite({QStringLiteral("O1/O2/O5/O4")}, QStringLiteral("C3"), occurrences) ==
        QStringLiteral("O1/O2/O5"));
  CHECK(parentOccurrenceToWrite({QStringLiteral("O1/O2/O3/O4")}, QStringLiteral("C3"), occurrences) ==
        QStringLiteral("O1/O2/O3"));
  // A parent used once, the root, or no path under the parent: none.
  CHECK(parentOccurrenceToWrite({QStringLiteral("O1/O6")}, QStringLiteral("C1"), occurrences).isEmpty());
  CHECK(parentOccurrenceToWrite({QStringLiteral("O7")}, QStringLiteral("C0"), occurrences).isEmpty());
  CHECK(parentOccurrenceToWrite({}, QStringLiteral("C3"), occurrences).isEmpty());
  CHECK(parentOccurrenceToWrite({QStringLiteral("O7/O8")}, QStringLiteral("C3"), occurrences).isEmpty());

  // An edit loads Logo under the recorded Common, not at its first path.
  const QString first = QStringLiteral("O1/O2/O3/O4");
  CHECK(loadedOccurrencePath(QStringLiteral("O4"), QStringLiteral("O1/O2/O5"), first, occurrences) ==
        QStringLiteral("O1/O2/O5/O4"));
  // Nothing recorded, or a recorded path that leads nowhere now: its first.
  CHECK(loadedOccurrencePath(QStringLiteral("O4"), QString(), first, occurrences) == first);
  CHECK(loadedOccurrencePath(QStringLiteral("O4"), QStringLiteral("O1/O9"), first, occurrences) == first);
  CHECK(loadedOccurrencePath(QStringLiteral("O4"), QStringLiteral("O1/O6"), first, occurrences) == first);
}

// The `context` of a new move of bodies or faces (mitcad#6494): the copy its
// first pick is at.
void pickedContextTests() {
  const QJsonArray occurrences = tree();
  const QString common = QStringLiteral("C3");
  // Common's body picked at its second copy, both shown: seen there, also
  // with another body picked at the first copy after it.
  CHECK(pickedContextOf({QStringLiteral("O1/O2/O5")}, common, occurrences) == QStringLiteral("O1/O2/O5"));
  CHECK(pickedContextOf({QStringLiteral("O1/O2/O5"), QStringLiteral("O1/O2/O3")}, common, occurrences) ==
        QStringLiteral("O1/O2/O5"));
  // At the first copy: nothing to write, as before.
  CHECK(pickedContextOf({QStringLiteral("O1/O2/O3")}, common, occurrences).isEmpty());
  CHECK(pickedContextOf({QStringLiteral("O1/O2/O3"), QStringLiteral("O1/O2/O5")}, common, occurrences).isEmpty());
  // No pick, or none that says a copy of Common: where Common is seen.
  CHECK(pickedContextOf({}, common, occurrences).isEmpty());
  CHECK(pickedContextOf({QString(), QStringLiteral("O7")}, common, occurrences).isEmpty());
  CHECK(pickedContextOf({QString(), QStringLiteral("O1/O2/O5")}, common, occurrences) == QStringLiteral("O1/O2/O5"));
  // The root's bodies have no copies.
  CHECK(pickedContextOf({QString()}, QStringLiteral("C0"), occurrences).isEmpty());
  CHECK(pickedContextOf({}, QString(), occurrences).isEmpty());

  // Clamp placed twice, its first copy hidden: before a pick at the shown
  // one; a body picked in the Browser at the hidden copy is seen there.
  QJsonObject hidden = node("O1", "C1", 10);
  hidden.insert(QStringLiteral("visible"), false);
  const QJsonArray clamps{hidden, node("O2", "C1", 20)};
  CHECK(pickedContextOf({}, QStringLiteral("C1"), clamps) == QStringLiteral("O2"));
  CHECK(pickedContextOf({QStringLiteral("O2")}, QStringLiteral("C1"), clamps) == QStringLiteral("O2"));
  CHECK(pickedContextOf({QStringLiteral("O1")}, QStringLiteral("C1"), clamps).isEmpty());
}

int moveTargetTests() {
  failures = 0;
  treeTests();
  targetTests();
  ancestorTargetTests();
  otherBranchTargetTests();
  importedPlateTests();
  frameTests();
  writtenPathTests();
  pickedContextTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(moveTargetTests);
