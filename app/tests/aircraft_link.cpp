// SPDX-License-Identifier: MIT
// The wings of the design an Aircraft study's surfaces are linked to
// (simulate/AircraftLink.hpp, mitcad#7785), from answers as the model gives
// them.
#include "UnitTests.hpp"
#include "simulate/AircraftLink.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "aircraft_link.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

QString q(const char* text) { return QString::fromUtf8(text); }

QJsonObject feature(const char* uid, const char* type, const char* name) {
  return {{q("uid"), q(uid)}, {q("type"), q(type)}, {q("name"), q(name)}};
}

void offeredTests() {
  const QJsonArray features{feature("F1", "box", "Box1"), feature("F2", "wing", "Wing1"),
                            feature("F3", "wing_structure", "Wing Structure1"), feature("F4", "wing", "Tail")};
  const auto wings = linkableWings(features);
  CHECK(wings.size() == 3);
  CHECK(wings.value(0) == qMakePair(q("F2"), q("Wing1")));
  CHECK(wings.value(1).first == q("F3") && wings.value(2).second == q("Tail"));
  CHECK(linkableWings(QJsonArray{feature("F1", "box", "Box1")}).isEmpty());
  CHECK(featureType(features, q("F3")) == q("wing_structure"));
  CHECK(featureType(features, q("F9")).isEmpty());
}

void surfaceTests() {
  const QJsonObject bare{{q("name"), q("Wing")}, {q("role"), q("wing")}};
  CHECK(!surfaceGiven(bare));
  CHECK(linkedControls(bare));
  const QJsonObject linked = linkedSurface(bare, q("F3"), true);
  CHECK(surfaceGiven(linked) && linkedFeature(linked) == q("F3"));
  // What is usual is not written.
  CHECK(linked.value(q("wing")).toObject() == (QJsonObject{{q("feature"), q("F3")}}));
  const QJsonObject without = linkedSurface(linked, q("F3"), false);
  CHECK(!linkedControls(without));
  CHECK(linkedControls(linkedSurface(without, q("F3"), true)));

  // The placement the study names stays with its wing, and goes with it.
  QJsonObject placed = linked;
  placed.insert(q("wing"), QJsonObject{{q("feature"), q("F3")}, {q("occurrence"), q("O2")}});
  CHECK(linkedSurface(placed, q("F3"), false).value(q("wing")).toObject().value(q("occurrence")) == q("O2"));
  CHECK(!linkedSurface(placed, q("F2"), true).value(q("wing")).toObject().contains(q("occurrence")));
  CHECK(linkedSurface(placed, QString(), true) == bare);
}

QJsonObject control(const char* name, const char* kind, const char* surface) {
  return {{q("name"), q(name)}, {q("kind"), q(kind)}, {q("surface"), q(surface)}};
}

// The linked wing's control surfaces are told apart from the study's own by
// their names and by the surface they are on.
void controlTests() {
  const QJsonObject read{{q("controls"), QJsonArray{control("Aileron", "aileron", "Wing"), control("Flap", "flap", "Wing"),
                                                    control("Elevator", "elevator", "Tailplane")}}};
  QJsonObject aircraft{
      {q("surfaces"), QJsonArray{linkedSurface({{q("name"), q("Wing")}}, q("F3"), true),
                                 QJsonObject{{q("name"), q("Tailplane")}, {q("bodies"), QJsonArray{q("F5.b0")}}}}},
      {q("controls"), QJsonArray{control("Elevator", "elevator", "Tailplane")}}};
  CHECK(wingControls(read, aircraft).size() == 2);
  CHECK(wingControl(read, aircraft, q("aileron"), q("Wing")).value(q("name")) == q("Aileron"));
  CHECK(wingControl(read, aircraft, q("aileron"), q("Tailplane")).isEmpty());
  CHECK(wingControl(read, aircraft, q("elevator"), q("Tailplane")).isEmpty());
  // One corrected by the study is the study's.
  aircraft.insert(q("controls"), QJsonArray{control("Aileron", "aileron", "Wing")});
  CHECK(wingControls(read, aircraft).size() == 1);
  CHECK(wingControl(read, aircraft, q("aileron"), q("Wing")).isEmpty());
  CHECK(wingControls(QJsonObject(), aircraft).isEmpty());
}

} // namespace

int aircraftLinkTests() {
  failures = 0;
  offeredTests();
  surfaceTests();
  controlTests();
  return failures;
}

MITCAD_UNIT_TEST(aircraftLinkTests);
