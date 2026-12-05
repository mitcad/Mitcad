// SPDX-License-Identifier: MIT
// Thickness Analysis (mitcad#2639): the analysis' definition with its
// limits from the Plastic Rules or its own, the query it asks, the answer in
// the log's line and the result area's words, the scale's colors, what the
// view draws (the pieces colored by their walls, the thin walls, the walls
// over the maximum, the two markers and the legend) and the hover's pick.
#include "UnitTests.hpp"
#include "commands/PrintAnalysis.hpp"
#include "commands/ThicknessAnalysis.hpp"

#include <array>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <limits>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "thickness_analysis.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

QString name(const QString& uid) { return uid == QStringLiteral("F2.b0") ? QStringLiteral("Body1") : uid; }

// A triangle's 9 numbers at height z.
QJsonArray triangle(double z) { return QJsonArray{0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z}; }

// The model's answer for a 40 x 30 mm plate 2 mm thick with a boss
// (core/model-api's thickness_analysis): limits 2.5 mm from the Plastic
// Rules and 4 mm given; three pieces, walls 2 mm, 40 mm (a side, along the
// plate) and none; one thin piece.
QJsonObject plateAnswer() {
  QJsonArray positions;
  for (const double z : {0.0, 5.0, 9.0}) {
    for (const QJsonValue& number : triangle(z)) {
      positions.append(number);
    }
  }
  QJsonArray thin;
  thin.append(triangle(0.0));
  const QJsonObject mesh{{QStringLiteral("positions"), positions},
                         {QStringLiteral("values"), QJsonArray{2.0, 40.0, QJsonValue()}}};
  const QJsonArray thinnestAt{10.0, 5.0, 2.0};
  const QJsonArray thickestAt{0.0, 15.0, 1.0};
  const QJsonObject body{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                         {QStringLiteral("name"), QStringLiteral("Body1")},
                         {QStringLiteral("thinnest"), 2.0},
                         {QStringLiteral("thinnest_at"), thinnestAt},
                         {QStringLiteral("thickest"), 40.0},
                         {QStringLiteral("thickest_at"), thickestAt},
                         {QStringLiteral("pieces"), 3},
                         {QStringLiteral("mesh"), mesh},
                         {QStringLiteral("thin"), thin}};
  return {{QStringLiteral("minimum"), 2.5},
          {QStringLiteral("minimum_from"), QStringLiteral("rules")},
          {QStringLiteral("maximum"), 4.0},
          {QStringLiteral("maximum_from"), QStringLiteral("given")},
          {QStringLiteral("scale"), QStringLiteral("found")},
          {QStringLiteral("low"), 2.0},
          {QStringLiteral("high"), 40.0},
          {QStringLiteral("thin_area"), 2382.0},
          {QStringLiteral("thin_regions"), 1},
          {QStringLiteral("thick_area"), 298.0},
          {QStringLiteral("thick_regions"), 2},
          {QStringLiteral("thinnest"), 2.0},
          {QStringLiteral("thinnest_at"), thinnestAt},
          {QStringLiteral("thinnest_body"), QStringLiteral("F2.b0")},
          {QStringLiteral("thinnest_body_name"), QStringLiteral("Body1")},
          {QStringLiteral("thickest"), 40.0},
          {QStringLiteral("thickest_at"), thickestAt},
          {QStringLiteral("thickest_body"), QStringLiteral("F2.b0")},
          {QStringLiteral("thickest_body_name"), QStringLiteral("Body1")},
          {QStringLiteral("bodies"), QJsonArray{body}}};
}

mitcad::ThicknessColors testColors() {
  mitcad::ThicknessColors colors;
  colors.scale = {QColor(0, 0, 0), QColor(100, 100, 100), QColor(200, 200, 200)};
  colors.over = QColor(0xe8, 0x74, 0x0c);
  colors.thin = QColor(0xc2, 0x18, 0x8b);
  return colors;
}

