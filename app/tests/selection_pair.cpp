// SPDX-License-Identifier: MIT
// The selection card's values between two selected items (mitcad#6968,
// MitCad Cloud feedback report 2527): the picks taken, their references for
// the measure query, and the rows of an answer as Measure's panel names and
// writes them, in mm, in an inch design and in fractional inches; none for an
// answer without a distance.
#include "UnitTests.hpp"
#include "framework/LengthUnits.hpp"
#include "framework/Selection.hpp"
#include "framework/SelectionPair.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QtMath>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selection_pair.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

SelectionItem item(SelectKind kind, const char* owner, const char* name, const char* occurrence = "") {
  return {kind, QString::fromLatin1(owner), QString::fromLatin1(name), QString(), QString::fromLatin1(occurrence)};
}

QJsonObject pointPick() {
  return {{QStringLiteral("kind"), QStringLiteral("vertex")}, {QStringLiteral("point"), QJsonArray{0.0, 0.0, 0.0}}};
}

QJsonObject edgePick() { return {{QStringLiteral("kind"), QStringLiteral("edge")}, {QStringLiteral("length"), 40.0}}; }

QJsonObject answer(const QJsonObject& a, const QJsonObject& b, const QJsonObject& between) {
  return {{QStringLiteral("a"), a}, {QStringLiteral("b"), b}, {QStringLiteral("between"), between}};
}

const LengthFormat kMillimetres{QStringLiteral("mm"), LengthDisplay::Decimal};
const LengthFormat kInches{QStringLiteral("in"), LengthDisplay::Decimal};

void picksAndReferences() {
  const SelectionItem edge = item(SelectKind::Edge, "F1.b0", "E{F1:side0|F1:top}");
  const SelectionItem vertex = item(SelectKind::Vertex, "F1.b0", "V{F1:side0|F1:side1|F1:top}");
  const SelectionItem curve = item(SelectKind::SketchCurve, "F4", "c3", "O1/O2");
  const SelectionItem plane = item(SelectKind::Plane, "xy", "");
  CHECK(measurableInPair(item(SelectKind::Face, "F1.b0", "F1:top")));
  CHECK(measurableInPair(edge));
  CHECK(measurableInPair(vertex));
  CHECK(measurableInPair(curve));
  CHECK(measurableInPair(item(SelectKind::SketchPoint, "F4", "p1")));
  CHECK(measurableInPair(plane));
  CHECK(measurableInPair(item(SelectKind::Axis, "F6", "")));
  CHECK(measurableInPair(item(SelectKind::Point, "origin", "")));
  // Not what Measure's Faces, Edges and Vertices or its sketch picks take.
  CHECK(!measurableInPair(item(SelectKind::Body, "F1.b0", "")));
  CHECK(!measurableInPair(item(SelectKind::Profile, "F4", "r{c1}")));
  CHECK(!measurableInPair(item(SelectKind::SketchDimension, "F4", "d1")));
  CHECK(!measurableInPair(item(SelectKind::Component, "C1", "", "O1")));
  CHECK(!measurableInPair(fixedPointItem({1.0, 2.0, 3.0})));
  // A surface body's free edge alone, not its whole opening.
  const QJsonObject opening{{QStringLiteral("faces"), QJsonArray{QStringLiteral("F1:side0")}}};
  const SelectionItem open = freeEdgeItem(QStringLiteral("F1.b0"), opening, {20.0, 0.0, 20.0});
  CHECK(measurableInPair(open));
  CHECK(!measurableInPair(openingEdgeItem(QStringLiteral("F1.b0"), opening)));

  CHECK(pairReference(edge) == QJsonObject({{QStringLiteral("body"), QStringLiteral("F1.b0")},
                                            {QStringLiteral("edge"), QStringLiteral("E{F1:side0|F1:top}")}}));
  CHECK(pairReference(curve) == QJsonObject({{QStringLiteral("sketch"), QStringLiteral("F4")},
                                             {QStringLiteral("curve"), QStringLiteral("c3")},
                                             {QStringLiteral("occurrence"), QStringLiteral("O1/O2")}}));
  const QJsonObject datum{{QStringLiteral("datum"), QStringLiteral("xy")}};
  CHECK(pairReference(plane) == datum);
  CHECK(pairReference(open).value(QStringLiteral("opening")).toObject() == opening);
}

