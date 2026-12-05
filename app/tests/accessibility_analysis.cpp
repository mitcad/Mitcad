// SPDX-License-Identifier: MIT
// Accessibility Analysis (mitcad#2638): the analysis' definition for each
// method, the query it asks, the answer in the log's line, the result
// area's words, the result's rows (the classes with their swatches, the
// faces they paint and the box a click shows; the faces not reached per
// body), and the three classes the view draws with their legend.
#include "UnitTests.hpp"
#include "commands/AccessibilityAnalysis.hpp"
#include "commands/PrintAnalysis.hpp"

#include <array>
#include <cmath>
#include <cstdio>
#include <optional>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "accessibility_analysis.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

QString name(const QString& uid) { return uid == QStringLiteral("F2.b0") ? QStringLiteral("Body1") : uid; }

// A triangle at height z.
QJsonArray triangle(double z) { return QJsonArray{0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z}; }

// `count` such triangles (appended: see draft_analysis.cpp on MSVC and
// braced lists of one QJsonArray).
QJsonArray triangles(int count, double z) {
  QJsonArray list;
  for (int i = 0; i < count; ++i) {
    list.append(triangle(z));
  }
  return list;
}

QJsonArray xyz(double x, double y, double z) { return QJsonArray{x, y, z}; }

// A face of the answer.
QJsonObject face(const QString& face, int index, const QString& kind, double area, double share, double z) {
  return {{QStringLiteral("face"), face},
          {QStringLiteral("index"), index},
          {QStringLiteral("class"), kind},
          {QStringLiteral("area"), area},
          {QStringLiteral("reached_share"), share},
          {QStringLiteral("min"), xyz(0.0, 0.0, z)},
          {QStringLiteral("max"), xyz(20.0, 20.0, z)}};
}

// The model's answer for a 20 mm cube reached from +Z with a 2 mm tool
// (core/model-api's accessibility_analysis): the top accessible, one side
// partly, the bottom not.
QJsonObject cubeAnswer() {
  QJsonArray faces;
  faces.append(face(QStringLiteral("F2:start"), 0, QStringLiteral("inaccessible"), 400.0, 0.0, 0.0));
  faces.append(face(QStringLiteral("F2:end"), 1, QStringLiteral("accessible"), 400.0, 1.0, 20.0));
  faces.append(face(QStringLiteral("F2:side"), 2, QStringLiteral("partial"), 400.0, 0.25, 10.0));
  const QJsonObject body{
      {QStringLiteral("body"), QStringLiteral("F2.b0")},
      {QStringLiteral("name"), QStringLiteral("Body1")},
      {QStringLiteral("area"), 1200.0},
      {QStringLiteral("accessible_area"), 400.0},
      {QStringLiteral("partial_area"), 400.0},
      {QStringLiteral("inaccessible_area"), 400.0},
      {QStringLiteral("accessible_share"), 1.0 / 3.0},
      {QStringLiteral("partial_share"), 1.0 / 3.0},
      {QStringLiteral("inaccessible_share"), 1.0 / 3.0},
      {QStringLiteral("reached_area"), 500.0},
      {QStringLiteral("reached_share"), 500.0 / 1200.0},
      {QStringLiteral("faces"), faces},
      {QStringLiteral("triangles"),
       QJsonObject{{QStringLiteral("accessible"), triangles(2, 20.0)},
                   {QStringLiteral("partial"), triangles(1, 10.0)},
                   {QStringLiteral("inaccessible"), triangles(3, 0.0)}}}};
  return {{QStringLiteral("direction"), xyz(0.0, 0.0, 1.0)},
          {QStringLiteral("method"), QStringLiteral("direction")},
          {QStringLiteral("tool_radius"), 2.0},
          {QStringLiteral("obstacles"), 1},
          {QStringLiteral("bodies"), QJsonArray{body}},
          {QStringLiteral("area"), 1200.0},
          {QStringLiteral("accessible_area"), 400.0},
          {QStringLiteral("partial_area"), 400.0},
          {QStringLiteral("inaccessible_area"), 400.0},
          {QStringLiteral("accessible_share"), 1.0 / 3.0},
          {QStringLiteral("partial_share"), 1.0 / 3.0},
          {QStringLiteral("inaccessible_share"), 1.0 / 3.0},
          {QStringLiteral("reached_area"), 500.0},
          {QStringLiteral("reached_share"), 500.0 / 1200.0}};
}

