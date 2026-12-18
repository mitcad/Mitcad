// SPDX-License-Identifier: MIT
// Measure's face sets and a sheet's Flat Pattern rows (mitcad#5421, GitHub
// mitcad/Mitcad#1740; commands/MeasureSets.hpp):
// - a bracket's top skin as three faces in a row (a flange, a bend, the
//   base with a hole): the set's boundary leaves out the two edges the
//   faces share (the bend's tangent lines), its loops are the outer one
//   and the hole's, a picked edge's loop is found and an inner edge has
//   none; one face alone keeps its shared edges; a seam is inside its
//   face, a free edge on the boundary; faces given twice count once; the
//   outer loop without outer-wire marks is the longest;
// - the Flat Pattern group's rows from the measure query's `flat_pattern`:
//   Total boundary length, Outer and Inner in mm and with the other unit,
//   one row in words when it cannot be developed, none for a body that is
//   no sheet.
#include "UnitTests.hpp"
#include "commands/MeasureSets.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "measure_sets.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

bool near(double a, double b) { return std::abs(a - b) < 1e-9; }

mitcad::FaceSetEdge edge(int face0, int face1, int vertex0, int vertex1, double length, bool outerWire = true) {
  mitcad::FaceSetEdge e;
  e.faces = {{face0, face1}};
  e.vertices = {{vertex0, vertex1}};
  e.length = length;
  e.outerWire = outerWire;
  return e;
}

// The top skin: faces 0 (a flange, 15 long), 1 (a bend, 6 along it) and 2
// (the base, 30 long, with a hole of radius 2), each 60 wide, side by side;
// the faces 10 to 16 around them. Vertices 0 to 3 along the bottom, 4 to 7
// along the top, 8 on the hole.
std::vector<mitcad::FaceSetEdge> topSkin() {
  return {
      edge(0, 10, 0, 1, 15.0),                    // 0: the flange's bottom
      edge(1, 11, 1, 2, 6.0),                     // 1: the bend's bottom
      edge(2, 12, 2, 3, 30.0),                    // 2: the base's bottom
      edge(0, 13, 4, 5, 15.0),                    // 3: the flange's top
      edge(1, 13, 5, 6, 6.0),                     // 4: the bend's top
      edge(2, 13, 6, 7, 30.0),                    // 5: the base's top
      edge(0, 14, 0, 4, 60.0),                    // 6: the flange's end
      edge(0, 1, 1, 5, 60.0),                     // 7: a tangent line
      edge(1, 2, 2, 6, 60.0),                     // 8: a tangent line
      edge(2, 15, 3, 7, 60.0),                    // 9: the base's end
      edge(2, 16, 8, 8, 4.0 * kPi, false),        // 10: the hole
  };
}

void bracketSkin() {
  const std::vector<mitcad::FaceSetEdge> edges = topSkin();
  const mitcad::FaceSetBoundary boundary = mitcad::faceSetBoundary(edges, {0, 1, 2});
  CHECK((boundary.edges == std::vector<int>{0, 1, 2, 3, 4, 5, 6, 9, 10}));
  CHECK(boundary.loops.size() == 2);
  CHECK(near(boundary.total, 222.0 + 4.0 * kPi));
  CHECK(boundary.outer == 0);
  CHECK(near(boundary.outerLength, 222.0));
  CHECK(near(boundary.innerLength, 4.0 * kPi));
  // A picked outer edge's loop: the whole outline; the hole's edge its
  // own; a tangent line none.
  CHECK((mitcad::boundaryLoopOf(boundary, 3) == std::vector<int>{0, 1, 2, 3, 4, 5, 6, 9}));
  CHECK((mitcad::boundaryLoopOf(boundary, 10) == std::vector<int>{10}));
  CHECK(mitcad::boundaryLoopOf(boundary, 7).empty());
  // Faces given twice count once.
  const mitcad::FaceSetBoundary twice = mitcad::faceSetBoundary(edges, {2, 0, 1, 0});
  CHECK(near(twice.total, boundary.total) && twice.edges == boundary.edges);
}

void oneFace() {
  const std::vector<mitcad::FaceSetEdge> edges = topSkin();
  // The bend alone: its two tangent lines are its boundary.
  const mitcad::FaceSetBoundary bend = mitcad::faceSetBoundary(edges, {1});
  CHECK((bend.edges == std::vector<int>{1, 4, 7, 8}));
  CHECK(bend.loops.size() == 1);
  CHECK(near(bend.total, 132.0) && near(bend.outerLength, 132.0) && near(bend.innerLength, 0.0));
  // No face of the set: no boundary.
  const mitcad::FaceSetBoundary none = mitcad::faceSetBoundary(edges, {20});
  CHECK(none.edges.empty() && none.loops.empty() && none.outer == -1 && near(none.total, 0.0));
}

