// SPDX-License-Identifier: MIT
// A view's Pitch, Yaw and Roll (mitcad#5476, view/ViewAngles.hpp): the
// standard views come out exactly as the orientation cube's faces turn the
// view (Front, Top and the others), the convention's signs (yaw 90° from
// the left, a positive roll turns the model clockwise on the screen),
// wrapping and clamping, and angles read back from the view they give.
#include "UnitTests.hpp"
#include "view/ViewAngles.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <gp_Dir.hxx>
#include <gp_XYZ.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_angles.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }
// Exactly the same components (the standard views).
bool exact(const gp_Dir& a, const gp_XYZ& b) { return a.X() == b.X() && a.Y() == b.Y() && a.Z() == b.Z(); }
bool closeTo(const gp_Dir& a, const gp_XYZ& b) { return a.XYZ().IsEqual(b, 1e-12); }

mitcad::ViewFrame frame(double pitch, double yaw, double roll) { return mitcad::viewFrameOf({pitch, yaw, roll}); }

void standardViews() {
  // The orientation cube's faces (ViewController's kStandardViews): the
  // camera looks along -toEye with up.
  mitcad::ViewFrame front = frame(0, 0, 0);
  CHECK(exact(front.toEye, gp_XYZ(0, -1, 0)));
  CHECK(exact(front.up, gp_XYZ(0, 0, 1)));
  mitcad::ViewFrame top = frame(90, 0, 0);
  CHECK(exact(top.toEye, gp_XYZ(0, 0, 1)));
  CHECK(exact(top.up, gp_XYZ(0, 1, 0)));
  mitcad::ViewFrame bottom = frame(-90, 0, 0);
  CHECK(exact(bottom.toEye, gp_XYZ(0, 0, -1)));
  CHECK(exact(bottom.up, gp_XYZ(0, -1, 0)));
  mitcad::ViewFrame left = frame(0, 90, 0);
  CHECK(exact(left.toEye, gp_XYZ(-1, 0, 0)));
  CHECK(exact(left.up, gp_XYZ(0, 0, 1)));
  mitcad::ViewFrame right = frame(0, -90, 0);
  CHECK(exact(right.toEye, gp_XYZ(1, 0, 0)));
  CHECK(exact(right.up, gp_XYZ(0, 0, 1)));
  mitcad::ViewFrame back = frame(0, 180, 0);
  CHECK(exact(back.toEye, gp_XYZ(0, 1, 0)));
  CHECK(exact(back.up, gp_XYZ(0, 0, 1)));
  // And read back as such.
  const mitcad::ViewAngles a = mitcad::viewAnglesOf(gp_XYZ(0, -100, 0), gp_XYZ(0, 0, 0), gp_XYZ(0, 0, 1));
  CHECK(a.pitch == 0.0 && a.yaw == 0.0 && a.roll == 0.0);
  const mitcad::ViewAngles t = mitcad::viewAnglesOf(gp_XYZ(5, 5, 300), gp_XYZ(5, 5, 0), gp_XYZ(0, 1, 0));
  CHECK(t.pitch == 90.0 && t.yaw == 0.0 && t.roll == 0.0);
  const mitcad::ViewAngles b = mitcad::viewAnglesOf(gp_XYZ(0, 50, 0), gp_XYZ(0, 0, 0), gp_XYZ(0, 0, 1));
  CHECK(b.pitch == 0.0 && b.yaw == 180.0 && b.roll == 0.0);
}

void signs() {
  // Pitch 20, yaw -30: from the front right, above.
  const mitcad::ViewFrame v = frame(20, -30, 0);
  CHECK(v.toEye.X() > 0.0 && v.toEye.Y() < 0.0 && v.toEye.Z() > 0.0);
  CHECK(nearly(v.toEye.Z(), std::sin(20.0 * 3.14159265358979323846 / 180.0)));
  CHECK(v.up.Z() > 0.0 && std::abs(v.up.Dot(v.toEye)) < 1e-12);
  // Roll 90 from the front: the screen's up is the design's -X, so the
  // model's top (Z) points to the screen's right: turned clockwise.
  const mitcad::ViewFrame rolled = frame(0, 0, 90);
  CHECK(closeTo(rolled.up, gp_XYZ(-1, 0, 0)));
  const gp_XYZ screenRight = rolled.up.XYZ().Crossed(rolled.toEye.XYZ());
  CHECK(screenRight.IsEqual(gp_XYZ(0, 0, 1), 1e-12));
  // Top with yaw 90: up on the screen is the design's +X.
  CHECK(closeTo(frame(90, 90, 0).up, gp_XYZ(1, 0, 0)));
}

void wrapping() {
  CHECK(mitcad::wrapDegrees(270.0) == -90.0);
  CHECK(mitcad::wrapDegrees(-180.0) == 180.0);
  CHECK(mitcad::wrapDegrees(540.0) == 180.0);
  CHECK(mitcad::wrapDegrees(-360.0) == 0.0 && !std::signbit(mitcad::wrapDegrees(-360.0)));
  CHECK(mitcad::clampPitch(120.0) == 90.0);
  CHECK(mitcad::clampPitch(-95.0) == -90.0);
  // A yaw of 330 is -30; a pitch past the top stays at the top.
  CHECK(closeTo(frame(0, 330, 0).toEye, frame(0, -30, 0).toEye.XYZ()));
  CHECK(exact(frame(100, 0, 0).toEye, gp_XYZ(0, 0, 1)));
}

void roundTrip() {
  for (const double pitch : {-89.0, -45.0, -10.0, 0.0, 20.0, 60.0, 89.5}) {
    for (const double yaw : {-179.0, -90.0, -30.0, 0.0, 45.0, 135.0, 180.0}) {
      for (const double roll : {-120.0, 0.0, 15.0, 180.0}) {
        const mitcad::ViewFrame v = frame(pitch, yaw, roll);
        const gp_XYZ target(10.0, -20.0, 5.0);
        const gp_XYZ eye = target + v.toEye.XYZ() * 400.0;
        const mitcad::ViewAngles back = mitcad::viewAnglesOf(eye, target, v.up.XYZ());
        CHECK(std::abs(back.pitch - pitch) < 1e-9);
        CHECK(std::abs(mitcad::wrapDegrees(back.yaw - yaw)) < 1e-9);
        CHECK(std::abs(mitcad::wrapDegrees(back.roll - roll)) < 1e-9);
      }
    }
  }
  // Straight down: the yaw says where up points, the roll is 0.
  for (const double yaw : {-150.0, -90.0, 0.0, 40.0, 180.0}) {
    const mitcad::ViewFrame v = frame(90, yaw, 0);
    const mitcad::ViewAngles back = mitcad::viewAnglesOf(v.toEye.XYZ() * 50.0, gp_XYZ(0, 0, 0), v.up.XYZ());
    CHECK(back.pitch == 90.0);
    CHECK(std::abs(mitcad::wrapDegrees(back.yaw - yaw)) < 1e-9);
    CHECK(back.roll == 0.0);
  }
}

} // namespace

int viewAnglesTests() {
  failures = 0;
  standardViews();
  signs();
  wrapping();
  roundTrip();
  return failures;
}

MITCAD_UNIT_TEST(viewAnglesTests);
