// SPDX-License-Identifier: MIT
#pragma once

// A view's orientation as Pitch, Yaw and Roll in degrees (mitcad#5476,
// Edit Named View…, app/COMMANDS.md "Edit Named View: Pitch, Yaw and
// Roll"). Yaw turns about the design's Z axis: 0° looks at the Front,
// 90° from the Left, -90° from the Right, 180° from the Back. Pitch is the
// elevation of the eye above the horizon: 90° looks down from the Top,
// -90° up from the Bottom; there yaw says which way is up on the screen
// (0°: the design's Y up from the Top, as the orientation cube's Top face
// shows it). Roll turns about the line of sight, a positive roll turns the
// model clockwise on the screen. The standard views come out exact (the
// sines and cosines of whole quarter turns are exact), so Front and Top
// match the orientation cube's faces. Header-only: the unit tests
// (tests/view_angles.cpp) check the standard views and the round trip.

#include <algorithm>
#include <cmath>

#include <gp_Dir.hxx>
#include <gp_XYZ.hxx>

namespace mitcad {

struct ViewAngles {
  double pitch = 0.0; // degrees, -90 to 90
  double yaw = 0.0;   // degrees, -180 to 180
  double roll = 0.0;  // degrees, -180 to 180
};

// The way from the target to the eye and the screen's up.
struct ViewFrame {
  gp_Dir toEye = gp_Dir(0, -1, 0);
  gp_Dir up = gp_Dir(0, 0, 1);
};

// An angle in degrees turned into (-180, 180]: 270 is -90, -180 is 180.
inline double wrapDegrees(double degrees) {
  double turned = std::fmod(degrees, 360.0);
  if (turned > 180.0) {
    turned -= 360.0;
  } else if (turned <= -180.0) {
    turned += 360.0;
  }
  return turned == 0.0 ? 0.0 : turned; // no -0
}

// A pitch in degrees held to [-90, 90].
inline double clampPitch(double degrees) { return std::clamp(degrees, -90.0, 90.0); }

// The sine and the cosine of an angle in degrees, exact at whole quarter
// turns.
inline void sinCosDegrees(double degrees, double& sine, double& cosine) {
  double turned = std::fmod(degrees, 360.0);
  if (turned < 0.0) {
    turned += 360.0;
  }
  if (turned == 0.0) {
    sine = 0.0;
    cosine = 1.0;
  } else if (turned == 90.0) {
    sine = 1.0;
    cosine = 0.0;
  } else if (turned == 180.0) {
    sine = 0.0;
    cosine = -1.0;
  } else if (turned == 270.0) {
    sine = -1.0;
    cosine = 0.0;
  } else {
    constexpr double kRadiansPerDegree = 3.14159265358979323846 / 180.0;
    sine = std::sin(turned * kRadiansPerDegree);
    cosine = std::cos(turned * kRadiansPerDegree);
  }
}

// The view the angles give; pitch held to [-90, 90], yaw and roll wrapped.
inline ViewFrame viewFrameOf(const ViewAngles& angles) {
  double sinYaw = 0.0;
  double cosYaw = 1.0;
  double sinPitch = 0.0;
  double cosPitch = 1.0;
  double sinRoll = 0.0;
  double cosRoll = 1.0;
  sinCosDegrees(wrapDegrees(angles.yaw), sinYaw, cosYaw);
  sinCosDegrees(clampPitch(angles.pitch), sinPitch, cosPitch);
  sinCosDegrees(wrapDegrees(angles.roll), sinRoll, cosRoll);
  // Toward the eye on the horizon: yaw 0 from the front (-Y), 90° from the
  // left (-X).
  const gp_XYZ level(-sinYaw, -cosYaw, 0.0);
  const gp_XYZ toEye = level * cosPitch + gp_XYZ(0.0, 0.0, sinPitch);
  // Up on the screen without roll: the design's Z as far as the view lets
  // it be, toward the far side from the top.
  const gp_XYZ upright = level * -sinPitch + gp_XYZ(0.0, 0.0, cosPitch);
  const gp_XYZ right = upright.Crossed(toEye);
  // A positive roll turns the camera's up to the left on the screen: the
  // model turns clockwise.
  const gp_XYZ up = upright * cosRoll - right * sinRoll;
  return {gp_Dir(toEye), gp_Dir(up)};
}

// The angles of a view looking from `eye` at `target` with `up` on the
// screen. Straight down or up (no horizontal part of the line of sight)
// the roll is 0 and the yaw says where the screen's up points.
inline ViewAngles viewAnglesOf(const gp_XYZ& eye, const gp_XYZ& target, const gp_XYZ& up) {
  constexpr double kDegreesPerRadian = 180.0 / 3.14159265358979323846;
  ViewAngles angles;
  const gp_XYZ sight = eye - target;
  if (sight.Modulus() <= 1e-12 || up.Modulus() <= 1e-12) {
    return angles;
  }
  const gp_XYZ toEye = sight / sight.Modulus();
  const double level = std::hypot(toEye.X(), toEye.Y());
  if (level <= 1e-9) {
    const double side = toEye.Z() > 0.0 ? 1.0 : -1.0;
    angles.pitch = 90.0 * side;
    angles.yaw = wrapDegrees(std::atan2(side * up.X(), side * up.Y()) * kDegreesPerRadian);
    return angles;
  }
  angles.pitch = clampPitch(std::atan2(toEye.Z(), level) * kDegreesPerRadian);
  angles.yaw = wrapDegrees(std::atan2(-toEye.X(), -toEye.Y()) * kDegreesPerRadian);
  // The up without roll: Z square to the line of sight.
  gp_XYZ upright = gp_XYZ(0.0, 0.0, 1.0) - toEye * toEye.Z();
  upright /= upright.Modulus();
  const gp_XYZ right = upright.Crossed(toEye);
  angles.roll = wrapDegrees(std::atan2(-up.Dot(right), up.Dot(upright)) * kDegreesPerRadian);
  return angles;
}

} // namespace mitcad
