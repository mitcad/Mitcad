// SPDX-License-Identifier: MIT
// Export Turntable's content animation (mitcad#3840, view/TurntableAnimation.hpp):
// the kinds' keys; the frames' times evenly over the played span, the first
// at its start (an exploded view assembled) and the last at its end (the
// view exploded), a middle frame at the step under way; the frame counts a
// span suggests (an exploded view's seconds times the rate, a study's
// steps one a frame); the fit of a box seen along the camera and from any
// side; Follow the parts (mitcad#4581): the places it fits at (the ends and
// an exploded view's step ends, a study every 10 frames), the framing going
// linearly between neighbouring fits, the height a frame's bodies need
// (checked by OCCT's own projection of the box's corners), the widening
// ramped smoothly around a frame that needs more, and over a sequential
// exploded view like the one reported and an out-and-back study every frame
// holding its parts, the ends keeping their fits; and the framed camera
// showing that target and height on both projections and both frame shapes.
#include "UnitTests.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <initializer_list>
#include <optional>
#include <vector>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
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

// Follow the parts' places (mitcad#4581): an exploded view of nine 1 s
// steps played 0 to 9 s in 216 frames is fitted at its ends and its eight
// step ends between, each at its place between two frames; played back,
// the same places with the times the other way; a part of its span only the
// step ends inside it; a study every 10 frames and at its last.
void placeTests() {
  const std::vector<double> marks{1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0};
  const std::vector<mitcad::TurntableFitPlace> forward =
      mitcad::turntableFitPlaces(TurntableAnimate::Explode, 0.0, 9.0, 216, marks);
  CHECK(forward.size() == 10);
  for (std::size_t k = 0; k < forward.size(); ++k) {
    CHECK(nearly(forward[k].time, static_cast<double>(k), 1e-12));
    CHECK(nearly(forward[k].position, 215.0 * static_cast<double>(k) / 9.0, 1e-9));
  }
  CHECK(forward.front().position == 0.0 && forward.back().position == 215.0 && forward.back().time == 9.0);
  const std::vector<mitcad::TurntableFitPlace> back =
      mitcad::turntableFitPlaces(TurntableAnimate::Explode, 9.0, 0.0, 216, marks);
  CHECK(back.size() == 10);
  for (std::size_t k = 0; k < back.size(); ++k) {
    CHECK(nearly(back[k].time, 9.0 - static_cast<double>(k), 1e-12));
    CHECK(nearly(back[k].position, forward[k].position, 1e-9));
  }
  const std::vector<mitcad::TurntableFitPlace> part =
      mitcad::turntableFitPlaces(TurntableAnimate::Explode, 2.0, 5.0, 31, marks);
  CHECK(part.size() == 4);
  if (part.size() == 4) {
    CHECK(part[0].time == 2.0 && part[1].time == 3.0 && part[2].time == 4.0 && part[3].time == 5.0);
    CHECK(nearly(part[1].position, 10.0, 1e-9) && nearly(part[2].position, 20.0, 1e-9));
  }
  // No marks: the two ends, as before.
  CHECK(mitcad::turntableFitPlaces(TurntableAnimate::Explode, 0.0, 3.0, 72, {}).size() == 2);
  const std::vector<mitcad::TurntableFitPlace> study =
      mitcad::turntableFitPlaces(TurntableAnimate::Study, 0.0, 24.0, 25, {});
  CHECK(study.size() == 4);
  if (study.size() == 4) {
    CHECK(study[0].position == 0.0 && study[1].position == 10.0 && study[2].position == 20.0 &&
          study[3].position == 24.0);
    CHECK(nearly(study[1].time, 10.0, 1e-12) && study[3].time == 24.0);
  }
  CHECK(mitcad::turntableFitPlaces(TurntableAnimate::Study, 0.0, 20.0, 21, {}).size() == 3);
  CHECK(mitcad::turntableFitPlaces(TurntableAnimate::Study, 0.0, 20.0, 1, {}).size() == 1);
}

