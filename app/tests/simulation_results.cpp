// SPDX-License-Identifier: MIT
// The Simulate workspace's results (mitcad#1335, simulate/SimulationResults.hpp):
// the simulation_field query's answer read (and one whose arrays do not
// agree refused), the color scale from the lowest to the highest value,
// the vertex normals and the log line the UI tests read; the other color
// scales and what is drawn over the results (mitcad#6728); a signed field's
// peak in red whichever way it points (mitcad#7529).
#include "UnitTests.hpp"
#include "framework/Theme.hpp"
#include "simulate/NonlinearSteps.hpp"
#include "simulate/PathCurve.hpp"
#include "simulate/ReportPicture.hpp"
#include "simulate/ResultsRangeNote.hpp"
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

// The expected text with its no-break spaces written as underscores: a
// value and its unit stay on one line (mitcad#6603). The log lines have
// ordinary spaces, as the UI tests read them.
QString kept(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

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
  using mitcad::simulate::legendValue;
  CHECK(legendValue(0.0051234, QStringLiteral("mm")) == kept("0.00512_mm"));
  CHECK(legendValue(15.0, QStringLiteral("%")) == kept("15_%"));
  // An angle's sign stands at its number, and a number alone has no space.
  CHECK(legendValue(4.5, QStringLiteral("°")) == QStringLiteral("4.5°"));
  CHECK(legendValue(0.71, QString()) == QStringLiteral("0.71"));
}

