// SPDX-License-Identifier: MIT
// A Contour's Tab Positions (cam/CamTabPositions.hpp, mitcad#6197): two
// clicks on one edge are two tabs, a click on a tab takes it out, a vertex
// stays itself, and the model's positions come back as the same picks.
#include "UnitTests.hpp"
#include "cam/CamTabPositions.hpp"

#include <array>
#include <cmath>
#include <cstdio>
#include <limits>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_tab_positions.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::Selection;
using mitcad::SelectionItem;
using mitcad::SelectKind;
namespace cam = mitcad::cam;

SelectionItem clicked(SelectKind kind, double x, const QString& occurrence = QString()) {
  SelectionItem item{kind, QStringLiteral("F2.b0"), QStringLiteral("E{F2:end|F2:side}"), QStringLiteral("line"),
                     occurrence};
  item.at = std::array<double, 3>{x, 0.0, 10.0};
  return item;
}

} // namespace

int camTabPositionsTests() {
  // Two places on one edge: two picks, each a point of its own.
  Selection held;
  const SelectionItem first = cam::tabPosition(clicked(SelectKind::Edge, 20.0), held, 3.0);
  held << first;
  const SelectionItem second = cam::tabPosition(clicked(SelectKind::Edge, 40.0), held, 3.0);
  CHECK(mitcad::isFixedPoint(first) && mitcad::isFixedPoint(second));
  CHECK(first != second);
  held << second;
  const QJsonObject at{{QStringLiteral("point"), QJsonArray{20.0, 0.0, 10.0}}};
  CHECK(first.reference().toObject() == at);
  // On a tab, within its reach: that tab, for the click to take out.
  CHECK(cam::tabPosition(clicked(SelectKind::Edge, 42.5), held, 3.0) == second);
  CHECK(!held.contains(cam::tabPosition(clicked(SelectKind::Edge, 44.0), held, 3.0)));
  // The same place in another occurrence is another tab, in its component's
  // coordinates; a sketch curve's is one of the design.
  const SelectionItem placed = cam::tabPosition(clicked(SelectKind::Edge, 20.0, QStringLiteral("O1")), held, 3.0);
  CHECK(!held.contains(placed) && placed.occurrence == QStringLiteral("O1"));
  const SelectionItem curve =
      cam::tabPosition(clicked(SelectKind::SketchCurve, 60.0, QStringLiteral("O1")), held, 3.0);
  CHECK(mitcad::isFixedPoint(curve) && curve.occurrence.isEmpty());
  // A vertex, and an edge without its place, stay what they are.
  const SelectionItem vertex = clicked(SelectKind::Vertex, 20.0);
  CHECK(cam::tabPosition(vertex, held, 3.0) == vertex);
  SelectionItem unplaced = clicked(SelectKind::Edge, 20.0);
  unplaced.at.reset();
  CHECK(cam::tabPosition(unplaced, held, 3.0) == unplaced);
  // Only a point kept so is one.
  const SelectionItem origin{SelectKind::Point, QStringLiteral("origin"), QString(), QStringLiteral("point")};
  CHECK(!mitcad::isFixedPoint(origin) && !mitcad::fixedPointOf(origin));
  CHECK(origin.reference() == QJsonValue(QStringLiteral("origin")));

  CHECK(std::abs(cam::tabReach(6.0) - 3.0) < 1e-12);
  CHECK(cam::tabReach(std::numeric_limits<double>::quiet_NaN()) > 0.0 && cam::tabReach(0.0) > 0.0);

  // The model's positions as picks: places themselves, the rest through the
  // panel's reader of references.
  const QJsonObject sketchPoint{{QStringLiteral("sketch"), QStringLiteral("F1")},
                                {QStringLiteral("point"), QStringLiteral("p1")}};
  const QJsonArray positions{
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")}, {QStringLiteral("at"), at}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")}, {QStringLiteral("at"), sketchPoint}},
      QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                  {QStringLiteral("at"), at},
                  {QStringLiteral("occurrence"), QStringLiteral("O1")}}};
  int asked = 0;
  const Selection items = cam::tabPositionItems(positions, [&asked, &vertex](const QJsonArray& one) {
    asked += static_cast<int>(one.size());
    return Selection{vertex};
  });
  CHECK(items.size() == 3 && asked == 1);
  CHECK(items.value(0) == first);
  CHECK(items.value(1) == vertex);
  CHECK(items.value(2) == placed);

  // The other points of an operation that are places (mitcad#6681): picks
  // that give the same reference back; other references are none.
  const SelectionItem place = cam::placeItem(at, QStringLiteral("O1"));
  CHECK(place == placed && place.reference().toObject() == at);
  CHECK(!cam::placeItem(sketchPoint, QStringLiteral("O1")).isValid());
  CHECK(!cam::placeItem(QJsonValue(QStringLiteral("F3")), QString()).isValid());
  CHECK(!cam::placeItem(QJsonValue(), QString()).isValid());
  return failures;
}

MITCAD_UNIT_TEST(camTabPositionsTests);
