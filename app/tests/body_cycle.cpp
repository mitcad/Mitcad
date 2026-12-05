// SPDX-License-Identifier: MIT
// Cycle Bodies (mitcad#3251, GitHub mitcad/Mitcad#900 and #903;
// framework/BodyCycle.hpp) on the shown placements of a design with bodies
// in the root, a component placed twice (O1, O3) and a component nested in
// the first placement (O1/O2): every placement once in the given order, the
// repeated and nested ones each on their own; the press after the last ends
// the cycle; a pause without changes goes on in place; a placement hidden or
// deleted meanwhile is skipped, the current one too; an empty and a
// single-body view; and the three steps' looks, with a design that starts
// with a mix of see-through and opaque placements, its own looks again once
// the cycle ends.
#include "UnitTests.hpp"
#include "framework/BodyCycle.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "body_cycle.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

using mitcad::BodyCycle;
using mitcad::CyclePlace;
using Move = mitcad::BodyCycle::Move;
using Step = mitcad::BodyCycle::Step;

CyclePlace place(const char* body, const char* occurrence = "") {
  return CyclePlace{QString::fromLatin1(body), QString::fromLatin1(occurrence)};
}

// The Browser's order: the root's bodies, then Part:1 (O1) with Inner:1
// (O1/O2) nested in it, then Part:2 (O3), a copy of Part:1's bodies.
QVector<CyclePlace> design() {
  return {place("F2.b0"),       place("F4.b0"),       place("F8.b0", "O1"), place("F10.b0", "O1"),
          place("F14.b0", "O1/O2"), place("F8.b0", "O3"), place("F10.b0", "O3")};
}

QVector<CyclePlace> without(QVector<CyclePlace> shown, const CyclePlace& gone) {
  shown.removeAll(gone);
  return shown;
}

void everyPlacementOnce() {
  BodyCycle cycle;
  const QVector<CyclePlace> shown = design();
  CHECK(!cycle.isActive());
  CHECK(cycle.advance(shown) == Move::Started);
  CHECK(cycle.current() == shown.at(0));
  for (int i = 1; i < shown.size(); ++i) {
    CHECK(cycle.advance(shown) == Move::Moved);
    CHECK(cycle.current() == shown.at(i));
  }
  CHECK(cycle.visitedCount() == static_cast<int>(shown.size()));
  // The press after the last one ends it; the next starts again.
  CHECK(cycle.advance(shown) == Move::Ended);
  CHECK(!cycle.isActive());
  CHECK(cycle.advance(shown) == Move::Started);
  CHECK(cycle.current() == shown.at(0));
}

void hiddenMeanwhile() {
  BodyCycle cycle;
  const QVector<CyclePlace> shown = design();
  cycle.advance(shown);
  cycle.advance(shown);
  cycle.advance(shown);
  CHECK(cycle.current() == place("F8.b0", "O1"));
  // V hid the focused placement: the next press goes on from it.
  QVector<CyclePlace> now = without(shown, place("F8.b0", "O1"));
  CHECK(cycle.advance(now) == Move::Moved);
  CHECK(cycle.current() == place("F10.b0", "O1"));
  // The upcoming one hidden (or deleted) meanwhile: skipped.
  now = without(now, place("F14.b0", "O1/O2"));
  CHECK(cycle.advance(now) == Move::Moved);
  CHECK(cycle.current() == place("F8.b0", "O3"));
  // The same body in another placement is a placement of its own.
  CHECK(cycle.current().body == QStringLiteral("F8.b0"));
  // The current one and every later one gone: the press ends the cycle.
  now = without(without(now, place("F8.b0", "O3")), place("F10.b0", "O3"));
  CHECK(cycle.advance(now) == Move::Ended);
  CHECK(!cycle.isActive());
}

void pauseWithoutChanges() {
  BodyCycle cycle;
  const QVector<CyclePlace> shown = design();
  cycle.advance(shown);
  cycle.advance(shown);
  // A pause changes nothing: the next press is the next placement.
  CHECK(cycle.current() == place("F4.b0"));
  CHECK(cycle.advance(shown) == Move::Moved);
  CHECK(cycle.current() == place("F8.b0", "O1"));
  // A focused placement hidden and shown again meanwhile is not focused
  // twice: the next press goes on after the current one.
  CHECK(cycle.advance(without(shown, place("F2.b0"))) == Move::Moved);
  CHECK(cycle.current() == place("F10.b0", "O1"));
  CHECK(cycle.advance(shown) == Move::Moved);
  CHECK(cycle.current() == place("F14.b0", "O1/O2"));
}

void isolatedOut() {
  BodyCycle cycle;
  const QVector<CyclePlace> shown = design();
  cycle.advance(shown);
  // Isolate on the focused placement: it alone is shown; the next press ends.
  CHECK(cycle.advance(QVector<CyclePlace>{place("F2.b0")}) == Move::Ended);
}

