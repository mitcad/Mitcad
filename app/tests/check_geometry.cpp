// SPDX-License-Identifier: MIT
// Check Geometry (mitcad#3113): the query's bodies from the picks (a face,
// edge or vertex for its body, each placement once), the query, the
// findings in words and in the design's unit, the result's rows (each
// body's summary, the findings by severity with their places, links and
// tips, numbered by what they are), the result area's text and the log
// line.
#include "UnitTests.hpp"
#include "commands/CheckGeometry.hpp"

#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "check_geometry.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonArray xyz(double x, double y, double z) {
  QJsonArray point;
  point.append(x);
  point.append(y);
  point.append(z);
  return point;
}

QJsonArray names(const QStringList& list) { return QJsonArray::fromStringList(list); }

// A finding of the answer about Body1 (F2.b0), its box from `low` to `high`.
QJsonObject finding(const QString& kind, const QString& severity, const QStringList& edges, double value,
                    const QJsonArray& low, const QJsonArray& high) {
  QJsonArray places;
  for (const QString& edge : edges) {
    places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("edge")},
                              {QStringLiteral("body"), QStringLiteral("F2.b0")},
                              {QStringLiteral("name"), edge}});
  }
  return {{QStringLiteral("body"), QStringLiteral("F2.b0")},
          {QStringLiteral("name"), QStringLiteral("Body1")},
          {QStringLiteral("kind"), kind},
          {QStringLiteral("severity"), severity},
          {QStringLiteral("faces"), QJsonArray()},
          {QStringLiteral("edges"), names(edges)},
          {QStringLiteral("vertices"), QJsonArray()},
          {QStringLiteral("value"), value},
          {QStringLiteral("min"), low},
          {QStringLiteral("max"), high},
          {QStringLiteral("places"), places}};
}

void queryTests() {
  using mitcad::SelectKind;
  using mitcad::SelectionItem;
  mitcad::Selection picks;
  picks.append(SelectionItem{SelectKind::Face, QStringLiteral("F2.b0"), QStringLiteral("F2:side(c1)"), QString(),
                             QString()});
  picks.append(SelectionItem{SelectKind::Body, QStringLiteral("F2.b0"), QString(), QString(), QString()});
  picks.append(SelectionItem{SelectKind::Edge, QStringLiteral("F3.b0"), QStringLiteral("E{a|b}"), QString(),
                             QStringLiteral("O1")});
  picks.append(SelectionItem{SelectKind::Vertex, QStringLiteral("F3.b0"), QStringLiteral("V{a|b|c}"), QString(),
                             QStringLiteral("O2")});
  picks.append(SelectionItem{SelectKind::Profile, QStringLiteral("F1"), QStringLiteral("r{c1}"), QString(), QString()});
  const QJsonArray bodies = mitcad::checkGeometryBodies(picks);
  CHECK(bodies.size() == 3);
  CHECK(bodies.at(0).toObject() == QJsonObject({{QStringLiteral("body"), QStringLiteral("F2.b0")}}));
  CHECK(bodies.at(1).toObject() == QJsonObject({{QStringLiteral("body"), QStringLiteral("F3.b0")},
                                                {QStringLiteral("occurrence"), QStringLiteral("O1")}}));
  CHECK(bodies.at(2).toObject().value(QStringLiteral("occurrence")).toString() == QStringLiteral("O2"));
  const QJsonObject query = mitcad::checkGeometryQuery(bodies, 1.0, 0.01, false);
  CHECK(query.value(QStringLiteral("query")).toString() == QStringLiteral("check_geometry"));
  CHECK(query.value(QStringLiteral("bodies")).toArray() == bodies);
  CHECK(query.value(QStringLiteral("gap")).toDouble() == 1.0);
  CHECK(query.value(QStringLiteral("small")).toDouble() == 0.01);
  CHECK(!query.value(QStringLiteral("intersections")).toBool(true));
}