// Between two neighbouring fits the target and the height go linearly by
// the frame's place; each fit exact at its place; before the first and
// after the last those fits.
void framingTests() {
  const std::vector<mitcad::TurntableFitSample> fits{
      {0.0, TurntableFraming{gp_Pnt(0.0, 0.0, 0.0), 50.0}},
      {4.5, TurntableFraming{gp_Pnt(45.0, -18.0, 9.0), 140.0}},
      {10.0, TurntableFraming{gp_Pnt(45.0, -18.0, 9.0), 30.0}}};
  CHECK(mitcad::turntableFramingAt(fits, 0.0).height == 50.0);
  CHECK(mitcad::turntableFramingAt(fits, 4.5).height == 140.0);
  CHECK(mitcad::turntableFramingAt(fits, 10.0).height == 30.0);
  CHECK(mitcad::turntableFramingAt(fits, 10.0).target.Distance(gp_Pnt(45.0, -18.0, 9.0)) == 0.0);
  CHECK(mitcad::turntableFramingAt(fits, -1.0).height == 50.0);
  CHECK(mitcad::turntableFramingAt(fits, 12.0).height == 30.0);
  // Even steps up to the middle fit, then even steps down.
  for (int i = 1; i <= 4; ++i) {
    const TurntableFraming a = mitcad::turntableFramingAt(fits, i - 1);
    const TurntableFraming b = mitcad::turntableFramingAt(fits, i);
    const gp_XYZ moved = b.target.XYZ() - a.target.XYZ();
    CHECK(nearly(moved.X(), 10.0, 1e-9) && nearly(moved.Y(), -4.0, 1e-9) && nearly(moved.Z(), 2.0, 1e-9));
    CHECK(nearly(b.height - a.height, 20.0, 1e-9));
  }
  CHECK(nearly(mitcad::turntableFramingAt(fits, 7.25).height, 85.0, 1e-9));
  CHECK(mitcad::turntableFramingAt({}, 3.0).height == 0.0);
}

// Every corner of `box` inside the frame of `camera` framed at `framing`
// in `aspect`, with the fit's margin: the corners' places in the picture
// (OCCT's projection, -1 to 1 edge to edge) at most 1 / (1 + 2 margin).
// `tight`: one corner touching that bound.
bool holds(const occ::handle<Graphic3d_Camera>& camera, const TurntableFraming& framing, const Bnd_Box& box,
           double aspect, bool* tight = nullptr) {
  const occ::handle<Graphic3d_Camera> framed = mitcad::turntableFramed(camera, framing, aspect);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double bound = 1.0 / (1.0 + 2.0 * mitcad::kTurntableFitMargin);
  double most = 0.0;
  for (const double x : {x0, x1}) {
    for (const double y : {y0, y1}) {
      for (const double z : {z0, z1}) {
        const gp_Pnt shown = framed->Project(gp_Pnt(x, y, z));
        most = std::max({most, std::abs(shown.X()), std::abs(shown.Y())});
      }
    }
  }
  if (tight != nullptr) {
    *tight = nearly(most, bound, 1e-6);
  }
  return most <= bound + 1e-6;
}

// A camera looking along `direction` at `target`, the design's Z up.
occ::handle<Graphic3d_Camera> alongCamera(bool perspective, const gp_Dir& direction, const gp_Pnt& target) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(perspective ? Graphic3d_Camera::Projection_Perspective
                                        : Graphic3d_Camera::Projection_Orthographic);
  camera->SetEyeAndCenter(target.Translated(gp_Vec(direction) * -800.0), target);
  camera->SetUp(gp_Dir(0.0, 0.0, 1.0));
  camera->OrthogonalizeUp();
  camera->SetScale(300.0);
  return camera;
}

