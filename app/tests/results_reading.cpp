// SPDX-License-Identifier: MIT
// What the pointer reads on a structural study's results (mitcad#8205,
// simulate/ResultsReading.hpp): the frontmost element of the drawn shape, on
// each side of a node two elements share, a face behind it only from its own
// side or through a cut; the nearest node with its values in the design's
// units, whatever the deformation's scale; and what the model is asked.
#include "UnitTests.hpp"
#include "simulate/ResultsReading.hpp"
#include "simulate/SimulationResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "results_reading.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::simulate::ElementReading;
using mitcad::simulate::ReadingLine;
using mitcad::simulate::ResultsHit;
using mitcad::simulate::ResultsMesh;

bool same(double a, double b) { return std::abs(a - b) < 1e-6 * std::max(1.0, std::abs(b)); }

// The top of two elements, 7 and 9, that meet at x = 1, drawn moved up to
// z = 5, and the bottom of an element 4 under both at z = 0.
QJsonObject picture() {
  return {{QStringLiteral("study"), QStringLiteral("Bracket")},
          {QStringLiteral("solved"), true},
          {QStringLiteral("load_case"), QStringLiteral("Service")},
          {QStringLiteral("quantity"), QStringLiteral("stress_xx")},
          {QStringLiteral("averaging"), QStringLiteral("unaveraged")},
          {QStringLiteral("unit"), QStringLiteral("MPa")},
          {QStringLiteral("results"), QStringLiteral("key1")},
          {QStringLiteral("scale"), 50.0},
          {QStringLiteral("points"), QJsonArray{0, 0, 5, 1, 0, 5, 0, 1, 5, 1, 0, 5, 2, 0, 5, 1, 1, 5,
                                                0, 0, 0, 2, 0, 0, 0, 2, 0}},
          {QStringLiteral("values"), QJsonArray{100, 100, 100, 200, 200, 200, 50, 50, 50}},
          {QStringLiteral("triangles"), QJsonArray{0, 1, 2, 3, 4, 5, 6, 8, 7}},
          {QStringLiteral("elements"), QJsonArray{7, 9, 4}}};
}

ReadingLine down(double x, double y) {
  ReadingLine line;
  line.from = {x, y, 100.0};
  line.along = {0.0, 0.0, -1.0};
  return line;
}

// The element under the line; -1 for none.
int elementAt(const ResultsMesh& mesh, const ReadingLine& line) {
  const ResultsHit hit = mitcad::simulate::frontHit(mesh, line);
  return hit.triangle < 0 ? -1 : mesh.elements.at(static_cast<std::size_t>(hit.triangle));
}

void hitTests() {
  const ResultsMesh mesh = ResultsMesh::of(picture());
  CHECK(mesh.elements.size() == 3 && mesh.unaveraged);
  // On each side of the shared node at (1, 0, 5).
  CHECK(elementAt(mesh, down(0.9, 0.05)) == 7);
  CHECK(elementAt(mesh, down(1.05, 0.05)) == 9);
  const ResultsHit hit = mitcad::simulate::frontHit(mesh, down(0.9, 0.05));
  CHECK(same(hit.at[0], 0.9) && same(hit.at[1], 0.05) && same(hit.at[2], 5.0));
  // The bottom is behind them, seen where they are not and from below.
  CHECK(elementAt(mesh, down(0.9, 0.9)) == 4);
  CHECK(elementAt(mesh, down(3.0, 3.0)) == -1);
  ReadingLine up = down(0.9, 0.05);
  up.from[2] = -100.0;
  up.along[2] = 1.0;
  CHECK(elementAt(mesh, up) == 4);
  // Behind the eye nothing is seen; a cut takes the top away.
  ReadingLine close = down(0.9, 0.05);
  close.least = 97.0;
  CHECK(elementAt(mesh, close) == 4);
  ReadingLine cut = down(0.9, 0.05);
  cut.cuts = {{{0.0, 0.0, -1.0, 3.0}}};
  CHECK(elementAt(mesh, cut) == 4);
  // Of planes that cut out a box together, one alone takes nothing away.
  cut.cuts = {{{0.0, 0.0, -1.0, 3.0}, {1.0, 0.0, 0.0, 0.0}}};
  CHECK(elementAt(mesh, cut) == 7);
}

