// SPDX-License-Identifier: MIT
// The rings that show cosmetic threads (mitcad#6716, view/ThreadRings.hpp):
// one part placed 200 times has its rings made once, a body is asked for
// once while its geometry stays, and a tapering thread's rings follow its
// cone from the end it starts at.
#include "UnitTests.hpp"
#include "view/ThreadRings.hpp"

#include <cmath>
#include <cstdio>
#include <memory>
#include <set>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include <TopLoc_Location.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace {

using mitcad::LinkedThreadRings;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "thread_rings.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(double a, double b) { return std::abs(a - b) < 1e-9; }

// An M6 thread 10 mm long on `body`, as the `threads` query lists it.
QJsonObject thread(const QString& body) {
  return {{QStringLiteral("body"), body},
          {QStringLiteral("radius"), 3.0},
          {QStringLiteral("pitch"), 1.0},
          {QStringLiteral("internal"), false},
          {QStringLiteral("modeled"), false},
          {QStringLiteral("start"), QJsonArray{0.0, 0.0, 0.0}},
          {QStringLiteral("end"), QJsonArray{0.0, 0.0, 10.0}}};
}

TopLoc_Location moved(double x) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(x, 0.0, 0.0));
  return TopLoc_Location(move);
}

void onePartPlacedOftenTests() {
  const QString screw = QStringLiteral("F3.b0");
  const QString washer = QStringLiteral("F5.b0");
  const auto screwShape = std::make_shared<int>(1);
  const auto washerShape = std::make_shared<int>(2);
  std::vector<LinkedThreadRings::Body> bodies;
  for (int i = 0; i < 200; ++i) {
    bodies.push_back({screw, screwShape, moved(10.0 * i)});
    bodies.push_back({washer, washerShape, moved(10.0 * i)});
  }
  LinkedThreadRings rings;
  int threads = -1;
  CHECK(rings.placed(bodies, &threads).empty() && threads == 0);
  // Asked once each, whatever the number of their places.
  const LinkedThreadRings::Request asked = rings.unknown(bodies);
  CHECK(asked.uids() == QStringList({screw, washer}));
  rings.take(asked, {thread(screw)});
  CHECK(rings.built() == 1);
  const std::vector<mitcad::PlacedThreadRings> placed = rings.placed(bodies, &threads);
  CHECK(placed.size() == 200 && threads == 200);
  std::set<const mitcad::ThreadRingSet*> sets;
  for (const mitcad::PlacedThreadRings& one : placed) {
    sets.insert(one.rings.get());
  }
  CHECK(sets.size() == 1);
  CHECK(near(placed.back().placement.Transformation().TranslationPart().X(), 1990.0));
  // Shown again: nothing asked, nothing made.
  CHECK(rings.unknown(bodies).bodies.empty());
  CHECK(rings.placed(bodies, &threads).size() == 200 && rings.built() == 1);

  // Another geometry (its threads modeled): asked again, and no rings of
  // the one before meanwhile.
  const auto modeled = std::make_shared<int>(3);
  for (LinkedThreadRings::Body& body : bodies) {
    if (body.uid == screw) {
      body.geometry = modeled;
    }
  }
  const LinkedThreadRings::Request again = rings.unknown(bodies);
  CHECK(again.uids() == QStringList({screw}));
  CHECK(rings.placed(bodies, &threads).empty() && threads == 0);
  rings.take(again, {});
  CHECK(rings.placed(bodies, &threads).empty() && threads == 0 && rings.built() == 1);
  CHECK(rings.unknown(bodies).bodies.empty());

  // A deleted body is forgotten.
  rings.keepOnly([&](const QString& uid) { return uid != washer; });
  CHECK(rings.unknown(bodies).uids() == QStringList({washer}));
}

void ringTests() {
  const std::vector<mitcad::ThreadRing> straight = mitcad::threadRings(thread(QStringLiteral("F1.b0")));
  CHECK(straight.size() == 11);
  CHECK(near(straight.front().center.Z(), 0.0) && near(straight.back().center.Z(), 10.0));
  CHECK(near(straight.back().radius, 3.0));
  const mitcad::ThreadRingSet set(straight);
  CHECK(set.corners.size() == 11);
  std::size_t corners = 0;
  for (const int count : set.corners) {
    corners += static_cast<std::size_t>(count);
  }
  CHECK(corners == set.points.size());
  bool round = true;
  for (const gp_Pnt& point : set.points) {
    round = round && near(std::hypot(point.X(), point.Y()), 3.0);
  }
  CHECK(round);
  // A modeled thread is in the geometry; a body shown flat has rings only
  // where its Flat Pattern has a place for the thread.
  QJsonObject modeled = thread(QStringLiteral("F1.b0"));
  modeled.insert(QStringLiteral("modeled"), true);
  CHECK(mitcad::threadRings(modeled).empty());
  CHECK(mitcad::threadRings(thread(QStringLiteral("F1.b0")), true).empty());
  // A tapering one from its `end`: widening until it reaches the face.
  QJsonObject taper = thread(QStringLiteral("F1.b0"));
  taper.insert(QStringLiteral("taper"), 0.1);
  taper.insert(QStringLiteral("start_major_diameter"), 5.4);
  taper.insert(QStringLiteral("taper_from_end"), true);
  const std::vector<mitcad::ThreadRing> cone = mitcad::threadRings(taper);
  CHECK(cone.size() == 11);
  CHECK(near(cone.front().center.Z(), 10.0) && near(cone.front().radius, 2.7));
  CHECK(near(cone.at(2).radius, 2.8) && near(cone.back().radius, 3.0));
}

int threadRingsTests() {
  onePartPlacedOftenTests();
  ringTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(threadRingsTests);
