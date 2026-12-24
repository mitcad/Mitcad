// SPDX-License-Identifier: MIT
// The Simulate workspace's results (mitcad#1335, simulate/SimulationResults.hpp):
// the simulation_field query's answer read (and one whose arrays do not
// agree refused), the color scale from the lowest to the highest value,
// the vertex normals and the log line the UI tests read.
#include "UnitTests.hpp"
#include "simulate/SimulationResults.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "simulation_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-6; }

using mitcad::simulate::ResultsMesh;

// Two triangles of a unit square in the XY plane, values 0 to 3.
QJsonObject square() {
  return {{QStringLiteral("study"), QStringLiteral("Bracket")},
          {QStringLiteral("solved"), true},
          {QStringLiteral("current"), true},
          {QStringLiteral("load_case"), QStringLiteral("Service")},
          {QStringLiteral("quantity"), QStringLiteral("von_mises")},
          {QStringLiteral("unit"), QStringLiteral("MPa")},
          {QStringLiteral("scale"), 12.5},
          {QStringLiteral("min"), 0.0},
          {QStringLiteral("max"), 61.8},
          {QStringLiteral("points"), QJsonArray{0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0}},
          {QStringLiteral("values"), QJsonArray{0.0, 20.0, 61.8, 30.0}},
          {QStringLiteral("triangles"), QJsonArray{0, 1, 2, 0, 2, 3}}};
}

void readTests() {
  const ResultsMesh mesh = ResultsMesh::of(square());
  CHECK(mesh.vertices() == 4);
  CHECK(mesh.triangleCount() == 2);
  CHECK(!mesh.empty());
  CHECK(mesh.study == QStringLiteral("Bracket"));
  CHECK(mesh.unit == QStringLiteral("MPa"));
  CHECK(same(mesh.scale, 12.5));
  CHECK(mesh.log() ==
        QStringLiteral("Simulation results overlay: Bracket Service von_mises, 4 vertices, 2 triangles, 0 MPa to 61.8 MPa"));
  // Not solved, a triangle past the points, values not one per point.
  QJsonObject unsolved = square();
  unsolved.insert(QStringLiteral("solved"), false);
  CHECK(ResultsMesh::of(unsolved).empty());
  QJsonObject past = square();
  past.insert(QStringLiteral("triangles"), QJsonArray{0, 1, 4});
  CHECK(ResultsMesh::of(past).empty());
  QJsonObject short_ = square();
  short_.insert(QStringLiteral("values"), QJsonArray{1.0, 2.0});
  CHECK(ResultsMesh::of(short_).empty());
  CHECK(ResultsMesh().log() == QStringLiteral("Simulation results overlay: none"));
}

void scaleTests() {
  using mitcad::simulate::scaleColor;
  using mitcad::simulate::scaleOf;
  CHECK(same(scaleOf(0.0, 0.0, 10.0), 0.0));
  CHECK(same(scaleOf(10.0, 0.0, 10.0), 1.0));
  CHECK(same(scaleOf(2.5, 0.0, 10.0), 0.25));
  CHECK(same(scaleOf(-5.0, 0.0, 10.0), 0.0));
  CHECK(same(scaleOf(3.0, 3.0, 3.0), 0.5));
  const QColor low(0, 0, 255);
  const QColor mid(0, 255, 0);
  const QColor high(255, 0, 0);
  CHECK(scaleColor(0.0, low, mid, high) == low);
  CHECK(scaleColor(0.5, low, mid, high) == mid);
  CHECK(scaleColor(1.0, low, mid, high) == high);
  const QColor quarter = scaleColor(0.25, low, mid, high);
  CHECK(std::abs(quarter.greenF() - 0.5) < 0.01 && std::abs(quarter.blueF() - 0.5) < 0.01);
  CHECK(mitcad::simulate::legendValue(0.0051234, QStringLiteral("mm")) == QStringLiteral("0.00512 mm"));
}