void definitionTests() {
  const QJsonArray bodies{QStringLiteral("F2.b0")};
  // With the Plastic Rules: no limits written, the scale from the walls.
  const QJsonObject ruled = mitcad::thicknessAnalysisDef(bodies, true, 1.0, 4.0, false);
  CHECK(ruled.value(QStringLiteral("type")).toString() == QStringLiteral("thickness"));
  CHECK(ruled.value(QStringLiteral("bodies")).toArray() == bodies);
  for (const char* key : {"rules", "minimum", "maximum", "scale"}) {
    CHECK(!ruled.contains(QLatin1String(key)));
  }
  CHECK(mitcad::thicknessRulesOf(ruled));
  CHECK(same(mitcad::thicknessMinimumOf(ruled), 0.0) && same(mitcad::thicknessMaximumOf(ruled), 0.0));
  CHECK(!mitcad::thicknessScaleLimitsOf(ruled));
  // Its own limits, a maximum of 0 none; the scale between the limits.
  const QJsonObject own = mitcad::thicknessAnalysisDef(bodies, false, 1.5, 0.0, true);
  CHECK(!mitcad::thicknessRulesOf(own));
  CHECK(same(mitcad::thicknessMinimumOf(own), 1.5));
  CHECK(!own.contains(QStringLiteral("maximum")));
  CHECK(mitcad::thicknessScaleLimitsOf(own));
  CHECK(same(mitcad::thicknessMaximumOf(mitcad::thicknessAnalysisDef(bodies, false, 1.5, 4.0, false)), 4.0));

  // The query: the definition's fields.
  const QJsonObject query = mitcad::thicknessAnalysisQuery(own);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("thickness_analysis"));
  CHECK(query.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(query.value(QStringLiteral("rules")).toBool(true) == false);
  CHECK(same(query.value(QStringLiteral("minimum")).toDouble(), 1.5));
  CHECK(!query.contains(QStringLiteral("maximum")));
  CHECK(query.value(QStringLiteral("scale")).toString() == QStringLiteral("limits"));
  const QJsonObject ruledQuery = mitcad::thicknessAnalysisQuery(ruled);
  CHECK(ruledQuery.value(QStringLiteral("rules")).toBool(false));
  CHECK(!ruledQuery.contains(QStringLiteral("minimum")));
  CHECK(ruledQuery.value(QStringLiteral("scale")).toString() == QStringLiteral("found"));
}

void answerTests() {
  // Asked as a slow query; the answer kept.
  QStringList asked;
  QJsonObject answer;
  const QJsonObject def = mitcad::thicknessAnalysisDef(QJsonArray{QStringLiteral("F2.b0")}, true, 0.0, 0.0, false);
  QString error = mitcad::runThicknessAnalysis(
      def,
      [&asked](const QJsonObject& request, bool slow) {
        asked << request.value(QStringLiteral("query")).toString() + (slow ? QStringLiteral(" slow") : QString());
        return plateAnswer();
      },
      answer);
  CHECK(error.isEmpty());
  CHECK(asked == QStringList{QStringLiteral("thickness_analysis slow")});
  CHECK(answer == plateAnswer());
  // A gone body: the answer's error in words.
  error = mitcad::runThicknessAnalysis(
      def,
      [](const QJsonObject&, bool) {
        return QJsonObject{{QStringLiteral("error"), QStringLiteral("body F2.b0 does not exist at the timeline marker")}};
      },
      answer);
  CHECK(error.contains(QStringLiteral("does not exist")));

  // The log's line.
  CHECK(mitcad::thicknessAnalysisLog(plateAnswer(), name) ==
        QStringLiteral("thinnest 2.000 mm on Body1, thickest 40.000 mm on Body1, under 2.5 mm: 1 region(s) 2382.0 "
                       "mm^2, over 4 mm: 2 region(s) 298.0 mm^2"));
  QJsonObject unlimited = plateAnswer();
  unlimited.insert(QStringLiteral("maximum"), QJsonValue());
  CHECK(mitcad::thicknessAnalysisLog(unlimited, name).endsWith(QStringLiteral(", no maximum")));
  QJsonObject open = plateAnswer();
  open.insert(QStringLiteral("thinnest"), QJsonValue());
  CHECK(mitcad::thicknessAnalysisLog(open, name) == QStringLiteral("no wall found"));

  // The result area: the walls as links to where they are, the limits after
  // their swatches with where they come from, the scale, the method.
  const mitcad::ThicknessColors colors = testColors();
  const QString text = mitcad::thicknessAnalysisText(plateAnswer(), name, colors);
  CHECK(text.contains(QStringLiteral("Thinnest wall: <b><a href='point:10,5,2'>2.00 mm</a></b> on Body1")));
  CHECK(text.contains(QStringLiteral("Thickest wall: <b><a href='point:0,15,1'>40.00 mm</a></b> on Body1")));
  CHECK(text.contains(QStringLiteral("color:#c2188b")));
  CHECK(text.contains(QStringLiteral("color:#e8740c")));
  CHECK(text.contains(QStringLiteral("Under 2.5 mm (from the Plastic Rules): 2382.0 mm² in 1 region(s)")));
  CHECK(text.contains(QStringLiteral("Over 4 mm: 298.0 mm² in 2 region(s)")));
  CHECK(text.contains(QStringLiteral("The colors run from 2.00 mm to 40.00 mm.")));
  CHECK(text.contains(QStringLiteral("inward normal")));
  CHECK(!text.contains(QStringLiteral("<b>Body1</b>:")));
  CHECK(mitcad::thicknessAnalysisText(unlimited, name, colors).contains(QStringLiteral("No maximum")));
  CHECK(mitcad::thicknessAnalysisText(open, name, colors).contains(QStringLiteral("No wall found")));
}

