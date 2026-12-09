// SPDX-License-Identifier: MIT
// Symmetry Check (mitcad#3867): the analysis' definition in each plane mode
// (the occurrences left out when none is given), its tolerance and mode
// read back, the query it asks, the answer in the log's line and the result
// area's words with the legend's swatches (a mixed answer without the
// status, an all-symmetric one with it, several bodies with a total), the
// three classes the view draws with their legend and log, and the hover's
// class under a ray.
#include "UnitTests.hpp"
#include "commands/PrintAnalysis.hpp"
#include "commands/SymmetryCheck.hpp"

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "symmetry_check.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

QString name(const QString& uid) { return uid == QStringLiteral("F2.b0") ? QStringLiteral("Body1") : uid; }

// A triangle at height z.
QJsonArray triangle(double z) { return QJsonArray{0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z}; }

// `count` such triangles. Appended, not braced: MSVC reads a braced list
// whose one element is a QJsonArray as a copy of that array.
QJsonArray triangles(int count, double z) {
  QJsonArray list;
  for (int i = 0; i < count; ++i) {
    list.append(triangle(z));
  }
  return list;
}

QJsonObject face(const QString& ref, const char* symmetryClass) {
  return {{QStringLiteral("face"), ref},
          {QStringLiteral("class"), QLatin1String(symmetryClass)},
          {QStringLiteral("area"), 400.0}};
}

// The classes' areas and shares of a body or of the total, in mm².
void putAreas(QJsonObject& entry, double symmetric, double asymmetric, double unique) {
  const double area = symmetric + asymmetric + unique;
  entry.insert(QStringLiteral("area"), area);
  entry.insert(QStringLiteral("symmetric_area"), symmetric);
  entry.insert(QStringLiteral("asymmetric_area"), asymmetric);
  entry.insert(QStringLiteral("unique_area"), unique);
  entry.insert(QStringLiteral("symmetric_share"), symmetric / area);
  entry.insert(QStringLiteral("asymmetric_share"), asymmetric / area);
  entry.insert(QStringLiteral("unique_share"), unique / area);
  entry.insert(QStringLiteral("symmetric"), asymmetric == 0.0 && unique == 0.0);
}

// The model's answer for the box from -10 to 10 mm checked about its face
// x = 10 (core/model-api's symmetry_check): that face symmetric, the
// opposite one unique, the four sides asymmetric.
QJsonObject mixedAnswer() {
  QJsonObject body{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                   {QStringLiteral("name"), QStringLiteral("Body1")},
                   {QStringLiteral("faces"),
                    QJsonArray{face(QStringLiteral("F2:end_b"), "symmetric"),
                               face(QStringLiteral("F2:end_a"), "unique"), face(QStringLiteral("F2:s1"), "asymmetric"),
                               face(QStringLiteral("F2:s2"), "asymmetric"), face(QStringLiteral("F2:s3"), "asymmetric"),
                               face(QStringLiteral("F2:s4"), "asymmetric")}},
                   {QStringLiteral("triangles"),
                    QJsonObject{{QStringLiteral("symmetric"), triangles(2, 10.0)},
                                {QStringLiteral("asymmetric"), triangles(8, 5.0)},
                                {QStringLiteral("unique"), triangles(2, -10.0)}}}};
  putAreas(body, 400.0, 1600.0, 400.0);
  QJsonObject answer{{QStringLiteral("plane"),
                      QJsonObject{{QStringLiteral("origin"), QJsonArray{10.0, 0.0, 0.0}},
                                  {QStringLiteral("normal"), QJsonArray{1.0, 0.0, 0.0}}}},
                     {QStringLiteral("tolerance"), 0.01},
                     {QStringLiteral("bodies"), QJsonArray{body}}};
  putAreas(answer, 400.0, 1600.0, 400.0);
  return answer;
}

