// SPDX-License-Identifier: MIT
// What Sketch Dimension makes of one circle or arc picked by itself
// (mitcad#3213, mitcad#5479, Cloud report #2116;
// sketch/CircleDimensionChoice.hpp):
// - under Auto a circle gets a diameter, a slot's end arc a diameter (the
//   slot's width) and any other arc a radius;
// - a slot's end is an arc of half a turn joined tangentially at both ends:
//   the Slot tool's straight slot (Center to Center, Overall and Center
//   Point make the same curves) and arc slot, as the model makes them
//   (core/sketch/src/tools.rs, `straight_slot` and `arc_slot`, with their
//   tangent constraints), and a slot drawn by hand or imported, with no
//   constraints and ends within the length tolerance;
// - a 90 degree fillet's arc, a lone half circle, a half circle closed by
//   a line across it and one with a free end are not;
// - Radius and Diameter give every curve that one, a slot's end too.
#include "UnitTests.hpp"
#include "sketch/CircleDimensionChoice.hpp"
#include "sketch/SketchGeometry.hpp"
#include "sketch/SketchModel.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "circle_dimension_choice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

constexpr double kHalf = 3.14159265358979323846;

CurveData lineCurve(const char* id, const char* startId, V2 a, const char* endId, V2 b) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.curve = Curve2::line(a, b);
  c.start = QString::fromLatin1(startId);
  c.end = QString::fromLatin1(endId);
  c.points = QStringList{c.start, c.end};
  return c;
}

// An arc counter-clockwise from `start` to `end` (angles), its end points
// `startId` and `endId`.
CurveData arcCurve(const char* id, V2 center, double radius, double start, double end, const char* startId,
                   const char* endId) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("arc");
  c.curve = Curve2::arc(center, radius, start, end);
  c.start = QString::fromLatin1(startId);
  c.end = QString::fromLatin1(endId);
  c.points = QStringList{c.start, c.end};
  return c;
}

CurveData circleCurve(const char* id, V2 center, double radius) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("circle");
  c.curve = Curve2::circle(center, radius);
  return c;
}

ConstraintData tangent(const char* id, const char* a, const char* b) {
  ConstraintData k;
  k.id = QString::fromLatin1(id);
  k.type = QStringLiteral("tangent");
  k.json = QJsonObject{{QStringLiteral("type"), k.type},
                       {QStringLiteral("a"), QString::fromLatin1(a)},
                       {QStringLiteral("b"), QString::fromLatin1(b)}};
  k.refs = QStringList{QString::fromLatin1(a), QString::fromLatin1(b)};
  return k;
}

const CurveData& byId(const std::vector<CurveData>& curves, const char* id) {
  for (const CurveData& c : curves) {
    if (c.id == QLatin1String(id)) {
      return c;
    }
  }
  return curves.front();
}

// A straight slot between centres (0, 0) and (20, 0), 6 mm wide, as the
// model's slot command makes it: top line, the arc at b, bottom line, the
// arc at a, each line tangent to each arc.
void straightSlot(std::vector<CurveData>& curves, std::vector<ConstraintData>& constraints) {
  curves.push_back(lineCurve("c1", "p2", V2{20.0, 3.0}, "p1", V2{0.0, 3.0}));
  curves.push_back(arcCurve("c2", V2{20.0, 0.0}, 3.0, -kHalf / 2.0, kHalf / 2.0, "p3", "p2"));
  curves.push_back(lineCurve("c3", "p4", V2{0.0, -3.0}, "p3", V2{20.0, -3.0}));
  curves.push_back(arcCurve("c4", V2{0.0, 0.0}, 3.0, kHalf / 2.0, 3.0 * kHalf / 2.0, "p1", "p4"));
  constraints.push_back(tangent("k1", "c1", "c2"));
  constraints.push_back(tangent("k2", "c1", "c4"));
  constraints.push_back(tangent("k3", "c3", "c2"));
  constraints.push_back(tangent("k4", "c3", "c4"));
}