void definitionTests() {
  const QJsonArray bodies{QStringLiteral("F2.b0")};
  // The direction method with the defaults: only the type and the bodies.
  QJsonObject def = mitcad::accessibilityAnalysisDef(bodies, false, QJsonValue(), QString(), false, 0.0, std::nullopt);
  CHECK(def.value(QStringLiteral("type")).toString() == QStringLiteral("accessibility"));
  CHECK(def.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(def.size() == 2);
  CHECK(!mitcad::accessibilityPlaneMethod(def));
  CHECK(same(mitcad::accessibilityToolRadiusOf(def), 0.0));
  QJsonObject query = mitcad::accessibilityAnalysisQuery(def);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("accessibility_analysis"));
  CHECK(query.size() == 2);

  // A direction picked in an occurrence, flipped, a tool radius and
  // obstacles chosen.
  const QJsonObject edge{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("edge"), QStringLiteral("E1")}};
  const QJsonArray obstacles{QJsonObject{{QStringLiteral("body"), QStringLiteral("F4.b0")}}};
  def = mitcad::accessibilityAnalysisDef(bodies, false, edge, QStringLiteral("O1"), true, 2.5, obstacles);
  CHECK(def.value(QStringLiteral("direction")).toObject() == edge);
  CHECK(def.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1"));
  CHECK(def.value(QStringLiteral("flip")).toBool());
  CHECK(same(def.value(QStringLiteral("tool_radius")).toDouble(), 2.5));
  CHECK(def.value(QStringLiteral("obstacles")).toArray() == obstacles);
  CHECK(!def.contains(QStringLiteral("method")) && !def.contains(QStringLiteral("plane")));
  query = mitcad::accessibilityAnalysisQuery(def);
  CHECK(query.value(QStringLiteral("direction")).toObject() == edge);
  CHECK(query.value(QStringLiteral("flip")).toBool());
  CHECK(same(query.value(QStringLiteral("tool_radius")).toDouble(), 2.5));
  CHECK(query.value(QStringLiteral("obstacles")).toArray() == obstacles);
  // An empty selection of obstacles is kept: only the analysed bodies.
  def = mitcad::accessibilityAnalysisDef(bodies, false, QJsonValue(), QString(), false, 0.0, QJsonArray());
  CHECK(def.value(QStringLiteral("obstacles")).isArray());
  CHECK(mitcad::accessibilityAnalysisQuery(def).value(QStringLiteral("obstacles")).isArray());

  // The plane method: its plane, no flip.
  def = mitcad::accessibilityAnalysisDef(bodies, true, QStringLiteral("xy"), QString(), true, 0.0, std::nullopt);
  CHECK(def.value(QStringLiteral("method")).toString() == QStringLiteral("plane"));
  CHECK(def.value(QStringLiteral("plane")).toString() == QStringLiteral("xy"));
  CHECK(!def.contains(QStringLiteral("flip")) && !def.contains(QStringLiteral("direction")));
  CHECK(mitcad::accessibilityPlaneMethod(def));
  query = mitcad::accessibilityAnalysisQuery(def);
  CHECK(query.value(QStringLiteral("method")).toString() == QStringLiteral("plane"));
  CHECK(query.value(QStringLiteral("plane")).toString() == QStringLiteral("xy"));
  // A radius out of range is none.
  CHECK(same(mitcad::accessibilityToolRadiusOf(QJsonObject{{QStringLiteral("tool_radius"), -1.0}}), 0.0));
}