// The same box about x = 0: every face symmetric.
QJsonObject symmetricAnswer() {
  QJsonArray faces;
  for (const char* ref : {"F2:end_a", "F2:end_b", "F2:s1", "F2:s2", "F2:s3", "F2:s4"}) {
    faces.append(face(QString::fromLatin1(ref), "symmetric"));
  }
  QJsonObject body{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                   {QStringLiteral("name"), QStringLiteral("Body1")},
                   {QStringLiteral("faces"), faces},
                   {QStringLiteral("triangles"),
                    QJsonObject{{QStringLiteral("symmetric"), triangles(12, 0.0)},
                                {QStringLiteral("asymmetric"), QJsonArray()},
                                {QStringLiteral("unique"), QJsonArray()}}}};
  putAreas(body, 2400.0, 0.0, 0.0);
  QJsonObject answer{{QStringLiteral("plane"),
                      QJsonObject{{QStringLiteral("origin"), QJsonArray{0.0, 0.0, 0.0}},
                                  {QStringLiteral("normal"), QJsonArray{1.0, 0.0, 1e-12}}}},
                     {QStringLiteral("tolerance"), 0.01},
                     {QStringLiteral("bodies"), QJsonArray{body}}};
  putAreas(answer, 2400.0, 0.0, 0.0);
  return answer;
}

const std::array<QColor, 3> kColors = {QColor(0x11, 0x22, 0x33), QColor(0x44, 0x55, 0x66),
                                       QColor(0x77, 0x88, 0x99)};

