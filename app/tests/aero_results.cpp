// SPDX-License-Identifier: MIT
// An aerodynamics study's results (mitcad#6073, simulate/AeroResults.hpp and
// simulate/AircraftSections.hpp), from answers as the model gives them.
#include "UnitTests.hpp"
#include "simulate/AeroResults.hpp"
#include "simulate/AircraftSections.hpp"
#include "simulate/SimulationResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QRegularExpression>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "aero_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

bool alike(double a, double b) { return std::abs(a - b) < 1e-6; }

bool at(const FlowPoint3& point, double x, double y, double z) {
  return alike(point[0], x) && alike(point[1], y) && alike(point[2], z);
}

QString key(const char* name) { return QString::fromLatin1(name); }

// Whether every number of a text is joined to its unit by a nonbreaking space
// (mitcad#6596), and at least one is.
bool keptTogether(const QString& text) {
  static const QRegularExpression apart(QStringLiteral("[0-9] (%|mm|N|m/s|in\\b|lbf|ft/s)"));
  return text.contains(QChar(0x00A0)) && !text.contains(apart);
}

QJsonObject axes() {
  return {{key("forward"), QJsonArray{-1, 0, 0}}, {key("right"), QJsonArray{0, 1, 0}}, {key("up"), QJsonArray{0, 0, 1}}};
}

QJsonObject balanced() {
  return {{key("ahead_of_neutral_point"), 24.5},
          {key("stability_margin"), 0.1316},
          {key("center_of_gravity"), QJsonArray{75, 0, 0}},
          {key("neutral_point"), QJsonArray{99.5, 0, 0}},
          {key("stall"), QJsonObject{{key("first"), QStringLiteral("The wing stalls first at its root")}}},
          {key("balance_advice"),
           QJsonObject{{key("center_of_gravity"), QJsonArray{80.9, 0, 0}},
                       {key("text"), QStringLiteral("Move Battery 12 mm toward the tail")},
                       {key("note"), QStringLiteral("Counted from the front one")}}}};
}

void balanceTests() {
  const Units metric = unitsFor(QStringLiteral("mm"));
  CHECK(aeroBalanceLine(balanced(), metric).contains(QStringLiteral("24.5\u00a0mm in front of")));
  CHECK(aeroBalanceLine(balanced(), metric).contains(QStringLiteral("13.2\u00a0% of the mean chord")));
  CHECK(keptTogether(aeroBalanceLine(balanced(), metric)));
  QJsonObject tail = balanced();
  tail.insert(key("ahead_of_neutral_point"), -10.0);
  tail.insert(key("stability_margin"), -0.05);
  CHECK(aeroBalanceLine(tail, metric).startsWith(QStringLiteral("Not stable")));
  CHECK(aeroBalanceLine(tail, metric).contains(QStringLiteral("10.0\u00a0mm behind")));
  CHECK(aeroBalanceLine(tail, metric).contains(QStringLiteral("5.0\u00a0% of the mean chord")));
  CHECK(keptTogether(aeroBalanceLine(tail, metric)));
  CHECK(aeroBalanceLine(balanced(), unitsFor(QStringLiteral("in"))).contains(QStringLiteral("0.965\u00a0in")));
  CHECK(aeroBalanceLine(QJsonObject(), metric).contains(QStringLiteral("not known")));
  // The balance, where it stalls first, the advice and its note, each
  // through the words given.
  const QStringList lines =
      aeroWordLines(balanced(), metric, [](const QString& text) { return QStringLiteral("<%1>").arg(text); });
  CHECK(lines.size() == 4);
  CHECK(lines.value(1) == QStringLiteral("<The wing stalls first at its root>."));
  CHECK(lines.value(2) == QStringLiteral("<Move Battery 12 mm toward the tail>"));
}

