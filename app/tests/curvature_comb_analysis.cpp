// SPDX-License-Identifier: MIT
// Curvature Comb kept as an analysis (mitcad#3636): its definition with its
// own Density, Scale and Radius Limit, the query it asks, its error in
// words when no curve could be combed, and what the view draws while it is
// shown (the teeth and envelopes in the comb's color, the teeth and
// portions under the limit in the under-limit color, each curve's tightest
// bend marked with its radius, the inflections as rings, and the legend).
#include "UnitTests.hpp"
#include "commands/CurvatureCombAnalysis.hpp"
#include "commands/PrintAnalysis.hpp"

#include <cstdio>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "curvature_comb_analysis.cpp:%d: check failed: %s\n", line, expression);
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

QJsonObject tooth(double x, double tipY, bool under) {
  QJsonObject made{{QStringLiteral("t"), x}, {QStringLiteral("point"), xyz(x, 0.0, 0.0)},
                   {QStringLiteral("tip"), xyz(x, tipY, 0.0)}, {QStringLiteral("curvature"), tipY}};
  if (under) {
    made.insert(QStringLiteral("under"), true);
  }
  return made;
}

QJsonArray curves() {
  QJsonArray picked;
  picked.append(QJsonObject{{QStringLiteral("sketch"), QStringLiteral("F3")}, {QStringLiteral("curve"), QStringLiteral("c2")}});
  picked.append(QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                            {QStringLiteral("edge"), QStringLiteral("E{F2:side0|F2:top}")},
                            {QStringLiteral("occurrence"), QStringLiteral("O1")}});
  return picked;
}

void definitionTests() {
  mitcad::CurvatureCombSettings settings;
  settings.teeth = 30;
  settings.size = 2.0;
  const QJsonObject def = mitcad::curvatureCombAnalysisDef(curves(), settings, 5.0);
  CHECK(def.value(QStringLiteral("type")).toString() == QStringLiteral("curvature_comb"));
  CHECK(def.value(QStringLiteral("curves")).toArray() == curves());
  CHECK(def.value(QStringLiteral("teeth")).toInt() == 30 && def.value(QStringLiteral("size")).toDouble() == 2.0);
  CHECK(mitcad::curvatureCombLimitOf(def) == 5.0);
  const mitcad::CurvatureCombSettings back = mitcad::curvatureCombSettingsOf(def);
  CHECK(back.teeth == 30 && back.size == 2.0);
  // No limit: none in the definition.
  const QJsonObject unlimited = mitcad::curvatureCombAnalysisDef(curves(), settings, 0.0);
  CHECK(!unlimited.contains(QStringLiteral("limit")) && mitcad::curvatureCombLimitOf(unlimited) == 0.0);
  // Left out or out of range: the defaults.
  const mitcad::CurvatureCombSettings defaults =
      mitcad::curvatureCombSettingsOf(QJsonObject{{QStringLiteral("teeth"), 1}});
  CHECK(defaults.teeth == 50 && defaults.size == 1.0);
  // The query: the definition's curves and settings.
  const QJsonObject query = mitcad::curvatureCombAnalysisQuery(def);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("curvature_comb"));
  CHECK(query.value(QStringLiteral("items")).toArray() == curves());
  CHECK(query.value(QStringLiteral("teeth")).toInt() == 30 && query.value(QStringLiteral("size")).toDouble() == 2.0);
  CHECK(query.value(QStringLiteral("limit")).toDouble() == 5.0);
  CHECK(!query.contains(QStringLiteral("read")) && !query.contains(QStringLiteral("in_sketch")));
}