void colorTests() {
  const std::array<QColor, 3> scale = testColors().scale;
  CHECK(mitcad::thicknessColor(2.0, 2.0, 40.0, scale) == scale[0]);
  CHECK(mitcad::thicknessColor(1.0, 2.0, 40.0, scale) == scale[0]);
  CHECK(mitcad::thicknessColor(21.0, 2.0, 40.0, scale) == scale[1]);
  CHECK(mitcad::thicknessColor(40.0, 2.0, 40.0, scale) == scale[2]);
  CHECK(mitcad::thicknessColor(90.0, 2.0, 40.0, scale) == scale[2]);
  CHECK(mitcad::thicknessColor(11.5, 2.0, 40.0, scale) == QColor(50, 50, 50));
  // Equal ends: all at the thin end.
  CHECK(mitcad::thicknessColor(3.0, 3.0, 3.0, scale) == scale[0]);
  // The view's colors: the scale darkens, the thin walls are Print
  // Analysis', by the background.
  const mitcad::ThicknessColors light = mitcad::thicknessColors(false);
  const mitcad::ThicknessColors dark = mitcad::thicknessColors(true);
  CHECK(light.scale[0].lightnessF() > light.scale[2].lightnessF());
  CHECK(light.scale == dark.scale && light.over == dark.over);
  CHECK(light.thin != dark.thin);
}