void legendTests() {
  ResultsMesh mesh = ResultsMesh::of(square());
  mesh.title = QStringLiteral("Von Mises stress, Service");
  const mitcad::simulate::LegendText text = mitcad::simulate::legendText(mesh);
  CHECK(text.title == QStringLiteral("Von Mises stress, Service"));
  CHECK(text.low == QStringLiteral("0 MPa") && text.high == QStringLiteral("61.8 MPa"));
  CHECK(text.footer == QString::fromUtf8("Deformation \xc3\x97" "12.5"));
  CHECK(mitcad::simulate::legendLog(text) ==
        QString::fromUtf8("Simulation legend: Von Mises stress, Service: 0 MPa to 61.8 MPa; Deformation \xc3\x97" "12.5"));
  // A chosen view's legend under its report picture (mitcad#5179).
  CHECK(mitcad::simulate::legendWords(text) == QString::fromUtf8("0 MPa to 61.8 MPa; Deformation \xc3\x97" "12.5"));
  // Undeformed and out of date.
  mesh.scale = 0.0;
  mesh.current = false;
  CHECK(mitcad::simulate::legendText(mesh).footer == QStringLiteral("Undeformed; out of date: the design changed"));
  // Without a title: the quantity's id.
  mesh.title.clear();
  CHECK(mitcad::simulate::legendText(mesh).title == QStringLiteral("von_mises"));
  // A place without a value, a body without a yield strength, is not 0: it
  // is off the scale, and the legend says so.
  CHECK(!mesh.withoutValue);
  QJsonObject unknown = square();
  unknown.insert(QStringLiteral("values"), QJsonArray{0.0, 20.0, 61.8, QJsonValue()});
  const ResultsMesh partly = ResultsMesh::of(unknown);
  CHECK(partly.withoutValue && std::isnan(partly.values.back()));
  CHECK(mitcad::simulate::legendText(partly).footer ==
        QString::fromUtf8("Deformation \xc3\x97" "12.5; gray: not known"));
}

void normalTests() {
  const std::vector<float> normals = mitcad::simulate::vertexNormals(ResultsMesh::of(square()));
  CHECK(normals.size() == 12);
  for (std::size_t v = 0; v < 4; ++v) {
    CHECK(same(normals[v * 3], 0.0) && same(normals[v * 3 + 1], 0.0) && same(normals[v * 3 + 2], 1.0));
  }
}

// The surface's sharp edges (mitcad#6074): a flat square has its border, and
// a wall on one of its sides, made with corners of its own, is joined to it.
void creaseTests() {
  const ResultsMesh flat = ResultsMesh::of(square());
  CHECK(flat.creases == std::vector<int>({0, 1, 0, 3, 1, 2, 2, 3}));
  QJsonObject bent = square();
  bent.insert(QStringLiteral("points"),
              QJsonArray{0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1, 0, 0, 1});
  bent.insert(QStringLiteral("values"), QJsonArray{0, 0, 0, 0, 0, 0, 0, 0});
  bent.insert(QStringLiteral("triangles"), QJsonArray{0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6});
  ResultsMesh corner = ResultsMesh::of(bent);
  // Six open sides and the fold once.
  CHECK(corner.creases.size() == 14);
  CHECK(corner.creases[0] == 0 && corner.creases[1] == 1);
  // The same fold leaning by 14 degrees only is no sharp edge.
  for (const std::size_t vertex : {std::size_t{6}, std::size_t{7}}) {
    corner.points[vertex * 3 + 1] = -1.0f;
    corner.points[vertex * 3 + 2] = 0.25f;
  }
  CHECK(mitcad::simulate::creaseEdges(corner).size() == 12);
  // With the element edges shown they are not needed.
  QJsonObject meshed = square();
  meshed.insert(QStringLiteral("edges"), QJsonArray{0, 1});
  CHECK(ResultsMesh::of(meshed).creases.empty());
}