// The height a frame needs: at the box's middle seen square the fit's own
// height; off the middle more, by twice the offset; seen in perspective
// more where the box comes nearer the eye. Whatever it says, every corner
// is inside the frame so framed and one touches its margin, on both
// projections, wide and tall frames and from an oblique side.
void neededTests() {
  Bnd_Box box;
  box.Update(0.0, -10.0, -5.0, 100.0, 10.0, 5.0);
  const occ::handle<Graphic3d_Camera> top = topCamera(false, gp_Pnt(0.0, 0.0, 0.0), 2.0);
  const double grown = 1.0 + 2.0 * mitcad::kTurntableFitMargin;
  CHECK(nearly(mitcad::turntableHeightNeeded(top, box, gp_Pnt(50.0, 0.0, 0.0), 2.0), 50.0 * grown, 1e-9));
  CHECK(nearly(mitcad::turntableHeightNeeded(top, box, gp_Pnt(40.0, 0.0, 0.0), 2.0), 60.0 * grown, 1e-9));
  CHECK(nearly(mitcad::turntableHeightNeeded(top, box, gp_Pnt(50.0, 0.0, 0.0), 0.5), 200.0 * grown, 1e-9));
  CHECK(mitcad::turntableHeightNeeded(top, Bnd_Box(), gp_Pnt(0.0, 0.0, 0.0), 2.0) == 0.0);
  const occ::handle<Graphic3d_Camera> topPerspective = topCamera(true, gp_Pnt(0.0, 0.0, 0.0), 2.0);
  CHECK(mitcad::turntableHeightNeeded(topPerspective, box, gp_Pnt(50.0, 0.0, 0.0), 2.0) > 50.0 * grown + 1.0);

  Bnd_Box deep;
  deep.Update(-40.0, -120.0, -30.0, 260.0, 90.0, 150.0);
  for (const bool perspective : {false, true}) {
    for (const double aspect : {16.0 / 9.0, 9.0 / 16.0}) {
      for (const gp_Dir& direction : {gp_Dir(0.0, 0.0, -1.0), gp_Dir(-0.5682, 0.6536, -0.5)}) {
        for (const gp_Pnt& target : {gp_Pnt(110.0, -15.0, 60.0), gp_Pnt(60.0, 40.0, 0.0)}) {
          const occ::handle<Graphic3d_Camera> camera = direction.Z() < -0.99
                                                           ? topCamera(perspective, target, aspect)
                                                           : alongCamera(perspective, direction, target);
          const double needed = mitcad::turntableHeightNeeded(camera, deep, target, aspect);
          bool tight = false;
          CHECK(holds(camera, TurntableFraming{target, needed}, deep, aspect, &tight));
          CHECK(tight);
          // The fit's height at the box's middle is what it needs there
          // seen square to it.
          const std::optional<TurntableFraming> fit = mitcad::turntableFit(camera, deep, aspect, false);
          CHECK(fit.has_value());
          if (fit && !perspective) {
            CHECK(nearly(mitcad::turntableHeightNeeded(camera, deep, fit->target, aspect), fit->height, 1e-6));
          }
        }
      }
    }
  }
}

