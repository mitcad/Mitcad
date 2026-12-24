// SPDX-License-Identifier: MIT
// Which point a constraint takes where a point of the sketch lies on a
// derived offset's computed point (mitcad#6428, GitHub mitcad/Mitcad#1896;
// sketch/OffsetPointPick.hpp):
// - Coincident and Tangent keep the offset's point, but Coincident not
//   after a pick the offset computes too; every other constraint takes the
//   sketch's own;
// - the sketch's own point at a selected computed point: one not projected
//   before a projected one, none where the offset's point is alone, where
//   the selection has it already, and never an axis line's far end.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>

#include <QString>
#include <QStringList>

#include "sketch/OffsetPointPick.hpp"
#include "sketch/SketchModel.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_offset_point_pick.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

QString id(const char* name) { return QString::fromLatin1(name); }

PointData point(const char* name, V2 at) {
  PointData p;
  p.id = id(name);
  p.at = at;
  return p;
}

PointData computed(const char* name, V2 at) {
  PointData p = point(name, at);
  p.derived = true;
  return p;
}

// The offset k1 computes the curve c9 with the ends p10 (0, 49) and p11
// (0, 66). On p10 lie the axis line's far end p12, the projected p13 and
// the sketch's own p14, a millionth of a millimetre off; p15 is 0.01 mm
// away. p11 is alone. k2 is an offset held by constraints: its c16 is the
// sketch's own.
SketchModel sketchWithOffset() {
  SketchModel model;
  PointData axisEnd = point("p12", V2{0, 49});
  axisEnd.axis = QStringLiteral("y");
  PointData projected = point("p13", V2{0, 49});
  projected.reference = true;
  model.points = {computed("p10", V2{0, 49}),       computed("p11", V2{0, 66}), axisEnd, projected,
                  point("p14", V2{0, 49.000001}), point("p15", V2{0.01, 49})};
  OffsetData derived;
  derived.id = id("k1");
  derived.derived = true;
  derived.made = QStringList{id("c9")};
  OffsetData constrained;
  constrained.id = id("k2");
  constrained.made = QStringList{id("c16")};
  model.offsets = {derived, constrained};
  return model;
}

} // namespace

int sketchOffsetPointPickTests() {
  failures = 0;

  for (const char* type : {"symmetric", "midpoint", "horizontal_vertical", "fix"}) {
    CHECK(!takesOffsetPoint(id(type), false));
    CHECK(!takesOffsetPoint(id(type), true));
  }
  CHECK(takesOffsetPoint(id("coincident"), false));
  CHECK(!takesOffsetPoint(id("coincident"), true));
  CHECK(takesOffsetPoint(id("tangent"), false));
  CHECK(takesOffsetPoint(id("tangent"), true));

  SketchModel model = sketchWithOffset();
  CHECK(madeByDerivedOffset(model, id("p10")));
  CHECK(madeByDerivedOffset(model, id("c9")));
  CHECK(!madeByDerivedOffset(model, id("p14")));
  CHECK(!madeByDerivedOffset(model, id("c16")));
  CHECK(!madeByDerivedOffset(model, QString()));

  CHECK(ownPointAt(model, id("p10"), {}) == id("p14"));
  CHECK(ownPointAt(model, id("p10"), QStringList{id("p15")}) == id("p14"));
  CHECK(ownPointAt(model, id("p10"), QStringList{id("p14")}).isEmpty());
  CHECK(ownPointAt(model, id("p11"), {}).isEmpty());
  CHECK(ownPointAt(model, id("p99"), {}).isEmpty());

  // Without the sketch's own point there, the projected one.
  model.points.erase(model.points.begin() + 4);
  CHECK(ownPointAt(model, id("p10"), {}) == id("p13"));

  return failures;
}
MITCAD_UNIT_TEST(sketchOffsetPointPickTests);
