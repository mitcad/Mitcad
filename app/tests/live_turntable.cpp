// SPDX-License-Identifier: MIT
// View › Turntable (mitcad#3249, view/LiveTurntable.hpp): a frame's angle
// from the speed and the frame's time (a stall counted as a quarter
// second at most, a speed change applying from the next frame), the full
// turns, the angle brought into (-180, 180]; thirteen seconds of 60 frames
// a second at 30 degrees a second through Export Turntable's camera
// (turntableCamera) from the start camera: one full turn in 12 s, and at
// every second the camera turned about the design's Z axis by the angle
// turned, its tilt to the axis, its target's distance from the axis and
// its zoom kept (orthographic and perspective; a camera looking straight
// down the axis measured by its up); a measure of a camera moved off the
// turn tells it; and the view's navigation state (ViewNavigation) is on
// while the view turns and ends when it stops.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <limits>

#include <Graphic3d_Camera.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "view/LiveTurntable.hpp"
#include "view/Turntable.hpp"
#include "view/ViewNavigation.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "live_turntable.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }

// A camera as the 3D view has one, looking down at `target` from above
// and to the side.
occ::handle<Graphic3d_Camera> viewCamera(bool perspective, const gp_Pnt& target) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(perspective ? Graphic3d_Camera::Projection_Perspective
                                        : Graphic3d_Camera::Projection_Orthographic);
  camera->SetAspect(1.6);
  camera->SetEyeAndCenter(gp_Pnt(target.X() + 300.0, target.Y() - 400.0, target.Z() + 250.0), target);
  camera->SetUp(gp_Dir(0.0, 0.0, 1.0));
  camera->OrthogonalizeUp();
  camera->SetScale(120.0);
  return camera;
}

void angleTests() {
  using mitcad::liveTurntableAngle;
  CHECK(nearly(liveTurntableAngle(0.0, 30.0, 0.2), 6.0));
  // A frame at the cap counts in full.
  CHECK(nearly(liveTurntableAngle(0.0, 30.0, 0.25), 7.5));
  CHECK(nearly(liveTurntableAngle(100.0, 30.0, 1.0 / 60.0), 100.5));
  // A stall counts as a quarter second at most.
  CHECK(nearly(liveTurntableAngle(0.0, 30.0, 2.0), 7.5));
  CHECK(nearly(mitcad::kLiveTurntableMaxFrameSeconds, 0.25));
  // No time, a time back, a time or a speed that is no number: no turn.
  CHECK(liveTurntableAngle(42.0, 30.0, 0.0) == 42.0);
  CHECK(liveTurntableAngle(42.0, 30.0, -0.1) == 42.0);
  CHECK(liveTurntableAngle(42.0, 30.0, std::numeric_limits<double>::quiet_NaN()) == 42.0);
  CHECK(liveTurntableAngle(42.0, std::numeric_limits<double>::infinity(), 0.1) == 42.0);

  using mitcad::liveTurntableTurns;
  CHECK(liveTurntableTurns(0.0) == 0);
  CHECK(liveTurntableTurns(359.9) == 0);
  CHECK(liveTurntableTurns(360.0) == 1);
  CHECK(liveTurntableTurns(359.9999999999) == 1); // rounding of twelve seconds' frames
  CHECK(liveTurntableTurns(725.0) == 2);
  CHECK(liveTurntableTurns(-400.0) == 0);

  using mitcad::liveTurntableWrap;
  CHECK(nearly(liveTurntableWrap(0.0), 0.0));
  CHECK(nearly(liveTurntableWrap(190.0), -170.0));
  CHECK(nearly(liveTurntableWrap(180.0), 180.0));
  CHECK(nearly(liveTurntableWrap(-180.0), 180.0));
  CHECK(nearly(liveTurntableWrap(540.0), 180.0));
  CHECK(nearly(liveTurntableWrap(725.0), 5.0));
  CHECK(nearly(liveTurntableWrap(-725.0), -5.0));
}