void seamAndFreeEdge() {
  // A cylinder's side (face 0) with its seam, a top rim of one face only
  // (a free edge) and a bottom rim against face 1.
  const std::vector<mitcad::FaceSetEdge> edges = {
      edge(0, 0, 0, 1, 10.0),            // the seam
      edge(0, -1, 1, 1, 2.0 * kPi * 5),  // the top rim, free
      edge(0, 1, 0, 0, 2.0 * kPi * 5),   // the bottom rim
  };
  const mitcad::FaceSetBoundary side = mitcad::faceSetBoundary(edges, {0});
  CHECK((side.edges == std::vector<int>{1, 2}));
  // The two rims meet at the seam's ends only through the seam, which is
  // left out: two loops.
  CHECK(side.loops.size() == 2);
  CHECK(near(side.total, 20.0 * kPi));
}

void longestWithoutMarks() {
  // Two loops, neither on an outer wire: the longer is the outer one.
  const std::vector<mitcad::FaceSetEdge> edges = {
      edge(0, 1, 0, 0, 3.0, false),
      edge(0, 2, 1, 1, 7.0, false),
  };
  const mitcad::FaceSetBoundary boundary = mitcad::faceSetBoundary(edges, {0});
  CHECK(boundary.outer == 1);
  CHECK(near(boundary.outerLength, 7.0) && near(boundary.innerLength, 3.0));
}

void flatPattern() {
  using mitcad::LengthDisplay;
  using mitcad::LengthFormat;
  const LengthFormat mm{QStringLiteral("mm"), LengthDisplay::Decimal};
  const LengthFormat both{QStringLiteral("mm"), LengthDisplay::Decimal, true};
  // The bracket of tools/cli/tests/measure_flat_pattern_boundary.json: a
  // blank 131.30973355292326 x 60 with a hole 10 across.
  const double outer = 2.0 * (131.30973355292326 + 60.0);
  const double inner = 10.0 * kPi;
  const QJsonObject body{{QStringLiteral("kind"), QStringLiteral("body")},
                         {QStringLiteral("flat_pattern"),
                          QJsonObject{{QStringLiteral("outer_boundary_length"), outer},
                                      {QStringLiteral("inner_boundary_length"), inner},
                                      {QStringLiteral("boundary_length"), outer + inner}}}};
  const std::vector<mitcad::MeasureRow> rows = mitcad::flatPatternRows(body, mm);
  CHECK(rows.size() == 3);
  if (rows.size() == 3) {
    CHECK(rows[0].name == QStringLiteral("Total boundary length"));
    CHECK(rows[0].value == mitcad::lengthInUnit(outer + inner, mm));
    CHECK(rows[1].name == QStringLiteral("Outer") && rows[1].value == QStringLiteral("382.619 mm"));
    CHECK(rows[2].name == QStringLiteral("Inner") && rows[2].value == QStringLiteral("31.416 mm"));
    CHECK(!rows[1].tip.isEmpty() && !rows[2].tip.isEmpty());
  }
  // Also show in inches: both units, as a face's rows.
  const std::vector<mitcad::MeasureRow> shownBoth = mitcad::flatPatternRows(body, both);
  CHECK(shownBoth.size() == 3 && shownBoth[1].value == mitcad::lengthInUnit(outer, both) &&
        shownBoth[1].value.contains(QStringLiteral(" in)")));
  // A Flat Pattern that cannot be developed: one row in words.
  const QJsonObject refused{
      {QStringLiteral("kind"), QStringLiteral("body")},
      {QStringLiteral("flat_pattern"), QJsonObject{{QStringLiteral("refusal"), QStringLiteral("it is blocked")}}}};
  const std::vector<mitcad::MeasureRow> why =
      mitcad::flatPatternRows(refused, mm, [](const QString& text) { return QStringLiteral("[%1]").arg(text); });
  CHECK(why.size() == 1 && why.front().name == QStringLiteral("Flat Pattern") &&
        why.front().value == QStringLiteral("[it is blocked]"));
  // A body that is no sheet: no rows.
  CHECK(mitcad::flatPatternRows(QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")}}, mm).empty());
}

int measureSetsTests() {
  bracketSkin();
  oneFace();
  seamAndFreeEdge();
  longestWithoutMarks();
  flatPattern();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(measureSetsTests);
