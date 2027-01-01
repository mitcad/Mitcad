// SPDX-License-Identifier: MIT
// A drop study in words, tables and charts (mitcad#7011,
// simulate/DropResults.hpp), from answers as the model gives them: a plastic
// case dropped on its corner, a pair of bodies and a knock.
#include "UnitTests.hpp"
#include "simulate/DropResults.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drop_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::simulate;

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-6 * std::max(1.0, std::abs(b)); }

// Units as the app writes them: an underscore here for the no-break space.
QString united(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

QJsonObject peak(double value, double time) {
  return {{QStringLiteral("value"), value}, {QStringLiteral("time"), time}};
}

QJsonObject body(const char* name, double stress) {
  return {{QStringLiteral("name"), QString::fromLatin1(name)},
          {QStringLiteral("elastic"), false},
          {QStringLiteral("highest_stress"), peak(stress, 4.2e-4)},
          {QStringLiteral("yield_strength"), 40.0},
          {QStringLiteral("tensile_strength"), 45.0},
          {QStringLiteral("passes_yield_strength"), stress > 40.0},
          {QStringLiteral("passes_tensile_strength"), stress > 45.0},
          {QStringLiteral("plastic_strain"), QJsonValue()},
          {QStringLiteral("yielded_by"), QJsonValue()},
          {QStringLiteral("permanent_displacement"), QJsonValue()},
          {QStringLiteral("deceleration"), peak(1820.4, 3e-4)},
          {QStringLiteral("broken_elements"), 0}};
}

// The same, bent for good.
QJsonObject bentBody(const char* name, double stress) {
  QJsonObject bent = body(name, stress);
  bent.insert(QStringLiteral("plastic_strain"), QJsonObject{{QStringLiteral("value"), 0.0312}});
  bent.insert(QStringLiteral("yielded_by"), 1.5e-4);
  bent.insert(QStringLiteral("permanent_displacement"), QJsonObject{{QStringLiteral("value"), 0.254}});
  return bent;
}

QJsonObject dropOf(const QJsonArray& bodies, double stress) {
  QJsonObject highest = peak(stress, 4.2e-4);
  highest.insert(QStringLiteral("body"), bodies.first().toObject().value(QStringLiteral("name")));
  QJsonArray decelerations;
  double most = 100.0;
  for (const QJsonValue& own : bodies) {
    decelerations.append(QJsonObject{{QStringLiteral("name"), own.toObject().value(QStringLiteral("name"))},
                                     {QStringLiteral("values"), QJsonArray{0.0, most, 10.0}}});
    most += 100.0;
  }
  const QJsonObject energies{{QStringLiteral("motion"), 0.5},  {QStringLiteral("elastic"), 0.02},
                             {QStringLiteral("plastic"), 0.1}, {QStringLiteral("wave_damping"), 0.0},
                             {QStringLiteral("floor"), 0.0},   {QStringLiteral("friction"), 0.0},
                             {QStringLiteral("contact"), 0.0}, {QStringLiteral("gravity"), 0.001},
                             {QStringLiteral("missing"), 0.002}};
  const QJsonObject over{{QStringLiteral("motion"), QJsonArray{0.6, 0.3, 0.5}},
                         {QStringLiteral("elastic"), QJsonArray{0.0, 0.2, 0.02}},
                         {QStringLiteral("plastic"), QJsonArray{0.0, 0.1, 0.1}},
                         {QStringLiteral("missing"), QJsonArray{0.0, 0.001, 0.002}}};
  return {{QStringLiteral("end"), 1.3e-3},
          {QStringLiteral("mass"), 0.0512},
          {QStringLiteral("added_mass"), 0.0},
          {QStringLiteral("highest_stress"), highest},
          {QStringLiteral("largest_displacement"), peak(1.27, 1.3e-3)},
          {QStringLiteral("bodies"), bodies},
          {QStringLiteral("floor_force"), peak(2340.6, 3e-4)},
          {QStringLiteral("ball_force"), QJsonValue()},
          {QStringLiteral("energies"), energies},
          {QStringLiteral("energy_error"), 0.0123},
          {QStringLiteral("times"), QJsonArray{0.0, 4e-4, 8e-4, 1.3e-3}},
          {QStringLiteral("curves"),
           QJsonObject{{QStringLiteral("times"), QJsonArray{0.0, 3e-4, 1.3e-3}},
                       {QStringLiteral("floor_force"), QJsonArray{0.0, 2340.6, 0.0}},
                       {QStringLiteral("ball_force"), QJsonArray{0.0, 0.0, 0.0}},
                       {QStringLiteral("support_force"), QJsonArray{0.0, 0.0, 0.0}},
                       {QStringLiteral("decelerations"), decelerations},
                       {QStringLiteral("energies"), over}}}};
}

void wordTests() {
  // One meter: 4.43 m/s, as the ticket's phone case.
  CHECK(std::abs(impactSpeed(1000.0) - 4.4287) < 1e-4);
  CHECK(impactSpeed(0.0) == 0.0);
  // 20 g of steel: 16.9 mm across.
  CHECK(std::abs(steelBallDiameter(0.02) - 16.9455) < 1e-3);
  CHECK(steelBallDiameter(0.0) == 0.0);
  CHECK(dropNumber(2340.6) == QStringLiteral("2341"));
  CHECK(dropNumber(52.34) == QStringLiteral("52.3"));
  CHECK(dropTimeText(4.2e-4) == united("0.42_ms"));
  CHECK(dropMomentText(4.2e-4, 1.3e-3) == united("0.42 of 1.3_ms"));

  const QJsonObject solve{{QStringLiteral("end"), 1.3e-3},
                          {QStringLiteral("steps"), 30000},
                          {QStringLiteral("seconds"), 720.0}};
  CHECK(dropEstimateText(solve) ==
        united("Solving takes about 12_min: 1.3_ms of the impact in 30000 steps."));
  CHECK(dropEstimateText(QJsonObject()).isEmpty());
  // A time that was found is the longest: the solve ends with the impact.
  QJsonObject found = solve;
  found.insert(QStringLiteral("automatic"), true);
  CHECK(dropEstimateText(found) ==
        united("Solving takes up to about 12_min, less when the impact is over sooner: "
               "1.3_ms of the impact in 30000 steps."));
  // By the estimate at first, then by the time it has taken.
  const QString study = QStringLiteral("DropTest1");
  CHECK(dropSolvingText(study, 0.0, 0.0, 720.0, false) == united("Solving DropTest1: 0%, about 12_min left"));
  CHECK(dropSolvingText(study, 0.25, 100.0, 720.0, false) == united("Solving DropTest1: 25%, about 5_min left"));
  CHECK(dropSolvingText(study, 0.0, 0.0, 720.0, true) == united("Solving DropTest1: 0%, up to about 12_min left"));
  CHECK(dropSolvingText(study, 0.25, 100.0, 720.0, true) == united("Solving DropTest1: 25%, up to about 5_min left"));
  CHECK(dropSolvingText(study, 0.001, 0.5, 0.0, true) == QStringLiteral("Solving DropTest1: 0%"));
  // Under a second: words of its own, in the estimate too.
  CHECK(dropSolvingText(study, 0.5, 0.2, 0.8, true) == QStringLiteral("Solving DropTest1: 50%, less than a second left"));
  QJsonObject quick = solve;
  quick.insert(QStringLiteral("seconds"), 0.4);
  CHECK(dropEstimateText(quick) ==
        united("Solving takes less than a second: 1.3_ms of the impact in 30000 steps."));

  CHECK(dropSpeedUnit(unitsFor(QStringLiteral("in"))).name == QStringLiteral("ft/s"));
  CHECK(dropEnergyUnit(unitsFor(QStringLiteral("mm"))).name == QStringLiteral("J"));
}

void verdictTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  const QJsonObject whole = dropOf(QJsonArray{body("Case", 30.0)}, 30.0);
  CHECK(!dropDamages(whole));
  CHECK(dropVerdict(whole, mm) ==
        united("The highest stress is 30_MPa in Case, after 0.42_ms. No body passes its yield strength."));
  const QJsonObject bent = dropOf(QJsonArray{bentBody("Case", 42.0)}, 42.0);
  CHECK(dropDamages(bent));
  CHECK(dropVerdict(bent, mm) ==
        united("The highest stress is 42_MPa in Case, after 0.42_ms. Case has yielded by 0.15_ms."));
  const QJsonObject torn = dropOf(QJsonArray{bentBody("Case", 52.3)}, 52.3);
  CHECK(dropVerdict(torn, mm) ==
        united("The highest stress is 52.3_MPa in Case, after 0.42_ms. "
               "The stress passes the tensile strength of Case."));
  QJsonObject broken = bentBody("Case", 52.3);
  broken.insert(QStringLiteral("broken_elements"), 3);
  CHECK(dropVerdict(dropOf(QJsonArray{broken, bentBody("Lid", 42.0)}, 52.3), mm) ==
        united("The highest stress is 52.3_MPa in Case, after 0.42_ms. Broken: Case. Lid has yielded by 0.15_ms."));
  // An unknown strength is not said to hold.
  QJsonObject unknown = body("Case", 30.0);
  unknown.insert(QStringLiteral("yield_strength"), QJsonValue());
  CHECK(dropVerdict(dropOf(QJsonArray{unknown}, 30.0), mm) ==
        united("The highest stress is 30_MPa in Case, after 0.42_ms."));
  CHECK(dropVerdict(QJsonObject(), mm).isEmpty());
}

void tableTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  const Units inch = unitsFor(QStringLiteral("in"));
  const QJsonObject bent = dropOf(QJsonArray{bentBody("Case", 42.0)}, 42.0);
  CHECK(tableLog(dropNumbers(bent, mm)) ==
        united("Largest | After; Force on the floor: 2341_N | 0.3_ms; Displacement: 1.27_mm | 1.3_ms"));
  CHECK(tableLog(dropNumbers(bent, inch)) ==
        united("Largest | After; Force on the floor: 526_lbf | 0.3_ms; Displacement: 0.05_in | 1.3_ms"));
  CHECK(tableLog(dropBodies(bent, mm)) ==
        united("Case; Highest stress: 42_MPa; Highest stress after: 0.42_ms; Yield strength: 40_MPa; "
               "Tensile strength: 45_MPa; Yielded by: 0.15_ms; Plastic strain: 3.12_%; "
               "Permanent deformation: 0.254_mm; Deceleration: 1820_g; Deceleration after: 0.3_ms"));
  // A body that holds beside one that does not.
  CHECK(tableLog(dropBodies(dropOf(QJsonArray{bentBody("Case", 42.0), body("Lid", 30.0)}, 42.0), mm))
            .contains(united("Case | Lid; Highest stress: 42_MPa | 30_MPa")));
  CHECK(tableLog(dropBodies(dropOf(QJsonArray{bentBody("Case", 42.0), body("Lid", 30.0)}, 42.0), mm))
            .contains(united("Yielded by: 0.15_ms | –; Plastic strain: 3.12_% | –")));
  CHECK(dropNumbers(QJsonObject(), mm).isEmpty());
  CHECK(dropBodies(QJsonObject(), mm).isEmpty());

  CHECK(dropAddedMass(bent, mm).isEmpty());
  QJsonObject scaled = bent;
  scaled.insert(QStringLiteral("added_mass"), 0.000256);
  CHECK(dropAddedMass(scaled, mm) ==
        united("Mass scaling added 0.000256_kg, 0.5_% of the bodies' own 0.0512_kg."));

  const QString energies = tableLog(dropEnergies(bent, mm));
  CHECK(energies.startsWith(united("At the End; Motion: 0.5_J; Held in the bodies: 0.02_J; Taken by yielding: 0.1_J")));
  CHECK(energies.endsWith(united("Missing: 0.002_J")));
  CHECK(tableLog(dropEnergies(bent, inch)).contains(united("Motion: 0.369_ft·lbf")));
  CHECK(dropEnergySummary(bent) == united("at most 1.23_% missing"));
}

void chartTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  const Units inch = unitsFor(QStringLiteral("in"));
  const QJsonObject fall = dropOf(QJsonArray{body("Case", 30.0), body("Lid", 30.0)}, 30.0);
  // Only what is there: no ball and no supports in a fall.
  const NoteChart force = dropForceChart(fall, mm);
  CHECK(force.xTitle == QStringLiteral("Time (ms)") && force.yTitle == QStringLiteral("Force (N)"));
  CHECK(force.series.size() == 1 && force.series[0].name == QStringLiteral("Floor"));
  CHECK(force.series[0].points.size() == 3 && force.series[0].marks.size() == 1);
  CHECK(nearly(force.series[0].marks[0].x(), 0.3) && nearly(force.series[0].marks[0].y(), 2340.6));
  CHECK(dropForceChart(fall, inch).yTitle == QStringLiteral("Force (lbf)"));
  CHECK(nearly(dropForceChart(fall, inch).series[0].marks[0].y(), 2340.6 / 4.4482216152605));
  // A knock's own curve is the ball's, last and solid.
  QJsonObject knock = fall;
  QJsonObject curves = knock.value(QStringLiteral("curves")).toObject();
  curves.insert(QStringLiteral("ball_force"), QJsonArray{0.0, 90.0, 0.0});
  knock.insert(QStringLiteral("curves"), curves);
  knock.insert(QStringLiteral("ball_force"), peak(90.0, 3e-4));
  const NoteChart struck = dropForceChart(knock, mm);
  CHECK(struck.series.size() == 2 && struck.series[1].name == QStringLiteral("Ball"));

  // The body stopped hardest last.
  const NoteChart stopped = dropDecelerationChart(fall);
  CHECK(stopped.yTitle == QStringLiteral("Deceleration (g)") && stopped.series.size() == 2);
  CHECK(stopped.series[1].name == QStringLiteral("Lid") && nearly(stopped.series[1].marks[0].y(), 200.0));
  // One body needs no name.
  CHECK(dropDecelerationChart(dropOf(QJsonArray{body("Case", 30.0)}, 30.0)).series[0].name.isEmpty());

  // An energy too small to see has no curve.
  const NoteChart energy = dropEnergyChart(fall, mm);
  CHECK(energy.yTitle == QStringLiteral("Energy (J)") && energy.series.size() == 3);
  CHECK(energy.series.back().name == QStringLiteral("Motion"));
  CHECK(dropForceChart(QJsonObject(), mm).isEmpty() && dropDecelerationChart(QJsonObject()).isEmpty());

  // A long history keeps its shortest spike and is not drawn point by point.
  QJsonArray times;
  QJsonArray values;
  for (int i = 0; i < 5000; ++i) {
    times.append(1e-6 * i);
    values.append(i == 3217 ? 777.0 : 1.0);
  }
  QJsonObject over{{QStringLiteral("times"), times}, {QStringLiteral("floor_force"), values}};
  const NoteChart spike = dropForceChart({{QStringLiteral("curves"), over}}, mm);
  CHECK(spike.series.size() == 1 && spike.series[0].points.size() <= 400);
  CHECK(std::any_of(spike.series[0].points.begin(), spike.series[0].points.end(),
                    [](const QPointF& point) { return nearly(point.y(), 777.0) && nearly(point.x(), 3.217); }));
}

void timeTests() {
  const std::vector<double> times = dropTimes(dropOf(QJsonArray{body("Case", 30.0)}, 30.0));
  CHECK(times.size() == 4);
  CHECK(nearestDropTime(times, 0.0) == 0);
  CHECK(nearestDropTime(times, 4.2e-4) == 1);
  CHECK(nearestDropTime(times, 1.0) == 3);
  CHECK(nearestDropTime({}, 1.0) == 0);
}

} // namespace

int dropResultsTests() {
  failures = 0;
  wordTests();
  verdictTests();
  tableTests();
  chartTests();
  timeTests();
  return failures;
}
MITCAD_UNIT_TEST(dropResultsTests);