void wordsTests() {
  const QString mm = QStringLiteral("mm");
  // Counts in the source's plural form: the tests load no catalogue.
  QJsonObject opening = finding(QStringLiteral("opening"), QStringLiteral("opening"),
                                {QStringLiteral("E1"), QStringLiteral("E2"), QStringLiteral("E3"), QStringLiteral("E4")},
                                40.0, xyz(0, 0, 10), xyz(10, 10, 10));
  opening.insert(QStringLiteral("closed"), true);
  CHECK(mitcad::checkFindingTitle(opening) == QStringLiteral("Open boundary"));
  CHECK(mitcad::checkFindingMeasure(opening, mm) == QStringLiteral("40 mm round"));
  opening.insert(QStringLiteral("closed"), false);
  CHECK(mitcad::checkFindingMeasure(opening, mm) == QStringLiteral("40 mm long, not closed"));
  opening.insert(QStringLiteral("severity"), QStringLiteral("invalid"));
  CHECK(mitcad::checkFindingTitle(opening) == QStringLiteral("Hole in the solid"));
  // A gap from its smallest to its largest distance, in the design's unit.
  QJsonObject gap = finding(QStringLiteral("gap"), QStringLiteral("warning"), {QStringLiteral("E1"), QStringLiteral("E5")},
                            0.05, xyz(10, 0, 0), xyz(10.05, 10, 0));
  gap.insert(QStringLiteral("largest"), 0.08);
  CHECK(mitcad::checkFindingTitle(gap) == QStringLiteral("Gap between free edges"));
  CHECK(mitcad::checkFindingMeasure(gap, mm) == QStringLiteral("0.05 mm to 0.08 mm"));
  gap.insert(QStringLiteral("largest"), 0.05);
  CHECK(mitcad::checkFindingMeasure(gap, mm) == QStringLiteral("0.05 mm"));
  CHECK(mitcad::checkFindingMeasure(gap, QStringLiteral("in")) == QStringLiteral("0.002 in"));
  const QJsonObject edge = finding(QStringLiteral("small_edge"), QStringLiteral("warning"), {QStringLiteral("E9")},
                                   0.005, xyz(0, 10, 0), xyz(0.005, 10, 0));
  CHECK(mitcad::checkFindingTitle(edge) == QStringLiteral("Small edge"));
  CHECK(mitcad::checkFindingMeasure(edge, mm) == QStringLiteral("0.005 mm long"));
  QJsonObject face = finding(QStringLiteral("small_face"), QStringLiteral("warning"), {}, 0.004, xyz(0, 0, 0),
                             xyz(10, 0.004, 0));
  face.insert(QStringLiteral("faces"), names({QStringLiteral("F2:top")}));
  CHECK(mitcad::checkFindingTitle(face) == QStringLiteral("Sliver face"));
  CHECK(mitcad::checkFindingMeasure(face, mm) == QStringLiteral("0.004 mm wide"));
  face.insert(QStringLiteral("kind"), QStringLiteral("orientation"));
  CHECK(mitcad::checkFindingTitle(face) == QStringLiteral("Face turned against its neighbors"));
  CHECK(mitcad::checkFindingMeasure(face, mm) == QStringLiteral("1 face(s)"));
  face.insert(QStringLiteral("faces"), names({QStringLiteral("F2:top"), QStringLiteral("F2:side")}));
  CHECK(mitcad::checkFindingTitle(face) == QStringLiteral("Faces turned against each other"));
  CHECK(mitcad::checkFindingMeasure(face, mm) == QStringLiteral("2 face(s)"));
  // Invalid geometry by its part; the kernel's names are never the title.
  QJsonObject invalid = finding(QStringLiteral("invalid"), QStringLiteral("invalid"), {QStringLiteral("E2")}, 0.0,
                                xyz(0, 0, 0), xyz(1, 1, 1));
  invalid.insert(QStringLiteral("part"), QStringLiteral("edge"));
  invalid.insert(QStringLiteral("detail"), QStringLiteral("BRepCheck_InvalidCurveOnSurface"));
  CHECK(mitcad::checkFindingTitle(invalid) == QStringLiteral("Edge off its faces"));
  CHECK(!mitcad::checkFindingTitle(invalid).contains(QStringLiteral("BRepCheck")));
  invalid.insert(QStringLiteral("part"), QStringLiteral("shell"));
  CHECK(mitcad::checkFindingTitle(invalid) == QStringLiteral("Faces not forming a valid shell"));
  // The link: the box with a tenth of its size and half a millimetre more.
  CHECK(mitcad::checkFindingLink(edge) == QStringLiteral("box:-0.5005,9.4995,-0.5005,0.5055,10.5005,0.5005"));
  CHECK(mitcad::checkFindingLink(QJsonObject()).isEmpty());
}

