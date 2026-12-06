// SPDX-License-Identifier: MIT
// Curvature Comb (mitcad#2520): the curvature_comb query the panel and
// sketch mode ask, its answer as the teeth, the envelope and the
// inflection points the view draws, and the log line.
#include "UnitTests.hpp"
#include "commands/CurvatureComb.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "curvature_comb.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonArray xyz(double x, double y, double z) {
  QJsonArray p;
  p.append(x);
  p.append(y);
  p.append(z);
  return p;
}

QJsonObject tooth(double x, double y, double tipY) {
  return {{QStringLiteral("t"), x}, {QStringLiteral("point"), xyz(x, y, 0.0)},
          {QStringLiteral("tip"), xyz(x, tipY, 0.0)}, {QStringLiteral("curvature"), std::abs(tipY - y)}};
}

void queryTests() {
  mitcad::CurvatureCombSettings settings;
  CHECK(settings.teeth == 50 && settings.size == 1.0 && settings.valid());
  QJsonArray items;
  items.append(QJsonObject{{QStringLiteral("sketch"), QStringLiteral("F1")}, {QStringLiteral("curve"), QStringLiteral("c5")}});
  const QJsonObject query = mitcad::curvatureCombQuery(items, settings);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("curvature_comb"));
  CHECK(query.value(QStringLiteral("items")).toArray() == items);
  CHECK(query.value(QStringLiteral("teeth")).toInt() == 50);
  CHECK(query.value(QStringLiteral("size")).toDouble() == 1.0);
  CHECK(!query.contains(QStringLiteral("scale")) && !query.contains(QStringLiteral("in_sketch")));
  // A scale kept through a drag; sketch coordinates.
  const QJsonObject held = mitcad::curvatureCombQuery(items, settings, 12.5, true);
  CHECK(held.value(QStringLiteral("scale")).toDouble() == 12.5);
  CHECK(held.value(QStringLiteral("in_sketch")).toBool());
  // No scale for none yet.
  CHECK(!mitcad::curvatureCombQuery(items, settings, 0.0).contains(QStringLiteral("scale")));
  settings.teeth = 1;
  CHECK(!settings.valid());
  settings.teeth = 1000;
  settings.size = 0.0;
  CHECK(!settings.valid());
}

void answerTests() {
  // An open S curve with three teeth (the middle one on its inflection),
  // a straight line, a closed curve with three teeth and an item the model
  // could not comb.
  QJsonArray sTeeth;
  sTeeth.append(tooth(0.0, 0.0, 2.0));
  sTeeth.append(tooth(15.0, 0.0, 0.0));
  sTeeth.append(tooth(30.0, 0.0, -2.0));
  QJsonArray sInflections;
  sInflections.append(QJsonObject{{QStringLiteral("t"), 0.5}, {QStringLiteral("point"), xyz(15.0, 0.0, 0.0)}});
  QJsonArray roundTeeth;
  roundTeeth.append(tooth(0.0, 10.0, 15.0));
  roundTeeth.append(tooth(5.0, 10.0, 15.0));
  roundTeeth.append(tooth(10.0, 10.0, 15.0));
  QJsonArray combs;
  combs.append(QJsonObject{{QStringLiteral("item"), 0},
                           {QStringLiteral("kind"), QStringLiteral("edge")},
                           {QStringLiteral("closed"), false},
                           {QStringLiteral("straight"), false},
                           {QStringLiteral("min_radius"), 8.04},
                           {QStringLiteral("teeth"), sTeeth},
                           {QStringLiteral("inflections"), sInflections}});
  combs.append(QJsonObject{{QStringLiteral("item"), 1},
                           {QStringLiteral("closed"), false},
                           {QStringLiteral("straight"), true},
                           {QStringLiteral("min_radius"), QJsonValue()},
                           {QStringLiteral("teeth"), QJsonArray()},
                           {QStringLiteral("inflections"), QJsonArray()}});
  combs.append(QJsonObject{{QStringLiteral("item"), 2},
                           {QStringLiteral("closed"), true},
                           {QStringLiteral("straight"), false},
                           {QStringLiteral("min_radius"), 2.0},
                           {QStringLiteral("teeth"), roundTeeth},
                           {QStringLiteral("inflections"), QJsonArray()}});
  combs.append(QJsonObject{{QStringLiteral("item"), 3}, {QStringLiteral("error"), QStringLiteral("Sketch1 has no curve c99")}});
  const QJsonObject answer{{QStringLiteral("scale"), 40.0},
                           {QStringLiteral("teeth"), 3},
                           {QStringLiteral("combs"), combs},
                           {QStringLiteral("inflections"), 1}};
  const mitcad::CurvatureCombDrawing drawing = mitcad::curvatureCombDrawing(answer);
  CHECK(drawing.answered == 3 && drawing.straight == 1);
  CHECK(drawing.curves.size() == 2);
  CHECK(drawing.curves[0].item == 0 && !drawing.curves[0].closed && drawing.curves[0].tips.size() == 3);
  CHECK(drawing.curves[1].item == 2 && drawing.curves[1].closed);
  CHECK(drawing.inflections.size() == 1 && drawing.inflections[0][0] == 15.0);
  CHECK(drawing.errors == QStringList{QStringLiteral("Sketch1 has no curve c99")});
  CHECK(drawing.minRadius == 2.0 && drawing.scale == 40.0 && drawing.teeth == 3);
  CHECK(!drawing.empty());
  // The teeth: the S curve's middle one has no length.
  CHECK(drawing.teethLines().size() == 5);
  // The envelope: two pieces of the open curve, three of the closed one.
  const auto envelope = drawing.envelopeLines();
  CHECK(envelope.size() == 5);
  CHECK(envelope.back().first[0] == 10.0 && envelope.back().second[0] == 0.0);
  CHECK(mitcad::curvatureCombLog(drawing) ==
        QStringLiteral("3 curve(s) (1 straight), 3 teeth each, 1 inflection(s) at (15, 0, 0), minimum radius 2 mm, "
                       "scale 40; Sketch1 has no curve c99"));
  // Nothing answered.
  const mitcad::CurvatureCombDrawing none = mitcad::curvatureCombDrawing(QJsonObject());
  CHECK(none.empty() && none.answered == 0);
  CHECK(mitcad::curvatureCombLog(none) == QStringLiteral("no curve"));
}

