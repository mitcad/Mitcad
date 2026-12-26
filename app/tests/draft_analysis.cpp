// SPDX-License-Identifier: MIT
// Draft Analysis (mitcad#2166): the analysis' definition and its default
// angle, the query it asks, the answer in the log's line and the result
// area's words with the legend's swatches, the three classes the view
// draws with their legend, the refinement (mitcad#6673) and the classes'
// shading.
#include "UnitTests.hpp"
#include "commands/DraftAnalysis.hpp"
#include "commands/PrintAnalysis.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "draft_analysis.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

QString name(const QString& uid) { return uid == QStringLiteral("F2.b0") ? QStringLiteral("Body1") : uid; }

// A triangle at height z.
QJsonArray triangle(double z) { return QJsonArray{0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z}; }

// `count` such triangles. Appended, not braced: MSVC reads a braced list
// whose one element is a QJsonArray as a copy of that array, so
// QJsonArray{triangle(5.0)} was the triangle's nine numbers, not one
// triangle.
QJsonArray triangles(int count, double z) {
  QJsonArray list;
  for (int i = 0; i < count; ++i) {
    list.append(triangle(z));
  }
  return list;
}

// The model's answer for a 20 mm cube pulled along +Z (core/model-api's
// draft_analysis): the top along, the sides under, the bottom against.
QJsonObject cubeAnswer() {
  const QJsonObject body{
      {QStringLiteral("body"), QStringLiteral("F2.b0")},
      {QStringLiteral("name"), QStringLiteral("Body1")},
      {QStringLiteral("area"), 2400.0},
      {QStringLiteral("positive_area"), 400.0},
      {QStringLiteral("under_area"), 1600.0},
      {QStringLiteral("negative_area"), 400.0},
      {QStringLiteral("positive_share"), 1.0 / 6.0},
      {QStringLiteral("under_share"), 2.0 / 3.0},
      {QStringLiteral("negative_share"), 1.0 / 6.0},
      {QStringLiteral("triangles"),
       QJsonObject{{QStringLiteral("positive"), triangles(2, 20.0)},
                   {QStringLiteral("under"), triangles(1, 5.0)},
                   {QStringLiteral("negative"), triangles(3, 0.0)}}}};
  return {{QStringLiteral("pull"), QJsonArray{0.0, 0.0, 1.0}},
          {QStringLiteral("angle"), 1.0},
          {QStringLiteral("bodies"), QJsonArray{body}},
          {QStringLiteral("area"), 2400.0},
          {QStringLiteral("positive_area"), 400.0},
          {QStringLiteral("under_area"), 1600.0},
          {QStringLiteral("negative_area"), 400.0},
          {QStringLiteral("positive_share"), 1.0 / 6.0},
          {QStringLiteral("under_share"), 2.0 / 3.0},
          {QStringLiteral("negative_share"), 1.0 / 6.0}};
}

