// SPDX-License-Identifier: MIT
// A test flight's and a flight mode's picture (mitcad#6077, app/COMMANDS.md
// "The Simulate workspace: Test Flight"): where the ground lies as seen from
// the aircraft, the chase and the ground camera, the keys as controls, a
// flight mode as a motion one can watch, and the readouts in words. The
// aircraft stays where the design has it; the ground and the camera move, so
// that nothing of the design is touched. Plain Qt Core, read by the unit
// test flight_math; the view draws it in view/FlightView.cpp.
//
// The ground's axes: x along the start heading, y to its left, z up, in
// meters from the place on the ground under the start.
#pragma once

#include <array>
#include <cstddef>
#include <utility>
#include <vector>

#include <QJsonObject>
#include <QString>

namespace mitcad::simulate {

struct Units; // SimulationUnits.hpp

using Vector3 = std::array<double, 3>;

// The half of an aircraft that is not modeled: bodies the picture shows a
// second time, mirrored in the plane of symmetry.
struct MirrorImages {
  Vector3 point{};                                 // of the plane (mm)
  Vector3 across{0.0, 1.0, 0.0};                   // the unit vector across it
  std::vector<std::pair<QString, QString>> bodies; // each one's name and its occurrence
};

// The aircraft in the design: its unit axes, its center of gravity (mm) and
// its size, the wing's span (mm).
struct FlightAircraft {
  Vector3 forward{1.0, 0.0, 0.0};
  Vector3 right{0.0, -1.0, 0.0};
  Vector3 up{0.0, 0.0, 1.0};
  Vector3 center{};
  double span = 1000.0;
  MirrorImages images;

  // From `simulation_surfaces`' answer: its axes, its center of gravity, its
  // longest span and the bodies of a half modeled alone. False when the
  // answer has no axes.
  static bool of(const QJsonObject& surfaces, FlightAircraft& aircraft);
};

// Where the aircraft is in the ground's axes and how it is turned.
struct FlightPose {
  Vector3 position{}; // m
  // The unit quaternion w, x, y, z that turns the aircraft's axes (forward,
  // left, up) into the ground's.
  std::array<double, 4> turn{1.0, 0.0, 0.0, 0.0};

  // From a flight's frame: forward, right and down from the start, and the
  // quaternion that turns forward, right and down.
  static FlightPose ofFrame(const Vector3& position, const std::array<double, 4>& attitude);
  // From the turning in roll (to the right), pitch (nose up) and yaw (nose
  // to the right), in degrees.
  static FlightPose ofAngles(const Vector3& position, double roll, double pitch, double yaw);
};

// A direction of the aircraft (forward, left, up) in the ground's axes, and
// back.
Vector3 turned(const std::array<double, 4>& turn, const Vector3& way);
Vector3 turnedBack(const std::array<double, 4>& turn, const Vector3& way);

// The ground as the design's coordinates see it while the aircraft stands
// still in the design: the ground's axes as unit vectors and its origin (mm).
struct GroundPlace {
  Vector3 x{1.0, 0.0, 0.0};
  Vector3 y{0.0, 1.0, 0.0};
  Vector3 z{0.0, 0.0, 1.0};
  Vector3 origin{};

  static GroundPlace of(const FlightAircraft& aircraft, const FlightPose& pose);
  // A point of the ground's axes (m) in the design (mm), a direction, and a
  // point and a direction of the design in the ground's axes.
  Vector3 point(const Vector3& at) const;
  Vector3 way(const Vector3& direction) const;
  Vector3 pointBack(const Vector3& at) const;
  Vector3 wayBack(const Vector3& direction) const;
};

// A camera in the ground's axes (m).
struct FlightCamera {
  Vector3 eye{};
  Vector3 target{};
  Vector3 up{0.0, 0.0, 1.0};
};

// Behind the aircraft and a little over it, looking where it flies; it turns
// after the aircraft's way over the ground and keeps the horizon level.
class ChaseCamera {
public:
  void reset(const FlightPose& pose, double span);
  FlightCamera follow(const FlightPose& pose, double seconds);

private:
  FlightCamera at(const FlightPose& pose) const;
  double m_distance = 5.0;
  double m_heading = 0.0; // radians, to the left
  Vector3 m_last{};
};

// A pilot standing on the ground beside the start, eyes 1.7 m high.
FlightCamera pilotCamera(const FlightPose& pose, double span);

// The keys a flight is flown with.
enum class FlightKey { NoseUp, NoseDown, RollLeft, RollRight, YawLeft, YawRight, ThrottleUp, ThrottleDown };
constexpr std::size_t kFlightKeys = 8;

// What a gamepad's sticks ask for, -1 to 1 each, 0 in the middle, with the
// signs of FlightControls.
struct FlightSticks {
  double elevator = 0.0;
  double ailerons = 0.0;
  double rudder = 0.0;
  double throttle = 0.0; // more or less, by how fast it is to change