// Show Mesh's edges and the markers of the lowest and highest values and of
// the worst elements (mitcad#3352).
void markerTests() {
  QJsonObject field = square();
  field.insert(QStringLiteral("min_at"), QJsonArray{0, 0, 0});
  field.insert(QStringLiteral("max_at"), QJsonArray{1, 1, 0});
  ResultsMesh mesh = ResultsMesh::of(field);
  CHECK(mesh.markers.size() == 2);
  CHECK(mesh.markers[0].kind == mitcad::simulate::ResultsMarker::Kind::Lowest);
  CHECK(mesh.markers[1].kind == mitcad::simulate::ResultsMarker::Kind::Highest);
  CHECK(same(mesh.markers[1].x, 1.0) && same(mesh.markers[1].y, 1.0));
  CHECK(mesh.markerLabel(mesh.markers[0]) == QStringLiteral("Min 0 MPa"));
  CHECK(mesh.markerLabel(mesh.markers[1]) == QStringLiteral("Max 61.8 MPa"));
  // Not shown until asked for.
  CHECK(mesh.markersLog() == QStringLiteral("Simulation markers: none"));
  mesh.showMarkers = true;
  CHECK(mesh.markersLog() == QStringLiteral("Simulation markers: Bracket min 0 MPa, max 61.8 MPa"));

  // Show Mesh's answer: edges and the worst elements.
  QJsonObject quality = square();
  quality.insert(QStringLiteral("quantity"), QStringLiteral("element_quality"));
  quality.insert(QStringLiteral("unit"), QString());
  quality.insert(QStringLiteral("edges"), QJsonArray{0, 1, 1, 2, 2, 3, 3, 0});
  quality.insert(QStringLiteral("worst"),
                 QJsonArray{QJsonObject{{QStringLiteral("radius_ratio"), 0.123},
                                        {QStringLiteral("at"), QJsonArray{0.5, 0.5, 0}}},
                            QJsonObject{{QStringLiteral("radius_ratio"), 0.4},
                                        {QStringLiteral("at"), QJsonArray{0.2, 0.5, 0}}}});
  ResultsMesh shown = ResultsMesh::of(quality);
  CHECK(shown.edges.size() == 8);
  CHECK(shown.markers.size() == 2);
  CHECK(shown.markers[0].kind == mitcad::simulate::ResultsMarker::Kind::Worst);
  CHECK(shown.markerLabel(shown.markers[0]) == QStringLiteral("0.12"));
  shown.showMarkers = true;
  CHECK(shown.markersLog() == QStringLiteral("Simulation markers: Bracket 2 worst elements, lowest quality 0.12"));
  // A mesh generated before any solve is shown as well (mitcad#6149); a
  // study neither solved nor meshed shows nothing.
  QJsonObject before = quality;
  before.insert(QStringLiteral("solved"), false);
  CHECK(ResultsMesh::of(before).empty());
  before.insert(QStringLiteral("meshed"), true);
  const ResultsMesh generated = ResultsMesh::of(before);
  CHECK(generated.triangleCount() == shown.triangleCount());
  CHECK(generated.edges.size() == 8);
  CHECK(generated.markers.size() == 2);
  // An edge past the points, or half an edge, refuses the answer.
  QJsonObject past = quality;
  past.insert(QStringLiteral("edges"), QJsonArray{0, 4});
  CHECK(ResultsMesh::of(past).empty());
  QJsonObject odd = quality;
  odd.insert(QStringLiteral("edges"), QJsonArray{0, 1, 2});
  CHECK(ResultsMesh::of(odd).empty());
  // A marker without its three coordinates is left out.
  QJsonObject broken = square();
  broken.insert(QStringLiteral("min_at"), QJsonArray{0, 0});
  CHECK(ResultsMesh::of(broken).markers.empty());
}