// Widening: a frame 24 mm short in the middle of 61 frames 100 mm high
// takes its own need, the 11 frames on either side 2 mm less each, the
// rest as they were; one 10 mm short two frames from the first ramps down
// to it, the first keeping its height; a frame that holds its bodies stays.
void widenTests() {
  std::vector<double> heights(61, 100.0);
  std::vector<double> needed(61, 80.0);
  needed[30] = 124.0;
  std::vector<double> widened = mitcad::turntableWidened(heights, needed);
  CHECK(widened.size() == 61);
  CHECK(nearly(widened[30], 124.0, 1e-9));
  for (int k = 1; k < mitcad::kTurntableWidenFrames; ++k) {
    const double expected = 100.0 + 24.0 * (1.0 - static_cast<double>(k) / mitcad::kTurntableWidenFrames);
    CHECK(nearly(widened[static_cast<std::size_t>(30 - k)], expected, 1e-9));
    CHECK(nearly(widened[static_cast<std::size_t>(30 + k)], expected, 1e-9));
  }
  CHECK(widened[18] == 100.0 && widened[42] == 100.0);
  CHECK(widened[0] == 100.0 && widened[60] == 100.0);
  needed[2] = 110.0;
  widened = mitcad::turntableWidened(heights, needed);
  CHECK(widened[0] == 100.0 && nearly(widened[1], 105.0, 1e-9) && nearly(widened[2], 110.0, 1e-9));
  CHECK(widened[3] > 100.0 && widened[3] < 110.0);
  // The first frame short itself: its need, ramping down after it.
  needed[0] = 106.0;
  widened = mitcad::turntableWidened(heights, needed);
  CHECK(nearly(widened[0], 106.0, 1e-9) && widened[1] >= 105.0);
  for (std::size_t i = 0; i < widened.size(); ++i) {
    CHECK(widened[i] >= needed[i] - 1e-9 && widened[i] >= heights[i]);
  }
}

// One part of a pose: a box moved by an offset.
struct Part {
  Bnd_Box box;
  gp_XYZ offset;
};

Bnd_Box boxOf(const std::vector<Part>& parts) {
  Bnd_Box all;
  for (const Part& part : parts) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    part.box.Get(x0, y0, z0, x1, y1, z1);
    all.Update(x0 + part.offset.X(), y0 + part.offset.Y(), z0 + part.offset.Z(), x1 + part.offset.X(),
               y1 + part.offset.Y(), z1 + part.offset.Z());
  }
  return all;
}

// Follow the parts over the frames as the export works it out
// (TurntableExport.cpp, finishFraming): the fits at the places, each
// frame's framing interpolated, its height widened to what its bodies need;
// every frame then holds its bodies, and the first and the last keep their
// own fit where it holds theirs.
std::vector<TurntableFraming> followed(const occ::handle<Graphic3d_Camera>& camera, TurntableAnimate animate,
                                       double from, double to, int frames, const std::vector<double>& marks,
                                       const std::function<Bnd_Box(double)>& poseAt, double aspect,
                                       std::vector<double>* fitHeights) {
  std::vector<mitcad::TurntableFitSample> fits;
  for (const mitcad::TurntableFitPlace& place : mitcad::turntableFitPlaces(animate, from, to, frames, marks)) {
    const std::optional<TurntableFraming> fit = mitcad::turntableFit(camera, poseAt(place.time), aspect, false);
    CHECK(fit.has_value());
    if (fit) {
      fits.push_back({place.position, *fit});
    }
  }
  std::vector<TurntableFraming> framings;
  std::vector<double> heights;
  std::vector<double> needed;
  for (int i = 0; i < frames; ++i) {
    const TurntableFraming framing = mitcad::turntableFramingAt(fits, i);
    framings.push_back(framing);
    heights.push_back(framing.height);
    needed.push_back(mitcad::turntableHeightNeeded(
        camera, poseAt(mitcad::turntableContentTime(from, to, i, frames)), framing.target, aspect));
  }
  const std::vector<double> widened = mitcad::turntableWidened(heights, needed);
  for (std::size_t i = 0; i < framings.size(); ++i) {
    framings[i].height = widened[i];
  }
  *fitHeights = heights;
  return framings;
}

