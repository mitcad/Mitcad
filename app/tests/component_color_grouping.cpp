// SPDX-License-Identifier: MIT
// View › Component Colors' groupings (mitcad#5523, ComponentColorGroups in
// browser/ComponentColors.hpp): the palette index of a body under each
// grouping, with a subassembly placed twice at the top level that holds one
// component twice and another once, a plain component at the top level and
// a body in the root.
//   - For Each Component: every occurrence of a component in its color,
//     a color chosen in the Browser included (as before the groupings).
//   - For Each Occurrence: every occurrence its own, depth first in the
//     Browser's order, cycling the 8 colors.
//   - For Each Top-Level Component: the top-level occurrence's component's
//     color, a chosen one included.
//   - For Each Top-Level Occurrence: a color per top-level occurrence.
//   - The root's own bodies -1 (the root's color) in every grouping; an
//     occurrence the snapshot does not have its component's color.
//   - The grouping's settings id read back; an unknown id is For Each
//     Component.

#include "UnitTests.hpp"

#include <cstdio>

#include <QString>
#include <QVector>

#include "browser/ComponentColors.hpp"
#include "browser/DocumentSnapshot.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "component_color_grouping.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Component component(const char* uid, int color = -1) {
  DocumentSnapshot::Component made;
  made.uid = QString::fromLatin1(uid);
  made.name = made.uid;
  made.color = color;
  return made;
}

DocumentSnapshot::Occurrence occurrence(const QString& uid, const QString& parent, const char* component,
                                        const QVector<DocumentSnapshot::Occurrence>& children = {}) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.path = parent.isEmpty() ? uid : parent + QLatin1Char('/') + uid;
  made.component = QString::fromLatin1(component);
  made.children = children;
  return made;
}

// Frame (C1, chosen color 6) placed twice at the top level (O1, O2), each
// holding Rail (C2) twice (O3, O4) and Plate (C3, chosen color 5) once
// (O5); Post (C4) once at the top level (O6).
QVector<DocumentSnapshot::Occurrence> occurrences() {
  QVector<DocumentSnapshot::Occurrence> top;
  for (const QString& frame : {QStringLiteral("O1"), QStringLiteral("O2")}) {
    top << occurrence(frame, QString(), "C1",
                      {occurrence(QStringLiteral("O3"), frame, "C2"), occurrence(QStringLiteral("O4"), frame, "C2"),
                       occurrence(QStringLiteral("O5"), frame, "C3")});
  }
  top << occurrence(QStringLiteral("O6"), QString(), "C4");
  return top;
}

const QVector<DocumentSnapshot::Component> kComponents = {component("C0"), component("C1", 6), component("C2"),
                                                          component("C3", 5), component("C4")};

int indexOf(ComponentColorGrouping grouping, const char* component, const char* occurrence) {
  const ComponentColorGroups groups(kComponents, occurrences(), grouping);
  return groups.index(QString::fromLatin1(component), QString::fromLatin1(occurrence));
}

void byComponentTests() {
  const ComponentColorGrouping by = ComponentColorGrouping::Component;
  CHECK(indexOf(by, "C0", "") == -1);
  CHECK(indexOf(by, "C1", "O1") == 6); // chosen
  CHECK(indexOf(by, "C2", "O1/O3") == 1);
  CHECK(indexOf(by, "C2", "O1/O4") == 1);
  CHECK(indexOf(by, "C2", "O2/O3") == 1);
  CHECK(indexOf(by, "C3", "O2/O5") == 5); // chosen
  CHECK(indexOf(by, "C4", "O6") == 3);    // automatic: its place
  // Today's index exactly.
  CHECK(indexOf(by, "C2", "O2/O4") == componentColorIndex(kComponents, QStringLiteral("C2")));
}

void byOccurrenceTests() {
  const ComponentColorGrouping by = ComponentColorGrouping::Occurrence;
  CHECK(indexOf(by, "C0", "") == -1);
  CHECK(indexOf(by, "C1", "O1") == 0);
  CHECK(indexOf(by, "C2", "O1/O3") == 1);
  CHECK(indexOf(by, "C2", "O1/O4") == 2);
  CHECK(indexOf(by, "C3", "O1/O5") == 3); // a chosen color does not hold
  CHECK(indexOf(by, "C1", "O2") == 4);
  CHECK(indexOf(by, "C2", "O2/O3") == 5);
  CHECK(indexOf(by, "C2", "O2/O4") == 6);
  CHECK(indexOf(by, "C3", "O2/O5") == 7);
  CHECK(indexOf(by, "C4", "O6") == 0); // the ninth: the 8 colors cycle
  // Two placements of one component differ.
  CHECK(indexOf(by, "C2", "O1/O3") != indexOf(by, "C2", "O2/O3"));
  // An occurrence the snapshot does not have: its component's color.
  CHECK(indexOf(by, "C2", "O9/O3") == 1);
}

void byTopLevelComponentTests() {
  const ComponentColorGrouping by = ComponentColorGrouping::TopLevelComponent;
  CHECK(indexOf(by, "C0", "") == -1);
  CHECK(indexOf(by, "C1", "O1") == 6); // Frame's chosen color
  CHECK(indexOf(by, "C2", "O1/O3") == 6);
  CHECK(indexOf(by, "C3", "O1/O5") == 6);
  CHECK(indexOf(by, "C2", "O2/O4") == 6); // both placements share it
  CHECK(indexOf(by, "C4", "O6") == 3);
  CHECK(indexOf(by, "C2", "O9/O3") == 1);
}

void byTopLevelOccurrenceTests() {
  const ComponentColorGrouping by = ComponentColorGrouping::TopLevelOccurrence;
  CHECK(indexOf(by, "C0", "") == -1);
  CHECK(indexOf(by, "C1", "O1") == 0);
  CHECK(indexOf(by, "C2", "O1/O3") == 0);
  CHECK(indexOf(by, "C3", "O1/O5") == 0);
  CHECK(indexOf(by, "C1", "O2") == 1);
  CHECK(indexOf(by, "C2", "O2/O4") == 1);
  CHECK(indexOf(by, "C3", "O2/O5") == 1);
  CHECK(indexOf(by, "C4", "O6") == 2);
  CHECK(indexOf(by, "C2", "O9/O3") == 1);
}

void idTests() {
  for (const ComponentColorGrouping grouping : kComponentColorGroupings) {
    CHECK(componentColorGroupingOf(componentColorGroupingId(grouping)) == grouping);
  }
  CHECK(componentColorGroupingId(ComponentColorGrouping::Occurrence) == QStringLiteral("occurrence"));
  CHECK(componentColorGroupingId(ComponentColorGrouping::TopLevelOccurrence) ==
        QStringLiteral("top-level occurrence"));
  CHECK(componentColorGroupingOf(QString()) == ComponentColorGrouping::Component);
  CHECK(componentColorGroupingOf(QStringLiteral("part")) == ComponentColorGrouping::Component);
}

} // namespace

int componentColorGroupingTests() {
  failures = 0;
  byComponentTests();
  byOccurrenceTests();
  byTopLevelComponentTests();
  byTopLevelOccurrenceTests();
  idTests();
  return failures;
}
MITCAD_UNIT_TEST(componentColorGroupingTests);