  // The layout most model pilots fly: elevator and ailerons on the right
  // stick, rudder and throttle on the left. `Y` is positive for a stick
  // pulled back. The middle eighth of a stick's way counts as let go.
  static FlightSticks of(double leftX, double leftY, double rightX, double rightY);
};

// The controls as the held keys move them: gradually out, back to the middle
// when released; the throttle stays where it was left. A gamepad's stick is
// followed at once while no key of its control is held; its left stick springs
// back to the middle, so it moves the throttle as the keys do.
class FlightControls {
public:
  double elevator = 0.0; // -1 to 1, positive raises the nose
  double ailerons = 0.0; // positive rolls to the right
  double rudder = 0.0;   // positive turns the nose to the right
  double throttle = 0.0; // 0 to 1

  void hold(FlightKey key, bool held);
  void release(); // every key and stick
  void steer(const FlightSticks& sticks) { m_sticks = sticks; }
  bool held(FlightKey key) const { return m_held[static_cast<std::size_t>(key)]; }
  // Everything in the middle, the throttle given.
  void reset(double start);
  void advance(double seconds);

private:
  std::array<bool, kFlightKeys> m_held{};
  FlightSticks m_sticks;
};

// The down arrow raises the nose, as a stick pulled back does; `reversed`:
// the up arrow does.
FlightKey elevatorKey(bool downArrow, bool reversed);

// A flight mode (`simulation_flight_modes`) as a motion to watch: from its
// beginning until it has nearly died out (or grown to its size), over and
// over. Fast ones are slowed down and slow ones hurried so that a clip takes
// from 3 to 12 seconds.
class FlightMotion {
public:
  FlightMotion() = default;
  // `turning`: its largest turning (degrees); less where the way beside the
  // steady flight would grow past one and a half spans.
  FlightMotion(const QJsonObject& mode, double turning, double span);

  bool empty() const { return !(m_clip > 0.0); }
  // Beside the steady flight after `seconds` of watching.
  FlightPose at(double seconds) const;
  // Seconds of watching until it begins again, and how many seconds of the
  // flight one of them shows.
  double clip() const { return m_clip; }
  double rate() const { return m_rate; }
  // The largest turning shown (degrees).
  double turning() const { return m_turning; }

private:
  struct Part {
    double amplitude = 0.0;
    double phase = 0.0; // radians
  };
  std::array<Part, 6> m_parts{}; // forward, right, up, roll, pitch, yaw
  double m_growth = 0.0;         // 1/s
  double m_frequency = 0.0;      // rad/s
  double m_length = 0.0;         // s of the flight
  double m_clip = 0.0;
  double m_rate = 1.0;
  double m_scale = 1.0;
  double m_turning = 0.0;
};

// "Shown 4 times slower than it is.", "Shown 3 times faster than it is.";
// empty at about its own speed.
QString motionRateText(double rate);

// The readouts, each with its unit: "8.2 m/s", "29 m", "3.1°"; an inch
// design's in ft/s and ft. A nonbreaking space joins the two (withUnit).
QString flightSpeedText(double speed, const Units& units);
QString flightHeightText(double height, const Units& units);
QString flightAngleText(double radians);
// "Throttle 45 %", from a share of 0 to 1.
QString flightThrottleText(double share);
// "Stalled" while more than a tenth of the wing and tail is; else empty.
QString flightStallText(double stalled);
// Why a flight ended: it hit the ground at a speed, or (`speed` negative)
// its motion became too fast to compute.
QString flightEndText(double speed, const Units& units);

// A start field's text as Qt hands it to the field's validate: Qt has already
// put the suffix after a text that does not end with it, so a pasted "30 m"
// comes with the unit twice. One unit after the number, joined by an ordinary
// or a nonbreaking space, becomes the field's suffix; any other text is left
// for the field to refuse (mitcad#6813).
void joinTypedUnit(QString& text, const QString& suffix);

} // namespace mitcad::simulate