void definitionTests() {
  const QJsonArray bodies{QStringLiteral("F2.b0")};
  // Single reference: the origin's YZ plane, no occurrence.
  const QJsonObject reference = mitcad::symmetryCheckDef(bodies, QStringLiteral("reference"),
                                                         QJsonArray{QStringLiteral("yz")}, {QString()}, 0.01);
  CHECK(reference.value(QStringLiteral("type")).toString() == QStringLiteral("symmetry"));
  CHECK(reference.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(reference.value(QStringLiteral("mode")).toString() == QStringLiteral("reference"));
  CHECK(reference.value(QStringLiteral("references")).toArray() == QJsonArray{QStringLiteral("yz")});
  CHECK(!reference.contains(QStringLiteral("occurrences")));
  CHECK(same(reference.value(QStringLiteral("tolerance")).toDouble(), 0.01));
  CHECK(reference.size() == 5);

  // Two faces, the second in an occurrence: both kept, the first's null.
  const QJsonObject first{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("face"), QStringLiteral("F2:end_a")}};
  const QJsonObject second{{QStringLiteral("body"), QStringLiteral("F4.b0")}, {QStringLiteral("face"), QStringLiteral("F4:end_b")}};
  const QJsonObject faces = mitcad::symmetryCheckDef(bodies, QStringLiteral("faces"), QJsonArray{first, second},
                                                     {QString(), QStringLiteral("O1/O3")}, 0.05);
  CHECK(faces.value(QStringLiteral("mode")).toString() == QStringLiteral("faces"));
  CHECK(faces.value(QStringLiteral("references")).toArray().size() == 2);
  CHECK(faces.value(QStringLiteral("references")).toArray().at(0).toObject() == first);
  CHECK(faces.value(QStringLiteral("references")).toArray().at(1).toObject() == second);
  const QJsonArray occurrences = faces.value(QStringLiteral("occurrences")).toArray();
  CHECK(occurrences.size() == 2);
  CHECK(occurrences.at(0).isNull());
  CHECK(occurrences.at(1).toString() == QStringLiteral("O1/O3"));

  // Two points: a vertex and a sketch point, no occurrences.
  const QJsonObject vertex{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("vertex"), QStringLiteral("V1")}};
  const QJsonObject point{{QStringLiteral("sketch"), QStringLiteral("F1")}, {QStringLiteral("point"), QStringLiteral("p3")}};
  const QJsonObject points = mitcad::symmetryCheckDef(bodies, QStringLiteral("points"), QJsonArray{vertex, point},
                                                      {QString(), QString()}, 0.01);
  CHECK(points.value(QStringLiteral("mode")).toString() == QStringLiteral("points"));
  CHECK(points.value(QStringLiteral("references")).toArray().size() == 2);
  CHECK(!points.contains(QStringLiteral("occurrences")));

  // Read back: the mode and tolerance, their defaults when missing.
  CHECK(mitcad::symmetryModeOf(faces) == QStringLiteral("faces"));
  CHECK(mitcad::symmetryModeOf(points) == QStringLiteral("points"));
  CHECK(mitcad::symmetryModeOf(QJsonObject()) == QStringLiteral("reference"));
  CHECK(mitcad::symmetryModeOf(QJsonObject{{QStringLiteral("mode"), QStringLiteral("auto")}}) ==
        QStringLiteral("reference"));
  CHECK(mitcad::symmetryReferenceCount(QStringLiteral("reference")) == 1);
  CHECK(mitcad::symmetryReferenceCount(QStringLiteral("faces")) == 2);
  CHECK(same(mitcad::symmetryToleranceOf(faces), 0.05));
  CHECK(same(mitcad::symmetryToleranceOf(QJsonObject()), mitcad::kDefaultSymmetryTolerance));
  CHECK(same(mitcad::symmetryToleranceOf(QJsonObject{{QStringLiteral("tolerance"), 0.0}}),
             mitcad::kDefaultSymmetryTolerance));
  CHECK(same(mitcad::symmetryToleranceOf(QJsonObject{{QStringLiteral("tolerance"), -1.0}}),
             mitcad::kDefaultSymmetryTolerance));

  // The query: the definition's fields with "query" in place of "type",
  // the triangles asked for; an analysis' own fields left out.
  QJsonObject listed = faces;
  listed.insert(QStringLiteral("name"), QStringLiteral("Symmetry1"));
  listed.insert(QStringLiteral("visible"), true);
  listed.insert(QStringLiteral("plane"), QJsonObject());
  const QJsonObject query = mitcad::symmetryCheckQuery(listed);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("symmetry_check"));
  CHECK(!query.contains(QStringLiteral("type")));
  CHECK(!query.contains(QStringLiteral("name")) && !query.contains(QStringLiteral("visible")) &&
        !query.contains(QStringLiteral("plane")));
  CHECK(query.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(query.value(QStringLiteral("mode")).toString() == QStringLiteral("faces"));
  CHECK(query.value(QStringLiteral("references")).toArray() == faces.value(QStringLiteral("references")).toArray());
  CHECK(query.value(QStringLiteral("occurrences")).toArray() == occurrences);
  CHECK(same(query.value(QStringLiteral("tolerance")).toDouble(), 0.05));
  CHECK(query.value(QStringLiteral("triangles")) == QJsonValue(true));
  CHECK(mitcad::symmetryCheckQuery(reference, false).value(QStringLiteral("triangles")) == QJsonValue(false));
  CHECK(!mitcad::symmetryCheckQuery(reference).contains(QStringLiteral("occurrences")));
}

