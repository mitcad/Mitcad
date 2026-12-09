// SPDX-License-Identifier: MIT
// Export Turntable's content animation (mitcad#3840, view/TurntableAnimation.hpp):
// the kinds' keys; the frames' times evenly over the played span, the first
// at its start (an exploded view assembled) and the last at its end (the
// view exploded), a middle frame at the step under way; the frame counts a
// span suggests (an exploded view's seconds times the rate, a study's
// steps one a frame); the fit of a box seen along the camera and from any
// side; Follow the Parts' framing going from the first frame's fit to the
// last frame's by even amounts; and the framed camera showing that target
// and height on both projections and both frame shapes.
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <optional>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "view/Turntable.hpp"
#include "view/TurntableAnimation.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "turntable_animation.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

bool nearly(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }

using mitcad::TurntableAnimate;
using mitcad::TurntableFraming;

// A camera looking straight down the design's -Z at `target`, the design's
// Y up in the frame.
occ::handle<Graphic3d_Camera> topCamera(bool perspective, const gp_Pnt& target, double aspect) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(perspective ? Graphic3d_Camera::Projection_Perspective
                                        : Graphic3d_Camera::Projection_Orthographic);
  camera->SetAspect(aspect);
  camera->SetEyeAndCenter(gp_Pnt(target.X(), target.Y(), target.Z() + 500.0), target);
  camera->SetUp(gp_Dir(0.0, 1.0, 0.0));
  camera->OrthogonalizeUp();
  camera->SetScale(120.0);
  return camera;
}

void keyTests() {
  for (const TurntableAnimate animate : {TurntableAnimate::Camera, TurntableAnimate::Explode, TurntableAnimate::Study}) {
    CHECK(mitcad::turntableAnimateOf(mitcad::turntableAnimateKey(animate)) == animate);
  }
  CHECK(mitcad::turntableAnimateKey(TurntableAnimate::Camera) == QStringLiteral("camera"));
  CHECK(mitcad::turntableAnimateKey(TurntableAnimate::Explode) == QStringLiteral("explode"));
  CHECK(mitcad::turntableAnimateKey(TurntableAnimate::Study) == QStringLiteral("study"));
  CHECK(!mitcad::turntableAnimateOf(QStringLiteral("orbit")));
}

// A 3-step explode of 3 seconds at 24 fps: 72 frames, the first at 0 s
// (assembled), the last at 3 s (exploded), each 3/71 s on from the one
// before; a study from step 0 to 20 in 21 frames, one step a frame.
void timeTests() {
  const int frames = mitcad::turntableSpanFrames(3.0, 24.0);
  CHECK(frames == 72);
  CHECK(mitcad::turntableContentTime(0.0, 3.0, 0, frames) == 0.0);
  CHECK(mitcad::turntableContentTime(0.0, 3.0, frames - 1, frames) == 3.0);
  for (int i = 1; i < frames; ++i) {
    const double step = mitcad::turntableContentTime(0.0, 3.0, i, frames) -
                        mitcad::turntableContentTime(0.0, 3.0, i - 1, frames);
    CHECK(nearly(step, 3.0 / 71.0, 1e-12));
  }
  // The middle of a 3-step explode of 1 s steps: inside the second step.
  const double middle = mitcad::turntableContentTime(0.0, 3.0, 36, frames);
  CHECK(middle > 1.0 && middle < 2.0);
  // Played back, from exploded to assembled.
  CHECK(mitcad::turntableContentTime(3.0, 0.0, 0, frames) == 3.0);
  CHECK(mitcad::turntableContentTime(3.0, 0.0, frames - 1, frames) == 0.0);
  // One frame: the span's start.
  CHECK(mitcad::turntableContentTime(1.5, 3.0, 0, 1) == 1.5);

  const int studyFrames = mitcad::turntableStudyFrames(0.0, 20.0);
  CHECK(studyFrames == 21);
  for (int i = 0; i < studyFrames; ++i) {
    CHECK(nearly(mitcad::turntableContentTime(0.0, 20.0, i, studyFrames), i, 1e-12));
  }
  CHECK(mitcad::turntableStudyFrames(5.0, 5.0) == 2);
  CHECK(mitcad::turntableStudyFrames(0.0, 1e9) == mitcad::kTurntableMaxFrames);
  // Seconds times the rate, at least the two ends.
  CHECK(mitcad::turntableSpanFrames(0.01, 24.0) == 2);
  CHECK(mitcad::turntableSpanFrames(11.6, 24.0) == 278);
  CHECK(mitcad::turntableSpanFrames(1e6, 120.0) == mitcad::kTurntableMaxFrames);
  CHECK(mitcad::turntableSpanFrames(3.0, 0.0) == 2);
}

