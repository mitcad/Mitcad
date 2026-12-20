// SPDX-License-Identifier: MIT
// The drawing Dimension tool's Type list (mitcad#5674, GitHub
// mitcad/Mitcad#1771): Auto, Linear, Aligned, Angle, Radius, Parallel to
// Edge, Perpendicular to Edge, Tangent Near, Tangent Far and Diameter, the
// first four in their places and Diameter last; Tangent Near and Tangent
// Far take two picks and make a dimension the picks choose (measured as the
// Auto measures a tangent point), their side named by
// dimensionTangentSide; the edge directions still take three picks.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_dimension_types.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expression) check((expression), #expression, __LINE__)

using mitcad::drawings::DrawingToolDef;
using mitcad::drawings::ToolOption;
using mitcad::drawings::ToolPicks;

QHash<QString, QString> typed(const char* type) { return {{QStringLiteral("type"), QString::fromLatin1(type)}}; }

} // namespace

int drawingDimensionTypesTests() {
  failures = 0;
  const DrawingToolDef* dimension = mitcad::drawings::drawingTool(QStringLiteral("drawing.dimension"));
  CHECK(dimension != nullptr);
  if (dimension == nullptr) {
    return failures;
  }
  QStringList ids;
  for (const ToolOption& option : dimension->options) {
    if (option.id == QStringLiteral("type")) {
      for (const auto& choice : option.choices) {
        ids << choice.first;
      }
    }
  }
  CHECK(ids == (QStringList{QStringLiteral("auto"), QStringLiteral("linear"), QStringLiteral("aligned"),
                            QStringLiteral("angle"), QStringLiteral("radius"), QStringLiteral("parallel_to_edge"),
                            QStringLiteral("perpendicular_to_edge"), QStringLiteral("tangent_near"),
                            QStringLiteral("tangent_far"), QStringLiteral("diameter")}));

  CHECK(mitcad::drawings::dimensionTangentSide(QStringLiteral("tangent_near")) == QStringLiteral("near"));
  CHECK(mitcad::drawings::dimensionTangentSide(QStringLiteral("tangent_far")) == QStringLiteral("far"));
  CHECK(mitcad::drawings::dimensionTangentSide(QStringLiteral("auto")).isEmpty());
  CHECK(mitcad::drawings::dimensionTangentSide(QStringLiteral("parallel_to_edge")).isEmpty());

  // Two picks, a dimension the picks choose.
  CHECK(dimension->pickCount(typed("tangent_near")) == 2);
  CHECK(dimension->pickCount(typed("tangent_far")) == 2);
  CHECK(dimension->annotationType(typed("tangent_far")) == QStringLiteral("dimension"));
  CHECK(dimension->pickCount(typed("parallel_to_edge")) == 3);
  CHECK(dimension->annotationType(typed("perpendicular_to_edge")) == QStringLiteral("linear"));
  CHECK(dimension->pickCount(typed("auto")) == mitcad::drawings::kAutoPicks);

  // The command: the two picks, placed, no direction of its own.
  ToolPicks picks;
  picks.view = 1;
  picks.picks.append(QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                                 {QStringLiteral("edge"), QStringLiteral("E1")}});
  picks.picks.append(QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                                 {QStringLiteral("edge"), QStringLiteral("E2")},
                                 {QStringLiteral("extreme"), QJsonArray{0.0, 1.0, 0.0}}});
  picks.points = {QPointF(80.0, 40.0)};
  const QJsonObject command = dimension->command(QStringLiteral("D1"), 0, picks, typed("tangent_far"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("dimension"));
  CHECK(command.value(QStringLiteral("picks")).toArray() == picks.picks);
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  CHECK(!command.contains(QStringLiteral("along")));
  CHECK(!command.contains(QStringLiteral("reference")));
  // One pick is not enough.
  ToolPicks one = picks;
  one.picks.removeLast();
  CHECK(dimension->command(QStringLiteral("D1"), 0, one, typed("tangent_near")).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(drawingDimensionTypesTests);