void emptyAndSingle() {
  BodyCycle cycle;
  CHECK(cycle.advance({}) == Move::Empty);
  CHECK(!cycle.isActive());
  CHECK(!cycle.end());
  const QVector<CyclePlace> one{place("F2.b0")};
  CHECK(cycle.advance(one) == Move::Started);
  CHECK(cycle.current() == place("F2.b0"));
  CHECK(cycle.advance(one) == Move::Ended);
  CHECK(cycle.advance(one) == Move::Started);
  CHECK(cycle.end());
  CHECK(!cycle.isActive());
  // Everything hidden during a cycle: the next press ends it.
  cycle.advance(design());
  CHECK(cycle.advance({}) == Move::Ended);
}

// The design's own looks: F2.b0 Transparent itself, F10.b0 Transparent in
// both placements, F14.b0 inheriting Transparent from Inner:1 (O1/O2).
bool own(const CyclePlace& placed) {
  return placed.body == QStringLiteral("F2.b0") || placed.body == QStringLiteral("F10.b0") ||
         placed.occurrence == QStringLiteral("O1/O2");
}

QStringList drawnSeeThrough(const BodyCycle& cycle) {
  QStringList keys;
  for (const CyclePlace& placed : design()) {
    if (cycle.seeThrough(placed.body, placed.occurrence, own(placed))) {
      keys << placed.key();
    }
  }
  return keys;
}

QStringList starting() {
  return {QStringLiteral("F2.b0"), QStringLiteral("F10.b0@O1"), QStringLiteral("F14.b0@O1/O2"),
          QStringLiteral("F10.b0@O3")};
}

void steps() {
  BodyCycle cycle;
  const QVector<CyclePlace> shown = design();
  CHECK(cycle.step() == Step::Highlight);
  CHECK(drawnSeeThrough(cycle) == starting());
  // Highlight only changes no look.
  cycle.advance(shown);
  cycle.advance(shown);
  CHECK(cycle.current() == place("F4.b0"));
  CHECK(!cycle.changesLooks());
  CHECK(drawnSeeThrough(cycle) == starting());
  // Focused See-Through: the opaque focused placement alone added.
  cycle.setStep(Step::FocusedSeeThrough);
  CHECK(cycle.changesLooks());
  CHECK(drawnSeeThrough(cycle) == (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F4.b0"),
                                               QStringLiteral("F10.b0@O1"), QStringLiteral("F14.b0@O1/O2"),
                                               QStringLiteral("F10.b0@O3")}));
  // Others See-Through: every placement but the focused one.
  cycle.setStep(Step::OthersSeeThrough);
  QStringList others;
  for (const CyclePlace& placed : shown) {
    if (placed != place("F4.b0")) {
      others << placed.key();
    }
  }
  CHECK(drawnSeeThrough(cycle) == others);
  // The focused one opaque though Transparent itself, in one placement
  // alone (F10.b0 stays see-through in O3).
  cycle.advance(shown);
  cycle.advance(shown);
  CHECK(cycle.current() == place("F10.b0", "O1"));
  CHECK(!cycle.seeThrough(QStringLiteral("F10.b0"), QStringLiteral("O1"), true));
  CHECK(cycle.seeThrough(QStringLiteral("F10.b0"), QStringLiteral("O3"), true));
  // ... and though its transparency is inherited.
  cycle.advance(shown);
  CHECK(cycle.current() == place("F14.b0", "O1/O2"));
  CHECK(!cycle.seeThrough(QStringLiteral("F14.b0"), QStringLiteral("O1/O2"), true));
  CHECK(cycle.seeThrough(QStringLiteral("F2.b0"), QString(), true));
  CHECK(cycle.seeThrough(QStringLiteral("F4.b0"), QString(), false));
  // Focused See-Through on a see-through placement keeps it so.
  cycle.setStep(Step::FocusedSeeThrough);
  CHECK(drawnSeeThrough(cycle) == starting());
  // Ended: every placement's own look, whatever the step.
  cycle.setStep(Step::OthersSeeThrough);
  CHECK(cycle.end());
  CHECK(!cycle.changesLooks());
  CHECK(drawnSeeThrough(cycle) == starting());
}

void stepWords() {
  for (const Step step : {Step::Highlight, Step::FocusedSeeThrough, Step::OthersSeeThrough}) {
    CHECK(BodyCycle::stepOf(BodyCycle::stepId(step)) == step);
  }
  CHECK(BodyCycle::stepOf(QString()) == Step::Highlight);
  CHECK(BodyCycle::stepOf(QStringLiteral("unknown")) == Step::Highlight);
  CHECK(place("F8.b0", "O1/O2").key() == QStringLiteral("F8.b0@O1/O2"));
  CHECK(place("F2.b0").key() == QStringLiteral("F2.b0"));
}

} // namespace

int bodyCycleTests() {
  everyPlacementOnce();
  hiddenMeanwhile();
  pauseWithoutChanges();
  isolatedOut();
  emptyAndSingle();
  steps();
  stepWords();
  return failures;
}
MITCAD_UNIT_TEST(bodyCycleTests);