// A round spot of 100 MPa on a thick block: 70 MPa 6 mm inside, 46.5 MPa at
// most on the surface, which alone the colors reach.
void hiddenValueTests() {
  QJsonObject field = square();
  field.insert(QStringLiteral("max"), 46.5);
  field.insert(QStringLiteral("max_at"), QJsonArray{1, 1, 0});
  field.insert(QStringLiteral("hidden"),
               QJsonObject{{QStringLiteral("min"), QJsonValue()},
                           {QStringLiteral("max"), QJsonObject{{QStringLiteral("value"), 70.0},
                                                               {QStringLiteral("at"), QJsonArray{0.5, 0.5, -6}},
                                                               {QStringLiteral("body"), QStringLiteral("Block")}}}});
  ResultsMesh mesh = ResultsMesh::of(field);
  CHECK(mesh.markers.size() == 2);
  CHECK(mesh.markers[1].kind == mitcad::simulate::ResultsMarker::Kind::HiddenHighest);
  CHECK(same(mesh.markers[1].z, -6.0));
  CHECK(mesh.markerLabel(mesh.markers[1]) == QStringLiteral("Max inside 70 MPa"));
  CHECK(mesh.hiddenTexts() == QStringList{QStringLiteral("highest inside: 70 MPa")});
  CHECK(mitcad::simulate::legendText(mesh).footer ==
        QString::fromUtf8("Deformation \xc3\x97" "12.5; highest inside: 70 MPa"));
  // The colors' own range stays the surface's.
  CHECK(same(mesh.max, 46.5));
  mesh.showMarkers = true;
  CHECK(mesh.markersLog() == QStringLiteral("Simulation markers: Bracket max 46.5 MPa, hidden max 70 MPa"));
  // A section that misses it.
  mesh.cutTriangles = 1;
  CHECK(mesh.markerLabel(mesh.markers[1]) == QStringLiteral("Max not shown 70 MPa"));
  CHECK(mesh.hiddenTexts() == QStringList{QStringLiteral("highest not shown: 70 MPa")});
  CHECK(ResultsMesh::of(square()).hiddenTexts().isEmpty());
}

// Probes labeled and a section's cut face (mitcad#3881).
void probeAndSectionTests() {
  QJsonObject field = square();
  field.insert(QStringLiteral("probes"),
               QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("P1")},
                                      {QStringLiteral("at"), QJsonArray{0.5, 0.5, 0}},
                                      {QStringLiteral("drawn"), QJsonArray{0.5, 0.5, 0.25}},
                                      {QStringLiteral("value"), 12.3}},
                          QJsonObject{{QStringLiteral("name"), QStringLiteral("P2")},
                                      {QStringLiteral("at"), QJsonArray{9, 9, 9}},
                                      {QStringLiteral("drawn"), QJsonArray{9, 9, 9}},
                                      {QStringLiteral("value"), QJsonValue()}},
                          QJsonObject{{QStringLiteral("name"), QStringLiteral("P3")},
                                      {QStringLiteral("drawn"), QJsonArray{1, 2}}},
                          // In a body without a yield strength.
                          QJsonObject{{QStringLiteral("name"), QStringLiteral("P4")},
                                      {QStringLiteral("body"), QStringLiteral("Lid")},
                                      {QStringLiteral("drawn"), QJsonArray{1, 1, 0}},
                                      {QStringLiteral("value"), QJsonValue()}}});
  field.insert(QStringLiteral("section"), QJsonObject{{QStringLiteral("origin"), QJsonArray{0.5, 0, 0}},
                                                      {QStringLiteral("normal"), QJsonArray{1, 0, 0}},
                                                      {QStringLiteral("cut_triangles"), 1}});
  const ResultsMesh mesh = ResultsMesh::of(field);
  CHECK(!mesh.empty());
  // P3 has no place: left out.
  CHECK(mesh.probes.size() == 3);
  CHECK(mesh.probes[0].hasValue);
  CHECK(same(mesh.probes[0].z, 0.25));
  CHECK(!mesh.probes[1].hasValue);
  CHECK(mesh.probeLabel(mesh.probes[0]) == QStringLiteral("P1 12.3 MPa"));
  CHECK(mesh.probeLabel(mesh.probes[1]) == QStringLiteral("P2 outside the bodies"));
  CHECK(mesh.probeLabel(mesh.probes[2]) == QStringLiteral("P4 no value"));
  CHECK(mesh.probesLog() == QStringLiteral("Simulation probes: Bracket P1 12.3 MPa, P2 outside, P4 no value"));
  CHECK(mesh.cutTriangles == 1);
  CHECK(mesh.sectionLog() == QStringLiteral("Simulation section: Bracket 1 cut triangles"));
  CHECK(ResultsMesh::of(square()).sectionLog() == QStringLiteral("Simulation section: none"));
  CHECK(ResultsMesh::of(square()).probesLog() == QStringLiteral("Simulation probes: none"));
  // A cut face larger than the mesh refuses the answer.
  QJsonObject past = square();
  past.insert(QStringLiteral("section"), QJsonObject{{QStringLiteral("cut_triangles"), 3}});
  CHECK(ResultsMesh::of(past).empty());
}