void answerTests() {
  const QJsonObject answer = cubeAnswer();
  CHECK(mitcad::accessibilityAnalysisLog(answer, name) ==
        QStringLiteral("direction (0, 0, 1), tool radius 2 mm, 1 obstacle(s): Body1 accessible 400.0 mm^2 "
                       "(33.3 %), partly 400.0 mm^2 (33.3 %), not 400.0 mm^2 (33.3 %)"));
  QJsonObject plane = answer;
  plane.remove(QStringLiteral("direction"));
  plane.insert(QStringLiteral("plane"),
               QJsonObject{{QStringLiteral("origin"), xyz(0.0, 0.0, 15.0)}, {QStringLiteral("normal"), xyz(0.0, 0.0, 1.0)}});
  CHECK(mitcad::accessibilityAnalysisLog(plane, name)
            .startsWith(QStringLiteral("plane (0, 0, 15) normal (0, 0, 1), tool radius 2 mm")));

  const mitcad::AccessColors colors = {QColor(0x2b, 0x8c, 0xbe), QColor(0x7b, 0x5c, 0xc4), QColor(0xc2, 0x18, 0x5b)};
  const QString text = mitcad::accessibilityAnalysisText(answer, name, colors);
  CHECK(text.contains(QStringLiteral("Reached from the direction (0, 0, 1), by a tool of radius 2 mm.")));
  CHECK(text.contains(QStringLiteral("<b>Body1</b>")));
  CHECK(text.contains(QStringLiteral("color:#2b8cbe'>&#9632;</span> Accessible: 400.0 mm² (33.3 %)")));
  CHECK(text.contains(QStringLiteral("color:#7b5cc4'>&#9632;</span> Partly accessible: 400.0 mm² (33.3 %)")));
  CHECK(text.contains(QStringLiteral("color:#c2185b'>&#9632;</span> Not accessible: 400.0 mm² (33.3 %)")));
  CHECK(!text.contains(QStringLiteral("Total")));

  mitcad::Inspection result;
  mitcad::accessibilityRows(answer, name, colors, result);
  CHECK(result.values.size() == 3);
  if (result.values.size() == 3) {
    const mitcad::Inspection::Value& accessible = result.values[0];
    CHECK(accessible.name == QStringLiteral("Accessible"));
    CHECK(accessible.value == QStringLiteral("400.0 mm² (33.3 %)"));
    CHECK(accessible.swatch == colors[0] && accessible.main);
    CHECK(accessible.places.size() == 1);
    CHECK(accessible.places.at(0).toObject().value(QStringLiteral("name")).toString() == QStringLiteral("F2:end"));
    CHECK(accessible.places.at(0).toObject().value(QStringLiteral("kind")).toString() == QStringLiteral("face"));
    CHECK(accessible.places.at(0).toObject().value(QStringLiteral("body")).toString() == QStringLiteral("F2.b0"));
    // The box around its faces, a tenth of its size and 1 mm larger.
    CHECK(accessible.link == QStringLiteral("box:-3,-3,17,23,23,23"));
    CHECK(result.values[1].name == QStringLiteral("Partly accessible") && result.values[1].swatch == colors[1]);
    CHECK(result.values[2].name == QStringLiteral("Not accessible") && result.values[2].swatch == colors[2]);
    CHECK(result.values[2].places.size() == 1);
  }
  // The faces not reached, the partly reached one with its share.
  CHECK(result.groups.size() == 1);
  if (result.groups.size() == 1) {
    const mitcad::Inspection::Group& group = result.groups[0];
    CHECK(group.title == QStringLiteral("Body1: faces not reached"));
    CHECK(group.values.size() == 2);
    if (group.values.size() == 2) {
      CHECK(group.values[0].name == QStringLiteral("Face 1"));
      CHECK(group.values[0].value == QStringLiteral("not accessible"));
      CHECK(group.values[0].swatch == colors[2]);
      CHECK(group.values[1].name == QStringLiteral("Face 3"));
      CHECK(group.values[1].value == QStringLiteral("partly, 25 % reached"));
      CHECK(group.values[1].swatch == colors[1]);
      CHECK(group.values[1].places.size() == 1);
      CHECK(group.values[1].link.startsWith(QStringLiteral("box:")));
    }
  }

  // Two bodies: a total.
  QJsonObject two = answer;
  QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  QJsonObject other = bodies.at(0).toObject();
  other.insert(QStringLiteral("body"), QStringLiteral("F4.b0"));
  other.insert(QStringLiteral("name"), QStringLiteral("Body2"));
  bodies.append(other);
  two.insert(QStringLiteral("bodies"), bodies);
  CHECK(mitcad::accessibilityAnalysisText(two, name, colors).contains(QStringLiteral("<b>Total</b>")));
  CHECK(mitcad::accessibilityAnalysisLog(two, name).contains(QStringLiteral("; Body2 accessible ")));
  CHECK(mitcad::accessibilityAnalysisLog(two, name).contains(QStringLiteral("; total accessible ")));
  mitcad::Inspection both;
  mitcad::accessibilityRows(two, name, colors, both);
  CHECK(both.groups.size() == 2);
  CHECK(both.values.size() == 3 && both.values[0].places.size() == 2);
}