void definitionTests() {
  const QJsonArray bodies{QStringLiteral("F2.b0")};
  // Without a pull reference: null, the design's +Z; no occurrence.
  const QJsonObject plain = mitcad::draftAnalysisDef(bodies, QJsonValue(), QStringLiteral("O1"), false, 1.0);
  CHECK(plain.value(QStringLiteral("type")).toString() == QStringLiteral("draft"));
  CHECK(plain.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(plain.value(QStringLiteral("pull")).isNull());
  CHECK(!plain.contains(QStringLiteral("occurrence")));
  CHECK(plain.value(QStringLiteral("flip")) == QJsonValue(false));
  CHECK(same(plain.value(QStringLiteral("angle")).toDouble(), 1.0));
  // A face in an occurrence, flipped.
  const QJsonObject face{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("face"), QStringLiteral("F2:end_a")}};
  const QJsonObject picked = mitcad::draftAnalysisDef(bodies, face, QStringLiteral("O1/O3"), true, 2.5);
  CHECK(picked.value(QStringLiteral("pull")).toObject() == face);
  CHECK(picked.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1/O3"));
  CHECK(picked.value(QStringLiteral("flip")).toBool());
  // The root's occurrence is left out.
  CHECK(!mitcad::draftAnalysisDef(bodies, QStringLiteral("xy"), QString(), false, 1.0)
             .contains(QStringLiteral("occurrence")));

  // The angle: the definition's when in range, else the default.
  CHECK(same(mitcad::draftAngleOf(picked), 2.5));
  CHECK(same(mitcad::draftAngleOf(QJsonObject()), mitcad::kDefaultDraftAngle));
  CHECK(same(mitcad::draftAngleOf(QJsonObject{{QStringLiteral("angle"), 90.0}}), mitcad::kDefaultDraftAngle));
  CHECK(same(mitcad::draftAngleOf(QJsonObject{{QStringLiteral("angle"), 0.0}}), 0.0));

  // The query: the definition's fields.
  const QJsonObject query = mitcad::draftAnalysisQuery(picked);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("draft_analysis"));
  CHECK(query.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(query.value(QStringLiteral("pull")).toObject() == face);
  CHECK(query.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1/O3"));
  CHECK(query.value(QStringLiteral("flip")).toBool());
  CHECK(same(query.value(QStringLiteral("angle")).toDouble(), 2.5));
  const QJsonObject plainQuery = mitcad::draftAnalysisQuery(plain);
  CHECK(!plainQuery.contains(QStringLiteral("pull")) && !plainQuery.contains(QStringLiteral("occurrence")));
}

void answerTests() {
  // Asked as a slow query; the answer kept.
  QStringList asked;
  QJsonObject answer;
  const QJsonObject def = mitcad::draftAnalysisDef(QJsonArray{QStringLiteral("F2.b0")}, QJsonValue(), QString(),
                                                   false, 1.0);
  QString error = mitcad::runDraftAnalysis(
      def,
      [&asked](const QJsonObject& request, bool slow) {
        asked << request.value(QStringLiteral("query")).toString() + (slow ? QStringLiteral(" slow") : QString());
        return cubeAnswer();
      },
      answer);
  CHECK(error.isEmpty());
  CHECK(asked == QStringList{QStringLiteral("draft_analysis slow")});
  CHECK(answer == cubeAnswer());
  // A gone body: the answer's error in words.
  error = mitcad::runDraftAnalysis(
      def,
      [](const QJsonObject&, bool) {
        return QJsonObject{{QStringLiteral("error"), QStringLiteral("body F2.b0 does not exist at the timeline marker")}};
      },
      answer);
  CHECK(error.contains(QStringLiteral("does not exist")));

  // The log's line.
  CHECK(mitcad::draftAnalysisLog(cubeAnswer(), name) ==
        QStringLiteral("pull (0, 0, 1), angle 1: Body1 along 400.0 mm^2 (16.7 %), under 1600.0 mm^2 (66.7 %), "
                       "against 400.0 mm^2 (16.7 %)"));
  // Two bodies: each, then the total.
  QJsonObject two = cubeAnswer();
  QJsonArray bodies = two.value(QStringLiteral("bodies")).toArray();
  QJsonObject second = bodies.at(0).toObject();
  second.insert(QStringLiteral("body"), QStringLiteral("F4.b0"));
  second.remove(QStringLiteral("name"));
  bodies.append(second);
  two.insert(QStringLiteral("bodies"), bodies);
  for (const char* key : {"area", "positive_area", "under_area", "negative_area"}) {
    two.insert(QLatin1String(key), 2.0 * two.value(QLatin1String(key)).toDouble());
  }
  const QString log = mitcad::draftAnalysisLog(two, name);
  CHECK(log.contains(QStringLiteral("; F4.b0 along 400.0 mm^2 (16.7 %)")));
  CHECK(log.endsWith(QStringLiteral("; total along 800.0 mm^2 (16.7 %), under 3200.0 mm^2 (66.7 %), "
                                    "against 800.0 mm^2 (16.7 %)")));

  // The result area: the pull, each class after its swatch, the undercut
  // note; a total only for several bodies.
  const std::array<QColor, 3> colors = {QColor(0x11, 0x22, 0x33), QColor(0x44, 0x55, 0x66), QColor(0x77, 0x88, 0x99)};
  const QString text = mitcad::draftAnalysisText(cubeAnswer(), name, colors);
  CHECK(text.contains(QStringLiteral("Pulled along (0, 0, 1)")));
  CHECK(text.contains(QStringLiteral("<b>Body1</b>")));
  CHECK(text.contains(QStringLiteral("color:#112233")) && text.contains(QStringLiteral("color:#445566")) &&
        text.contains(QStringLiteral("color:#778899")));
  CHECK(text.contains(QStringLiteral("Draft 1° or more along the pull: 400.0 mm² (16.7 %)")));
  CHECK(text.contains(QStringLiteral("Needs more draft, under 1°: 1600.0 mm² (66.7 %)")));
  CHECK(text.contains(QStringLiteral("Draft 1° or more against the pull: 400.0 mm² (16.7 %)")));
  CHECK(text.contains(QStringLiteral("undercuts")));
  CHECK(!text.contains(QStringLiteral("Total")));
  CHECK(mitcad::draftAnalysisText(two, name, colors).contains(QStringLiteral("<b>Total</b>")));
}

void overlayTests() {
  const QJsonObject def = mitcad::draftAnalysisDef(QJsonArray{QStringLiteral("F2.b0")}, QJsonValue(), QString(),
                                                   false, 1.0);
  const QJsonObject json = mitcad::draftOverlayJson(def, cubeAnswer(), QStringLiteral("Draft1"));
  CHECK(json.value(QStringLiteral("title")).toString() == QStringLiteral("Draft1"));
  const QJsonObject draft = json.value(QStringLiteral("draft")).toObject();
  CHECK(same(draft.value(QStringLiteral("angle")).toDouble(), 1.0));
  CHECK(draft.value(QStringLiteral("positive")).toArray().size() == 1); // one body
  const QColor overhang(0x7e, 0x3f, 0xd0);
  const QColor thin(0xc2, 0x18, 0x8b);
  const QColor gap(0x00, 0x89, 0x7b);
  const std::array<QColor, 3> colors = {QColor(0x2b, 0x8c, 0xbe), QColor(0xc2, 0x18, 0x5b), QColor(0x7b, 0x5c, 0xc4)};
  const mitcad::PrintOverlay overlay = mitcad::printOverlayOf(json, overhang, thin, gap, colors);
  CHECK(!overlay.isEmpty());
  CHECK(overlay.overhangs.empty() && overlay.thin.empty() && overlay.gaps.empty() && !overlay.thinnest);
  CHECK(overlay.draft[0].size() == 18 && overlay.draft[1].size() == 9 && overlay.draft[2].size() == 27);
  CHECK(same(overlay.draft[0][2], 20.0) && same(overlay.draft[2][2], 0.0));
  CHECK(overlay.draftColors == colors);
  CHECK(overlay.legend.size() == 3);
  CHECK(overlay.legend[0].first == colors[0] &&
        overlay.legend[0].second == QStringLiteral("Draft 1° or more along the pull"));
  CHECK(overlay.legend[1].first == colors[1] && overlay.legend[1].second == QStringLiteral("Needs more draft, under 1°"));
  CHECK(overlay.legend[2].first == colors[2] &&
        overlay.legend[2].second == QStringLiteral("Draft 1° or more against the pull"));
  CHECK(mitcad::printOverlayLog(overlay) ==
        QStringLiteral("Print overlay: 0 overhang triangle(s) #7e3fd0, 0 thin triangle(s) #c2188b (0.0 mm^2), "
                       "no marker, draft 2 along #2b8cbe, 1 under #c2185b, 3 against #7b5cc4; legend Draft1: "
                       "#2b8cbe Draft 1° or more along the pull | #c2185b Needs more draft, under 1° | "
                       "#7b5cc4 Draft 1° or more against the pull"));
  // A Print Analysis' overlay has no draft classes.
  CHECK(mitcad::printOverlayOf(QJsonObject(), overhang, thin, gap, colors).isEmpty());
  // An answer without the triangles' faces: drawn flat.
  CHECK(overlay.draftNormals[0].empty() && overlay.draftLifts[0].empty());
  CHECK(overlay.draftBodies == QStringList{QStringLiteral("F2.b0")});

  // The refinement of a design (mitcad#6673): the areas in the panel and
  // the triangles in the view are one answer's, so another answer changes
  // both.
  QJsonObject finer = cubeAnswer();
  QJsonObject body = finer.value(QStringLiteral("bodies")).toArray().at(0).toObject();
  body.insert(QStringLiteral("under_area"), 1590.0);
  QJsonObject more = body.value(QStringLiteral("triangles")).toObject();
  more.insert(QStringLiteral("under"), triangles(4, 5.0));
  body.insert(QStringLiteral("triangles"), more);
  body.insert(QStringLiteral("triangle_faces"),
              QJsonObject{{QStringLiteral("positive"), QJsonArray{0, 0}},
                          {QStringLiteral("under"), QJsonArray{1, 1, 1, 1}},
                          {QStringLiteral("negative"), QJsonArray{2, 2, 2}}});
  QJsonArray bodies;
  bodies.append(body);
  finer.insert(QStringLiteral("bodies"), bodies);
  const mitcad::PrintOverlay shaded = mitcad::printOverlayOf(
      mitcad::draftOverlayJson(def, finer, QStringLiteral("Draft1")), overhang, thin, gap, colors);
  CHECK(shaded.draft[1].size() == 36);
  CHECK(mitcad::printOverlayLog(shaded).contains(QStringLiteral(", 4 under #c2185b")));
  CHECK(mitcad::draftAnalysisLog(finer, name).contains(QStringLiteral("under 1590.0 mm^2")));
  // Flat faces: every corner along its face's normal, no lift.
  for (std::size_t c = 0; c < 3; ++c) {
    CHECK(shaded.draftNormals[c].size() == shaded.draft[c].size());
    CHECK(shaded.draftLifts[c].size() == shaded.draft[c].size() / 3);
    CHECK(std::all_of(shaded.draftLifts[c].cbegin(), shaded.draftLifts[c].cend(), [](float lift) { return lift == 0.0f; }));
    for (std::size_t i = 0; i < shaded.draftNormals[c].size(); i += 3) {
      CHECK(same(shaded.draftNormals[c][i + 2], 1.0));
    }
  }
}

// A quarter of a cylinder's wall round Z (radius 10, height 10) in `steps`
// flat strips of two triangles, `first` on in class 1 and the rest in
// class 0, as triangles and their faces.
void addWall(mitcad::PrintOverlay& overlay, std::array<std::vector<mitcad::DraftFace>, 3>& faces, int steps,
             int first, bool mesh) {
  const auto at = [steps](int i, double z) {
    const double angle = std::acos(-1.0) / 2.0 * i / steps;
    return std::array<double, 3>{10.0 * std::cos(angle), 10.0 * std::sin(angle), z};
  };
  for (int i = 0; i < steps; ++i) {
    const std::size_t c = i < first ? 0 : 1;
    const std::array<std::array<double, 3>, 6> corners = {at(i, 0.0),     at(i + 1, 0.0),  at(i + 1, 10.0),
                                                          at(i, 0.0),     at(i + 1, 10.0), at(i, 10.0)};
    for (const std::array<double, 3>& corner : corners) {
      for (const double value : corner) {
        overlay.draft[c].push_back(static_cast<float>(value));
      }
    }
    faces[c].push_back({0, 0, mesh});
    faces[c].push_back({0, 0, mesh});
  }
}

// The shading of the classes (mitcad#6673).
void shadingTests() {
  // A round wall in two classes: at the border between them, as anywhere
  // inside the face, each corner has the surface's own normal, so no strip
  // and no class' border shows as an edge in the light.
  mitcad::PrintOverlay overlay;
  std::array<std::vector<mitcad::DraftFace>, 3> faces;
  addWall(overlay, faces, 6, 3, false);
  mitcad::shadeDraft(overlay, faces);
  for (std::size_t c = 0; c < 2; ++c) {
    CHECK(overlay.draftNormals[c].size() == overlay.draft[c].size());
    CHECK(overlay.draftLifts[c].size() == 18);
    for (std::size_t i = 0; i < overlay.draft[c].size(); i += 3) {
      const double x = overlay.draft[c][i];
      const double y = overlay.draft[c][i + 1];
      if (x < 0.01 || y < 0.01) {
        continue; // the face's border: one side's strips only
      }
      CHECK(std::abs(overlay.draftNormals[c][i] - x / 10.0) < 1e-4);
      CHECK(std::abs(overlay.draftNormals[c][i + 1] - y / 10.0) < 1e-4);
      CHECK(std::abs(overlay.draftNormals[c][i + 2]) < 1e-6);
    }
    // Each strip's corners lifted over the wall it lies under.
    const double under = 10.0 * (1.0 - std::cos(std::acos(-1.0) / 24.0));
    CHECK(std::all_of(overlay.draftLifts[c].cbegin(), overlay.draftLifts[c].cend(),
                      [under](float lift) { return lift >= under && lift < 4.0 * under; }));
  }
  // The strips stay joined where they meet, also at the border between the
  // classes: a corner moves one way and one length for all its triangles.
  int met = 0;
  for (std::size_t c = 0; c < 2; ++c) {
    for (std::size_t i = 0; i < overlay.draftLifts[c].size(); ++i) {
      for (std::size_t d = 0; d < 2; ++d) {
        for (std::size_t j = 0; j < overlay.draftLifts[d].size(); ++j) {
          const auto alike = [&](const std::array<std::vector<float>, 3>& numbers) {
            return numbers[c][i * 3] == numbers[d][j * 3] && numbers[c][i * 3 + 1] == numbers[d][j * 3 + 1] &&
                   numbers[c][i * 3 + 2] == numbers[d][j * 3 + 2];
          };
          if (c != d && alike(overlay.draft)) {
            ++met;
          }
          if (alike(overlay.draft)) {
            CHECK(alike(overlay.draftNormals));
            CHECK(overlay.draftLifts[c][i] == overlay.draftLifts[d][j]);
          }
        }
      }
    }
  }
  CHECK(met > 0);
  // Two faces that meet keep their own normals along the edge.
  mitcad::PrintOverlay corner;
  corner.draft[0] = {0.0f, 0.0f, 0.0f, 10.0f, 0.0f, 0.0f, 0.0f, 10.0f, 0.0f};
  corner.draft[1] = {0.0f, 0.0f, 0.0f, 10.0f, 0.0f, 0.0f, 0.0f, 0.0f, -10.0f};
  std::array<std::vector<mitcad::DraftFace>, 3> two;
  two[0].push_back({0, 0, false});
  two[1].push_back({0, 1, false});
  mitcad::shadeDraft(corner, two);
  CHECK(same(corner.draftNormals[0][2], 1.0) && same(corner.draftNormals[0][1], 0.0));
  CHECK(same(corner.draftNormals[1][1], 1.0) && same(corner.draftNormals[1][2], 0.0));
  // A mesh body's one face: its sharp edge stays sharp, its fine steps are
  // smooth, and its triangles are not lifted, being its faces.
  two[0].front() = mitcad::DraftFace{0, 0, true};
  two[1].front() = mitcad::DraftFace{0, 0, true};
  mitcad::shadeDraft(corner, two);
  CHECK(same(corner.draftNormals[0][2], 1.0) && same(corner.draftNormals[1][1], 1.0));
  mitcad::PrintOverlay mesh;
  std::array<std::vector<mitcad::DraftFace>, 3> meshFaces;
  addWall(mesh, meshFaces, 6, 6, true);
  mitcad::shadeDraft(mesh, meshFaces);
  CHECK(std::abs(mesh.draftNormals[0][3] - mesh.draft[0][3] / 10.0f) < 1e-4f);
  CHECK(std::all_of(mesh.draftLifts[0].cbegin(), mesh.draftLifts[0].cend(), [](float lift) { return lift == 0.0f; }));
  // Without every triangle's face: flat.
  faces[1].pop_back();
  mitcad::shadeDraft(overlay, faces);
  CHECK(overlay.draftNormals[0].empty() && overlay.draftNormals[1].empty());
}

// The refinement (mitcad#6673): in the definition and in the query alike.
void refinementTests() {
  const QJsonArray bodies{QStringLiteral("F2.b0")};
  const QString key = QStringLiteral("refinement");
  const auto defOf = [&bodies](const mitcad::DraftRefinement& refinement) {
    return mitcad::draftAnalysisDef(bodies, QJsonValue(), QString(), false, 1.0, refinement);
  };
  // Medium, and a definition of an older design, ask as before.
  const mitcad::DraftRefinement medium;
  CHECK(medium.choice == QStringLiteral("medium"));
  CHECK(!defOf(medium).contains(key));
  CHECK(!mitcad::draftAnalysisQuery(defOf(medium)).contains(key));
  CHECK(mitcad::DraftRefinement::of(defOf(medium)).choice == QStringLiteral("medium"));
  for (const QString& choice : {QStringLiteral("low"), QStringLiteral("high")}) {
    mitcad::DraftRefinement preset;
    preset.choice = choice;
    CHECK(defOf(preset).value(key).toString() == choice);
    CHECK(mitcad::draftAnalysisQuery(defOf(preset)).value(key).toString() == choice);
    CHECK(mitcad::DraftRefinement::of(defOf(preset)).choice == choice);
    CHECK(preset.problem().first.isEmpty());
  }
  // Custom: mm and radians in the file, degrees in the panel.
  mitcad::DraftRefinement custom;
  custom.choice = QStringLiteral("custom");
  custom.surfaceDeviation = 0.5;
  custom.normalDeviation = 40.0;
  const QJsonObject own = defOf(custom).value(key).toObject();
  CHECK(same(own.value(QStringLiteral("deviation")).toDouble(), 0.5));
  CHECK(same(own.value(QStringLiteral("angle")).toDouble(), 40.0 * std::acos(-1.0) / 180.0));
  CHECK(mitcad::draftAnalysisQuery(defOf(custom)).value(key).toObject() == own);
  const mitcad::DraftRefinement read = mitcad::DraftRefinement::of(defOf(custom));
  CHECK(read.choice == QStringLiteral("custom") && same(read.surfaceDeviation, 0.5) && same(read.normalDeviation, 40.0));
  // One tolerance alone: Medium's other one.
  const mitcad::DraftRefinement one = mitcad::DraftRefinement::of(
      QJsonObject{{key, QJsonObject{{QStringLiteral("deviation"), 2.0}}}});
  CHECK(same(one.surfaceDeviation, 2.0) && same(one.normalDeviation, 15.0));
  // Out of range: which input, and the range in words. A preset's own
  // numbers are not looked at.
  CHECK(custom.problem().first.isEmpty());
  for (const double deviation : {0.0, -1.0, 0.00005, 100.5, std::nan("")}) {
    mitcad::DraftRefinement bad = custom;
    bad.surfaceDeviation = deviation;
    CHECK(bad.problem().first == QStringLiteral("surface_deviation"));
    CHECK(bad.problem().second.contains(QStringLiteral("0.0001 mm")));
    bad.choice = QStringLiteral("high");
    CHECK(bad.problem().first.isEmpty());
  }
  for (const double degrees : {0.0, 0.4, 90.5, std::nan("")}) {
    mitcad::DraftRefinement bad = custom;
    bad.normalDeviation = degrees;
    CHECK(bad.problem().first == QStringLiteral("normal_deviation"));
  }
  custom.surfaceDeviation = 0.0001;
  custom.normalDeviation = 90.0;
  CHECK(custom.problem().first.isEmpty());
}

// In an inch design (mitcad#3449): the classes' areas in square inches; a
// mm design (its unit "mm") as before.
void designUnitTests() {
  const std::array<QColor, 3> colors = {QColor(0x11, 0x22, 0x33), QColor(0x44, 0x55, 0x66), QColor(0x77, 0x88, 0x99)};
  const QString text = mitcad::draftAnalysisText(cubeAnswer(), name, colors, QStringLiteral("in"));
  CHECK(text.contains(QStringLiteral("Draft 1° or more along the pull: 0.620001 in² (16.7 %)")));
  CHECK(text.contains(QStringLiteral("Needs more draft, under 1°: 2.480005 in² (66.7 %)")));
  CHECK(!text.contains(QStringLiteral("mm")));
  CHECK(mitcad::draftAnalysisText(cubeAnswer(), name, colors, QStringLiteral("mm"))
            .contains(QStringLiteral("Needs more draft, under 1°: 1600.0 mm² (66.7 %)")));
}

} // namespace

int draftAnalysisTests() {
  failures = 0;
  definitionTests();
  answerTests();
  overlayTests();
  shadingTests();
  refinementTests();
  designUnitTests();
  return failures;
}
MITCAD_UNIT_TEST(draftAnalysisTests);
