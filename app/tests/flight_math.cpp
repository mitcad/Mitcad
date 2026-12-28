// SPDX-License-Identifier: MIT
// A test flight's and a flight mode's picture (mitcad#6077,
// simulate/FlightMath.hpp).
#include "UnitTests.hpp"
#include "simulate/FlightMath.hpp"
#include "simulate/FlowScene.hpp"
#include "simulate/FlowStudy.hpp"
#include "simulate/SimulationUnits.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "flight_math.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::simulate;

bool at(const Vector3& point, double x, double y, double z, double off = 1e-6) {
  return std::abs(point[0] - x) < off && std::abs(point[1] - y) < off && std::abs(point[2] - z) < off;
}

QString key(const char* name) { return QString::fromLatin1(name); }

// An aircraft flying along -X with Y up, as a design may have it.
FlightAircraft glider() {
  const QJsonObject read{{key("axes"), QJsonObject{{key("forward"), QJsonArray{-1, 0, 0}},
                                                   {key("right"), QJsonArray{0, 0, -1}},
                                                   {key("up"), QJsonArray{0, 1, 0}},
                                                   {key("origin"), QJsonArray{0, 0, 0}}}},
                         {key("balance"), QJsonObject{{key("center_of_gravity"), QJsonArray{75, 0, 0}}}},
                         {key("surfaces"), QJsonArray{QJsonObject{{key("span"), 1600.0}},
                                                      QJsonObject{{key("span"), 500.0}}}}};
  FlightAircraft aircraft;
  CHECK(FlightAircraft::of(read, aircraft));
  return aircraft;
}

void groundTests() {
  FlightAircraft none;
  CHECK(!FlightAircraft::of(QJsonObject(), none));
  const FlightAircraft aircraft = glider();
  CHECK(aircraft.span == 1600.0);
  CHECK(aircraft.images.bodies.empty()); // both halves modeled
  // Level flight 30 m up: the ground lies 30 m under the aircraft, straight
  // ahead is -X.
  const FlightPose level = FlightPose::ofFrame({0.0, 0.0, -30.0}, {1.0, 0.0, 0.0, 0.0});
  const GroundPlace ground = GroundPlace::of(aircraft, level);
  CHECK(at(ground.point({0.0, 0.0, 0.0}), 75.0, -30000.0, 0.0));
  CHECK(at(ground.point({1.0, 0.0, 30.0}), -925.0, 0.0, 0.0));
  CHECK(at(ground.point({0.0, 1.0, 30.0}), 75.0, 0.0, 1000.0)); // left is +Z
  CHECK(at(ground.pointBack(ground.point({3.0, -2.0, 1.0})), 3.0, -2.0, 1.0));
  CHECK(at(ground.wayBack(ground.way({0.0, 0.0, 1.0})), 0.0, 0.0, 1.0));
  // The aircraft stands still in the design wherever it flies.
  const FlightPose away = FlightPose::ofAngles({120.0, -40.0, 25.0}, 30.0, 10.0, 70.0);
  CHECK(at(GroundPlace::of(aircraft, away).point(away.position), 75.0, 0.0, 0.0, 1e-4));
  // The nose up, to the right, and rolled to the right.
  CHECK(turned(FlightPose::ofAngles({}, 0.0, 10.0, 0.0).turn, {1.0, 0.0, 0.0})[2] > 0.17);
  CHECK(turned(FlightPose::ofAngles({}, 0.0, 0.0, 10.0).turn, {1.0, 0.0, 0.0})[1] < -0.17);
  CHECK(turned(FlightPose::ofAngles({}, 10.0, 0.0, 0.0).turn, {0.0, 1.0, 0.0})[2] > 0.17);
  // The same turn from a flight's frame: 10° of pitch there raises the nose.
  const double half = 5.0 * 3.14159265358979323846 / 180.0;
  const FlightPose pitched = FlightPose::ofFrame({5.0, 2.0, -30.0}, {std::cos(half), 0.0, std::sin(half), 0.0});
  CHECK(at(pitched.position, 5.0, -2.0, 30.0));
  CHECK(turned(pitched.turn, {1.0, 0.0, 0.0})[2] > 0.17);
}