QJsonObject answer() {
  QJsonArray teeth;
  teeth.append(tooth(0.0, 1.0, false));
  teeth.append(tooth(5.0, 3.0, true));
  teeth.append(tooth(10.0, 1.0, false));
  QJsonArray points;
  points.append(xyz(4.0, 0.0, 0.0));
  points.append(xyz(6.0, 0.0, 0.0));
  QJsonArray under;
  under.append(QJsonObject{{QStringLiteral("start"), 0.4}, {QStringLiteral("end"), 0.6}, {QStringLiteral("points"), points}});
  QJsonArray inflections;
  inflections.append(QJsonObject{{QStringLiteral("t"), 0.3}, {QStringLiteral("point"), xyz(3.0, 0.0, 0.0)}});
  QJsonArray combs;
  combs.append(QJsonObject{{QStringLiteral("item"), 0}, {QStringLiteral("closed"), false},
                           {QStringLiteral("straight"), false},
                           {QStringLiteral("tightest"),
                            QJsonObject{{QStringLiteral("point"), xyz(5.0, 0.0, 0.0)}, {QStringLiteral("radius"), 3.0}}},
                           {QStringLiteral("under"), under}, {QStringLiteral("teeth"), teeth},
                           {QStringLiteral("inflections"), inflections}});
  combs.append(QJsonObject{{QStringLiteral("item"), 1}, {QStringLiteral("error"), QStringLiteral("gone")}});
  QJsonArray first;
  first.append(0);
  return {{QStringLiteral("scale"), 1.0},
          {QStringLiteral("teeth"), 3},
          {QStringLiteral("limit"), 4.0},
          {QStringLiteral("combs"), combs},
          {QStringLiteral("smallest"), QJsonObject{{QStringLiteral("radius"), 3.0}, {QStringLiteral("combs"), first}}}};
}

void overlayTests() {
  const QColor comb(10, 120, 200);
  const QColor under(200, 40, 160);
  mitcad::PrintOverlay overlay;
  QJsonObject json = mitcad::curvatureCombOverlayJson(answer(), QStringLiteral("CurvatureComb1"));
  mitcad::addCurvatureCombOverlay(json, {comb, under}, overlay);
  // Three teeth, the envelope and the portion under the limit.
  CHECK(overlay.isoLines.size() == 5);
  CHECK(overlay.isoColors.size() == 5);
  CHECK(overlay.isoColors[0][0] == comb.rgb() && overlay.isoColors[1][0] == under.rgb() &&
        overlay.isoColors[2][0] == comb.rgb());
  CHECK(overlay.isoLines[3].size() == 9 && overlay.isoColors[3][0] == comb.rgb()); // the envelope
  CHECK(overlay.isoColors[4][0] == under.rgb());                                    // the portion
  // The tightest bend marked with its radius, the inflection a ring.
  CHECK(overlay.markers.size() == 2);
  CHECK(overlay.markers[0].label == QStringLiteral("Radius 3.00 mm") && overlay.markers[0].point[0] == 5.0);
  CHECK(overlay.markers[1].label.isEmpty() && overlay.markers[1].point[0] == 3.0);
  CHECK(overlay.title == QStringLiteral("CurvatureComb1") && overlay.surface);
  CHECK(overlay.legend.size() == 2 && overlay.legend[1].first == under &&
        overlay.legend[1].second == QStringLiteral("Radius under 4.00 mm"));
  CHECK(!overlay.isEmpty());
  CHECK(mitcad::printOverlayLog(overlay).contains(QStringLiteral("2 marker(s): Radius 3.00 mm at (5, 0, 0)")));
  // In inches (the design's unit, withDesignUnit).
  mitcad::PrintOverlay inches;
  mitcad::addCurvatureCombOverlay(mitcad::withDesignUnit(json, QStringLiteral("in")), {comb, under}, inches);
  CHECK(inches.markers[0].label.startsWith(QStringLiteral("Radius 0.118")));
  // Another overlay adds nothing.
  mitcad::PrintOverlay other;
  mitcad::addCurvatureCombOverlay(QJsonObject{{QStringLiteral("title"), QStringLiteral("Print1")}}, {comb, under}, other);
  CHECK(other.isEmpty());
}

void runTests() {
  QJsonObject def = mitcad::curvatureCombAnalysisDef(curves(), mitcad::CurvatureCombSettings(), 0.0);
  // One curve combed: no error.
  QJsonObject got;
  CHECK(mitcad::runCurvatureCombAnalysis(
            def, [](const QJsonObject&, bool) { return answer(); }, got)
            .isEmpty());
  CHECK(got == answer());
  // None combed: the first curve's error.
  QJsonArray lost;
  lost.append(QJsonObject{{QStringLiteral("item"), 0}, {QStringLiteral("error"), QStringLiteral("not there")}});
  const QJsonObject gone{{QStringLiteral("combs"), lost}};
  CHECK(mitcad::runCurvatureCombAnalysis(
            def, [&gone](const QJsonObject&, bool) { return gone; }, got) == QStringLiteral("not there"));
}

} // namespace

int curvatureCombAnalysisTests() {
  failures = 0;
  definitionTests();
  overlayTests();
  runTests();
  return failures;
}
MITCAD_UNIT_TEST(curvatureCombAnalysisTests);