// The reported case (GitHub mitcad/Mitcad#1591): an exploded view of nine
// 1 s steps run one after another (up, +x, -x, -y, +y, down, then three
// more +x), 216 frames from 0 to 9 s, seen from an oblique side, wide and
// tall, on both projections: every frame holds the posed parts, where the
// two ends' fits alone (the earlier framing) cropped the frames after the
// first step; the ends keep their fits where those hold them.
void sequentialExplodeTests() {
  std::vector<Part> assembled;
  const auto part = [](double x0, double y0, double z0, double x1, double y1, double z1) {
    Part p;
    p.box.Update(x0, y0, z0, x1, y1, z1);
    return p;
  };
  assembled.push_back(part(0.0, 0.0, 40.0, 250.0, 200.0, 53.0));   // the lid
  assembled.push_back(part(0.0, 0.0, 0.0, 30.0, 200.0, 40.0));     // the sides
  assembled.push_back(part(220.0, 0.0, 0.0, 250.0, 200.0, 40.0));
  assembled.push_back(part(30.0, 0.0, 0.0, 220.0, 20.0, 40.0));    // the ends
  assembled.push_back(part(30.0, 180.0, 0.0, 220.0, 200.0, 40.0));
  assembled.push_back(part(0.0, 0.0, -10.0, 250.0, 200.0, 0.0));   // the floor
  assembled.push_back(part(60.0, 60.0, 0.0, 120.0, 140.0, 25.0));  // three inside
  assembled.push_back(part(130.0, 60.0, 0.0, 190.0, 140.0, 25.0));
  assembled.push_back(part(100.0, 30.0, 0.0, 150.0, 60.0, 15.0));
  // Step k moves part k by its whole move over its second.
  const std::vector<gp_XYZ> moves{gp_XYZ(0.0, 0.0, 200.6), gp_XYZ(215.7, 0.0, 0.0), gp_XYZ(-215.7, 0.0, 0.0),
                                  gp_XYZ(0.0, -264.4, 0.0), gp_XYZ(0.0, 264.4, 0.0), gp_XYZ(0.0, 0.0, -190.6),
                                  gp_XYZ(160.0, 0.0, 0.0), gp_XYZ(200.0, 0.0, 0.0), gp_XYZ(240.0, 0.0, 0.0)};
  const auto poseAt = [&assembled, &moves](double time) {
    std::vector<Part> parts = assembled;
    for (std::size_t k = 0; k < moves.size(); ++k) {
      const double share = std::clamp(time - static_cast<double>(k), 0.0, 1.0);
      parts[k].offset = moves[k] * share;
    }
    return boxOf(parts);
  };
  const std::vector<double> marks{1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0};
  const gp_Pnt middle(125.0, 100.0, 26.51);
  for (const bool perspective : {false, true}) {
    for (const double aspect : {1920.0 / 1080.0, 1080.0 / 1920.0}) {
      const occ::handle<Graphic3d_Camera> camera =
          alongCamera(perspective, gp_Dir(-0.5682, 0.6536, -0.5), middle);
      std::vector<double> fitHeights;
      const std::vector<TurntableFraming> framings =
          followed(camera, TurntableAnimate::Explode, 0.0, 9.0, 216, marks, poseAt, aspect, &fitHeights);
      int held = 0;
      for (int i = 0; i < 216; ++i) {
        held += holds(camera, framings[static_cast<std::size_t>(i)],
                      poseAt(mitcad::turntableContentTime(0.0, 9.0, i, 216)), aspect)
                    ? 1
                    : 0;
      }
      CHECK(held == 216);
      // The ends: their own fit where it holds them (orthographic: always).
      for (const double time : {0.0, 9.0}) {
        const std::optional<TurntableFraming> fit = mitcad::turntableFit(camera, poseAt(time), aspect, false);
        const TurntableFraming& end = time == 0.0 ? framings.front() : framings.back();
        CHECK(fit && end.target.Distance(fit->target) < 1e-9);
        CHECK(fit && (perspective || holds(camera, *fit, poseAt(time), aspect)));
        if (fit && holds(camera, *fit, poseAt(time), aspect)) {
          CHECK(nearly(end.height, fit->height, 1e-9));
        }
      }
      // The earlier framing, the ends' fits alone: at 1 s the risen lid
      // is not in its frame.
      const std::optional<TurntableFraming> first = mitcad::turntableFit(camera, poseAt(0.0), aspect, false);
      const std::optional<TurntableFraming> last = mitcad::turntableFit(camera, poseAt(9.0), aspect, false);
      if (first && last && aspect > 1.0) {
        const std::vector<mitcad::TurntableFitSample> ends{{0.0, *first}, {215.0, *last}};
        const int atOne = 24; // 1.005 s
        CHECK(!holds(camera, mitcad::turntableFramingAt(ends, atOne),
                     poseAt(mitcad::turntableContentTime(0.0, 9.0, atOne, 216)), aspect));
      }
    }
  }
}