void overlayTests() {
  const QJsonObject json = mitcad::accessibilityOverlayJson(cubeAnswer(), QStringLiteral("Accessibility1"));
  CHECK(json.value(QStringLiteral("title")).toString() == QStringLiteral("Accessibility1"));
  const QJsonObject classes = json.value(QStringLiteral("accessibility")).toObject();
  CHECK(classes.value(QStringLiteral("accessible")).toArray().size() == 1); // one body
  const QColor overhang(0x7e, 0x3f, 0xd0);
  const QColor thin(0xc2, 0x18, 0x8b);
  const QColor gap(0x00, 0x89, 0x7b);
  // The window's draft colors: towards the pull, under, against.
  const std::array<QColor, 3> draft = {QColor(0x2b, 0x8c, 0xbe), QColor(0xc2, 0x18, 0x5b), QColor(0x7b, 0x5c, 0xc4)};
  const mitcad::PrintOverlay overlay = mitcad::printOverlayOf(json, overhang, thin, gap, draft);
  CHECK(!overlay.isEmpty());
  CHECK(overlay.accessibility);
  // Accessible in the first place, not accessible in the second, partly in
  // the third.
  CHECK(overlay.draft[0].size() == 18 && overlay.draft[1].size() == 27 && overlay.draft[2].size() == 9);
  CHECK(same(overlay.draft[0][2], 20.0) && same(overlay.draft[1][2], 0.0) && same(overlay.draft[2][2], 10.0));
  CHECK(overlay.legend.size() == 3);
  if (overlay.legend.size() == 3) {
    CHECK(overlay.legend[0].first == draft[0] && overlay.legend[0].second == QStringLiteral("Accessible"));
    CHECK(overlay.legend[1].first == draft[2] && overlay.legend[1].second == QStringLiteral("Partly accessible"));
    CHECK(overlay.legend[2].first == draft[1] && overlay.legend[2].second == QStringLiteral("Not accessible"));
  }
  CHECK(mitcad::printOverlayLog(overlay) ==
        QStringLiteral("Print overlay: 0 overhang triangle(s) #7e3fd0, 0 thin triangle(s) #c2188b (0.0 mm^2), "
                       "no marker, accessibility 2 accessible #2b8cbe, 1 partly #7b5cc4, 3 not #c2185b; legend "
                       "Accessibility1: #2b8cbe Accessible | #7b5cc4 Partly accessible | #c2185b Not accessible"));
  // A Draft Analysis' overlay is not an accessibility one.
  CHECK(!mitcad::printOverlayOf(QJsonObject{{QStringLiteral("draft"), QJsonObject{{QStringLiteral("angle"), 1.0}}}},
                                overhang, thin, gap, draft)
             .accessibility);
}

// In an inch design (mitcad#3449): the tool's radius, the plane's point,
// the classes' areas and the face rows' areas in inches; a mm design (its
// unit "mm") as before, the log always in mm.
void designUnitTests() {
  const QString inch = QStringLiteral("in");
  const mitcad::AccessColors colors = {QColor(0x2b, 0x8c, 0xbe), QColor(0x7b, 0x5c, 0xc4), QColor(0xc2, 0x18, 0x5b)};
  const QJsonObject answer = cubeAnswer();
  const QString text = mitcad::accessibilityAnalysisText(answer, name, colors, inch);
  CHECK(text.contains(QStringLiteral("Reached from the direction (0, 0, 1), by a tool of radius 0.0787 in.")));
  CHECK(text.contains(QStringLiteral("Accessible: 0.620001 in² (33.3 %)")));
  CHECK(!text.contains(QStringLiteral("mm")));
  QJsonObject plane = answer;
  plane.remove(QStringLiteral("direction"));
  plane.insert(QStringLiteral("plane"),
               QJsonObject{{QStringLiteral("origin"), xyz(0.0, 0.0, 15.0)}, {QStringLiteral("normal"), xyz(0.0, 0.0, 1.0)}});
  CHECK(mitcad::accessibilityAnalysisText(plane, name, colors, inch)
            .contains(QStringLiteral("Reached from the plane through (0, 0, 0.5906), square to it")));
  CHECK(mitcad::accessibilityAnalysisText(plane, name, colors, QStringLiteral("mm"))
            .contains(QStringLiteral("Reached from the plane through (0, 0, 15), square to it, by a tool of radius 2 "
                                     "mm.")));
  mitcad::Inspection result;
  mitcad::accessibilityRows(answer, name, colors, result, inch);
  CHECK(result.values.size() == 3 && result.values[0].value == QStringLiteral("0.620001 in² (33.3 %)"));
  CHECK(result.groups.size() == 1 && result.groups[0].values.size() == 2 &&
        result.groups[0].values[0].tip == QStringLiteral("0.620001 in²; click to show the face"));
  mitcad::Inspection millimetres;
  mitcad::accessibilityRows(answer, name, colors, millimetres, QStringLiteral("mm"));
  CHECK(millimetres.values.size() == 3 && millimetres.values[0].value == QStringLiteral("400.0 mm² (33.3 %)"));
  CHECK(millimetres.groups.size() == 1 && millimetres.groups[0].values.size() == 2 &&
        millimetres.groups[0].values[0].tip == QStringLiteral("400.0 mm²; click to show the face"));
  CHECK(mitcad::accessibilityAnalysisLog(answer, name).contains(QStringLiteral("tool radius 2 mm")));
}

} // namespace

int accessibilityAnalysisTests() {
  failures = 0;
  definitionTests();
  answerTests();
  overlayTests();
  designUnitTests();
  return failures;
}
MITCAD_UNIT_TEST(accessibilityAnalysisTests);
