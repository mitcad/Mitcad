// SPDX-License-Identifier: MIT
// Set All to Transparent's groups (mitcad#3286, GitHub mitcad/Mitcad#901;
// framework/GroupSeeThrough.hpp), on a design with bodies in the root, a
// component placed twice (O1, O2) with a component nested in each
// placement, and a component whose path starts as O1's does (O12): the
// root's group covers every body; a placed component's its own bodies and
// its nested ones in that placement alone; a body's the other bodies
// directly under the same placed parent, not itself, not the same bodies
// in the other placement, not the nested ones. The view's see-through
// state (its own Transparent or a group's) is the starting mix again once
// the groups are off, whatever mix it started with.
#include "UnitTests.hpp"
#include "framework/GroupSeeThrough.hpp"

#include <cstdio>

#include <QString>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "group_see_through.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::GroupSeeThrough;
using mitcad::SeeThroughGroup;

// A body where an occurrence places it, with its own Transparent (the
// body's or an occurrence's on its path).
struct Placed {
  QString body;
  QString occurrence;
  bool own = false;
};

// The design, with a mix of see-through and opaque bodies.
const QVector<Placed> kDesign{
    {QStringLiteral("F1.b0"), QString(), true},                  // 0: root, its own Transparent
    {QStringLiteral("F2.b0"), QString(), false},                 // 1: root
    {QStringLiteral("F3.b0"), QString(), false},                 // 2: root
    {QStringLiteral("F4.b0"), QStringLiteral("O1"), false},      // 3: the component's, first placement
    {QStringLiteral("F4.b1"), QStringLiteral("O1"), true},       // 4: its own Transparent
    {QStringLiteral("F5.b0"), QStringLiteral("O1/O4"), false},   // 5: nested in the first placement
    {QStringLiteral("F4.b0"), QStringLiteral("O2"), false},      // 6: the second placement
    {QStringLiteral("F4.b1"), QStringLiteral("O2"), true},       // 7
    {QStringLiteral("F5.b0"), QStringLiteral("O2/O5"), true},    // 8: nested, the occurrence transparent
    {QStringLiteral("F6.b0"), QStringLiteral("O12"), false},     // 9: another component
};

// Which bodies the view draws see-through.
QVector<bool> seeThrough(const GroupSeeThrough& groups) {
  QVector<bool> shown;
  for (const Placed& placed : kDesign) {
    shown << (placed.own || groups.covers(placed.body, placed.occurrence));
  }
  return shown;
}

QVector<bool> starting() {
  QVector<bool> shown;
  for (const Placed& placed : kDesign) {
    shown << placed.own;
  }
  return shown;
}

// The bodies a group covers, by index into kDesign.
QVector<int> covered(const SeeThroughGroup& group) {
  QVector<int> which;
  for (int i = 0; i < kDesign.size(); ++i) {
    if (group.covers(kDesign[i].body, kDesign[i].occurrence)) {
      which << i;
    }
  }
  return which;
}

void scopes() {
  CHECK(covered(SeeThroughGroup::design()) == (QVector<int>{0, 1, 2, 3, 4, 5, 6, 7, 8, 9}));
  // The first placement and what is nested in it; not the second, not O12.
  CHECK(covered(SeeThroughGroup::inOccurrence(QStringLiteral("O1"))) == (QVector<int>{3, 4, 5}));
  CHECK(covered(SeeThroughGroup::inOccurrence(QStringLiteral("O2/O5"))) == (QVector<int>{8}));
  // A body's siblings in its placement: not itself, not the nested body,
  // not the same bodies in the other placement.
  CHECK(covered(SeeThroughGroup::siblingsOf(QStringLiteral("F4.b0"), QStringLiteral("O1"))) == (QVector<int>{4}));
  // A root body's: the root's other bodies, not those placed in it.
  CHECK(covered(SeeThroughGroup::siblingsOf(QStringLiteral("F2.b0"), QString())) == (QVector<int>{0, 2}));
  CHECK(SeeThroughGroup::design().text() == QStringLiteral("design"));
  CHECK(SeeThroughGroup::inOccurrence(QStringLiteral("O1/O4")).text() == QStringLiteral("O1/O4"));
  CHECK(SeeThroughGroup::siblingsOf(QStringLiteral("F4.b0"), QStringLiteral("O1")).text() ==
        QStringLiteral("siblings of F4.b0 in O1"));
  CHECK(SeeThroughGroup::siblingsOf(QStringLiteral("F2.b0"), QString()).text() ==
        QStringLiteral("siblings of F2.b0"));
}