void rowsTests() {
  const QString mm = QStringLiteral("mm");
  QJsonObject opening = finding(QStringLiteral("opening"), QStringLiteral("opening"),
                                {QStringLiteral("E1"), QStringLiteral("E2"), QStringLiteral("E3")}, 30.0,
                                xyz(0, 0, 10), xyz(10, 10, 10));
  opening.insert(QStringLiteral("closed"), true);
  QJsonObject small1 = finding(QStringLiteral("small_edge"), QStringLiteral("warning"), {QStringLiteral("E8")}, 0.005,
                               xyz(0, 0, 0), xyz(0.005, 0, 0));
  QJsonObject small2 = finding(QStringLiteral("small_edge"), QStringLiteral("warning"), {QStringLiteral("E9")}, 0.006,
                               xyz(1, 0, 0), xyz(1.006, 0, 0));
  QJsonObject invalid = finding(QStringLiteral("invalid"), QStringLiteral("invalid"), {QStringLiteral("E2")}, 0.0,
                                xyz(0, 0, 0), xyz(1, 1, 1));
  invalid.insert(QStringLiteral("part"), QStringLiteral("edge"));
  invalid.insert(QStringLiteral("detail"), QStringLiteral("BRepCheck_InvalidCurveOnSurface"));
  QJsonArray findings;
  findings.append(opening);
  findings.append(small1);
  findings.append(small2);
  findings.append(invalid);
  const QJsonObject body{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                         {QStringLiteral("name"), QStringLiteral("Body1")},
                         {QStringLiteral("kind"), QStringLiteral("surface")},
                         {QStringLiteral("valid"), false},
                         {QStringLiteral("counts"), QJsonObject{{QStringLiteral("opening"), 1},
                                                                {QStringLiteral("small_edge"), 2},
                                                                {QStringLiteral("invalid"), 1},
                                                                {QStringLiteral("gap"), 0}}}};
  QJsonArray bodies;
  bodies.append(body);
  const QJsonObject answer{{QStringLiteral("gap"), 1.0},
                           {QStringLiteral("small"), 0.01},
                           {QStringLiteral("bodies"), bodies},
                           {QStringLiteral("findings"), findings},
                           {QStringLiteral("counts"), QJsonObject{{QStringLiteral("invalid"), 1},
                                                                  {QStringLiteral("opening"), 1},
                                                                  {QStringLiteral("warning"), 2}}},
                           {QStringLiteral("unlisted"), 0}};
  mitcad::Inspection result;
  mitcad::checkGeometryRows(answer, mm, result);
  CHECK(result.values.size() == 1);
  if (result.values.size() == 1) {
    CHECK(result.values[0].name == QStringLiteral("Body1"));
    CHECK(result.values[0].value == QStringLiteral("Surface body: 1 invalid, 1 opening(s), 2 warning(s)"));
    CHECK(result.values[0].main);
    CHECK(result.values[0].places.size() == 1);
  }
  CHECK(result.groups.size() == 3);
  if (result.groups.size() == 3) {
    CHECK(result.groups[0].title == QStringLiteral("Invalid geometry (1)"));
    CHECK(result.groups[1].title == QStringLiteral("Openings (1)"));
    CHECK(result.groups[2].title == QStringLiteral("Warnings (2)"));
    const auto& bad = result.groups[0].values;
    CHECK(bad.size() == 1 && bad[0].name == QStringLiteral("Edge off its faces 1"));
    // The kernel's status names in the tip only.
    CHECK(bad.size() == 1 && bad[0].tip.startsWith(QStringLiteral("BRepCheck_InvalidCurveOnSurface")));
    CHECK(bad.size() == 1 && !bad[0].value.contains(QStringLiteral("BRepCheck")));
    const auto& open = result.groups[1].values;
    CHECK(open.size() == 1 && open[0].name == QStringLiteral("Open boundary 1"));
    CHECK(open.size() == 1 && open[0].value == QStringLiteral("30 mm round"));
    CHECK(open.size() == 1 && open[0].places.size() == 3);
    CHECK(open.size() == 1 && open[0].link == QStringLiteral("box:-1.5,-1.5,8.5,11.5,11.5,11.5"));
    const auto& warn = result.groups[2].values;
    CHECK(warn.size() == 2 && warn[0].name == QStringLiteral("Small edge 1") &&
          warn[1].name == QStringLiteral("Small edge 2"));
    CHECK(warn.size() == 2 && warn[1].value == QStringLiteral("0.006 mm long"));
  }
  CHECK(mitcad::checkGeometryLog(answer) ==
        QStringLiteral("invalid 1, opening 1, warning 2; Body1 surface, checker invalid: invalid 1, opening 1, "
                       "small_edge 2"));
  const QString text = mitcad::checkGeometryText(answer, mm);
  CHECK(text.startsWith(QStringLiteral("Gaps up to 1 mm, small geometry under 0.01 mm.")));
  CHECK(text.contains(QStringLiteral("<b>Openings (1)</b><br>Open boundary 1: 30 mm round")));
  CHECK(!text.contains(QStringLiteral("BRepCheck")));

  // Two bodies, the second clean: each finding names its body; a solid
  // with nothing found says so.
  QJsonArray two = bodies;
  two.append(QJsonObject{{QStringLiteral("body"), QStringLiteral("F3.b0")},
                         {QStringLiteral("name"), QStringLiteral("Body2")},
                         {QStringLiteral("kind"), QStringLiteral("solid")},
                         {QStringLiteral("valid"), true},
                         {QStringLiteral("counts"), QJsonObject{{QStringLiteral("opening"), 0}}}});
  QJsonObject both = answer;
  both.insert(QStringLiteral("bodies"), two);
  both.insert(QStringLiteral("unlisted"), 3);
  mitcad::Inspection several;
  mitcad::checkGeometryRows(both, mm, several);
  CHECK(several.values.size() == 3);
  if (several.values.size() == 3) {
    CHECK(several.values[1].name == QStringLiteral("Body2"));
    CHECK(several.values[1].value == QStringLiteral("Solid: no findings"));
    CHECK(!several.values[1].main);
    CHECK(several.values[2].name == QStringLiteral("Not listed"));
    CHECK(several.values[2].value == QStringLiteral("3 finding(s)"));
  }
  CHECK(several.groups.size() == 3);
  if (several.groups.size() == 3) {
    CHECK(several.groups[2].values[0].value == QStringLiteral("Body1: 0.005 mm long"));
  }
  CHECK(mitcad::checkGeometryLog(both).endsWith(QStringLiteral("; Body2 solid: none")));
}