void answerTests() {
  // Asked as a slow query; the answer kept.
  QStringList asked;
  QJsonObject answer;
  const QJsonObject def = mitcad::symmetryCheckDef(QJsonArray{QStringLiteral("F2.b0")}, QStringLiteral("reference"),
                                                   QJsonArray{QStringLiteral("yz")}, {}, 0.01);
  QString error = mitcad::runSymmetryCheck(
      def,
      [&asked](const QJsonObject& request, bool slow) {
        asked << request.value(QStringLiteral("query")).toString() + (slow ? QStringLiteral(" slow") : QString());
        return mixedAnswer();
      },
      answer);
  CHECK(error.isEmpty());
  CHECK(asked == QStringList{QStringLiteral("symmetry_check slow")});
  CHECK(answer == mixedAnswer());
  // Faces that are not parallel: the answer's error in words.
  error = mitcad::runSymmetryCheck(
      def,
      [](const QJsonObject&, bool) {
        return QJsonObject{{QStringLiteral("error"), QStringLiteral("the two faces are not parallel")}};
      },
      answer);
  CHECK(error.contains(QStringLiteral("not parallel")));

  // The log's lines: a mixed body is not symmetric within the tolerance.
  CHECK(mitcad::symmetryCheckLog(mixedAnswer(), name) ==
        QStringLiteral("plane (10, 0, 0) normal (1, 0, 0), tolerance 0.01 mm: Body1 symmetric 1 face(s) 400.0 mm^2 "
                       "(16.7 %), asymmetric 4 face(s) 1600.0 mm^2 (66.7 %), unique 1 face(s) 400.0 mm^2 (16.7 %), "
                       "not symmetric within 0.01 mm"));
  // Every face symmetric (a normal's tiny noise rounded away).
  CHECK(mitcad::symmetryCheckLog(symmetricAnswer(), name) ==
        QStringLiteral("plane (0, 0, 0) normal (1, 0, 0), tolerance 0.01 mm: Body1 symmetric 6 face(s) 2400.0 mm^2 "
                       "(100.0 %), asymmetric 0 face(s) 0.0 mm^2 (0.0 %), unique 0 face(s) 0.0 mm^2 (0.0 %), "
                       "symmetric within 0.01 mm"));
  // Two bodies, one symmetric and one not: each, then the total, which is
  // not symmetric.
  QJsonObject two = mixedAnswer();
  QJsonArray bodies = two.value(QStringLiteral("bodies")).toArray();
  QJsonObject second = symmetricAnswer().value(QStringLiteral("bodies")).toArray().at(0).toObject();
  second.insert(QStringLiteral("body"), QStringLiteral("F4.b0"));
  second.remove(QStringLiteral("name"));
  bodies.append(second);
  two.insert(QStringLiteral("bodies"), bodies);
  putAreas(two, 2800.0, 1600.0, 400.0);
  const QString log = mitcad::symmetryCheckLog(two, name);
  CHECK(log.contains(QStringLiteral("; F4.b0 symmetric 6 face(s) 2400.0 mm^2 (100.0 %), ")));
  CHECK(log.contains(QStringLiteral("unique 0 face(s) 0.0 mm^2 (0.0 %), symmetric within 0.01 mm; total ")));
  CHECK(log.endsWith(QStringLiteral("; total symmetric 7 face(s) 2800.0 mm^2 (58.3 %), asymmetric 4 face(s) "
                                    "1600.0 mm^2 (33.3 %), unique 1 face(s) 400.0 mm^2 (8.3 %), "
                                    "not symmetric within 0.01 mm")));

  // The result area of the mixed answer: the plane and the tolerance, each
  // class after its swatch with its area and share, no "Symmetric within"
  // status, no total for one body.
  const QString mixed = mitcad::symmetryCheckText(mixedAnswer(), name, kColors);
  CHECK(mixed.contains(QStringLiteral("through (10, 0, 0) with the normal (1, 0, 0)")));
  CHECK(mixed.contains(QStringLiteral("within 0.01 mm.")));
  CHECK(mixed.contains(QStringLiteral("<b>Body1</b>")));
  CHECK(mixed.contains(QStringLiteral("color:#112233")) && mixed.contains(QStringLiteral("color:#445566")) &&
        mixed.contains(QStringLiteral("color:#778899")));
  CHECK(mixed.contains(QStringLiteral("Symmetric: 400.0 mm² (16.7 %), 1 face(s)")));
  CHECK(mixed.contains(QStringLiteral("Asymmetric: 1600.0 mm² (66.7 %), 4 face(s)")));
  CHECK(mixed.contains(QStringLiteral("Unique: 400.0 mm² (16.7 %), 1 face(s)")));
  CHECK(!mixed.contains(QStringLiteral("Symmetric within")));
  CHECK(mixed.contains(QStringLiteral("Not symmetric within 0.01 mm")));
  CHECK(!mixed.contains(QStringLiteral("Total")));
  // The all-symmetric answer: the status line.
  const QString symmetric = mitcad::symmetryCheckText(symmetricAnswer(), name, kColors);
  CHECK(symmetric.contains(QStringLiteral("Symmetric: 2400.0 mm² (100.0 %), 6 face(s)")));
  CHECK(symmetric.contains(QStringLiteral("<b>Symmetric within 0.01 mm</b>")));
  CHECK(!symmetric.contains(QStringLiteral("Not symmetric")));
  // Several bodies: a total, whose status is the selection's.
  const QString several = mitcad::symmetryCheckText(two, name, kColors);
  CHECK(several.contains(QStringLiteral("<b>Total</b>")));
  CHECK(several.contains(QStringLiteral("<b>F4.b0</b>")));
  CHECK(several.count(QStringLiteral("Symmetric within 0.01 mm")) == 1); // F4.b0's, not the total's
  CHECK(several.count(QStringLiteral("Not symmetric within 0.01 mm")) == 2); // Body1's and the total's
}