// Thirteen seconds at 60 frames a second and 30 degrees a second, each
// frame's camera turned from the start camera as the view turns it.
void turnTests(bool perspective) {
  const gp_Pnt middle(10.0, -5.0, 3.0); // the bodies' box's middle
  const occ::handle<Graphic3d_Camera> start = viewCamera(perspective, gp_Pnt(40.0, 20.0, 0.0));
  const gp_Ax1 axis(middle, gp_Dir(0.0, 0.0, 1.0));
  double angle = 0.0;
  int turnsAt12 = -1;
  int checked = 0;
  for (int frame = 1; frame <= 13 * 60; ++frame) {
    angle = mitcad::liveTurntableAngle(angle, 30.0, 1.0 / 60.0);
    if (frame == 12 * 60) {
      turnsAt12 = mitcad::liveTurntableTurns(angle);
      CHECK(nearly(angle, 360.0, 1e-6));
    }
    if (frame % 60 != 0) {
      continue;
    }
    const occ::handle<Graphic3d_Camera> camera =
        mitcad::turntableCamera(start, axis, std::fmod(angle, 360.0));
    const mitcad::LiveTurntableMeasure measure = mitcad::measureLiveTurntable(*start, *camera, axis, angle);
    CHECK(measure.off < 1e-6);
    // (About the circle: at half a turn the sum may round to either side.)
    CHECK(std::abs(mitcad::liveTurntableWrap(measure.expected - 30.0 * frame / 60.0)) < 1e-6);
    CHECK(nearly(measure.tilt, measure.startTilt, 1e-6));
    CHECK(nearly(measure.target, measure.startTarget, 1e-6));
    CHECK(nearly(measure.zoom, 1.0, 1e-12));
    CHECK(camera->IsOrthographic() == !perspective);
    ++checked;
  }
  CHECK(checked == 13);
  CHECK(turnsAt12 == 1); // one turn in 12 s
  CHECK(nearly(angle, 390.0, 1e-6));
  // The start camera is left as it was.
  CHECK(start->Center().Distance(gp_Pnt(40.0, 20.0, 0.0)) < 1e-9);
}

void measureTests() {
  const gp_Ax1 axis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  const occ::handle<Graphic3d_Camera> start = viewCamera(false, gp_Pnt(0.0, 0.0, 0.0));
  // A camera turned 100 degrees, measured against 100 and against 460.
  const occ::handle<Graphic3d_Camera> turned = mitcad::turntableCamera(start, axis, 100.0);
  CHECK(mitcad::measureLiveTurntable(*start, *turned, axis, 100.0).off < 1e-6);
  CHECK(mitcad::measureLiveTurntable(*start, *turned, axis, 460.0).off < 1e-6);
  CHECK(nearly(mitcad::measureLiveTurntable(*start, *turned, axis, 100.0).turned, 100.0, 1e-6));
  // Against another angle, or with the zoom changed: the measure tells.
  CHECK(nearly(mitcad::measureLiveTurntable(*start, *turned, axis, 90.0).off, 10.0, 1e-6));
  const occ::handle<Graphic3d_Camera> zoomed = new Graphic3d_Camera(turned);
  zoomed->SetScale(60.0);
  CHECK(nearly(mitcad::measureLiveTurntable(*start, *zoomed, axis, 100.0).zoom, 0.5, 1e-12));
  // Looking straight down the axis (the Top view): the turn is its up's.
  const occ::handle<Graphic3d_Camera> top = new Graphic3d_Camera();
  top->SetProjectionType(Graphic3d_Camera::Projection_Orthographic);
  top->SetEyeAndCenter(gp_Pnt(0.0, 0.0, 500.0), gp_Pnt(0.0, 0.0, 0.0));
  top->SetUp(gp_Dir(0.0, 1.0, 0.0));
  const occ::handle<Graphic3d_Camera> topTurned = mitcad::turntableCamera(top, axis, 45.0);
  const mitcad::LiveTurntableMeasure topMeasure = mitcad::measureLiveTurntable(*top, *topTurned, axis, 45.0);
  CHECK(nearly(topMeasure.turned, 45.0, 1e-6) && topMeasure.off < 1e-6);
  CHECK(nearly(topMeasure.tilt, 180.0, 1e-6) && nearly(topMeasure.startTilt, 180.0, 1e-6));
}

// The view navigates while it turns (the rendered view waits for the end).
void navigationTests() {
  using mitcad::ViewNavigation;
  using Change = ViewNavigation::Change;
  ViewNavigation navigation;
  CHECK(!navigation.turning());
  navigation.setTurning(true);
  CHECK(navigation.turning());
  CHECK(navigation.update(0, false) == Change::Started && navigation.active());
  // However long it turns, past any quiet time.
  CHECK(navigation.update(60000, false) == Change::None && navigation.active());
  navigation.setTurning(false);
  CHECK(navigation.update(60010, false) == Change::Ended && !navigation.active());
}

} // namespace

int liveTurntableTests() {
  angleTests();
  turnTests(false);
  turnTests(true);
  measureTests();
  navigationTests();
  return failures;
}

MITCAD_UNIT_TEST(liveTurntableTests);