// An arc slot around (0, 0) on a 20 mm arc from 0 to 90 degrees, 6 mm
// wide, as the model's arc slot makes it: the outer side, the cap at the
// end, the inner side, the cap at the start, each side tangent to each cap.
void arcSlot(std::vector<CurveData>& curves, std::vector<ConstraintData>& constraints) {
  curves.push_back(arcCurve("c11", V2{0.0, 0.0}, 23.0, 0.0, kHalf / 2.0, "p11", "p12"));
  curves.push_back(arcCurve("c12", V2{0.0, 20.0}, 3.0, kHalf / 2.0, 3.0 * kHalf / 2.0, "p12", "p14"));
  curves.push_back(arcCurve("c13", V2{0.0, 0.0}, 17.0, 0.0, kHalf / 2.0, "p13", "p14"));
  curves.push_back(arcCurve("c14", V2{20.0, 0.0}, 3.0, kHalf, 2.0 * kHalf, "p13", "p11"));
  constraints.push_back(tangent("k11", "c11", "c12"));
  constraints.push_back(tangent("k12", "c11", "c14"));
  constraints.push_back(tangent("k13", "c13", "c12"));
  constraints.push_back(tangent("k14", "c13", "c14"));
}

// A slot drawn by hand or imported: turned by 30 degrees, every curve with
// points of its own (no shared ids, ends a micrometre apart), no
// constraints.
std::vector<CurveData> handDrawnSlot() {
  const double turn = kHalf / 6.0;
  const auto at = [turn](double x, double y) {
    return V2{x * std::cos(turn) - y * std::sin(turn), x * std::sin(turn) + y * std::cos(turn)};
  };
  const double e = 0.001;
  std::vector<CurveData> curves;
  curves.push_back(lineCurve("c21", "p21", at(30.0, 4.0), "p22", at(0.0, 4.0 + e)));
  curves.push_back(arcCurve("c22", at(0.0, 0.0), 4.0, kHalf / 2.0 + turn, 3.0 * kHalf / 2.0 + turn, "p23", "p24"));
  curves.push_back(lineCurve("c23", "p25", at(0.0, -4.0), "p26", at(30.0, -4.0)));
  curves.push_back(arcCurve("c24", at(30.0, 0.0), 4.0, -kHalf / 2.0 + turn, kHalf / 2.0 + turn, "p27", "p28"));
  return curves;
}

} // namespace

