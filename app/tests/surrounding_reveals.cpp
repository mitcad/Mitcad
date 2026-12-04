// SPDX-License-Identifier: MIT
// Show Surrounding Bodies' toggles (mitcad#3114, GitHub mitcad/Mitcad#989;
// framework/SurroundingReveals.hpp): the surrounding_bodies answer read;
// a toggle turned on shows only the hidden bodies given, each where its
// occurrence places it (not a sibling under the same hidden parent, not
// the same body in another occurrence); turned off it hides them again;
// another body's toggle leaves the first one's as it is; a body two
// toggles show stays shown until both are off; nothing to show turns
// nothing on.
#include "UnitTests.hpp"
#include "framework/SurroundingReveals.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "surrounding_reveals.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::NearBody;
using mitcad::PlacedBody;
using mitcad::SurroundingReveals;

// The anchors: one component's body placed twice (O1, O2) and a body of
// the root.
const PlacedBody kFirst{QStringLiteral("F1.b0"), QStringLiteral("O1")};
const PlacedBody kSecond{QStringLiteral("F1.b0"), QStringLiteral("O2")};
const PlacedBody kRoot{QStringLiteral("F9.b0"), QString()};
// Hidden bodies near them: the same body in two occurrences, and two
// siblings under one hidden parent (O5).
const PlacedBody kBolt1{QStringLiteral("F3.b0"), QStringLiteral("O3")};
const PlacedBody kBolt2{QStringLiteral("F3.b0"), QStringLiteral("O4")};
const PlacedBody kNut{QStringLiteral("F4.b0"), QStringLiteral("O5")};
const PlacedBody kSibling{QStringLiteral("F5.b0"), QStringLiteral("O5")};

void readsTheAnswer() {
  const QJsonObject answer{
      {QStringLiteral("within"), 1.0},
      {QStringLiteral("bodies"),
       QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                              {QStringLiteral("occurrence"), QString()},
                              {QStringLiteral("visible"), true},
                              {QStringLiteral("distance"), 0.0}},
                  QJsonObject{{QStringLiteral("body"), QStringLiteral("F3.b0")},
                              {QStringLiteral("occurrence"), QStringLiteral("O1/O4")},
                              {QStringLiteral("visible"), false},
                              {QStringLiteral("distance"), 0.8}},
                  // No body: left out.
                  QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O2")}}}}};
  const QVector<NearBody> listed = mitcad::nearBodiesOf(answer);
  CHECK(listed.size() == 2);
  if (listed.size() == 2) {
    CHECK(listed[0].placed == (PlacedBody{QStringLiteral("F2.b0"), QString()}));
    CHECK(listed[0].visible);
    CHECK(listed[1].placed == (PlacedBody{QStringLiteral("F3.b0"), QStringLiteral("O1/O4")}));
    CHECK(!listed[1].visible);
    CHECK(listed[1].distance > 0.79 && listed[1].distance < 0.81);
  }
  CHECK(mitcad::nearBodiesOf(QJsonObject()).isEmpty());
}

void toggledOnAndOff() {
  SurroundingReveals reveals;
  CHECK(reveals.isEmpty());
  CHECK(reveals.turnOn(kFirst, {kBolt1, kNut}));
  CHECK(reveals.isActive(kFirst));
  CHECK(!reveals.isActive(kSecond)); // the same body elsewhere: a toggle of its own
  CHECK(reveals.isShown(kBolt1.body, kBolt1.occurrence));
  CHECK(reveals.isShown(kNut.body, kNut.occurrence));
  // Only the bodies given: not the same body in another occurrence, not a
  // sibling under the nut's hidden parent.
  CHECK(!reveals.isShown(kBolt2.body, kBolt2.occurrence));
  CHECK(!reveals.isShown(kSibling.body, kSibling.occurrence));
  // Off again: exactly those it showed are hidden again.
  const QVector<PlacedBody> hiddenAgain = reveals.turnOff(kFirst);
  CHECK(hiddenAgain == (QVector<PlacedBody>{kBolt1, kNut}));
  CHECK(!reveals.isActive(kFirst));
  CHECK(!reveals.isShown(kBolt1.body, kBolt1.occurrence));
  CHECK(!reveals.isShown(kNut.body, kNut.occurrence));
  CHECK(reveals.isEmpty());
  // Off when it is off: nothing.
  CHECK(reveals.turnOff(kFirst).isEmpty());
}

void anotherBodyKeepsTheFirst() {
  SurroundingReveals reveals;
  CHECK(reveals.turnOn(kFirst, {kBolt1}));
  CHECK(reveals.turnOn(kSecond, {kBolt2}));
  CHECK(reveals.count() == 2);
  CHECK(reveals.isActive(kFirst) && reveals.isActive(kSecond));
  CHECK(reveals.turnOff(kSecond) == (QVector<PlacedBody>{kBolt2}));
  // The first body's surroundings stay as they were.
  CHECK(reveals.isActive(kFirst));
  CHECK(reveals.isShown(kBolt1.body, kBolt1.occurrence));
  CHECK(!reveals.isShown(kBolt2.body, kBolt2.occurrence));
}

void twoTogglesShowOneBody() {
  SurroundingReveals reveals;
  CHECK(reveals.turnOn(kFirst, {kNut}));
  CHECK(reveals.turnOn(kRoot, {kNut, kSibling}));
  // The first off: the nut stays, the second toggle shows it too.
  CHECK(reveals.turnOff(kFirst).isEmpty());
  CHECK(reveals.isShown(kNut.body, kNut.occurrence));
  CHECK(reveals.turnOff(kRoot) == (QVector<PlacedBody>{kNut, kSibling}));
  CHECK(!reveals.isShown(kNut.body, kNut.occurrence));
}

void nothingToShow() {
  SurroundingReveals reveals;
  // Nothing hidden near it: no toggle turned on.
  CHECK(!reveals.turnOn(kFirst, {}));
  CHECK(!reveals.isActive(kFirst));
  // The anchor itself and a body given twice count once or not at all.
  CHECK(!reveals.turnOn(kFirst, {kFirst}));
  CHECK(reveals.turnOn(kFirst, {kNut, kNut, kFirst}));
  CHECK(reveals.shownBy(kFirst) == (QVector<PlacedBody>{kNut}));
  // On again with what is near it now.
  CHECK(reveals.turnOn(kFirst, {kBolt1}));
  CHECK(reveals.count() == 1);
  CHECK(reveals.shownBy(kFirst) == (QVector<PlacedBody>{kBolt1}));
  CHECK(!reveals.isShown(kNut.body, kNut.occurrence));
  reveals.clear();
  CHECK(reveals.isEmpty());
}

} // namespace

int surroundingRevealsTests() {
  readsTheAnswer();
  toggledOnAndOff();
  anotherBodyKeepsTheFirst();
  twoTogglesShowOneBody();
  nothingToShow();
  return failures;
}
MITCAD_UNIT_TEST(surroundingRevealsTests);
