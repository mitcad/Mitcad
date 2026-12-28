// SPDX-License-Identifier: MIT
// A test flight's and a flight mode's picture (mitcad#6077): see
// FlightMath.hpp.
#include "FlightMath.hpp"

#include "FlowStudy.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::simulate {
namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kDegree = kPi / 180.0;

// The keys: seconds to full deflection, seconds back to the middle, seconds
// from no throttle to full.
constexpr double kOutSeconds = 0.4;
constexpr double kBackSeconds = 0.25;
constexpr double kThrottleSeconds = 1.5;

double dot(const Vector3& a, const Vector3& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

Vector3 sum(const Vector3& a, const Vector3& b, double by) {
  return {a[0] + by * b[0], a[1] + by * b[1], a[2] + by * b[2]};
}

Vector3 cross(const Vector3& a, const Vector3& b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}

bool vectorOf(const QJsonValue& value, Vector3& vector) {
  const QJsonArray numbers = value.toArray();
  if (numbers.size() != 3) {
    return false;
  }
  for (int k = 0; k < 3; ++k) {
    if (!numbers.at(k).isDouble()) {
      return false;
    }
    vector[static_cast<std::size_t>(k)] = numbers.at(k).toDouble();
  }
  return true;
}

std::array<double, 4> product(const std::array<double, 4>& a, const std::array<double, 4>& b) {
  return {a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
          a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]};
}

QString shown(double value, int decimals) { return localNumber(value, decimals); }

} // namespace

bool FlightAircraft::of(const QJsonObject& surfaces, FlightAircraft& aircraft) {
  const QJsonObject axes = surfaces.value(QStringLiteral("axes")).toObject();
  FlightAircraft found;
  if (!vectorOf(axes.value(QStringLiteral("forward")), found.forward) ||
      !vectorOf(axes.value(QStringLiteral("right")), found.right) ||
      !vectorOf(axes.value(QStringLiteral("up")), found.up)) {
    return false;
  }
  const QJsonObject balance = surfaces.value(QStringLiteral("balance")).toObject();
  if (!vectorOf(balance.value(QStringLiteral("center_of_gravity")), found.center) &&
      !vectorOf(axes.value(QStringLiteral("origin")), found.center)) {
    return false;
  }
  double span = 0.0;
  for (const QJsonValue& surface : surfaces.value(QStringLiteral("surfaces")).toArray()) {
    span = std::max(span, surface.toObject().value(QStringLiteral("span")).toDouble());
  }
  if (span > 0.0) {
    found.span = span;
  }
  // The images need the plane they are mirrored in.
  if (vectorOf(axes.value(QStringLiteral("origin")), found.images.point)) {
    found.images.across = found.right;
    for (const QJsonValue& value : surfaces.value(QStringLiteral("mirrored_bodies")).toArray()) {
      const QJsonObject body = value.toObject();
      found.images.bodies.emplace_back(body.value(QStringLiteral("body")).toString(),
                                       body.value(QStringLiteral("occurrence")).toString());
    }
  }
  aircraft = found;
  return true;
}

FlightPose FlightPose::ofFrame(const Vector3& position, const std::array<double, 4>& attitude) {
  // Half a turn about the forward axis takes right and down to left and up.
  return {{position[0], -position[1], -position[2]}, {attitude[0], attitude[1], -attitude[2], -attitude[3]}};
}

FlightPose FlightPose::ofAngles(const Vector3& position, double roll, double pitch, double yaw) {
  // With y to the left and z up, a positive turn about y lowers the nose
  // and one about z turns it to the left.
  const double r = 0.5 * roll * kDegree;
  const double p = -0.5 * pitch * kDegree;
  const double w = -0.5 * yaw * kDegree;
  const std::array<double, 4> about = product(product({std::cos(w), 0.0, 0.0, std::sin(w)},
                                                      {std::cos(p), 0.0, std::sin(p), 0.0}),
                                              {std::cos(r), std::sin(r), 0.0, 0.0});
  return {position, about};
}

Vector3 turned(const std::array<double, 4>& turn, const Vector3& way) {
  const Vector3 axis{turn[1], turn[2], turn[3]};
  const Vector3 first = cross(axis, way);
  const Vector3 second = cross(axis, sum(first, way, turn[0]));
  return sum(way, second, 2.0);
}

Vector3 turnedBack(const std::array<double, 4>& turn, const Vector3& way) {
  return turned({turn[0], -turn[1], -turn[2], -turn[3]}, way);
}

GroundPlace GroundPlace::of(const FlightAircraft& aircraft, const FlightPose& pose) {
  // A direction given along the aircraft's forward, left and up in the
  // design.
  const auto inDesign = [&aircraft](const Vector3& own) {
    Vector3 way{};
    way = sum(way, aircraft.forward, own[0]);
    way = sum(way, aircraft.right, -own[1]);
    return sum(way, aircraft.up, own[2]);
  };
  GroundPlace place;
  place.x = inDesign(turnedBack(pose.turn, {1.0, 0.0, 0.0}));
  place.y = inDesign(turnedBack(pose.turn, {0.0, 1.0, 0.0}));
  place.z = inDesign(turnedBack(pose.turn, {0.0, 0.0, 1.0}));
  place.origin = aircraft.center;
  place.origin = sum(place.origin, place.x, -1000.0 * pose.position[0]);
  place.origin = sum(place.origin, place.y, -1000.0 * pose.position[1]);
  place.origin = sum(place.origin, place.z, -1000.0 * pose.position[2]);
  return place;
}

