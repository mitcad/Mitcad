// SPDX-License-Identifier: MIT
// A loudspeaker study's answers in charts, tables, words and pictures
// (mitcad#7998, simulate/LoudspeakerText.hpp), from answers as the model gives
// them.
#include "UnitTests.hpp"
#include "simulate/LoudspeakerText.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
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
    std::fprintf(stderr, "loudspeaker_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::simulate;

bool nearly(double a, double b, double within) { return std::abs(a - b) <= within; }

QString united(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

const QString kBox = QLatin1String(kBoxPage);
const QString kInside = QLatin1String(kInsidePage);
const QString kOutside = QLatin1String(kOutsidePage);

// A vented box of 12.4 L whose cone goes past its excursion and whose port is
// loud; neither the walls nor the radiation are solved.
QJsonObject results() {
  const QJsonArray frequencies{20.0, 40.0, 80.0, 160.0};
  const QJsonObject driver{{QStringLiteral("name"), QStringLiteral("Woofer")},
                           {QStringLiteral("excursion"), QJsonArray{7.0, 1.0, 3.0, 1.0}},
                           {QStringLiteral("xmax"), 5.0}};
  const QJsonObject port{{QStringLiteral("name"), QStringLiteral("Port 1")},
                         {QStringLiteral("speed"), QJsonArray{9.0, 21.0, 4.0, 1.0}}};
  const QJsonObject amplifier{{QStringLiteral("size"), QJsonArray{8.0, 6.5, 12.0, 7.0}},
                              {QStringLiteral("phase"), QJsonArray{10.0, 0.0, -20.0, 5.0}},
                              {QStringLiteral("lowest"), 6.5},
                              {QStringLiteral("lowest_at"), 40.0}};
  const QJsonObject box{
      {QStringLiteral("box_type"), QStringLiteral("vented")},
      {QStringLiteral("frequencies"), frequencies},
      {QStringLiteral("level"), QJsonArray{60.0, 82.0, 86.0, 86.5}},
      {QStringLiteral("phase"), QJsonArray{170.0, 190.0, 100.0, 20.0}},
      {QStringLiteral("chambers"), QJsonArray{QJsonObject{{QStringLiteral("volume"), 12.4}}}},
      {QStringLiteral("tunings"),
       QJsonArray{QJsonObject{{QStringLiteral("frequency"), 41.8}, {QStringLiteral("by"), QStringLiteral("Port 1")}}}},
      {QStringLiteral("lower_limit"), 44.2},
      {QStringLiteral("impedance"), QJsonArray{amplifier}},
      {QStringLiteral("drivers"), QJsonArray{driver}},
      {QStringLiteral("ports"), QJsonArray{port}}};
  return {{QStringLiteral("solved"), true},
          {QStringLiteral("box"), box},
          {QStringLiteral("inside"), QJsonValue()},
          {QStringLiteral("outside"), QJsonValue()}};
}

const NoteTable::Line* lineOf(const NoteTable& table, const QString& name) {
  for (const NoteTable::Line& line : table.lines) {
    if (line.name == name) {
      return &line;
    }
  }
  return nullptr;
}

void pageTests() {
  LoudspeakerCurves curves;
  curves.results = results();
  CHECK(loudspeakerPageSolved(curves.results, kBox) && !loudspeakerPageSolved(curves.results, kInside));
  // A radiation stopped before its first frequency is not one to show.
  QJsonObject stopped = curves.results;
  stopped.insert(QStringLiteral("outside"), QJsonObject{{QStringLiteral("solved"), 0}, {QStringLiteral("wanted"), 41}});
  CHECK(!loudspeakerPageSolved(stopped, kOutside));

  // What is missing: turned off, not solved yet, or of an older design.
  const QJsonObject off{{QStringLiteral("air_and_walls"), QJsonObject{{QStringLiteral("solve"), false}}}};
  CHECK(loudspeakerMissing(curves.results, off, kInside).contains(QStringLiteral("Loudspeaker Settings")));
  CHECK(loudspeakerMissing(curves.results, QJsonObject(), kInside).contains(QStringLiteral("not solved yet")));
  QJsonObject changed = curves.results;
  changed.insert(QStringLiteral("out_of_date"), true);
  CHECK(loudspeakerMissing(changed, QJsonObject(), kInside).contains(QStringLiteral("design changed")));

  const Units mm = unitsFor(QStringLiteral("mm"));
  const Units inch = unitsFor(QStringLiteral("in"));
  const NoteTable numbers = loudspeakerNumbers(curves, kBox, mm);
  const NoteTable::Line* volume = lineOf(numbers, QStringLiteral("Volume"));
  CHECK(volume != nullptr && volume->cells.value(0) == united("12.4_L"));
  // 12.4 L / 28.3168 L in a cubic foot.
  const NoteTable inches = loudspeakerNumbers(curves, kBox, inch);
  volume = lineOf(inches, QStringLiteral("Volume"));
  CHECK(volume != nullptr && volume->cells.value(0) == united("0.438_ft³"));
  // The cone past its excursion and a port that is heard stand out.
  const NoteTable::Line* cone = lineOf(numbers, QStringLiteral("Largest excursion of Woofer"));
  const NoteTable::Line* air = lineOf(numbers, QStringLiteral("Air speed in Port 1"));
  CHECK(cone != nullptr && cone->marked);
  CHECK(air != nullptr && air->marked);

  // The phase from 170 to 190° goes on at -170°, and the curve breaks there.
  const NoteChart phase = loudspeakerChart(curves, kBox, QStringLiteral("phase"), mm);
  CHECK(phase.frequencies && phase.series.size() == 1);
  const std::vector<QPointF>& points = phase.series.front().points;
  CHECK(points.size() == 6 && std::isnan(points[1].y()) && nearly(points[2].y(), -170.0, 1e-9));
}

// How strongly the cone and the port meet a standing wave; a box without a
// port has the cone's share alone.
void standingWaveTests() {
  const Units mm = unitsFor(QStringLiteral("mm"));
  const QJsonObject vented{{QStringLiteral("frequency"), 430.0},
                           {QStringLiteral("meets"), 0.5},
                           {QStringLiteral("driver"), QStringLiteral("Woofer")},
                           {QStringLiteral("port_meets"), 0.204},
                           {QStringLiteral("port"), QStringLiteral("Port 1")}};
  QJsonObject closed = vented;
  closed.insert(QStringLiteral("port_meets"), QJsonValue());
  closed.insert(QStringLiteral("port"), QJsonValue());
  LoudspeakerCurves curves;
  curves.results = {{QStringLiteral("inside"), QJsonObject{{QStringLiteral("standing_waves"), QJsonArray{vented, closed}}}}};
  const NoteTable numbers = loudspeakerNumbers(curves, kInside, mm);
  const NoteTable::Line* first = lineOf(numbers, QStringLiteral("Standing wave 1"));
  const NoteTable::Line* second = lineOf(numbers, QStringLiteral("Standing wave 2"));
  CHECK(first != nullptr && first->cells.value(0) == united("430_Hz, met 50_% by Woofer and 20_% by Port 1"));
  CHECK(second != nullptr && second->cells.value(0) == united("430_Hz, met 50_% by Woofer"));
}

// A pick in a component of the driver's own is the driver's.
void driverPlaceTests() {
  const QStringList drivers{QStringLiteral("O2"), QStringLiteral("O5/O7")};
  CHECK(driverPlace(drivers, QStringLiteral("O2")) == QStringLiteral("O2"));
  CHECK(driverPlace(drivers, QStringLiteral("O5/O7/O9/O1")) == QStringLiteral("O5/O7"));
  CHECK(driverPlace(drivers, QStringLiteral("O21")).isEmpty());
  CHECK(driverPlace(drivers, QStringLiteral("O5")).isEmpty() && driverPlace(drivers, QString()).isEmpty());
}

// A filter stays with its group when another one is taken out, and has none
// once its own is.
void groupRemovalTests() {
  CHECK(groupAfterRemoval(QStringLiteral("2"), 0) == QStringLiteral("1"));
  CHECK(groupAfterRemoval(QStringLiteral("0"), 1) == QStringLiteral("0"));
  CHECK(groupAfterRemoval(QStringLiteral("1"), 1).isEmpty() && groupAfterRemoval(QString(), 0).isEmpty());
}

// The way out of a box that is not found leads to the panel that mends it.
void remedyTests() {
  const auto driver = [](const char* name, const char* place, bool cone) {
    return QJsonObject{{QStringLiteral("name"), QString::fromLatin1(name)},
                       {QStringLiteral("occurrence"), QString::fromLatin1(place)},
                       {QStringLiteral("kind"), QStringLiteral("driver")},
                       {QStringLiteral("has_cone"), cone}};
  };
  const auto box = [](const QJsonArray& drivers, const QJsonArray& grouped, const QJsonObject& problem) {
    const QJsonArray ways = grouped.isEmpty()
                                ? QJsonArray()
                                : QJsonArray{QJsonObject{{QStringLiteral("drivers"), grouped}}};
    return QJsonObject{{QStringLiteral("drivers"), drivers},
                       {QStringLiteral("values"), QJsonObject{{QStringLiteral("ways"), ways}}},
                       {QStringLiteral("problem"), problem}};
  };
  const QJsonObject text{{QStringLiteral("text"), QStringLiteral("Woofer:1: Re is not known")}};
  const QJsonObject leak{{QStringLiteral("text"), QStringLiteral("the box leaks")},
                         {QStringLiteral("at"), QJsonArray{1.0, 2.0, 3.0}}};
  const QJsonObject other{{QStringLiteral("text"), QStringLiteral("the damping material is gone")}};
  const QJsonObject woofer = driver("Woofer:1", "O1", true);
  const QJsonObject tweeter = driver("Tweeter:1", "O2", true);
  CHECK(loudspeakerRemedy(box({}, {}, other)) == QStringLiteral("drivers"));
  CHECK(loudspeakerRemedy(box({woofer}, {}, text)) == QStringLiteral("drivers"));
  CHECK(loudspeakerRemedy(box({driver("Woofer:1", "O1", false)}, {}, leak)) == QStringLiteral("box"));
  CHECK(loudspeakerRemedy(box({woofer, tweeter}, {QStringLiteral("O1")}, other)) == QStringLiteral("crossover"));
  CHECK(loudspeakerRemedy(box({woofer, tweeter}, {QStringLiteral("O2"), QStringLiteral("O1")}, other)) ==
        QStringLiteral("box"));
  // Two drivers without groups are told of them before the solve.
  CHECK(!loudspeakerGroupsHint(box({woofer, tweeter}, {}, {})).isEmpty());
  CHECK(loudspeakerGroupsHint(box({woofer}, {}, {})).isEmpty());
}

void partsTests() {
  bool ok = false;
  const std::vector<double> parts = partValues(QStringLiteral("0,82 mH; 6.8 µF, 2.2"), &ok);
  CHECK(ok && parts.size() == 3 && nearly(parts[0], 0.82, 1e-12) && nearly(parts[1], 6.8, 1e-12) &&
        nearly(parts[2], 2.2, 1e-12));
  CHECK(partValues(QStringLiteral("  "), &ok).empty() && ok);
  static_cast<void>(partValues(QStringLiteral("0.82; -3"), &ok));
  CHECK(!ok);
  static_cast<void>(partValues(QStringLiteral("0.82; big"), &ok));
  CHECK(!ok);
  // Angles as people write them, with a comma between them or in them.
  CHECK(anglesTyped(QString::fromUtf8("−30°, 7,5; 15 20")) ==
        QStringList({QStringLiteral("-30"), QStringLiteral("7.5"), QStringLiteral("15"), QStringLiteral("20")}));
}

void pictureTests() {
  // 20 µPa is 0 dB, and 0.2 Pa is 80 dB; a place 80 dB under the loudest is
  // drawn at the scale's low end, 40 dB under it.
  const QJsonObject answer{{QStringLiteral("study"), QStringLiteral("Loudspeaker1")},
                           {QStringLiteral("show"), QStringLiteral("air")},
                           {QStringLiteral("frequency"), 430.0},
                           {QStringLiteral("points"), QJsonArray{0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0}},
                           {QStringLiteral("triangles"), QJsonArray{0, 1, 2}},
                           {QStringLiteral("real"), QJsonArray{0.0, 0.02, 2e-5}},
                           {QStringLiteral("imaginary"), QJsonArray{0.2, 0.0, 0.0}},
                           {QStringLiteral("largest"), 0.2},
                           {QStringLiteral("largest_level"), 80.0}};
  const Units mm = unitsFor(QStringLiteral("mm"));
  const LoudspeakerPicture still = loudspeakerPicture(answer, QJsonObject(), false, mm, ColorScale::BlueToViolet);
  CHECK(still.motion.empty() && still.mesh.unit == QStringLiteral("dB") && still.mesh.values.size() == 3);
  CHECK(nearly(static_cast<double>(still.mesh.values[0]), 80.0, 1e-4) &&
        nearly(static_cast<double>(still.mesh.values[1]), 60.0, 1e-4) &&
        nearly(static_cast<double>(still.mesh.values[2]), 40.0, 1e-4));

  // Played, the pressure swings to √2 of its effective value, a quarter of a
  // turn apart at the first two places: re cos φ − im sin φ.
  const LoudspeakerPicture played = loudspeakerPicture(answer, QJsonObject(), true, mm, ColorScale::BlueToViolet);
  CHECK(!played.motion.empty());
  const ResultsMesh quarter = played.motion.frame(0.25);
  CHECK(nearly(static_cast<double>(quarter.values[0]), -0.2 * std::sqrt(2.0), 1e-6) &&
        nearly(static_cast<double>(quarter.values[1]), 0.0, 1e-6));

  // A probe reads the nearest place, and none farther away than its reach.
  const ResultsProbe closest = loudspeakerProbe(still.mesh, QStringLiteral("P1"), QJsonArray{9.0, 0.0, 0.0}, 5.0);
  CHECK(closest.hasValue && nearly(closest.value, 60.0, 1e-4));
  CHECK(!loudspeakerProbe(still.mesh, QStringLiteral("P2"), QJsonArray{0.0, 0.0, 90.0}, 5.0).hasValue);
}

// What every driver has alike has no column in the Drivers panel's table: Is
// comes with a passive radiator, Measured with a curve read from a file.
void driversTableTests() {
  const auto driver = [](const char* name, const char* kind, const QJsonValue& rear, bool level, bool impedance) {
    return QJsonObject{{QStringLiteral("name"), QString::fromLatin1(name)},
                       {QStringLiteral("kind"), QString::fromLatin1(kind)},
                       {QStringLiteral("front"), QStringLiteral("outside")},
                       {QStringLiteral("rear"), rear},
                       {QStringLiteral("has_cone"), true},
                       {QStringLiteral("measured_level"), level},
                       {QStringLiteral("measured_impedance"), impedance}};
  };
  const auto table = [](const QJsonArray& drivers) {
    return loudspeakerDrivers({{QStringLiteral("drivers"), drivers}});
  };
  const QJsonValue chamber = QJsonObject{{QStringLiteral("chamber"), 0}};
  const QJsonValue closed = QStringLiteral("closed");

  const NoteTable plain = table({driver("Woofer", "driver", chamber, false, false),
                                 driver("Tweeter", "driver", closed, false, false)});
  CHECK(plain.columns == QStringList({QStringLiteral("Front"), QStringLiteral("Rear")}));
  CHECK(plain.lines.size() == 2 &&
        plain.lines[0].cells == QStringList({QStringLiteral("Outside"), QStringLiteral("Chamber 1")}) &&
        plain.lines[1].cells == QStringList({QStringLiteral("Outside"), QStringLiteral("Closed")}));

  const NoteTable whole = table({driver("Woofer", "driver", chamber, true, true),
                                 driver("Cone", "passive_radiator", chamber, false, false)});
  CHECK(whole.columns == QStringList({QStringLiteral("Is"), QStringLiteral("Front"), QStringLiteral("Rear"),
                                      QStringLiteral("Measured")}));
  CHECK(whole.lines.size() == 2 &&
        whole.lines[0].cells == QStringList({QStringLiteral("Driver"), QStringLiteral("Outside"),
                                             QStringLiteral("Chamber 1"), QStringLiteral("Level, Impedance")}) &&
        whole.lines[1].cells == QStringList({QStringLiteral("Radiator"), QStringLiteral("Outside"),
                                             QStringLiteral("Chamber 1"), QString::fromUtf8("–")}));
}

} // namespace

int loudspeakerTextTests() {
  failures = 0;
  pageTests();
  standingWaveTests();
  driverPlaceTests();
  groupRemovalTests();
  remedyTests();
  partsTests();
  pictureTests();
  driversTableTests();
  return failures;
}
MITCAD_UNIT_TEST(loudspeakerTextTests);