// A box 100 x 20 x 10 about (50, 0, 0) seen from above in a frame twice as
// wide as tall: its width rules, 100 mm a 50 mm high frame, with the
// margin 55 mm; seen from any side its diagonal does.
void fitTests() {
  Bnd_Box box;
  box.Update(0.0, -10.0, -5.0, 100.0, 10.0, 5.0);
  const occ::handle<Graphic3d_Camera> camera = topCamera(false, gp_Pnt(0.0, 0.0, 0.0), 2.0);
  const std::optional<TurntableFraming> fit = mitcad::turntableFit(camera, box, 2.0, false);
  CHECK(fit.has_value());
  if (fit) {
    CHECK(fit->target.Distance(gp_Pnt(50.0, 0.0, 0.0)) < 1e-9);
    CHECK(nearly(fit->height, 50.0 * (1.0 + 2.0 * mitcad::kTurntableFitMargin), 1e-9));
  }
  // A tall frame: the width still rules, at twice the height.
  const std::optional<TurntableFraming> tall = mitcad::turntableFit(camera, box, 0.5, false);
  CHECK(tall && nearly(tall->height, 200.0 * (1.0 + 2.0 * mitcad::kTurntableFitMargin), 1e-9));
  const double diagonal = gp_XYZ(100.0, 20.0, 10.0).Modulus();
  const std::optional<TurntableFraming> any = mitcad::turntableFit(camera, box, 2.0, true);
  CHECK(any && nearly(any->height, diagonal * (1.0 + 2.0 * mitcad::kTurntableFitMargin), 1e-9));
  CHECK(any && any->target.Distance(gp_Pnt(50.0, 0.0, 0.0)) < 1e-9);
  CHECK(!mitcad::turntableFit(camera, Bnd_Box(), 2.0, false));
}

// Follow the Parts: from a fit at the origin 50 mm high to one at
// (30, -12, 6) 110 mm high over 7 frames, every frame 5, -2, 1 mm and 10 mm
// on from the one before, the ends exact.
void framingTests() {
  const TurntableFraming first{gp_Pnt(0.0, 0.0, 0.0), 50.0};
  const TurntableFraming last{gp_Pnt(30.0, -12.0, 6.0), 110.0};
  const int frames = 7;
  CHECK(mitcad::turntableFramingAt(first, last, 0, frames).target.Distance(first.target) == 0.0);
  CHECK(mitcad::turntableFramingAt(first, last, frames - 1, frames).target.Distance(last.target) == 0.0);
  CHECK(mitcad::turntableFramingAt(first, last, frames - 1, frames).height == 110.0);
  for (int i = 1; i < frames; ++i) {
    const TurntableFraming a = mitcad::turntableFramingAt(first, last, i - 1, frames);
    const TurntableFraming b = mitcad::turntableFramingAt(first, last, i, frames);
    const gp_XYZ moved = b.target.XYZ() - a.target.XYZ();
    CHECK(nearly(moved.X(), 5.0, 1e-9) && nearly(moved.Y(), -2.0, 1e-9) && nearly(moved.Z(), 1.0, 1e-9));
    CHECK(nearly(b.height - a.height, 10.0, 1e-9));
  }
  CHECK(mitcad::turntableFramingAt(first, last, 0, 1).height == 50.0);
}

// The framed camera: the framing's target and height shown, its direction
// and up kept, on both projections and in a wide and a tall frame.
void framedTests() {
  const TurntableFraming framing{gp_Pnt(40.0, 25.0, -8.0), 210.0};
  for (const bool perspective : {false, true}) {
    for (const double aspect : {16.0 / 9.0, 0.75}) {
      const occ::handle<Graphic3d_Camera> camera = topCamera(perspective, gp_Pnt(0.0, 0.0, 0.0), 1.6);
      const occ::handle<Graphic3d_Camera> framed = mitcad::turntableFramed(camera, framing, aspect);
      CHECK(framed->Center().Distance(framing.target) < 1e-6);
      CHECK(framed->Direction().IsEqual(camera->Direction(), 1e-9));
      CHECK(framed->Up().IsEqual(camera->Up(), 1e-9));
      CHECK(framed->IsOrthographic() == !perspective);
      CHECK(nearly(framed->ViewDimensions().Y(), 210.0, 1e-6));
      CHECK(nearly(framed->Aspect(), aspect, 1e-12));
      // The camera given stays as it was.
      CHECK(camera->Center().Distance(gp_Pnt(0.0, 0.0, 0.0)) < 1e-9);
      CHECK(nearly(camera->Aspect(), 1.6, 1e-12));
    }
  }
}

} // namespace

int turntableAnimationTests() {
  failures = 0;
  keyTests();
  timeTests();
  fitTests();
  framingTests();
  framedTests();
  if (failures == 0) {
    std::printf("turntable_animation: all checks passed\n");
  }
  return failures;
}

MITCAD_UNIT_TEST(turntableAnimationTests);