Vector3 GroundPlace::way(const Vector3& direction) const {
  Vector3 found{};
  found = sum(found, x, direction[0]);
  found = sum(found, y, direction[1]);
  return sum(found, z, direction[2]);
}

Vector3 GroundPlace::point(const Vector3& at) const { return sum(origin, way(at), 1000.0); }

Vector3 GroundPlace::wayBack(const Vector3& direction) const {
  return {dot(direction, x), dot(direction, y), dot(direction, z)};
}

Vector3 GroundPlace::pointBack(const Vector3& at) const {
  const Vector3 from = wayBack(sum(at, origin, -1.0));
  return {from[0] / 1000.0, from[1] / 1000.0, from[2] / 1000.0};
}

void ChaseCamera::reset(const FlightPose& pose, double span) {
  m_distance = std::max(0.5, 2.2 * span / 1000.0);
  const Vector3 nose = turned(pose.turn, {1.0, 0.0, 0.0});
  m_heading = std::atan2(nose[1], nose[0]);
  m_last = pose.position;
}

FlightCamera ChaseCamera::at(const FlightPose& pose) const {
  const Vector3 along{std::cos(m_heading), std::sin(m_heading), 0.0};
  FlightCamera camera;
  camera.eye = sum(pose.position, along, -m_distance);
  camera.eye[2] = std::max(0.3, camera.eye[2] + 0.35 * m_distance);
  camera.target = sum(pose.position, along, 0.6 * m_distance);
  return camera;
}

FlightCamera ChaseCamera::follow(const FlightPose& pose, double seconds) {
  const double dx = pose.position[0] - m_last[0];
  const double dy = pose.position[1] - m_last[1];
  m_last = pose.position;
  // While it goes up or down only, the camera stays as it is turned.
  if (seconds > 0.0 && std::hypot(dx, dy) > 0.2 * seconds) {
    const double off = std::remainder(std::atan2(dy, dx) - m_heading, 2.0 * kPi);
    m_heading += off * (1.0 - std::exp(-2.5 * seconds));
  }
  return at(pose);
}

FlightCamera pilotCamera(const FlightPose& pose, double span) {
  FlightCamera camera;
  camera.eye = {0.0, std::max(10.0, 6.0 * span / 1000.0), 1.7};
  camera.target = pose.position;
  return camera;
}

void FlightControls::hold(FlightKey key, bool held) { m_held[static_cast<std::size_t>(key)] = held; }

void FlightControls::release() {
  m_held.fill(false);
  m_sticks = {};
}

FlightSticks FlightSticks::of(double leftX, double leftY, double rightX, double rightY) {
  constexpr double kMiddle = 0.125;
  const auto pushed = [](double way) {
    const double out = std::clamp((std::abs(way) - kMiddle) / (1.0 - kMiddle), 0.0, 1.0);
    return way < 0.0 ? -out : out;
  };
  FlightSticks sticks;
  sticks.elevator = pushed(rightY);
  sticks.ailerons = pushed(rightX);
  sticks.rudder = pushed(leftX);
  sticks.throttle = -pushed(leftY);
  return sticks;
}

void FlightControls::reset(double start) {
  elevator = 0.0;
  ailerons = 0.0;
  rudder = 0.0;
  throttle = std::clamp(start, 0.0, 1.0);
  release();
}

void FlightControls::advance(double seconds) {
  if (!(seconds > 0.0)) {
    return;
  }
  const auto pushed = [this](FlightKey more, FlightKey less) {
    return (held(more) ? 1.0 : 0.0) - (held(less) ? 1.0 : 0.0);
  };
  const auto move = [seconds](double& value, double wanted) {
    const bool out = wanted != 0.0 && wanted * value >= 0.0;
    const double step = seconds / (out ? kOutSeconds : kBackSeconds);
    value = value < wanted ? std::min(wanted, value + step) : std::max(wanted, value - step);
  };
  const auto steered = [&move](double& value, double keys, double stick) {
    if (keys == 0.0 && stick != 0.0) {
      value = stick;
    } else {
      move(value, keys);
    }
  };
  steered(elevator, pushed(FlightKey::NoseUp, FlightKey::NoseDown), m_sticks.elevator);
  steered(ailerons, pushed(FlightKey::RollRight, FlightKey::RollLeft), m_sticks.ailerons);
  steered(rudder, pushed(FlightKey::YawRight, FlightKey::YawLeft), m_sticks.rudder);
  const double more =
      std::clamp(pushed(FlightKey::ThrottleUp, FlightKey::ThrottleDown) + m_sticks.throttle, -1.0, 1.0);
  throttle = std::clamp(throttle + more * seconds / kThrottleSeconds, 0.0, 1.0);
}

