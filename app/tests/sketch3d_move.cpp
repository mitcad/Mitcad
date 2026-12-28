// SPDX-License-Identifier: MIT
// Move/Copy in a 3D sketch without the view (mitcad#6144): the picks of its
// Origin and Target Point (a point by its id, a place its snaps found) read
// back whole and given to the model.
#include "UnitTests.hpp"
#include "sketch/Sketch3dMove.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonValue>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch3d_move.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

Sketch3dPoint point(const char* id, const Xyz& at) {
  Sketch3dPoint p;
  p.id = QString::fromLatin1(id);
  p.at = at;
  return p;
}

Sketch3dCurve line(const char* id, const char* first, const char* second) {
  Sketch3dCurve c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.points = {QString::fromLatin1(first), QString::fromLatin1(second)};
  return c;
}

void picks(const Sketch3dModel& model) {
  const Xyz third{1.0 / 3.0, -20.0, 1e-7};
  CHECK(placePick3({-15.0, 10.0, 2.5}) == QStringLiteral("@-15,10,2.5"));
  CHECK(pickedPlace3(placePick3(third)) == third);
  CHECK(!pickedPlace3(QStringLiteral("p3")));
  CHECK(!pickedPlace3(QStringLiteral("@1,2"))); // a planar sketch's place
  CHECK(!pickedPlace3(QStringLiteral("@1,2,a")));
  CHECK(!pickedPlace3(QStringLiteral("@1,2,nan")));
  CHECK(!pickedPlace3(QString()));

  CHECK(pickPlace3(model, QStringLiteral("p2")) == Xyz({20.0, 4.0, 6.0}));
  CHECK(pickPlace3(model, placePick3(third)) == third);
  CHECK(!pickPlace3(model, QStringLiteral("p9")));

  CHECK(pickInput3(QStringLiteral("p2")) == QJsonValue(QStringLiteral("p2")));
  CHECK(pickInput3(QStringLiteral("@1,2,3")) == QJsonValue(QJsonArray{1.0, 2.0, 3.0}));
}

int sketch3dMoveTests() {
  failures = 0;
  Sketch3dModel model;
  model.points = {point("p1", {10.0, -1e-9, 0.0}), point("p2", {20.0, 4.0, 6.0}), point("p3", {30.0, 0.0, -2.5})};
  // Their points as Sketch3dModel::read lists them: the end before the start.
  model.curves = {line("c4", "p2", "p1"), line("c5", "p3", "p2")};
  picks(model);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(sketch3dMoveTests);
