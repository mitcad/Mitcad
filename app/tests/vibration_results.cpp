// SPDX-License-Identifier: MIT
// A vibration study's answers in words, tables and charts (mitcad#6852,
// simulate/VibrationResults.hpp), from answers as the model gives them: the
// arm of tools/cli/tests/simulation_vibration.json, shaken at its base.
#include "UnitTests.hpp"
#include "simulate/SimulationUnits.hpp"
#include "simulate/VibrationResults.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "vibration_results.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::simulate;

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }

// Units as the app writes them: an underscore here for the no-break space.
QString united(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

QJsonObject largest(double value) {
  return {{QStringLiteral("value"), value},
          {QStringLiteral("body"), QStringLiteral("Arm")},
          {QStringLiteral("frequency"), 208.9},
          {QStringLiteral("mode"), 1}};
}

QJsonArray peaks() {
  return {QJsonObject{{QStringLiteral("frequency"), 208.9},
                      {QStringLiteral("mode"), 1},
                      {QStringLiteral("stress"), 120.4},
                      {QStringLiteral("displacement"), 1.1145},
                      {QStringLiteral("acceleration"), 195.8}},
          QJsonObject{{QStringLiteral("frequency"), 1250.0},
                      {QStringLiteral("mode"), QJsonValue()},
                      {QStringLiteral("stress"), 3.0},
                      {QStringLiteral("displacement"), 0.01},
                      {QStringLiteral("acceleration"), 1250.4}}};
}

QJsonObject curve() {
  return {{QStringLiteral("frequency"), QJsonArray{10.0, 208.9, 500.0}},
          {QStringLiteral("stress"), QJsonArray{1.0, 120.4, 2.0}},
          {QStringLiteral("displacement"), QJsonArray{0.0, 1.1145, 0.004}},
          {QStringLiteral("acceleration"), QJsonArray{5.0, 195.8, 4.0}}};
}

QJsonObject body(const char* name, double stress, const QJsonValue& safety) {
  return {{QStringLiteral("name"), QString::fromLatin1(name)},
          {QStringLiteral("stress"), stress},
          {QStringLiteral("frequency"), 208.9},
          {QStringLiteral("safety_factor"), safety}};
}

void sweptTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  CHECK(frequencyText(208.9) == united("209_Hz"));
  CHECK(frequencyText(1250.4) == united("1250_Hz"));
  CHECK(modeText(QJsonValue(2)) == QStringLiteral("Mode 2"));
  CHECK(modeText(QJsonValue()).isEmpty());

  const auto choices = peakChoices(peaks());
  CHECK(choices.size() == 2);
  CHECK(choices.value(0).first == QStringLiteral("0") && choices.value(0).second == united("Mode 1: 209_Hz"));
  CHECK(choices.value(1).first == QStringLiteral("1") && choices.value(1).second == united("1250_Hz"));

  QJsonObject vibration{{QStringLiteral("largest_stress"), largest(120.4)},
                        {QStringLiteral("largest_displacement"), largest(1.1145)},
                        {QStringLiteral("largest_acceleration"), largest(195.8)},
                        {QStringLiteral("bodies"), QJsonArray{body("Arm", 120.4, 2.948)}}};
  CHECK(tableLog(vibrationNumbers(vibration, mm)) ==
        united("Largest | Frequency | Mode | Body; Von Mises stress: 120_MPa | 209_Hz | Mode 1 | Arm; "
               "Displacement: 1.11_mm | 209_Hz | Mode 1 | Arm; Acceleration: 196_g | 209_Hz | Mode 1 | Arm"));
  CHECK(vibrationNumbers(QJsonObject(), mm).isEmpty());
  // One body's numbers are those above; two have a line each.
  CHECK(vibrationBodies(vibration, mm).isEmpty());
  vibration.insert(QStringLiteral("bodies"),
                   QJsonArray{body("Arm", 120.4, 2.948), body("Lid", 40.0, QJsonValue())});
  CHECK(tableLog(vibrationBodies(vibration, mm)) ==
        united("Largest Stress | Frequency | Safety Factor; Arm: 120_MPa | 209_Hz | 2.95; Lid: 40_MPa | 209_Hz | –"));

  CHECK(tableLog(peakTable(peaks(), mm)) ==
        united("Frequency | Stress | Displacement | Acceleration; Mode 1: 209_Hz | 120_MPa | 1.11_mm | 196_g; "
               "No mode: 1250_Hz | 3_MPa | 0.01_mm | 1250_g"));
  // A picked point's peaks have no stress.
  QJsonObject own = peaks().first().toObject();
  own.remove(QStringLiteral("stress"));
  CHECK(tableLog(peakTable(QJsonArray{own}, mm)) ==
        united("Frequency | Displacement | Acceleration; Mode 1: 209_Hz | 1.11_mm | 196_g"));
  CHECK(peakTable(QJsonArray(), mm).isEmpty());
}

void chartTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  const NoteChart moved = responseChart(curve(), QStringLiteral("displacement"), peaks(), mm);
  CHECK(moved.logarithmic && moved.series.size() == 1);
  CHECK(moved.xTitle == QStringLiteral("Frequency (Hz)") && moved.yTitle == QStringLiteral("Displacement (mm)"));
  // The point at rest has no place on an axis in powers of ten.
  CHECK(moved.series[0].points.size() == 2);
  CHECK(moved.series[0].marks.size() == 2);
  CHECK(moved.series[0].markNames == (QStringList{QStringLiteral("Mode 1"), QString()}));
  CHECK(chartLog(moved).endsWith(QStringLiteral("; marks Mode 1 at 209")));
  const NoteChart inches =
      responseChart(curve(), QStringLiteral("displacement"), peaks(), unitsFor(QStringLiteral("in")));
  CHECK(inches.yTitle == QStringLiteral("Displacement (in)"));
  CHECK(nearly(inches.series[0].points[0].y(), 1.1145 / 25.4));
  CHECK(nearly(inches.series[0].marks[0].y(), 1.1145 / 25.4));
  CHECK(responseChart(curve(), QStringLiteral("acceleration"), QJsonArray(), mm).yTitle ==
        QStringLiteral("Acceleration (g)"));
  CHECK(responseChart(curve(), QStringLiteral("stress"), QJsonArray(), mm).series[0].points.size() == 3);
  CHECK(responseChart(QJsonObject(), QStringLiteral("stress"), peaks(), mm).isEmpty());
  // A random shaking's density: mm²/Hz, in an inch design in²/Hz.
  const QJsonObject density{{QStringLiteral("frequency"), QJsonArray{20.0, 2000.0}},
                            {QStringLiteral("displacement_density"), QJsonArray{25.4 * 25.4, 1.0}}};
  const NoteChart spread =
      responseChart(density, QStringLiteral("displacement_density"), QJsonArray(), unitsFor(QStringLiteral("in")));
  CHECK(spread.yTitle == QString::fromUtf8("Displacement density (in²/Hz)"));
  CHECK(nearly(spread.series[0].points[0].y(), 1.0));
}

void randomTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  const auto value = [](double number) { return QJsonObject{{QStringLiteral("value"), number}}; };
  const QJsonObject rms{{QStringLiteral("stress"), value(10.0)},
                        {QStringLiteral("displacement"), value(0.1)},
                        {QStringLiteral("acceleration"), value(12.0)}};
  const QJsonObject most{{QStringLiteral("stress"), value(30.0)},
                         {QStringLiteral("displacement"), value(0.3)},
                         {QStringLiteral("acceleration"), value(36.0)}};
  const QJsonObject vibration{{QStringLiteral("rms"), rms},
                              {QStringLiteral("three_sigma"), most},
                              {QStringLiteral("bodies"), QJsonArray{body("Arm", 30.0, 11.83), body("Lid", 9.0, 39.4)}}};
  CHECK(tableLog(vibrationNumbers(vibration, mm)) ==
        united("RMS | Three Times the RMS; Von Mises stress: 10_MPa | 30_MPa; Displacement: 0.1_mm | 0.3_mm; "
               "Acceleration: 12_g | 36_g"));
  CHECK(tableLog(vibrationBodies(vibration, mm)) ==
        united("Three Times the RMS Stress | Safety Factor; Arm: 30_MPa | 11.8; Lid: 9_MPa | 39.4"));
  CHECK(shakesAtRandom({{QStringLiteral("shaking"), QJsonObject{{QStringLiteral("type"), QStringLiteral("random")}}}}));
  CHECK(!shakesAtRandom({{QStringLiteral("shaking"), QJsonObject{{QStringLiteral("type"), QStringLiteral("loads")}}}}));
  CHECK(!shakesAtRandom(QJsonObject()));
  // The model's USUAL_DAMPING, in %.
  CHECK(tableLog(usualDamping()) ==
        united("One piece of metal: 0.2 to 1_%; Bolted or riveted metal: 2 to 5_%; "
               "Printed or molded plastic: 1 to 4_%"));
  // mitcad#7998: a material's own is half its loss factor, once however many
  // bodies are of it; one without a loss factor says nothing.
  const auto of = [](const char* id, const char* name, const QJsonValue& loss) {
    return QJsonObject{{QStringLiteral("material"), QLatin1String(id)},
                       {QStringLiteral("material_name"), QLatin1String(name)},
                       {QStringLiteral("loss_factor"), loss}};
  };
  const QJsonArray materials{of("mdf_raw", "MDF - raw", 0.0252), of("pla", "PLA Plastic", QJsonValue()),
                             of("mdf_raw", "MDF - raw", 0.0252)};
  CHECK(tableLog(usualDamping(materials)) ==
        united("One piece of metal: 0.2 to 1_%; Bolted or riveted metal: 2 to 5_%; "
               "Printed or molded plastic: 1 to 4_%; MDF - raw, the bare material: 1.26_%"));
}

} // namespace

int vibrationResultsTests() {
  failures = 0;
  sweptTests();
  chartTests();
  randomTests();
  return failures;
}
MITCAD_UNIT_TEST(vibrationResultsTests);