void flightTests() {
  const QJsonObject solved{{key("speed"), 8.0},
                           {key("angle"), 0.5},
                           {key("sideslip"), 0.0},
                           {key("controls"), QJsonObject{{key("Elevator"), 0.7}, {key("Rudder"), 0.0}}}};
  AeroFlight flight = AeroFlight::of(solved);
  CHECK(flight.controls.size() == 2);
  CHECK(flight.json() == solved);
  CHECK(flight.same(AeroFlight::of(solved)));
  flight.controls.front().second = 1.7;
  CHECK(!flight.same(AeroFlight::of(solved)));
  const QJsonObject forces{
      {key("forces"), QJsonObject{{key("lift"), 14.2}, {key("drag"), 0.86}, {key("pitch"), 0.07}, {key("roll"), 0.0}}},
      {key("lift_to_drag"), 16.6},
      {key("load_factor"), 2.4},
      {key("stall_margin"), 0.29}};
  const QString lines = aeroFlightLines(forces, unitsFor(QStringLiteral("mm"))).join(QLatin1Char('\n'));
  CHECK(lines.contains(QStringLiteral("Lift 14.2\u00a0N, drag 0.86\u00a0N")));
  CHECK(lines.contains(QStringLiteral("2.40 times the weight")));
  CHECK(lines.contains(QStringLiteral("nose up 70\u00a0N")));
  CHECK(!lines.contains(QStringLiteral("rolls")));
  CHECK(lines.contains(QStringLiteral("29\u00a0% of its lift left")));
  CHECK(keptTogether(lines));
  CHECK(keptTogether(aeroFlightLines(forces, unitsFor(QStringLiteral("in"))).join(QLatin1Char('\n'))));
  CHECK(aeroFlightLines(QJsonObject(), unitsFor(QStringLiteral("mm"))).isEmpty());
  CHECK(aeroFlightLegend(8.0, 2.44, unitsFor(QStringLiteral("mm"))) ==
        QStringLiteral("8.0\u00a0m/s, angle of attack 2.4°"));
}

QJsonArray strips() {
  const auto strip = [](const char* surface, double x, double y, double z, double lift, double left) {
    return QJsonObject{{key("surface"), key(surface)},
                       {key("at"), QJsonArray{x, y, z}},
                       {key("lift_per_span"), lift},
                       {key("lift"), 0.1 * lift},
                       {key("stall_margin"), left}};
  };
  return {strip("Wing", 50, -400, 0, 5, 0.6), strip("Wing", 50, 0, 0, 10, 0.4), strip("Wing", 50, 400, 0, 5, 0.6),
          strip("Fin", 700, 0, 50, 2, 0.9), strip("Fin", 700, 0, 150, 2, 0.9)};
}

void sceneTests() {
  FlowScene marks;
  addAeroMarks(marks, balanced());
  // The neutral point, the center of gravity and where it is wanted.
  CHECK(marks.marks.size() == 3);
  CHECK(marks.lines.empty());
  QJsonObject fine = balanced();
  fine.remove(key("balance_advice"));
  fine.insert(key("neutral_spread"),
              QJsonObject{{key("front"), QJsonArray{80, 0, 0}}, {key("rear"), QJsonArray{112, 0, 0}}});
  FlowScene spread;
  addAeroMarks(spread, fine);
  CHECK(spread.marks.size() == 2);
  CHECK(spread.lines.size() == 1);

  FlowScene band;
  CHECK(addLiftBand(band, strips(), axes()) == 5);
  // A line down to each strip and one along each surface.
  CHECK(band.lines.size() == 7);
  const FlowLine& top = band.lines.at(3);
  CHECK(top.points.size() == 3);
  // The most lift stands the farthest up, the half as much half as far.
  CHECK(top.points.at(1)[2] > 0.0);
  CHECK(alike(top.points.at(1)[2], 2.0 * top.points.at(0)[2]));
  // A fin's to the right.
  const FlowLine& fin = band.lines.at(6);
  CHECK(fin.points.at(0)[1] > 0.0);
  CHECK(alike(fin.points.at(0)[2], 50.0));
  FlowScene none;
  CHECK(addLiftBand(none, QJsonArray(), axes()) == 0);
}