// In an inch design (mitcad#3449): the areas in square inches and the
// tolerance in inches; the log keeps its mm.
void designUnitTests() {
  CHECK(mitcad::symmetryToleranceText(0.01, QString()) == QStringLiteral("0.01 mm"));
  CHECK(mitcad::symmetryToleranceText(0.01, QStringLiteral("mm")) == QStringLiteral("0.01 mm"));
  CHECK(mitcad::symmetryToleranceText(0.0254, QStringLiteral("in")) == QStringLiteral("0.001 in"));
  const QString text = mitcad::symmetryCheckText(symmetricAnswer(), name, kColors, QStringLiteral("in"));
  CHECK(text.contains(QStringLiteral("Symmetric: 3.72")) && text.contains(QStringLiteral("in²")));
  CHECK(text.contains(QStringLiteral("Symmetric within 0.000394 in")));
  // No millimetre unit ("Symmetric" itself holds the letters "mm").
  CHECK(!text.contains(QStringLiteral(" mm")) && !text.contains(QStringLiteral("mm²")));
}

void overlayTests() {
  const QJsonObject json = mitcad::symmetryOverlayJson(mixedAnswer(), QStringLiteral("Symmetry1"));
  CHECK(json.value(QStringLiteral("title")).toString() == QStringLiteral("Symmetry1"));
  const QJsonObject symmetry = json.value(QStringLiteral("symmetry")).toObject();
  CHECK(symmetry.value(QStringLiteral("symmetric")).toArray().size() == 1); // one body
  CHECK(symmetry.value(QStringLiteral("asymmetric")).toArray().at(0).toArray().size() == 8);
  CHECK(symmetry.value(QStringLiteral("unique")).toArray().at(0).toArray().size() == 2);

  // Print Analysis' part reads none of it; the symmetry part adds the
  // classes in their colors with the legend naming them.
  const QColor overhang(0x7e, 0x3f, 0xd0);
  const QColor thin(0xc2, 0x18, 0x8b);
  const QColor gap(0x00, 0x89, 0x7b);
  const std::array<QColor, 3> draft = {QColor(0x2b, 0x8c, 0xbe), QColor(0xc2, 0x18, 0x5b), QColor(0x7b, 0x5c, 0xc4)};
  mitcad::PrintOverlay overlay = mitcad::printOverlayOf(json, overhang, thin, gap, draft);
  CHECK(overlay.draft[0].empty() && overlay.draft[1].empty() && overlay.draft[2].empty());
  CHECK(overlay.legend.empty());
  const std::array<QColor, 3> colors = {QColor(0x12, 0x8c, 0x7e), QColor(0x7b, 0x4f, 0xd0), QColor(0xad, 0x14, 0x57)};
  mitcad::addSymmetryOverlay(json, colors, overlay);
  CHECK(!overlay.isEmpty());
  CHECK(overlay.symmetry && !overlay.accessibility);
  CHECK(overlay.draft[0].size() == 18 && overlay.draft[1].size() == 72 && overlay.draft[2].size() == 18);
  CHECK(same(overlay.draft[0][2], 10.0) && same(overlay.draft[2][2], -10.0));
  CHECK(overlay.draftColors == colors);
  CHECK(overlay.title == QStringLiteral("Symmetry1"));
  CHECK(overlay.legend.size() == 3);
  CHECK(overlay.legend[0].first == colors[0] && overlay.legend[0].second == QStringLiteral("Symmetric"));
  CHECK(overlay.legend[1].first == colors[1] && overlay.legend[1].second == QStringLiteral("Asymmetric"));
  CHECK(overlay.legend[2].first == colors[2] && overlay.legend[2].second == QStringLiteral("Unique"));
  CHECK(mitcad::printOverlayLog(overlay) ==
        QStringLiteral("Print overlay: 0 overhang triangle(s) #7e3fd0, 0 thin triangle(s) #c2188b (0.0 mm^2), "
                       "no marker, symmetry 2 symmetric #128c7e, 8 asymmetric #7b4fd0, 2 unique #ad1457; legend "
                       "Symmetry1: #128c7e Symmetric | #7b4fd0 Asymmetric | #ad1457 Unique"));
  // Another analysis' overlay is left as it is.
  mitcad::PrintOverlay none;
  mitcad::addSymmetryOverlay(QJsonObject(), colors, none);
  CHECK(none.isEmpty() && !none.symmetry);
  // The view's colors are the theme's roles, by its background.
  CHECK(mitcad::symmetryColors(false)[0] != mitcad::symmetryColors(true)[0]);
  CHECK(mitcad::symmetryColors(false)[0] != mitcad::symmetryColors(false)[1]);
}