void overlayTests() {
  const mitcad::ThicknessColors colors = testColors();
  const QJsonObject json = mitcad::thicknessOverlayJson(plateAnswer(), QStringLiteral("Thickness1"));
  CHECK(json.value(QStringLiteral("title")).toString() == QStringLiteral("Thickness1"));
  const QJsonObject thickness = json.value(QStringLiteral("thickness")).toObject();
  CHECK(thickness.value(QStringLiteral("meshes")).toArray().size() == 1); // one body
  CHECK(same(thickness.value(QStringLiteral("maximum")).toDouble(), 4.0));
  mitcad::PrintOverlay overlay;
  mitcad::addThicknessOverlay(json, colors, overlay);
  CHECK(!overlay.isEmpty());
  CHECK(overlay.surface);
  CHECK(overlay.title == QStringLiteral("Thickness1"));
  // The piece without a wall is left out; the 40 mm one is over the
  // maximum.
  CHECK(overlay.shaded.size() == 18);
  CHECK(overlay.thicknessValues == (std::vector<float>{2.0f, 40.0f}));
  CHECK(overlay.shadedColors.size() == 6);
  if (overlay.shadedColors.size() == 6) {
    CHECK(overlay.shadedColors[0] == colors.scale[0].rgb() && overlay.shadedColors[2] == colors.scale[0].rgb());
    CHECK(overlay.shadedColors[3] == colors.over.rgb() && overlay.shadedColors[5] == colors.over.rgb());
  }
  CHECK(overlay.thin.size() == 9);
  CHECK(overlay.thinColor == colors.thin);
  CHECK(overlay.thinnest.has_value() && overlay.thinnestLabel == QStringLiteral("Thinnest 2.00 mm"));
  CHECK(overlay.thickest.has_value() && overlay.thickestLabel == QStringLiteral("Thickest 40.00 mm"));
  if (overlay.thickest) {
    CHECK(same((*overlay.thickest)[1], 15.0));
  }
  CHECK(overlay.thickColor == colors.scale[2]);
  CHECK(overlay.legend.size() == 5);
  if (overlay.legend.size() == 5) {
    CHECK(overlay.legend[0].first == colors.thin && overlay.legend[0].second == QStringLiteral("Under 2.5 mm"));
    CHECK(overlay.legend[1].first == colors.scale[0] && overlay.legend[1].second == QStringLiteral("2.00 mm"));
    CHECK(overlay.legend[2].second == QStringLiteral("21.00 mm"));
    CHECK(overlay.legend[3].first == colors.scale[2] && overlay.legend[3].second == QStringLiteral("40.00 mm"));
    CHECK(overlay.legend[4].first == colors.over && overlay.legend[4].second == QStringLiteral("Over 4 mm"));
  }
  const QString log = mitcad::printOverlayLog(overlay);
  CHECK(log.contains(QStringLiteral(", 1 thin triangle(s) #c2188b (0.5 mm^2), marker Thinnest 2.00 mm at (10, 5, 2), "
                                    "marker Thickest 40.00 mm at (0, 15, 1), thickness 2 piece(s); legend "
                                    "Thickness1: #c2188b Under 2.5 mm | #000000 2.00 mm")));
  CHECK(log.endsWith(QStringLiteral("#e8740c Over 4 mm")));

  // Without a maximum nothing is over it and the legend has no entry for
  // it; another analysis' overlay adds nothing.
  QJsonObject unlimited = plateAnswer();
  unlimited.insert(QStringLiteral("maximum"), QJsonValue());
  mitcad::PrintOverlay plain;
  mitcad::addThicknessOverlay(mitcad::thicknessOverlayJson(unlimited, QStringLiteral("T")), colors, plain);
  CHECK(plain.legend.size() == 4);
  CHECK(plain.shadedColors.size() == 6 && plain.shadedColors[3] == colors.scale[2].rgb());
  mitcad::PrintOverlay other;
  mitcad::addThicknessOverlay(QJsonObject{{QStringLiteral("title"), QStringLiteral("Print1")}}, colors, other);
  CHECK(other.isEmpty());
}

void hoverTests() {
  // Two pieces over each other at z 0 and z 5, walls 2 and 5 mm.
  std::vector<float> pieces;
  for (const float z : {0.0f, 5.0f}) {
    for (const float v : {0.0f, 0.0f, z, 1.0f, 0.0f, z, 0.0f, 1.0f, z}) {
      pieces.push_back(v);
    }
  }
  const std::vector<float> walls{2.0f, 5.0f};
  const std::optional<double> above = mitcad::thicknessAt(pieces, walls, {0.2, 0.2, 10.0}, {0.0, 0.0, -1.0});
  CHECK(above.has_value() && same(*above, 5.0));
  const std::optional<double> below = mitcad::thicknessAt(pieces, walls, {0.2, 0.2, -10.0}, {0.0, 0.0, 1.0});
  CHECK(below.has_value() && same(*below, 2.0));
  CHECK(!mitcad::thicknessAt(pieces, walls, {5.0, 5.0, 10.0}, {0.0, 0.0, -1.0}));
  // A piece without a wall is passed through.
  const std::vector<float> unknown{std::numeric_limits<float>::quiet_NaN(), 5.0f};
  const std::optional<double> through = mitcad::thicknessAt(pieces, unknown, {0.2, 0.2, -10.0}, {0.0, 0.0, 1.0});
  CHECK(through.has_value() && same(*through, 5.0));
}