void mirrorTests() {
  // Half the wing modeled, the plane of symmetry at y = 50.
  const QJsonObject read{{key("axes"), QJsonObject{{key("forward"), QJsonArray{-1, 0, 0}},
                                                   {key("right"), QJsonArray{0, 1, 0}},
                                                   {key("up"), QJsonArray{0, 0, 1}},
                                                   {key("origin"), QJsonArray{0, 50, 0}}}},
                         {key("balance"), QJsonObject{{key("center_of_gravity"), QJsonArray{75, 50, 0}}}},
                         {key("mirrored_bodies"),
                          QJsonArray{QJsonObject{{key("body"), key("F2.b0")}},
                                     QJsonObject{{key("body"), key("F3.b0")}, {key("occurrence"), key("O1")}}}}};
  FlightAircraft aircraft;
  CHECK(FlightAircraft::of(read, aircraft));
  CHECK(at(aircraft.images.point, 0.0, 50.0, 0.0) && at(aircraft.images.across, 0.0, 1.0, 0.0));
  CHECK(aircraft.images.bodies.size() == 2);
  if (aircraft.images.bodies.size() == 2) {
    CHECK(aircraft.images.bodies[0].first == key("F2.b0") && aircraft.images.bodies[0].second.isEmpty());
    CHECK(aircraft.images.bodies[1].first == key("F3.b0") && aircraft.images.bodies[1].second == key("O1"));
  }
}

void cameraTests() {
  const FlightPose start = FlightPose::ofAngles({0.0, 0.0, 30.0}, 0.0, 0.0, 0.0);
  ChaseCamera chase;
  chase.reset(start, 1600.0);
  const FlightCamera behind = chase.follow(start, 0.0);
  CHECK(behind.eye[0] < 0.0 && behind.eye[2] > 30.0 && behind.target[0] > 0.0);
  // Flying to the left for three seconds, it has turned after the aircraft.
  FlightPose pose = start;
  FlightCamera now = behind;
  for (int i = 0; i < 300; ++i) {
    pose.position[1] += 0.08;
    now = chase.follow(pose, 0.01);
  }
  CHECK(now.eye[1] < pose.position[1] - 1.0);
  CHECK(std::abs(now.eye[0] - pose.position[0]) < 0.5);
  // Never under the ground.
  FlightPose low = start;
  low.position[2] = 0.0;
  chase.reset(low, 100.0);
  CHECK(chase.follow(low, 0.0).eye[2] >= 0.3);
  const FlightCamera pilot = pilotCamera(pose, 1600.0);
  CHECK(at(pilot.target, pose.position[0], pose.position[1], pose.position[2]));
  CHECK(std::abs(pilot.eye[2] - 1.7) < 1e-9 && pilot.eye[1] >= 10.0);
}

void controlTests() {
  CHECK(elevatorKey(true, false) == FlightKey::NoseUp);
  CHECK(elevatorKey(false, false) == FlightKey::NoseDown);
  CHECK(elevatorKey(true, true) == FlightKey::NoseDown);
  FlightControls controls;
  controls.reset(0.25);
  controls.hold(FlightKey::NoseUp, true);
  controls.advance(0.1);
  CHECK(controls.elevator > 0.1 && controls.elevator < 1.0); // gradually
  controls.advance(2.0);
  CHECK(controls.elevator == 1.0);
  controls.hold(FlightKey::NoseUp, false);
  controls.advance(0.05);
  CHECK(controls.elevator > 0.0 && controls.elevator < 1.0);
  controls.advance(2.0);
  CHECK(controls.elevator == 0.0); // back in the middle
  CHECK(std::abs(controls.throttle - 0.25) < 1e-12); // stays where it was left
  controls.hold(FlightKey::ThrottleUp, true);
  controls.advance(5.0);
  CHECK(controls.throttle == 1.0);
  controls.release();
  CHECK(!controls.held(FlightKey::ThrottleUp));
}