void onAndOffRestores() {
  const SeeThroughGroup design = SeeThroughGroup::design();
  GroupSeeThrough groups;
  CHECK(groups.isEmpty());
  CHECK(!groups.isOn(design)); // unchecked at first
  CHECK(seeThrough(groups) == starting());
  CHECK(groups.set(design, true));
  CHECK(groups.isOn(design)); // the same menu again: checked
  CHECK(seeThrough(groups) == QVector<bool>(kDesign.size(), true));
  // On when it is on: nothing.
  CHECK(!groups.set(design, true));
  CHECK(groups.count() == 1);
  CHECK(groups.set(design, false));
  CHECK(!groups.isOn(design));
  CHECK(seeThrough(groups) == starting());
  CHECK(!groups.set(design, false));
}

void placementAlone() {
  GroupSeeThrough groups;
  CHECK(groups.set(SeeThroughGroup::inOccurrence(QStringLiteral("O1")), true));
  const QVector<bool> shown = seeThrough(groups);
  QVector<bool> expected = starting();
  expected[3] = true;
  expected[5] = true;
  CHECK(shown == expected);
  // The second placement's bodies as they were: F4.b0 opaque there.
  CHECK(!shown[6]);
  CHECK(!groups.isOn(SeeThroughGroup::inOccurrence(QStringLiteral("O2"))));
  CHECK(groups.set(SeeThroughGroup::inOccurrence(QStringLiteral("O1")), false));
  CHECK(seeThrough(groups) == starting());
}

void siblingsLeaveTheBody() {
  GroupSeeThrough groups;
  const SeeThroughGroup siblings = SeeThroughGroup::siblingsOf(QStringLiteral("F2.b0"), QString());
  CHECK(groups.set(siblings, true));
  const QVector<bool> shown = seeThrough(groups);
  CHECK(shown[0] && shown[2]);
  CHECK(!shown[1]); // the clicked body stays opaque for inspection
  CHECK(!shown[3] && !shown[9]);
  // Another body's checkbox is its own.
  CHECK(!groups.isOn(SeeThroughGroup::siblingsOf(QStringLiteral("F3.b0"), QString())));
  CHECK(groups.set(siblings, false));
  CHECK(seeThrough(groups) == starting());
}

void twoGroupsOneBody() {
  GroupSeeThrough groups;
  const SeeThroughGroup placement = SeeThroughGroup::inOccurrence(QStringLiteral("O1"));
  const SeeThroughGroup siblings = SeeThroughGroup::siblingsOf(QStringLiteral("F4.b1"), QStringLiteral("O1"));
  CHECK(groups.set(placement, true));
  CHECK(groups.set(siblings, true));
  // The placement's off: F4.b0 stays, the siblings' group covers it.
  CHECK(groups.set(placement, false));
  CHECK(groups.covers(QStringLiteral("F4.b0"), QStringLiteral("O1")));
  CHECK(!groups.covers(QStringLiteral("F5.b0"), QStringLiteral("O1/O4")));
  CHECK(groups.set(siblings, false));
  CHECK(seeThrough(groups) == starting());
  CHECK(groups.set(placement, true));
  groups.clear();
  CHECK(groups.isEmpty());
  CHECK(seeThrough(groups) == starting());
}

} // namespace

int groupSeeThroughTests() {
  scopes();
  onAndOffRestores();
  placementAlone();
  siblingsLeaveTheBody();
  twoGroupsOneBody();
  return failures;
}
MITCAD_UNIT_TEST(groupSeeThroughTests);