FlightKey elevatorKey(bool downArrow, bool reversed) {
  return downArrow != reversed ? FlightKey::NoseUp : FlightKey::NoseDown;
}

FlightMotion::FlightMotion(const QJsonObject& mode, double turning, double span) {
  const QJsonArray root = mode.value(QStringLiteral("root")).toArray();
  const QJsonObject shape = mode.value(QStringLiteral("shape")).toObject();
  if (root.size() != 2 || shape.isEmpty() || !(turning > 0.0)) {
    return;
  }
  m_growth = root.at(0).toDouble();
  m_frequency = std::abs(root.at(1).toDouble());
  const char* const names[] = {"forward", "right", "up", "roll", "pitch", "yaw"};
  double way = 0.0;
  double most = 0.0;
  for (std::size_t k = 0; k < m_parts.size(); ++k) {
    const QJsonObject part = shape.value(QLatin1String(names[k])).toObject();
    m_parts[k].amplitude = part.value(QStringLiteral("amplitude")).toDouble();
    m_parts[k].phase = part.value(QStringLiteral("phase")).toDouble() * kDegree;
    double& largest = k < 3 ? way : most;
    largest = std::max(largest, std::abs(m_parts[k].amplitude));
  }
  if (!(way > 0.0) && !(most > 0.0)) {
    return;
  }
  // The largest turning wanted, unless its way would leave the picture.
  const double room = 1.5 * span / 1000.0;
  m_scale = most > 0.0 ? turning / most : room / way;
  if (way * m_scale > room && room > 0.0) {
    m_scale = room / way;
  }
  m_turning = m_scale * most;
  // Until a tenth is left (or it has grown tenfold), at least one swing and
  // at most five.
  const double fade = std::abs(m_growth) > 1e-9 ? std::log(10.0) / std::abs(m_growth) : 0.0;
  if (m_frequency > 1e-9) {
    const double period = 2.0 * kPi / m_frequency;
    m_length = fade > 0.0 ? std::clamp(fade, period, 5.0 * period) : 5.0 * period;
  } else {
    m_length = fade > 0.0 ? fade : 10.0;
  }
  m_clip = std::clamp(m_length, 3.0, 12.0);
  m_rate = m_length / m_clip;
}

FlightPose FlightMotion::at(double seconds) const {
  if (empty()) {
    return {};
  }
  const double t = std::fmod(std::max(0.0, seconds), m_clip) * m_rate;
  // A growing one ends at its size.
  const double size = m_scale * std::exp(m_growth * (m_growth > 0.0 ? t - m_length : t));
  std::array<double, 6> now{};
  for (std::size_t k = 0; k < now.size(); ++k) {
    now[k] = size * m_parts[k].amplitude * std::cos(m_frequency * t + m_parts[k].phase);
  }
  return FlightPose::ofAngles({now[0], -now[1], now[2]}, now[3], now[4], now[5]);
}

QString motionRateText(double rate) {
  if (rate >= 1.5) {
    return QCoreApplication::translate("SimulationFlight", "Shown %1 times faster than it is.").arg(shown(rate, 0));
  }
  if (rate > 0.0 && rate <= 1.0 / 1.5) {
    return QCoreApplication::translate("SimulationFlight", "Shown %1 times slower than it is.")
        .arg(shown(1.0 / rate, 0));
  }
  return QString();
}

QString flightSpeedText(double speed, const Units& units) {
  const QuantityUnit unit = flowUnit(QStringLiteral("m/s"), units);
  return withUnit(shown(toShown(speed, unit), 1), unit.name);
}

QString flightHeightText(double height, const Units& units) {
  const QuantityUnit unit = flowUnit(QStringLiteral("m"), units);
  const double value = toShown(height, unit);
  return withUnit(shown(value, value < 10.0 ? 1 : 0), unit.name);
}

QString flightAngleText(double radians) { return shown(radians / kDegree, 1) + QChar(0x00B0); }

QString flightThrottleText(double share) {
  // The percent sign stays in the text: some languages write it first.
  return QCoreApplication::translate("SimulationFlight", "Throttle %1\u00a0%").arg(shown(100.0 * share, 0));
}

QString flightStallText(double stalled) {
  return stalled > 0.1 ? QCoreApplication::translate("SimulationFlight", "Stalled") : QString();
}

QString flightEndText(double speed, const Units& units) {
  if (speed < 0.0) {
    return QCoreApplication::translate("SimulationFlight", "The flight ended: its motion became too fast to compute.");
  }
  const QuantityUnit unit = flowUnit(QStringLiteral("m/s"), units);
  return QCoreApplication::translate("SimulationFlight", "The aircraft hit the ground at %1.")
      .arg(withUnit(shown(toShown(speed, unit), 0), unit.name));
}

void joinTypedUnit(QString& text, const QString& suffix) {
  if (!suffix.startsWith(QChar(0x00A0))) {
    return;
  }
  const QString typed = text.endsWith(suffix) ? text.chopped(suffix.size()) : text;
  if (typed.endsWith(suffix) || typed.endsWith(QLatin1Char(' ') + suffix.mid(1))) {
    text = typed.chopped(suffix.size()) + suffix;
  }
}

} // namespace mitcad::simulate