void rows() {
  // Two lines: the closest distance and the angle.
  const QJsonObject lines{{QStringLiteral("distance"), 20.0}, {QStringLiteral("angle"), qDegreesToRadians(45.0)}};
  CHECK(pairRows(answer(edgePick(), edgePick(), lines), kMillimetres) ==
        QStringList({QStringLiteral("Minimum distance: <b>20 mm</b>"), QStringLiteral("Angle: <b>45°</b>")}));
  // As many decimals as Measure's panel shows, in inches too.
  CHECK(pairRows(answer(edgePick(), edgePick(), lines), kInches).value(0) ==
        QStringLiteral("Minimum distance: <b>0.7874 in</b>"));
  CHECK(pairRows(answer(edgePick(), edgePick(), lines), kInches).value(0).contains(lengthInUnit(20.0, kInches)));
  // A fractional inch design: 38.1 mm is 1 1/2".
  const QJsonObject half{{QStringLiteral("distance"), 38.1}, {QStringLiteral("angle"), QJsonValue::Null}};
  const LengthFormat fractions{QStringLiteral("in"), LengthDisplay::FractionalInches};
  CHECK(pairRows(answer(edgePick(), pointPick(), half), fractions) ==
        QStringList({QStringLiteral("Minimum distance: <b>%1</b>").arg(lengthInUnit(38.1, fractions).toHtmlEscaped())}));
  // Two points: their Distance.
  CHECK(pairRows(answer(pointPick(), pointPick(), {{QStringLiteral("distance"), 65.0}}), kMillimetres) ==
        QStringList({QStringLiteral("Distance: <b>65 mm</b>")}));
  // Two holes' rims.
  const QJsonObject rims{{QStringLiteral("distance"), 26.5},
                         {QStringLiteral("angle"), 0.0},
                         {QStringLiteral("axis_distance"), 35.0},
                         {QStringLiteral("center_distance"), 35.0}};
  CHECK(pairRows(answer(edgePick(), edgePick(), rims), kMillimetres) ==
        QStringList({QStringLiteral("Minimum distance: <b>26.5 mm</b>"), QStringLiteral("Angle: <b>0°</b>"),
                     QStringLiteral("Axis distance: <b>35 mm</b>"), QStringLiteral("Center distance: <b>35 mm</b>")}));
  // Parallel planes: the gap, and the longer actual minimum beside it.
  QJsonObject planes{{QStringLiteral("distance"), 5.0}, {QStringLiteral("offset"), 5.0}};
  CHECK(pairRows(answer({}, {}, planes), kMillimetres) == QStringList({QStringLiteral("Distance: <b>5 mm</b>")}));
  planes.insert(QStringLiteral("distance"), 13.0);
  CHECK(pairRows(answer({}, {}, planes), kMillimetres) ==
        QStringList({QStringLiteral("Distance: <b>5 mm</b>"), QStringLiteral("Minimum distance: <b>13 mm</b>")}));
  // Nothing measured: no rows, never a zero.
  CHECK(pairRows({}, kMillimetres).isEmpty());
  CHECK(pairRows(answer(edgePick(), edgePick(), {{QStringLiteral("angle"), 1.0}}), kMillimetres).isEmpty());
  CHECK(pairDirectionRows({}, kMillimetres).isEmpty());
}

} // namespace

int selectionPairTests() {
  failures = 0;
  picksAndReferences();
  rows();
  return failures;
}

MITCAD_UNIT_TEST(selectionPairTests);