// mitcad#3636: the radius limit and Read Radius in the query, each curve's
// tightest bend, the portions under the limit and the reading in the
// answer, and the sketch palettes' Density and Scale.
void boundsTests() {
  QJsonArray items;
  items.append(QJsonObject{{QStringLiteral("sketch"), QStringLiteral("F3")}, {QStringLiteral("curve"), QStringLiteral("c1")}});
  const mitcad::CurvatureCombSettings settings;
  const QJsonObject limited = mitcad::curvatureCombQuery(items, settings, std::nullopt, false, 4.0,
                                                         mitcad::CombRead{0, {1.0, 2.0, 3.0}});
  CHECK(limited.value(QStringLiteral("limit")).toDouble() == 4.0);
  const QJsonObject read = limited.value(QStringLiteral("read")).toObject();
  CHECK(read.value(QStringLiteral("item")).toInt() == 0);
  CHECK(read.value(QStringLiteral("at")).toArray() == xyz(1.0, 2.0, 3.0));
  // No limit of 0 or less; no read of an item that is not there.
  const QJsonObject none = mitcad::curvatureCombQuery(items, settings, std::nullopt, false, 0.0,
                                                      mitcad::CombRead{3, {0.0, 0.0, 0.0}});
  CHECK(!none.contains(QStringLiteral("limit")) && !none.contains(QStringLiteral("read")));

  // Two bent curves of the same smallest radius, the first with a portion
  // under the limit and its middle tooth there, and a reading.
  QJsonArray teeth;
  teeth.append(tooth(0.0, 0.0, 1.0));
  QJsonObject under = tooth(5.0, 0.0, 3.0);
  under.insert(QStringLiteral("under"), true);
  teeth.append(under);
  teeth.append(tooth(10.0, 0.0, 1.0));
  QJsonArray portionPoints;
  portionPoints.append(xyz(4.0, 0.0, 0.0));
  portionPoints.append(xyz(5.0, 0.0, 0.0));
  portionPoints.append(xyz(6.0, 0.0, 0.0));
  QJsonArray portions;
  portions.append(QJsonObject{{QStringLiteral("start"), 0.4}, {QStringLiteral("end"), 0.6},
                              {QStringLiteral("points"), portionPoints}});
  QJsonArray combs;
  combs.append(QJsonObject{{QStringLiteral("item"), 0}, {QStringLiteral("closed"), false},
                           {QStringLiteral("straight"), false}, {QStringLiteral("min_radius"), 2.0},
                           {QStringLiteral("tightest"),
                            QJsonObject{{QStringLiteral("point"), xyz(5.0, 0.0, 0.0)}, {QStringLiteral("radius"), 2.0}}},
                           {QStringLiteral("under"), portions}, {QStringLiteral("teeth"), teeth},
                           {QStringLiteral("inflections"), QJsonArray()}});
  combs.append(QJsonObject{{QStringLiteral("item"), 1}, {QStringLiteral("closed"), true},
                           {QStringLiteral("straight"), false}, {QStringLiteral("min_radius"), 2.0},
                           {QStringLiteral("tightest"),
                            QJsonObject{{QStringLiteral("point"), xyz(0.0, 9.0, 0.0)}, {QStringLiteral("radius"), 2.0}}},
                           {QStringLiteral("under"), QJsonArray()}, {QStringLiteral("teeth"), teeth},
                           {QStringLiteral("inflections"), QJsonArray()}});
  QJsonArray tied;
  tied.append(0);
  tied.append(1);
  const QJsonObject answer{
      {QStringLiteral("scale"), 2.0},
      {QStringLiteral("teeth"), 3},
      {QStringLiteral("limit"), 4.0},
      {QStringLiteral("combs"), combs},
      {QStringLiteral("smallest"), QJsonObject{{QStringLiteral("radius"), 2.0}, {QStringLiteral("combs"), tied}}},
      {QStringLiteral("reading"),
       QJsonObject{{QStringLiteral("state"), QStringLiteral("bent")}, {QStringLiteral("point"), xyz(1.0, 0.0, 0.0)},
                   {QStringLiteral("radius"), 12.5}, {QStringLiteral("center"), xyz(1.0, -12.5, 0.0)},
                   {QStringLiteral("axis"), xyz(0.0, 0.0, 1.0)}}}};
  const mitcad::CurvatureCombDrawing drawing = mitcad::curvatureCombDrawing(answer);
  CHECK(drawing.markers.size() == 2 && drawing.markers[0].smallest && drawing.markers[1].smallest);
  CHECK(drawing.smallestPoints().size() == 2 && drawing.smallestPoints()[1][1] == 9.0);
  CHECK(drawing.portions.size() == 1 && drawing.portionLines().size() == 2);
  CHECK(drawing.underTeethLines().size() == 2); // the middle tooth of each curve
  CHECK(drawing.teethLines().size() == 6);
  CHECK(drawing.limit == 4.0 && drawing.minRadius == 2.0);
  using State = mitcad::CurvatureCombDrawing::Reading::State;
  CHECK(drawing.reading.state == State::Bent && drawing.reading.radius == 12.5);
  CHECK(drawing.reading.center[1] == -12.5 && drawing.reading.axis[2] == 1.0);
  CHECK(mitcad::curvatureCombLog(drawing) ==
        QStringLiteral("2 curve(s), 3 teeth each, no inflection, minimum radius 2 mm, scale 2, tightest 2 mm at (5, "
                       "0, 0)*, 2 mm at (0, 9, 0)*, 1 portion(s) under 4 mm, read 12.5 mm at (1, 0, 0)"));
  // A straight place and an undefined one.
  QJsonObject straight = answer;
  straight.insert(QStringLiteral("reading"), QJsonObject{{QStringLiteral("state"), QStringLiteral("straight")},
                                                         {QStringLiteral("point"), xyz(2.0, 0.0, 0.0)}});
  CHECK(mitcad::curvatureCombDrawing(straight).reading.state == State::Straight);
  CHECK(mitcad::curvatureCombLog(mitcad::curvatureCombDrawing(straight))
            .endsWith(QStringLiteral("read infinite radius at (2, 0, 0)")));
  QJsonObject undefined = answer;
  undefined.insert(QStringLiteral("reading"), QJsonObject{{QStringLiteral("state"), QStringLiteral("undefined")},
                                                          {QStringLiteral("point"), xyz(0.0, 0.0, 0.0)}});
  CHECK(mitcad::curvatureCombDrawing(undefined).reading.state == State::Undefined);

  // The palettes' Density and Scale: within their ranges only.
  mitcad::CurvatureCombSettings palette;
  CHECK(mitcad::curvatureCombSettingsFrom(QStringLiteral("120"), QStringLiteral("2.5"), palette));
  CHECK(palette.teeth == 120 && palette.size == 2.5);
  CHECK(!mitcad::curvatureCombSettingsFrom(QStringLiteral("1"), QStringLiteral("2"), palette));
  CHECK(!mitcad::curvatureCombSettingsFrom(QStringLiteral("1001"), QStringLiteral("2"), palette));
  CHECK(!mitcad::curvatureCombSettingsFrom(QStringLiteral("50"), QStringLiteral("0"), palette));
  CHECK(!mitcad::curvatureCombSettingsFrom(QStringLiteral("50.5"), QStringLiteral("1"), palette));
  CHECK(palette.teeth == 120 && palette.size == 2.5); // left as it was
}

} // namespace

int curvatureCombTests() {
  failures = 0;
  queryTests();
  answerTests();
  boundsTests();
  return failures;
}
MITCAD_UNIT_TEST(curvatureCombTests);