// A gap between two selected bodies (mitcad#3307): titled as one between
// bodies, naming both, counted in both bodies' summaries, painting both
// edges; the log counts the gaps between bodies.
void betweenTests() {
  const QString mm = QStringLiteral("mm");
  QJsonObject gap = finding(QStringLiteral("gap"), QStringLiteral("warning"), {QStringLiteral("E1")}, 0.05,
                            xyz(40, 0, 0), xyz(40.05, 30, 0));
  gap.insert(QStringLiteral("largest"), 0.05);
  gap.insert(QStringLiteral("other"), QJsonObject{{QStringLiteral("body"), QStringLiteral("F4.b0")},
                                                  {QStringLiteral("name"), QStringLiteral("Body2")},
                                                  {QStringLiteral("edges"), names({QStringLiteral("E7")})}});
  QJsonArray places = gap.value(QStringLiteral("places")).toArray();
  places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("edge")},
                            {QStringLiteral("body"), QStringLiteral("F4.b0")},
                            {QStringLiteral("name"), QStringLiteral("E7")}});
  gap.insert(QStringLiteral("places"), places);
  CHECK(mitcad::checkFindingTitle(gap) == QStringLiteral("Gap between bodies"));
  CHECK(mitcad::checkFindingMeasure(gap, mm) == QStringLiteral("0.05 mm"));
  QJsonArray bodies;
  for (const auto& [uid, name] : {std::make_pair(QStringLiteral("F2.b0"), QStringLiteral("Body1")),
                                  std::make_pair(QStringLiteral("F4.b0"), QStringLiteral("Body2"))}) {
    bodies.append(QJsonObject{{QStringLiteral("body"), uid},
                              {QStringLiteral("name"), name},
                              {QStringLiteral("kind"), QStringLiteral("surface")},
                              {QStringLiteral("valid"), true},
                              {QStringLiteral("counts"), QJsonObject{{QStringLiteral("gap"), 0}}}});
  }
  QJsonArray findings;
  findings.append(gap);
  const QJsonObject answer{{QStringLiteral("gap"), 1.0},
                           {QStringLiteral("small"), 0.01},
                           {QStringLiteral("bodies"), bodies},
                           {QStringLiteral("findings"), findings},
                           {QStringLiteral("counts"), QJsonObject{{QStringLiteral("invalid"), 0},
                                                                  {QStringLiteral("opening"), 0},
                                                                  {QStringLiteral("warning"), 1}}},
                           {QStringLiteral("unlisted"), 0},
                           {QStringLiteral("gaps_between"), 1}};
  mitcad::Inspection result;
  mitcad::checkGeometryRows(answer, mm, result);
  CHECK(result.values.size() == 2);
  if (result.values.size() == 2) {
    CHECK(result.values[0].value == QStringLiteral("Surface body: 1 warning(s)"));
    CHECK(result.values[1].value == QStringLiteral("Surface body: 1 warning(s)"));
  }
  // The gap once, not once for each of its bodies.
  CHECK(result.groups.size() == 1 && result.groups[0].values.size() == 1);
  if (result.groups.size() == 1 && result.groups[0].values.size() == 1) {
    const auto& row = result.groups[0].values[0];
    CHECK(row.name == QStringLiteral("Gap between bodies 1"));
    CHECK(row.value == QStringLiteral("Body1 and Body2: 0.05 mm"));
    CHECK(row.places.size() == 2);
    CHECK(row.places.size() == 2 &&
          row.places.at(1).toObject().value(QStringLiteral("body")).toString() == QStringLiteral("F4.b0"));
  }
  CHECK(mitcad::checkGeometryLog(answer).startsWith(
      QStringLiteral("invalid 0, opening 0, warning 1; gaps between bodies 1; Body1 surface")));
}

} // namespace

int checkGeometryTests() {
  failures = 0;
  queryTests();
  wordsTests();
  rowsTests();
  betweenTests();
  return failures;
}
MITCAD_UNIT_TEST(checkGeometryTests);