// A gamepad's sticks (mitcad#6634).
void stickTests() {
  // Let go, a stick rests a little off its middle.
  const FlightSticks still = FlightSticks::of(0.1, -0.1, 0.1, 0.1);
  CHECK(still.elevator == 0.0 && still.ailerons == 0.0 && still.rudder == 0.0 && still.throttle == 0.0);
  // The right one pulled back raises the nose, to the right rolls right; the
  // left one to the right turns right, pushed forward gives throttle.
  const FlightSticks out = FlightSticks::of(1.0, -1.0, 1.0, 1.0);
  CHECK(out.elevator == 1.0 && out.ailerons == 1.0 && out.rudder == 1.0 && out.throttle == 1.0);
  const FlightSticks half = FlightSticks::of(0.0, 0.0, -0.5625, 0.0); // half way from 0.125 to 1
  CHECK(std::abs(half.ailerons + 0.5) < 1e-12 && half.elevator == 0.0);

  FlightControls controls;
  controls.reset(0.5);
  controls.steer(FlightSticks::of(0.0, 1.0, -0.5625, 0.0));
  controls.advance(0.016);
  CHECK(std::abs(controls.ailerons + 0.5) < 1e-12); // followed at once
  CHECK(controls.elevator == 0.0);
  CHECK(controls.throttle < 0.5 && controls.throttle > 0.45); // gradually
  controls.advance(5.0);
  CHECK(controls.throttle == 0.0);
  // A held key wins over the stick.
  controls.hold(FlightKey::RollRight, true);
  controls.advance(2.0);
  CHECK(controls.ailerons == 1.0);
  // Losing the keyboard lets go of both.
  controls.release();
  controls.advance(2.0);
  CHECK(controls.ailerons == 0.0);
}

QJsonObject mode(double growth, double frequency, double way) {
  const auto part = [](double amplitude) { return QJsonObject{{key("amplitude"), amplitude}, {key("phase"), 0.0}}; };
  return {{key("root"), QJsonArray{growth, frequency}},
          {key("shape"), QJsonObject{{key("forward"), part(0.0)}, {key("right"), part(0.0)}, {key("up"), part(way)},
                                     {key("roll"), part(0.0)}, {key("pitch"), part(1.0)}, {key("yaw"), part(0.0)}}}};
}

void motionTests() {
  CHECK(FlightMotion().empty());
  CHECK(FlightMotion(QJsonObject(), 10.0, 1600.0).empty());
  // One that swings in 4.6 s and halves in 7.1 s, 10° large.
  const FlightMotion slow(mode(-0.0976, 1.366, 0.02), 10.0, 1600.0);
  CHECK(!slow.empty());
  CHECK(std::abs(slow.turning() - 10.0) < 1e-9);
  CHECK(slow.clip() >= 3.0 && slow.clip() <= 12.0);
  CHECK(std::abs(slow.at(0.0).position[2] - 0.2) < 1e-9);
  CHECK(std::abs(slow.at(slow.clip()).position[2] - 0.2) < 1e-9); // from the beginning again
  // A way that would leave the picture makes the turning smaller.
  const FlightMotion wide(mode(-0.0976, 1.366, 1.0), 10.0, 1600.0);
  CHECK(std::abs(wide.at(0.0).position[2] - 2.4) < 1e-9);
  CHECK(wide.turning() < 10.0);
  // A fast one is slowed down, a slow one hurried.
  CHECK(FlightMotion(mode(-8.0, 12.0, 0.0), 10.0, 1600.0).rate() < 0.5);
  const FlightMotion spiral(mode(0.02, 0.0, 0.0), 10.0, 1600.0);
  CHECK(spiral.rate() > 5.0);
  // A growing one ends at its size.
  CHECK(turned(spiral.at(0.0).turn, {1.0, 0.0, 0.0})[2] < 0.03);
  CHECK(motionRateText(1.0).isEmpty());
  CHECK(motionRateText(9.6).contains(QStringLiteral("10 times faster")));
  CHECK(motionRateText(0.25).contains(QStringLiteral("4 times slower")));
}