void readingTests() {
  ResultsMesh mesh = ResultsMesh::of(picture());
  mesh.quantityTitle = QStringLiteral("Stress XX");
  // The shared node and another, each side with its own stress there.
  const auto answer = [](double stress, double strain) {
    return QJsonObject{{QStringLiteral("unit"), QStringLiteral("MPa")},
                       {QStringLiteral("drawn"), QJsonArray{1, 0, 5, 0, 1, 5}},
                       {QStringLiteral("von_mises"), QJsonArray{stress, 1.0}},
                       {QStringLiteral("equivalent_strain"), QJsonArray{strain, 0.5}},
                       {QStringLiteral("displacement"), QJsonArray{0.1, 0.2}},
                       {QStringLiteral("values"), QJsonArray{-stress, QJsonValue()}}};
  };
  const auto metric = mitcad::simulate::unitsFor(QStringLiteral("mm"));
  const auto words = [&mesh](const ElementReading& reading, int node) {
    return mitcad::simulate::readingLines(reading, node, mesh).join(QLatin1Char('|')).replace(QChar(0x00A0), QLatin1Char(' '));
  };
  const ElementReading left = ElementReading::of(answer(100.0, 0.001), metric);
  const ElementReading right = ElementReading::of(answer(200.0, 0.003), metric);
  CHECK(left.nearest({0.9, 0.05, 5.0}) == 0 && left.nearest({0.1, 0.8, 5.0}) == 1);
  CHECK(words(left, 0) == QStringLiteral("Stress XX: -100 MPa|Von Mises stress: 100 MPa|"
                                         "Equivalent strain: 0.001|Displacement: 0.1 mm"));
  CHECK(words(right, 0) == QStringLiteral("Stress XX: -200 MPa|Von Mises stress: 200 MPa|"
                                          "Equivalent strain: 0.003|Displacement: 0.1 mm"));
  // One of the three is not said twice; what is not known is left out.
  mesh.quantity = QStringLiteral("von_mises");
  CHECK(words(left, 0).startsWith(QStringLiteral("Von Mises stress: 100 MPa|Equivalent")));
  QJsonObject beam = answer(100.0, 0.0);
  beam.insert(QStringLiteral("equivalent_strain"), QJsonValue());
  CHECK(!ElementReading::of(beam, metric).nodes.front().strain);
  CHECK(!words(ElementReading::of(beam, metric), 0).contains(QStringLiteral("strain")));
  // An inch design, beside the first results.
  const ElementReading inch = ElementReading::of(answer(100.0, 0.001), mitcad::simulate::unitsFor(QStringLiteral("in")), 30.0);
  CHECK(std::abs(inch.nodes[0].vonMises - 14503.77) < 0.01 && same(inch.nodes[0].displacement, 0.1 / 25.4));
  CHECK(same(inch.nodes[0].at[0], 31.0) && *inch.nodes[0].strain == 0.001);
  CHECK(words(inch, 0).contains(QStringLiteral(" psi")) && words(inch, 0).endsWith(QStringLiteral(" in")));
  // Lists that do not agree are no reading.
  QJsonObject broken = answer(1.0, 1.0);
  broken.insert(QStringLiteral("displacement"), QJsonArray{0.1});
  CHECK(ElementReading::of(broken, metric).nodes.empty() && ElementReading::of(broken, metric).nearest({}) == -1);
}

void askingTests() {
  QJsonObject field = picture();
  const QJsonObject alone = mitcad::simulate::elementQuery(ResultsMesh::of(field), 1);
  CHECK(alone.value(QStringLiteral("study")) == QStringLiteral("Bracket"));
  CHECK(alone.value(QStringLiteral("load_case")) == QStringLiteral("Service"));
  CHECK(alone.value(QStringLiteral("element")).toInt() == 9);
  CHECK(alone.value(QStringLiteral("averaging")) == QStringLiteral("unaveraged"));
  CHECK(alone.value(QStringLiteral("results")) == QStringLiteral("key1"));
  // The last triangle is of another study shown beside.
  field.insert(QStringLiteral("averaging"), QStringLiteral("averaged"));
  field.insert(QStringLiteral("beside"),
               QJsonObject{{QStringLiteral("study"), QStringLiteral("Fine")},
                           {QStringLiteral("load_case"), QStringLiteral("Lift")},
                           {QStringLiteral("results"), QStringLiteral("key2")},
                           {QStringLiteral("offset"), QJsonArray{30.0, 0.0, 0.0}},
                           {QStringLiteral("from_triangle"), 2}});
  const ResultsMesh both = ResultsMesh::of(field);
  CHECK(!both.unaveraged && !mitcad::simulate::elementQuery(both, 1).contains(QStringLiteral("averaging")));
  CHECK(mitcad::simulate::elementQuery(both, 1).value(QStringLiteral("study")) == QStringLiteral("Bracket"));
  const QJsonObject other = mitcad::simulate::elementQuery(both, 2);
  CHECK(other.value(QStringLiteral("study")) == QStringLiteral("Fine"));
  CHECK(other.value(QStringLiteral("load_case")) == QStringLiteral("Lift"));
  CHECK(other.value(QStringLiteral("results")) == QStringLiteral("key2"));
  CHECK(mitcad::simulate::elementOffset(both, 1) == 0.0 && mitcad::simulate::elementOffset(both, 2) == 30.0);
  // Elements that are not one for each triangle are none.
  field.insert(QStringLiteral("elements"), QJsonArray{7});
  CHECK(ResultsMesh::of(field).elements.empty());
}

} // namespace

int resultsReadingTests() {
  failures = 0;
  hitTests();
  readingTests();
  askingTests();
  return failures;
}
MITCAD_UNIT_TEST(resultsReadingTests);