// In an inch design (mitcad#3449, GitHub mitcad/Mitcad#1136): the walls,
// limits, areas and scale of the result area and the view's markers and
// legend in inches; a mm design (its unit "mm" or none) as before, the log
// always in mm.
void designUnitTests() {
  const mitcad::ThicknessColors colors = testColors();
  const QString text = mitcad::thicknessAnalysisText(plateAnswer(), name, colors, QStringLiteral("in"));
  CHECK(text.contains(QStringLiteral("Thinnest wall: <b><a href='point:10,5,2'>0.0787 in</a></b> on Body1")));
  CHECK(text.contains(QStringLiteral("Thickest wall: <b><a href='point:0,15,1'>1.5748 in</a></b> on Body1")));
  CHECK(text.contains(QStringLiteral("Under 0.0984 in (from the Plastic Rules): 3.692107 in² in 1 region(s)")));
  CHECK(text.contains(QStringLiteral("Over 0.1575 in: 0.461901 in² in 2 region(s)")));
  CHECK(text.contains(QStringLiteral("The colors run from 0.0787 in to 1.5748 in.")));
  CHECK(!text.contains(QStringLiteral(" mm")));
  for (const QString& unit : {QStringLiteral("mm"), QString()}) {
    const QString millimetres = mitcad::thicknessAnalysisText(plateAnswer(), name, colors, unit);
    CHECK(millimetres.contains(QStringLiteral("Under 2.5 mm (from the Plastic Rules): 2382.0 mm² in 1 region(s)")));
    CHECK(millimetres.contains(QStringLiteral("The colors run from 2.00 mm to 40.00 mm.")));
  }
  CHECK(mitcad::thicknessAnalysisLog(plateAnswer(), name).startsWith(QStringLiteral("thinnest 2.000 mm")));

  // The view: the window adds the design's unit to the overlay it shows
  // (withDesignUnit).
  const QJsonObject json = mitcad::thicknessOverlayJson(plateAnswer(), QStringLiteral("Thickness1"));
  mitcad::PrintOverlay overlay;
  mitcad::addThicknessOverlay(mitcad::withDesignUnit(json, QStringLiteral("in")), colors, overlay);
  CHECK(overlay.unit == QStringLiteral("in"));
  CHECK(overlay.thinnestLabel == QStringLiteral("Thinnest 0.0787 in"));
  CHECK(overlay.thickestLabel == QStringLiteral("Thickest 1.5748 in"));
  CHECK(overlay.legend.size() == 5);
  if (overlay.legend.size() == 5) {
    CHECK(overlay.legend[0].second == QStringLiteral("Under 0.0984 in"));
    CHECK(overlay.legend[1].second == QStringLiteral("0.0787 in"));
    CHECK(overlay.legend[2].second == QStringLiteral("0.8268 in"));
    CHECK(overlay.legend[3].second == QStringLiteral("1.5748 in"));
    CHECK(overlay.legend[4].second == QStringLiteral("Over 0.1575 in"));
  }
  mitcad::PrintOverlay millimetres;
  mitcad::addThicknessOverlay(mitcad::withDesignUnit(json, QStringLiteral("mm")), colors, millimetres);
  CHECK(millimetres.unit.isEmpty());
  CHECK(millimetres.thinnestLabel == QStringLiteral("Thinnest 2.00 mm"));
  CHECK(millimetres.legend.size() == 5 && millimetres.legend[2].second == QStringLiteral("21.00 mm"));
}

} // namespace

int thicknessAnalysisTests() {
  failures = 0;
  definitionTests();
  answerTests();
  colorTests();
  overlayTests();
  hoverTests();
  designUnitTests();
  return failures;
}

MITCAD_UNIT_TEST(thicknessAnalysisTests);