void legendTests() {
  ResultsMesh mesh = ResultsMesh::of(square());
  mesh.title = QStringLiteral("Von Mises stress, Service");
  const mitcad::simulate::LegendText text = mitcad::simulate::legendText(mesh);
  CHECK(text.title == QStringLiteral("Von Mises stress, Service"));
  CHECK(text.low == kept("0_MPa") && text.high == kept("61.8_MPa"));
  CHECK(text.footer == QString::fromUtf8("Deformation \xc3\x97" "12.5"));
  CHECK(mitcad::simulate::legendLog(text) ==
        QString::fromUtf8("Simulation legend: Von Mises stress, Service: 0 MPa to 61.8 MPa; Deformation \xc3\x97" "12.5"));
  // A chosen view's legend under its report picture (mitcad#5179).
  CHECK(mitcad::simulate::legendWords(text) == kept("0_MPa to 61.8_MPa; Deformation \xc3\x97" "12.5"));
  // A bar that stands says each on a line of its own (mitcad#8158).
  mesh.quantityTitle = QStringLiteral("Von Mises stress");
  mesh.caseTitle = QStringLiteral("Load case: Service");
  CHECK(mitcad::simulate::legendText(mesh).heading ==
        QStringList({QStringLiteral("Von Mises stress"), QStringLiteral("Load case: Service"), QStringLiteral("Study: Bracket")}));
  CHECK(mitcad::simulate::legendText(mesh).title == text.title);
  // Without a deformation (a flow study's), and a title with a value in it.
  ResultsMesh rigid = mesh;
  rigid.rigid = true;
  rigid.title = kept("Time to reach 30_°C");
  const mitcad::simulate::LegendText plain = mitcad::simulate::legendText(rigid);
  CHECK(mitcad::simulate::legendWords(plain) == kept("0_MPa to 61.8_MPa"));
  CHECK(mitcad::simulate::legendLog(plain) ==
        QStringLiteral("Simulation legend: Time to reach 30 °C: 0 MPa to 61.8 MPa"));
  // Undeformed and out of date.
  mesh.scale = 0.0;
  mesh.current = false;
  CHECK(mitcad::simulate::legendText(mesh).footer == QStringLiteral("Undeformed; out of date: the design changed"));
  // A load step of a study that is still being solved (mitcad#6969): the
  // share of the load it carries, not how far the solve is.
  QJsonObject running = square();
  running.insert(QStringLiteral("so_far"), QJsonObject{{QStringLiteral("steps"), 4},
                                                       {QStringLiteral("load"), 0.4},
                                                       {QStringLiteral("shown"), 0.3}});
  const mitcad::simulate::LegendText soFar = mitcad::simulate::legendText(ResultsMesh::of(running));
  CHECK(soFar.footer == QString::fromUtf8("Deformation \xc3\x97" "12.5; load ") +
                            kept("30_% of the full load, still solving"));
  CHECK(mitcad::simulate::legendLog(soFar).endsWith(QStringLiteral("; load 30 % of the full load, still solving")));
  CHECK(!text.footer.contains(QStringLiteral("solving")));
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
  CHECK(mesh.markerLabel(mesh.markers[0]) == kept("Min 0_MPa"));
  CHECK(mesh.markerLabel(mesh.markers[1]) == kept("Max 61.8_MPa"));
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
  CHECK(mesh.markerLabel(mesh.markers[1]) == kept("Max inside 70_MPa"));
  CHECK(mesh.hiddenTexts() == QStringList{kept("highest inside: 70_MPa")});
  CHECK(mitcad::simulate::legendText(mesh).footer ==
        kept("Deformation \xc3\x97" "12.5; highest inside: 70_MPa"));
  CHECK(mitcad::simulate::legendLog(mitcad::simulate::legendText(mesh))
            .endsWith(QStringLiteral("; highest inside: 70 MPa")));
  // The colors' own range stays the surface's.
  CHECK(same(mesh.max, 46.5));
  mesh.showMarkers = true;
  CHECK(mesh.markersLog() == QStringLiteral("Simulation markers: Bracket max 46.5 MPa, hidden max 70 MPa"));
  // A section that misses it.
  mesh.cutTriangles = 1;
  CHECK(mesh.markerLabel(mesh.markers[1]) == kept("Max not shown 70_MPa"));
  CHECK(mesh.hiddenTexts() == QStringList{kept("highest not shown: 70_MPa")});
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
  CHECK(mesh.probeLabel(mesh.probes[0]) == kept("P1 12.3_MPa"));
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

// A result's chart along a path (mitcad#8145): its name and unit, its signs, a
// gap where the path leaves the bodies, and the path where the shape is drawn.
void pathCurveTests() {
  using namespace mitcad::simulate;
  const Units inch = unitsFor(QStringLiteral("in"));
  QJsonObject answer{{QStringLiteral("solved"), true},
                     {QStringLiteral("distance"), QJsonArray{0.0, 25.4, 50.8}},
                     {QStringLiteral("values"), QJsonArray{-2.54, QJsonValue(), 5.08}},
                     {QStringLiteral("min"), -2.54},
                     {QStringLiteral("max"), 5.08},
                     {QStringLiteral("points"), QJsonArray{0, 0, 0, 1, 0, 0, 2, 0, 0}}};
  const ResultCurve moved = pathCurve(answer, QStringLiteral("Displacement Z"),
                                      legendUnit(QStringLiteral("displacement_z"), inch), inch.length, QString());
  CHECK(moved.chart.xTitle == QStringLiteral("Distance along the path (in)") &&
        moved.chart.yTitle == QStringLiteral("Displacement Z (in)"));
  CHECK(moved.chart.gaps && moved.chart.series.size() == 1 && moved.chart.series[0].points.size() == 3);
  CHECK(same(moved.chart.series[0].points[0].y(), -0.1) && std::isnan(moved.chart.series[0].points[1].y()) &&
        same(moved.chart.series[0].points[2].x(), 2.0));
  CHECK(moved.text == kept("Lowest -0.1_in, highest 0.2_in"));
  // A number without a unit has its name alone.
  const ResultCurve factor = pathCurve(answer, QStringLiteral("Safety factor"),
                                       legendUnit(QStringLiteral("safety_factor"), inch), inch.length, QString());
  CHECK(factor.chart.yTitle == QStringLiteral("Safety factor") &&
        factor.text == QStringLiteral("Lowest -2.54, highest 5.08"));
  // On the deformed shape, with its places at rest; as it is without one.
  FlowScene still;
  markPath(still, answer);
  CHECK(still.path.size() == 3 && still.pathAtRest.empty() && still.marks.size() == 1);
  answer.insert(QStringLiteral("drawn"), QJsonArray{0, 0, 4, 1, 0, 5, 2, 0, 6});
  FlowScene bent;
  markPath(bent, answer);
  CHECK(bent.path.front() == (FlowPoint3{0.0, 0.0, 4.0}) && bent.marks.front().at == bent.path.front());
  CHECK(bent.pathAtRest.size() == 3 && bent.pathAtRest[2] == (FlowPoint3{2.0, 0.0, 0.0}));
  // No value anywhere: said, and no empty chart.
  answer.insert(QStringLiteral("min"), QJsonValue());
  answer.insert(QStringLiteral("max"), QJsonValue());
  const ResultCurve outside = pathCurve(answer, QString(), {}, inch.length, QStringLiteral("outside"));
  CHECK(outside.chart.isEmpty() && outside.text == QStringLiteral("outside"));
  CHECK(isContactQuantity(QStringLiteral("contact_gap")) && !isContactQuantity(QStringLiteral("von_mises")));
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
  CHECK(text.high == kept("40_MPa"));
  CHECK(text.footer == QStringLiteral("Deformation ×12.5; fixed range; 4 bands"));
  CHECK(mesh.optionsLog() ==
        QStringLiteral("Simulation view options: Bracket 1 iso-surfaces, outline 2 segments, beside Fine Service, "
                       "fixed range 0 MPa to 40 MPa, 4 bands"));
  CHECK(ResultsMesh::of(square()).optionsLog() == QStringLiteral("Simulation view options: none"));
  // Each element's own values are named as such (mitcad#8205); the averages are not.
  QJsonObject own = square();
  own.insert(QStringLiteral("averaging"), QStringLiteral("unaveraged"));
  CHECK(ResultsMesh::of(own).optionsLog() == QStringLiteral("Simulation view options: Bracket unaveraged"));
  CHECK(mitcad::simulate::legendText(ResultsMesh::of(own)).title == QStringLiteral("von_mises (unaveraged)"));
  own.insert(QStringLiteral("averaging"), QStringLiteral("averaged"));
  CHECK(mitcad::simulate::legendText(ResultsMesh::of(own)).title == QStringLiteral("von_mises"));
  // Only the study beside is out of date (mitcad#6634).
  CHECK(mesh.besideCurrent);
  mesh.besideCurrent = false;
  CHECK(mitcad::simulate::legendText(mesh).footer.endsWith(
      QStringLiteral("; Fine out of date: the design changed")));
  mesh.besideStudy = mesh.study;
  CHECK(!mitcad::simulate::legendText(mesh).footer.contains(QStringLiteral("out of date")));
}

// What is drawn over the results, and their other colors (mitcad#6728).
void overlayTests() {
  using namespace mitcad::simulate;
  QJsonObject field = square();
  field.insert(QStringLiteral("mesh_edges"), QJsonArray{0, 1, 1, 2, 2, 3, 3, 0, 0, 2});
  field.insert(QStringLiteral("grid"), QJsonArray{0, 1, 3, 2});
  QJsonObject wall{{QStringLiteral("kind"), QStringLiteral("support")},
                   {QStringLiteral("name"), QStringLiteral("Wall")},
                   {QStringLiteral("type"), QStringLiteral("fixed")},
                   {QStringLiteral("triangles"), QJsonArray()},
                   {QStringLiteral("segments"), QJsonArray()},
                   {QStringLiteral("points"), QJsonArray()},
                   {QStringLiteral("anchors"), QJsonArray()},
                   {QStringLiteral("arrows"), QJsonArray()}};
  field.insert(QStringLiteral("glyphs"), QJsonArray{wall});
  ResultsMesh mesh = ResultsMesh::of(field);
  CHECK(mesh.elementEdges == std::vector<int>({0, 1, 1, 2, 2, 3, 3, 0, 0, 2}));
  CHECK(mesh.grid == std::vector<int>({0, 1, 3, 2}));
  CHECK(mesh.glyphs.glyphs.size() == 1);
  CHECK(mesh.optionsLog() == QStringLiteral("Simulation view options: Bracket mesh edges 5, grid 2, 1 supports, 0 loads"));
  // A line to a vertex there is not leaves its lines out, not the results.
  field.insert(QStringLiteral("grid"), QJsonArray{0, 4});
  CHECK(!ResultsMesh::of(field).empty());
  CHECK(ResultsMesh::of(field).grid.empty());
  // Without being asked for there are none.
  CHECK(ResultsMesh::of(square()).elementEdges.empty() && ResultsMesh::of(square()).glyphs.empty());

  // The scales: their keys, any other text the default.
  for (const ColorScale scale : {ColorScale::BlueToViolet, ColorScale::GreenToRed, ColorScale::Thermal,
                                 ColorScale::Rainbow, ColorScale::Viridis}) {
    CHECK(colorScaleOf(colorScaleKey(scale)) == scale);
  }
  CHECK(colorScaleKey(ColorScale::GreenToRed) == QStringLiteral("green_to_red"));
  CHECK(colorScaleOf(QString()) == ColorScale::BlueToViolet);
  CHECK(colorScaleOf(QStringLiteral("rainbow")) == ColorScale::Rainbow);
  CHECK(colorScaleOf(QStringLiteral("viridis")) == ColorScale::Viridis);
  CHECK(colorScaleOf(QStringLiteral("not_a_palette")) == ColorScale::BlueToViolet);
  // The default says nothing; another its name in a report's caption and the
  // log, not on the bar, which has its colors (mitcad#7830).
  mesh = ResultsMesh::of(square());
  CHECK(legendText(mesh).palette.isEmpty());
  const QString footer = legendText(mesh).footer;
  mesh.colorScale = ColorScale::GreenToRed;
  CHECK(legendWords(legendText(mesh)).endsWith(QStringLiteral("12.5; palette: Traffic Palette")));
  CHECK(legendText(mesh).footer == footer);
  CHECK(mesh.optionsLog() == QStringLiteral("Simulation view options: Bracket colors green_to_red"));
  // Bodies that do not deform (a fatigue study's life) say it too.
  mesh.rigid = true;
  mesh.colorScale = ColorScale::Thermal;
  CHECK(legendText(mesh).footer.isEmpty());
  CHECK(legendWords(legendText(mesh)).endsWith(QStringLiteral("; palette: Thermal")));

  // Colors evenly spaced along a scale; three of them as the scale has always
  // mixed them.
  const std::vector<QColor> stops = {QColor(0, 0, 0), QColor(255, 0, 0), QColor(255, 255, 0), QColor(255, 255, 255)};
  CHECK(scaleColor(0.0, stops) == stops.front());
  CHECK(scaleColor(1.0, stops) == stops.back());
  CHECK(scaleColor(7.0, stops) == stops.back());
  CHECK(std::abs(scaleColor(0.5, stops).greenF() - 0.5) < 0.01 && std::abs(scaleColor(0.5, stops).redF() - 1.0) < 0.01);
  CHECK(!scaleColor(0.5, std::vector<QColor>()).isValid());
  const std::vector<QColor> three = {QColor(0, 0, 255), QColor(0, 255, 0), QColor(255, 0, 0)};
  for (int k = 0; k <= 20; ++k) {
    const QColor now = scaleColor(k / 20.0, three);
    const QColor before = scaleColor(k / 20.0, three[0], three[1], three[2]);
    CHECK(std::abs(now.redF() - before.redF()) < 1e-3f && std::abs(now.greenF() - before.greenF()) < 1e-3f &&
          std::abs(now.blueF() - before.blueF()) < 1e-3f);
  }
}

// A signed field of `low` to `high` in Traffic Palette, both marked.
ResultsMesh signedField(const char* quantity, double low, double high) {
  QJsonObject field = square();
  field.insert(QStringLiteral("quantity"), QString::fromLatin1(quantity));
  field.insert(QStringLiteral("unit"), QStringLiteral("mm"));
  field.insert(QStringLiteral("scale"), 1.0);
  field.insert(QStringLiteral("min"), low);
  field.insert(QStringLiteral("max"), high);
  field.insert(QStringLiteral("values"), QJsonArray{low, high, 0.0, low});
  field.insert(QStringLiteral("min_at"), QJsonArray{0, 0, 0});
  field.insert(QStringLiteral("max_at"), QJsonArray{1, 0, 0});
  ResultsMesh mesh = ResultsMesh::of(field);
  mesh.colorScale = mitcad::simulate::ColorScale::GreenToRed;
  mesh.showMarkers = true;
  return mesh;
}

// Traffic Palette of a signed quantity has red on the value farthest from zero
// (mitcad#7529), whichever way it points; the values keep their signs.
void magnitudeTests() {
  using namespace mitcad::simulate;
  using mitcad::ColorRole;
  using mitcad::viewColor;
  const QColor green = viewColor(ColorRole::SimulationGreen, false);
  const QColor red = viewColor(ColorRole::SimulationRed, false);

  // The reported load step: the top pressed down by 0.75 mm, the held bottom
  // up by next to nothing.
  ResultsMesh reported = signedField("displacement_z", -0.75, 0.000524);
  reported.title = QStringLiteral("Displacement Z, Step 15");
  CHECK(same(reported.colorAt(-0.75), 1.0) && reported.colorAt(0.000524) < 0.001);
  CHECK(reported.markers.size() == 2);
  if (reported.markers.size() == 2) {
    CHECK(reported.markerColor(reported.markers[0], false) == red);
    CHECK(reported.markerColor(reported.markers[1], false).green() - green.green() <= 1);
    CHECK(reported.markerLabel(reported.markers[0]) == kept("Min -0.75_mm"));
    CHECK(reported.markerLabel(reported.markers[1]) == kept("Max 0.000524_mm"));
  }
  ResultsProbe probe;
  probe.name = QStringLiteral("P1");
  probe.value = -0.75;
  probe.hasValue = true;
  CHECK(reported.probeLabel(probe) == kept("P1 -0.75_mm"));
  // The legend, its values in the report, the report's table and the panel.
  const LegendText text = legendText(reported);
  CHECK(text.title == QStringLiteral("Displacement Z, Step 15 (magnitude)"));
  CHECK(text.low == kept("0_mm") && text.high == kept("0.75_mm"));
  const std::vector<ScaleTick> ticks = scaleTicks(reported);
  CHECK(ticks.size() == 5 && ticks[2].text == QStringLiteral("0.375"));
  const auto table = reportValues(reported);
  CHECK(table.size() == 2 && table[0].second == kept("-0.75_mm") && table[1].second == kept("0.000524_mm"));
  CHECK(resultsRangeNote(reported, true) ==
        kept("Magnitude 0_mm (green) to 0.75_mm (red); deformation \xc3\x97" "1\n"
             "Lowest value -0.75_mm, highest 0.000524_mm"));

  // Each signed field: either sign the larger, equal ones alike, all negative.
  for (const char* quantity : {"displacement_x", "displacement_y", "displacement_z", "stress_xx", "stress_yy",
                               "stress_zz", "stress_xy", "stress_yz", "stress_zx", "max_principal", "mid_principal",
                               "min_principal"}) {
    const ResultsMesh up = signedField(quantity, -2.0, 8.0);
    CHECK(same(up.colorAt(8.0), 1.0) && same(up.colorAt(-2.0), 0.25) && same(up.colorAt(0.0), 0.0));
    const ResultsMesh even = signedField(quantity, -5.0, 5.0);
    CHECK(same(even.colorAt(-5.0), 1.0) && same(even.colorAt(5.0), 1.0));
    const ResultsMesh down = signedField(quantity, -8.0, -2.0);
    CHECK(same(down.colorAt(-8.0), 1.0) && same(down.colorAt(-2.0), 0.25));
  }
  // Between corners of -4 and 4 the value passes zero: the triangles are cut
  // there, the shared edge once; one with a corner at zero into two.
  ResultsMesh bent = signedField("stress_xx", -4.0, 4.0);
  bent.values = {-4.0f, 4.0f, 12.0f, 0.0f};
  const ColoredSurface surface = bent.coloredSurface(0);
  CHECK(surface.triangles == std::vector<int>({0, 4, 5, 4, 1, 2, 4, 2, 5, 3, 0, 5, 3, 5, 2}));
  CHECK(surface.zeros.size() == 2);
  if (surface.zeros.size() == 2) {
    CHECK(surface.zeros[0].from == 0 && surface.zeros[0].to == 1 && same(surface.zeros[0].share, 0.5));
    CHECK(surface.zeros[1].from == 0 && surface.zeros[1].to == 2 && same(surface.zeros[1].share, 0.25));
  }
  // Not where the colors go by the signed value.
  const std::vector<QColor> cutColors = bent.surfaceColors(surface, false);
  CHECK(cutColors.size() == 6 && cutColors[0] == cutColors[1] && cutColors[4] == green && cutColors[5] == green);
  bent.colorScale = ColorScale::Thermal;
  CHECK(bent.coloredSurface(0).triangles == bent.triangles && bent.coloredSurface(0).zeros.empty());
  // Nothing moved: no peak, in the bar neither.
  ResultsMesh still = signedField("displacement_x", 0.0, 0.0);
  still.scale = 0.0;
  CHECK(same(still.colorAt(0.0), 0.0) && still.scaleColors(false) == std::vector<QColor>(4, green));
  CHECK(resultsRangeNote(still, true).startsWith(kept("Every value is 0_mm (green)\n")));

  // Fixed: the magnitudes the typed range covers, the ones past it clipped;
  // Bands flat after that.
  ResultsMesh fixed = signedField("stress_xx", -90.0, 40.0);
  fixed.fixedRange = true;
  fixed.rangeMin = -50.0;
  fixed.rangeMax = 20.0;
  CHECK(same(fixed.colorMin(), 0.0) && same(fixed.colorMax(), 50.0));
  CHECK(same(fixed.colorAt(-90.0), 1.0) && same(fixed.colorAt(-25.0), 0.5) && same(fixed.colorAt(25.0), 0.5));
  fixed.rangeMax = -10.0;
  CHECK(same(fixed.colorMin(), 10.0) && same(fixed.colorMax(), 50.0));
  CHECK(same(fixed.colorAt(-30.0), 0.5) && same(fixed.colorAt(5.0), 0.0));
  fixed.bands = 4;
  CHECK(same(fixed.colorAt(-90.0), 0.875) && same(fixed.colorAt(-31.0), 0.625) && same(fixed.colorAt(31.0), 0.625));
  CHECK(scaleTicks(fixed).size() == 4 && scaleTicks(fixed)[0].text == QStringLiteral("15"));

  // A value a section leaves out, past the colors: red, with its sign.
  ResultsMesh cut = signedField("stress_zz", -10.0, 30.0);
  cut.cutTriangles = 1;
  ResultsMarker hidden;
  hidden.kind = ResultsMarker::Kind::HiddenLowest;
  hidden.value = -70.0;
  CHECK(cut.markerColor(hidden, false) == red && cut.markerLabel(hidden) == kept("Min not shown -70_mm"));

  // Beside: one range over both (the query's lowest and highest are of both),
  // and an iso-surface typed with its sign in its magnitude's color.
  ResultsMesh both = signedField("displacement_y", -4.0, 1.0);
  both.title = QStringLiteral("Displacement Y");
  both.besideStudy = QStringLiteral("Fine");
  ResultsIso iso;
  iso.value = -2.0;
  both.isoSurfaces.push_back(iso);
  CHECK(legendText(both).title == QStringLiteral("Displacement Y (magnitude); beside: Fine"));
  CHECK(same(both.colorAt(1.0), 0.25) && same(both.colorAt(both.isoSurfaces[0].value), 0.5));

  // The load steps one after another share the largest value of them all.
  const StepAnimation steps({signedField("displacement_z", -0.25, 0.1), signedField("displacement_z", -0.75, 0.0)});
  CHECK(same(steps.frame(0).colorAt(-0.25), 1.0 / 3.0) && same(steps.frame(0).colorMax(), 0.75));

  // The other scales, and quantities without a direction, are as they were.
  reported.colorScale = ColorScale::BlueToViolet;
  CHECK(same(reported.colorAt(-0.75), 0.0) && legendText(reported).low == kept("-0.75_mm"));
  CHECK(!signedField("displacement", 0.0, 3.0).byMagnitude() && !signedField("temperature", -5.0, 3.0).byMagnitude());
}

// Traffic Palette has red on the values to mind (mitcad#6725): the highest
// stress, the lowest safety factor. The other scales never turn round.
void scaleDirectionTests() {
  using namespace mitcad::simulate;
  using mitcad::ColorRole;
  using mitcad::viewColor;
  ResultsMesh mesh = ResultsMesh::of(square());
  mesh.quantity = QStringLiteral("von_mises");
  for (const bool dark : {false, true}) {
    const std::vector<QColor> usual = {viewColor(ColorRole::SimulationLow, dark),
                                       viewColor(ColorRole::SimulationMid, dark),
                                       viewColor(ColorRole::SimulationHigh, dark)};
    const std::vector<QColor> rising = {
        viewColor(ColorRole::SimulationGreen, dark), viewColor(ColorRole::SimulationYellow, dark),
        viewColor(ColorRole::SimulationOrange, dark), viewColor(ColorRole::SimulationRed, dark)};
    ResultsMesh safety = mesh;
    safety.quantity = QStringLiteral("safety_factor");
    CHECK(mesh.scaleColors(dark) == usual && safety.scaleColors(dark) == usual);
    ResultsMesh stress = mesh;
    stress.colorScale = safety.colorScale = ColorScale::GreenToRed;
    CHECK(stress.scaleColors(dark) == rising);
    CHECK(safety.scaleColors(dark) == std::vector<QColor>(rising.rbegin(), rising.rend()));
    stress.colorScale = safety.colorScale = ColorScale::Thermal;
    CHECK(stress.scaleColors(dark).size() == 5 && stress.scaleColors(dark) == safety.scaleColors(dark));
    // Rainbow Palette and Purple to Yellow Palette go by the signed value and
    // never turn round (mitcad#7830).
    for (const ColorScale palette : {ColorScale::Rainbow, ColorScale::Viridis}) {
      stress.colorScale = safety.colorScale = palette;
      CHECK(stress.scaleColors(dark).size() == 5 && stress.scaleColors(dark) == safety.scaleColors(dark));
      ResultsMesh down = signedField("displacement_z", -0.75, 0.25);
      down.colorScale = palette;
      CHECK(same(down.colorAt(-0.75), 0.0) && same(down.colorAt(0.25), 1.0));
      CHECK(down.markerColor(down.markers[0], dark) == down.scaleColors(dark).front());
    }
  }
  // The panel names the colors at the ends, on the deformed bodies and on those
  // at rest: the last word in brackets is the last color's.
  mesh.scale = 0.0;
  mesh.colorScale = ColorScale::Rainbow;
  CHECK(resultsRangeNote(mesh, true) == kept("Lowest 0_MPa (blue) to highest 61.8_MPa (red)"));
  mesh.colorScale = ColorScale::Viridis;
  CHECK(resultsRangeNote(mesh, true) == kept("Lowest 0_MPa (purple) to highest 61.8_MPa (yellow)"));
  mesh.scale = 12.5;
  CHECK(resultsRangeNote(mesh, true) ==
        kept("Lowest 0_MPa (purple) to highest 61.8_MPa (yellow); deformation \xc3\x97" "12.5"));
  mesh.colorScale = ColorScale::Rainbow;
  CHECK(resultsRangeNote(mesh, true) ==
        kept("Lowest 0_MPa (blue) to highest 61.8_MPa (red); deformation \xc3\x97" "12.5"));
  for (const char* low : {"safety_factor", "print_safety", "material_safety", "layer_safety", "life",
                          "fatigue_safety_factor", "stall_margin"}) {
    CHECK(lowIsWorse(QString::fromLatin1(low)));
  }
  for (const char* high : {"von_mises", "displacement", "damage", "temperature", "section_lift"}) {
    CHECK(!lowIsWorse(QString::fromLatin1(high)));
  }
  // The caption and the log name it as the bar runs.
  mesh.quantity = QStringLiteral("safety_factor");
  mesh.colorScale = ColorScale::GreenToRed;
  CHECK(legendWords(legendText(mesh)).endsWith(QStringLiteral("; palette: Traffic Palette (reversed)")));
  CHECK(mesh.optionsLog() == QStringLiteral("Simulation view options: Bracket colors red_to_green"));
  mesh.rigid = true;
  CHECK(legendText(mesh).palette == QStringLiteral("Traffic Palette (reversed)"));
  magnitudeTests();
}

// Grid Size when Grid is first ticked (mitcad#6728): a round length, about a
// tenth of the longest side, in the design's unit.
void gridSizeTests() {
  using mitcad::simulate::gridSizeFor;
  ResultsMesh mesh;
  CHECK(same(gridSizeFor(mesh, 1.0), 0.0));
  mesh.points = {0.0f, 0.0f, 0.0f, 100.0f, 20.0f, 10.0f};
  CHECK(same(gridSizeFor(mesh, 1.0), 10.0));
  CHECK(same(gridSizeFor(mesh, 25.4), 0.5)); // 100 mm is 3.94 in
  mesh.points = {0.0f, 0.0f, 0.0f, 240.0f, 20.0f, 10.0f};
  CHECK(same(gridSizeFor(mesh, 1.0), 20.0));
  mesh.points = {-3.0f, 0.0f, 0.0f, 3.0f, 2.0f, 1.0f};
  CHECK(same(gridSizeFor(mesh, 1.0), 0.5));
  mesh.points = {5.0f, 5.0f, 5.0f};
  CHECK(same(gridSizeFor(mesh, 1.0), 0.0));
}

} // namespace

int simulationResultsTests() {
  failures = 0;
  overlayTests();
  scaleDirectionTests();
  gridSizeTests();
  readTests();
  scaleTests();
  legendTests();
  normalTests();
  creaseTests();
  markerTests();
  hiddenValueTests();
  probeAndSectionTests();
  pathCurveTests();
  viewerOptionTests();
  return failures;
}
MITCAD_UNIT_TEST(simulationResultsTests);