// An out-and-back study (a lever turned 0 to 90 degrees and back over 41
// steps, a frame a step): both ends have one fit, the middle reaches past
// it; fitted every 10 frames and widened, every frame holds the parts, the
// ends keep their fit, and the height changes smoothly (no frame's change
// more than the widening's ramp allows).
void outAndBackTests() {
  Bnd_Box base;
  base.Update(0.0, 0.0, 0.0, 120.0, 40.0, 10.0);
  const auto poseAt = [&base](double step) {
    const double angle = std::acos(0.0) * (1.0 - std::abs(step - 20.0) / 20.0);
    Bnd_Box all = base;
    // The lever 100 x 10 x 5 on the base's top, turning about z through
    // (60, 20).
    for (const double x : {-50.0, 50.0}) {
      for (const double y : {-5.0, 5.0}) {
        const double turnedX = 60.0 + x * std::cos(angle) - y * std::sin(angle);
        const double turnedY = 20.0 + x * std::sin(angle) + y * std::cos(angle);
        all.Update(turnedX, turnedY, 10.0);
        all.Update(turnedX, turnedY, 15.0);
      }
    }
    return all;
  };
  for (const bool perspective : {false, true}) {
    for (const double aspect : {4.0 / 3.0, 3.0 / 4.0}) {
      const occ::handle<Graphic3d_Camera> camera = topCamera(perspective, gp_Pnt(60.0, 20.0, 5.0), aspect);
      std::vector<double> fitHeights;
      const std::vector<TurntableFraming> framings =
          followed(camera, TurntableAnimate::Study, 0.0, 40.0, 41, {}, poseAt, aspect, &fitHeights);
      const std::optional<TurntableFraming> end = mitcad::turntableFit(camera, poseAt(0.0), aspect, false);
      CHECK(end.has_value());
      CHECK(nearly(framings.front().height, framings.back().height, 1e-9));
      // Orthographic: always held by their own fit.
      CHECK(end && (perspective || holds(camera, *end, poseAt(0.0), aspect)));
      if (end && holds(camera, *end, poseAt(0.0), aspect)) {
        CHECK(nearly(framings.front().height, end->height, 1e-9));
      }
      // The ends' fit alone (the earlier framing) does not hold the lever
      // turned square in a wide frame.
      if (end && aspect > 1.0) {
        CHECK(!holds(camera, *end, poseAt(20.0), aspect));
      }
      double widest = 0.0;
      double steepestFit = 0.0;
      for (std::size_t i = 0; i < framings.size(); ++i) {
        CHECK(holds(camera, framings[i], poseAt(static_cast<double>(i)), aspect));
        widest = std::max(widest, framings[i].height - fitHeights[i]);
        if (i > 0) {
          steepestFit = std::max(steepestFit, std::abs(fitHeights[i] - fitHeights[i - 1]));
        }
      }
      for (std::size_t i = 1; i < framings.size(); ++i) {
        CHECK(std::abs(framings[i].height - framings[i - 1].height) <= steepestFit + widest / 2.0 + 1e-9);
      }
    }
  }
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
  placeTests();
  framingTests();
  neededTests();
  widenTests();
  sequentialExplodeTests();
  outAndBackTests();
  framedTests();
  if (failures == 0) {
    std::printf("turntable_animation: all checks passed\n");
  }
  return failures;
}

MITCAD_UNIT_TEST(turntableAnimationTests);