void colorTests() {
  // Halfway between the first two strips, and on the fifth.
  const QJsonArray along{0, 1, 0.5, 4, 4, 0.0};
  const std::vector<float> values = valuesAlong(along, strips(), QStringLiteral("stall_margin"));
  CHECK(values.size() == 2);
  CHECK(std::abs(values.at(0) - 0.5f) < 1e-6f);
  CHECK(std::abs(values.at(1) - 0.9f) < 1e-6f);
  CHECK(valuesAlong(QJsonArray{0, 9, 0.5}, strips(), QStringLiteral("stall_margin")).empty());
  CHECK(valuesAlong(along, strips(), QStringLiteral("unknown")).empty());
  CHECK(stripKey(QStringLiteral("section_lift")) == QStringLiteral("lift"));
  CHECK(stripKey(QStringLiteral("stall_margin")) == QStringLiteral("stall_margin"));
  ResultsMesh mesh;
  mesh.quantity = QStringLiteral("stall_margin");
  mesh.values = {0.25f, 0.5f};
  mesh.min = 0.25;
  mesh.max = 0.5;
  showStallInPercent(mesh);
  CHECK(mesh.unit == QStringLiteral("%"));
  CHECK(std::abs(mesh.values.at(1) - 50.0f) < 1e-4f);
  CHECK(alike(mesh.colorMin(), 0.0) && alike(mesh.colorMax(), 100.0));
}

void sectionTests() {
  const auto station = [](double share, double y, double chord, double twist) {
    return QJsonObject{{key("at"), share},
                       {key("leading_edge"), QJsonArray{0, y, 0}},
                       {key("chord"), chord},
                       {key("twist"), twist},
                       {key("outline"), QJsonArray{QJsonArray{1, 0}, QJsonArray{0, 0}, QJsonArray{0.5, 0.1}}}};
  };
  const QJsonObject read{
      {key("axes"), axes()},
      {key("surfaces"),
       QJsonArray{QJsonObject{{key("name"), QStringLiteral("Wing")},
                              {key("stations"), QJsonArray{station(0.0, 0, 200, 0), station(1.0, 800, 100, 0)}}}}}};
  const FlowScene scene = sectionScene(read, QStringLiteral("Wing"), 1.0, unitsFor(QStringLiteral("mm")));
  CHECK(scene.lines.size() == 2);
  CHECK(scene.marks.size() == 1);
  const FlowLine& root = scene.lines.at(0);
  // Closed; the trailing edge a chord behind the nose, the top up.
  CHECK(root.points.size() == 4);
  CHECK(at(root.points.at(0), 200, 0, 0));
  CHECK(at(root.points.at(1), 0, 0, 0));
  CHECK(at(root.points.at(2), 100, 0, 20));
  CHECK(at(root.points.at(3), 200, 0, 0));
  CHECK(at(scene.marks.front().at, 0, 800, 0));
  CHECK(scene.marks.front().caption == QStringLiteral("Wing, 100\u00a0%: chord 100.0\u00a0mm, twist 0.0°"));
  // The log line has ordinary spaces: the UI tests read it.
  CHECK(scene.log(QStringLiteral("Aerodynamics1"))
            .endsWith(QStringLiteral("1 marks [Wing, 100 %: chord 100.0 mm, twist 0.0°]")));
  // The Surfaces panel's choice of a section and its lengths.
  CHECK(sectionPlace(0.5) == QStringLiteral("50\u00a0% of the way out"));
  CHECK(aircraftLength(1635.0, 0, unitsFor(QStringLiteral("mm"))) == QStringLiteral("1635\u00a0mm"));
  CHECK(aircraftLength(25.4, 2, unitsFor(QStringLiteral("in"))) == QStringLiteral("1.00\u00a0in"));
  // A nose turned up stands over its trailing edge.
  const QJsonObject twisted{
      {key("axes"), axes()},
      {key("surfaces"), QJsonArray{QJsonObject{{key("name"), QStringLiteral("Wing")},
                                               {key("stations"), QJsonArray{station(0.0, 0, 200, 5)}}}}}};
  const FlowScene turned = sectionScene(twisted, QString(), 0.0, unitsFor(QStringLiteral("mm")));
  CHECK(turned.marks.empty());
  CHECK(turned.lines.size() == 1);
  CHECK(turned.lines.front().points.at(0)[2] < 0.0);
  CHECK(sectionScene(QJsonObject(), QStringLiteral("Wing"), 0.0, unitsFor(QStringLiteral("mm"))).empty());
}

} // namespace

int aeroResultsTests() {
  failures = 0;
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  balanceTests();
  flightTests();
  sceneTests();
  colorTests();
  sectionTests();
  QLocale::setDefault(before);
  return failures;
}

MITCAD_UNIT_TEST(aeroResultsTests);