int circleDimensionChoiceTests() {
  failures = 0;

  // The preference: Auto gives a circle and a slot's end a diameter, any
  // other arc a radius; Radius and Diameter every curve that one.
  CHECK(circleDimensionIsDiameter(CircleDimension::Auto, false));
  CHECK(!circleDimensionIsDiameter(CircleDimension::Auto, true));
  CHECK(!circleDimensionIsDiameter(CircleDimension::Auto, true, false));
  CHECK(circleDimensionIsDiameter(CircleDimension::Auto, true, true));
  CHECK(!circleDimensionIsDiameter(CircleDimension::Radius, false));
  CHECK(!circleDimensionIsDiameter(CircleDimension::Radius, true));
  CHECK(!circleDimensionIsDiameter(CircleDimension::Radius, true, true));
  CHECK(circleDimensionIsDiameter(CircleDimension::Diameter, false));
  CHECK(circleDimensionIsDiameter(CircleDimension::Diameter, true));
  CHECK(circleDimensionIsDiameter(CircleDimension::Diameter, true, true));

  // A Center to Center Slot: both end arcs are slot ends, with their
  // tangent constraints and without them (the geometry alone).
  {
    std::vector<CurveData> curves;
    std::vector<ConstraintData> constraints;
    straightSlot(curves, constraints);
    CHECK(isSlotEnd(byId(curves, "c2"), curves, constraints));
    CHECK(isSlotEnd(byId(curves, "c4"), curves, constraints));
    CHECK(isSlotEnd(byId(curves, "c2"), curves, {}));
    CHECK(isSlotEnd(byId(curves, "c4"), curves, {}));
    // Under Auto that makes a diameter: the slot's width.
    CHECK(circleDimensionIsDiameter(CircleDimension::Auto, true, isSlotEnd(byId(curves, "c2"), curves, constraints)));
    // Its lines are no arcs.
    CHECK(!isSlotEnd(byId(curves, "c1"), curves, constraints));
  }

  // An arc slot: its caps are slot ends, its side arcs (a quarter turn)
  // are not.
  {
    std::vector<CurveData> curves;
    std::vector<ConstraintData> constraints;
    arcSlot(curves, constraints);
    CHECK(isSlotEnd(byId(curves, "c12"), curves, constraints));
    CHECK(isSlotEnd(byId(curves, "c14"), curves, constraints));
    CHECK(isSlotEnd(byId(curves, "c12"), curves, {}));
    CHECK(isSlotEnd(byId(curves, "c14"), curves, {}));
    CHECK(!isSlotEnd(byId(curves, "c11"), curves, constraints));
    CHECK(!isSlotEnd(byId(curves, "c13"), curves, constraints));
  }

  // A slot drawn by hand or imported: tangent within the tolerance at ends
  // that are a micrometre apart.
  {
    const std::vector<CurveData> curves = handDrawnSlot();
    CHECK(isSlotEnd(byId(curves, "c22"), curves, {}));
    CHECK(isSlotEnd(byId(curves, "c24"), curves, {}));
  }

  // A 90 degree fillet between two lines: a radius, tangent constraints or
  // not.
  {
    std::vector<CurveData> curves;
    curves.push_back(lineCurve("c31", "p31", V2{2.0, 0.0}, "p32", V2{10.0, 0.0}));
    curves.push_back(lineCurve("c32", "p33", V2{0.0, 10.0}, "p34", V2{0.0, 2.0}));
    curves.push_back(arcCurve("c33", V2{2.0, 2.0}, 2.0, kHalf, 3.0 * kHalf / 2.0, "p34", "p31"));
    const std::vector<ConstraintData> constraints{tangent("k31", "c31", "c33"), tangent("k32", "c32", "c33")};
    CHECK(!isSlotEnd(byId(curves, "c33"), curves, constraints));
    CHECK(!circleDimensionIsDiameter(CircleDimension::Auto, true, isSlotEnd(byId(curves, "c33"), curves, constraints)));
  }

  // A lone half circle with free ends: a radius, also beside a slot.
  {
    std::vector<CurveData> curves;
    std::vector<ConstraintData> constraints;
    straightSlot(curves, constraints);
    curves.push_back(arcCurve("c41", V2{0.0, 50.0}, 5.0, 0.0, kHalf, "p41", "p42"));
    CHECK(!isSlotEnd(byId(curves, "c41"), curves, constraints));
  }

  // A half circle closed by a line across it (a D): the line is not
  // tangent, a radius.
  {
    std::vector<CurveData> curves;
    curves.push_back(arcCurve("c51", V2{0.0, 0.0}, 5.0, 0.0, kHalf, "p51", "p52"));
    curves.push_back(lineCurve("c52", "p52", V2{-5.0, 0.0}, "p51", V2{5.0, 0.0}));
    CHECK(!isSlotEnd(byId(curves, "c51"), curves, {}));
  }

  // A half circle with a tangent line at one end only: a radius.
  {
    std::vector<CurveData> curves;
    curves.push_back(arcCurve("c61", V2{0.0, 0.0}, 5.0, 0.0, kHalf, "p61", "p62"));
    curves.push_back(lineCurve("c62", "p61", V2{5.0, 0.0}, "p63", V2{5.0, -10.0}));
    const std::vector<ConstraintData> constraints{tangent("k61", "c61", "c62")};
    CHECK(!isSlotEnd(byId(curves, "c61"), curves, constraints));
  }

  // A circle is no arc: never a slot's end (Auto gives it a diameter by
  // itself).
  {
    std::vector<CurveData> curves;
    curves.push_back(circleCurve("c71", V2{0.0, 0.0}, 5.0));
    CHECK(!isSlotEnd(byId(curves, "c71"), curves, {}));
  }

  return failures;
}
MITCAD_UNIT_TEST(circleDimensionChoiceTests);