// The viewer's options (mitcad#5178): bands, a fixed range, iso-surfaces,
// the outline, the results beside, their legend and log lines.
void viewerOptionTests() {
  using mitcad::simulate::bandedScale;
  // Smooth below two bands; else the middle of the band.
  CHECK(same(bandedScale(0.3, 0), 0.3));
  CHECK(same(bandedScale(0.3, 1), 0.3));
  CHECK(same(bandedScale(0.3, 4), 0.375));
  CHECK(same(bandedScale(0.0, 4), 0.125));
  CHECK(same(bandedScale(1.0, 4), 0.875));
  QJsonObject field = square();
  field.insert(QStringLiteral("iso"),
               QJsonArray{QJsonObject{{QStringLiteral("value"), 30.0},
                                      {QStringLiteral("points"), QJsonArray{0, 0, 0, 1, 0, 0, 1, 1, 0}}},
                          // Not whole triangles: left out.
                          QJsonObject{{QStringLiteral("value"), 40.0}, {QStringLiteral("points"), QJsonArray{0, 0}}}});
  field.insert(QStringLiteral("outline"), QJsonArray{0, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1, 0});
  field.insert(QStringLiteral("beside"), QJsonObject{{QStringLiteral("study"), QStringLiteral("Fine")},
                                                     {QStringLiteral("load_case"), QStringLiteral("Service")}});
  ResultsMesh mesh = ResultsMesh::of(field);
  CHECK(!mesh.empty());
  CHECK(mesh.isoSurfaces.size() == 1);
  CHECK(same(mesh.isoSurfaces[0].value, 30.0));
  CHECK(mesh.outline.size() == 12);
  CHECK(mesh.besideStudy == QStringLiteral("Fine"));
  // The automatic range is the values'; a fixed one clamps and bands.
  CHECK(same(mesh.colorAt(61.8), 1.0));
  mesh.fixedRange = true;
  mesh.rangeMin = 0.0;
  mesh.rangeMax = 40.0;
  mesh.bands = 4;
  CHECK(same(mesh.colorAt(61.8), 0.875));
  CHECK(same(mesh.colorAt(15.0), 0.375));
  const mitcad::simulate::LegendText text = mitcad::simulate::legendText(mesh);
  CHECK(text.title == QStringLiteral("von_mises; beside: Fine, Service"));
  CHECK(text.high == QStringLiteral("40 MPa"));
  CHECK(text.footer == QStringLiteral("Deformation ×12.5; fixed range; 4 bands"));
  CHECK(mesh.optionsLog() ==
        QStringLiteral("Simulation view options: Bracket 1 iso-surfaces, outline 2 segments, beside Fine Service, "
                       "fixed range 0 MPa to 40 MPa, 4 bands"));
  CHECK(ResultsMesh::of(square()).optionsLog() == QStringLiteral("Simulation view options: none"));
}

} // namespace

int simulationResultsTests() {
  failures = 0;
  readTests();
  scaleTests();
  legendTests();
  normalTests();
  creaseTests();
  markerTests();
  hiddenValueTests();
  probeAndSectionTests();
  viewerOptionTests();
  return failures;
}
MITCAD_UNIT_TEST(simulationResultsTests);