// The hover: the class of the nearest triangle along the ray.
void hoverTests() {
  // A triangle of each class, stacked along z: unique at z 0, asymmetric
  // at z 5, symmetric at z 10, all over (0.2, 0.2).
  std::array<std::vector<float>, 3> classes;
  const auto add = [&classes](std::size_t c, float z) {
    const float v[9] = {0.0f, 0.0f, z, 1.0f, 0.0f, z, 0.0f, 1.0f, z};
    classes[c].insert(classes[c].end(), v, v + 9);
  };
  add(0, 10.0f);
  add(1, 5.0f);
  add(2, 0.0f);
  // From above: the symmetric one first.
  std::optional<int> found = mitcad::symmetryClassAt(classes, {0.2, 0.2, 20.0}, {0.0, 0.0, -1.0});
  CHECK(found && *found == 0);
  // From below: the unique one first.
  found = mitcad::symmetryClassAt(classes, {0.2, 0.2, -20.0}, {0.0, 0.0, 1.0});
  CHECK(found && *found == 2);
  // From between: the asymmetric one, below the start.
  found = mitcad::symmetryClassAt(classes, {0.2, 0.2, 7.0}, {0.0, 0.0, -1.0});
  CHECK(found && *found == 1);
  // Beside them: none.
  CHECK(!mitcad::symmetryClassAt(classes, {5.0, 5.0, 20.0}, {0.0, 0.0, -1.0}));
  CHECK(!mitcad::symmetryClassAt({}, {0.2, 0.2, 20.0}, {0.0, 0.0, -1.0}));
  CHECK(mitcad::symmetryHoverText(0) == QStringLiteral("Symmetric face"));
  CHECK(mitcad::symmetryHoverText(1) == QStringLiteral("Asymmetric face"));
  CHECK(mitcad::symmetryHoverText(2) == QStringLiteral("Unique face"));
}

} // namespace

int symmetryCheckTests() {
  failures = 0;
  definitionTests();
  answerTests();
  designUnitTests();
  overlayTests();
  hoverTests();
  return failures;
}
MITCAD_UNIT_TEST(symmetryCheckTests);