void textTests() {
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  const Units metric = unitsFor(QStringLiteral("mm"));
  const Units inch = unitsFor(QStringLiteral("in"));
  CHECK(flightSpeedText(8.24, metric) == QStringLiteral("8.2\u00a0m/s"));
  CHECK(flightSpeedText(3.048, inch) == QStringLiteral("10.0\u00a0ft/s"));
  CHECK(flightHeightText(29.4, metric) == QStringLiteral("29\u00a0m"));
  CHECK(flightHeightText(2.44, metric) == QStringLiteral("2.4\u00a0m"));
  CHECK(flightAngleText(0.0541) == QString::fromUtf8("3.1°"));
  CHECK(flightThrottleText(0.452) == QStringLiteral("Throttle 45\u00a0%"));
  CHECK(flightStallText(0.05).isEmpty());
  CHECK(!flightStallText(0.4).isEmpty());
  CHECK(flightEndText(9.2, metric) == QStringLiteral("The aircraft hit the ground at 9\u00a0m/s."));
  CHECK(flightEndText(3.048, inch) == QStringLiteral("The aircraft hit the ground at 10\u00a0ft/s."));
  // The log has ordinary spaces: the UI tests read it.
  CHECK(loggedText(flightEndText(9.2, metric)) == QStringLiteral("The aircraft hit the ground at 9 m/s."));
  CHECK(!flightEndText(-1.0, metric).contains(QStringLiteral("ground")));
  QLocale::setDefault(before);
}

// The number left of a text pasted into a start field, or nothing when the
// field refuses it. Qt puts the suffix after a text that does not end with it
// before it calls validate; the field then takes one suffix off and reads the
// rest as a number (mitcad#6813).
QString startNumber(QString text, const QString& unit) {
  const QString suffix = withUnit(QString(), unit);
  if (!text.endsWith(suffix)) {
    text += suffix;
  }
  joinTypedUnit(text, suffix);
  CHECK(text.endsWith(suffix)); // the nonbreaking space stays the field's
  const QString number = text.chopped(suffix.size()).trimmed();
  bool read = false;
  number.toDouble(&read);
  return read ? number : QString();
}

void startFieldTests() {
  const auto unitOf = [](const char* quantity, const char* length) {
    return flowUnit(QString::fromLatin1(quantity), unitsFor(QString::fromLatin1(length))).name;
  };
  // Height's and Speed's (and Wind's) in a metric and in an inch design.
  const QString units[] = {unitOf("m", "mm"), unitOf("m/s", "mm"), unitOf("m", "in"), unitOf("m/s", "in")};
  CHECK(units[0] == QStringLiteral("m") && units[1] == QStringLiteral("m/s"));
  CHECK(units[2] == QStringLiteral("ft") && units[3] == QStringLiteral("ft/s"));
  const QString number = QStringLiteral("30");
  const QChar joint(0x00A0);
  for (const QString& unit : units) {
    const QString spaced = QLatin1Char(' ') + unit;
    const QString joined = joint + unit;
    CHECK(startNumber(number, unit) == number);
    CHECK(startNumber(number + spaced, unit) == number);
    CHECK(startNumber(number + joined, unit) == number);
    // Pasted over the number alone, before the suffix that stays (Tab and
    // Select All select no suffix).
    CHECK(startNumber(number + spaced + joined, unit) == number);
    CHECK(startNumber(number + joined + joined, unit) == number);
    // The unit twice.
    CHECK(startNumber(number + spaced + spaced, unit).isEmpty());
    CHECK(startNumber(number + joined + spaced, unit).isEmpty());
    CHECK(startNumber(number + joined + joined + joined, unit).isEmpty());
    // Another unit.
    for (const QString& other : units) {
      if (other != unit) {
        CHECK(startNumber(number + QLatin1Char(' ') + other, unit).isEmpty());
        CHECK(startNumber(number + joint + other, unit).isEmpty());
      }
    }
    CHECK(startNumber(number + QStringLiteral(" kg"), unit).isEmpty());
  }
}

} // namespace

int flightMathTests() {
  failures = 0;
  groundTests();
  mirrorTests();
  cameraTests();
  controlTests();
  stickTests();
  motionTests();
  textTests();
  startFieldTests();
  return failures;
}

MITCAD_UNIT_TEST(flightMathTests);
