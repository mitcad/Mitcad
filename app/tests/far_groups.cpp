// SPDX-License-Identifier: MIT
// What a camera makes of a design shown in groups far apart (mitcad#7093,
// view/FarGroups.hpp): how large it draws a group, the group it looks at,
// and the depth range, which follows that group near it, at any zoom and
// direction, and reaches everything where another group is in sight or the
// group is too small to see, and the bodies a render is made about
// (mitcad#7852). The rule that makes the groups and the box a
// fit frames is the model's (core/model-base/src/far_groups.rs, with its
// tests there).
#include "UnitTests.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "view/FarGroups.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "far_groups.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using mitcad::cornersOf;
using mitcad::depthBounds;
using mitcad::depthGroup;
using mitcad::drawnBox;
using mitcad::groupLookedAt;
using mitcad::renderedGroup;

constexpr double kHeight = 800.0; // pixels
constexpr double kFar = 2.6e10;   // mm

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-6 * std::max(std::abs(a), std::abs(b)); }

Bnd_Box box(double x, double y, double z, double size) {
  return Bnd_Box(gp_Pnt(x, y, z), gp_Pnt(x + size, y + size, z + size));
}

// A camera of a view 1.5 times as wide as tall that shows `height` mm at
// `target`, looking along `direction`.
occ::handle<Graphic3d_Camera> cameraAt(const gp_Pnt& target, const gp_Dir& direction, double height,
                                       bool perspective) {
  occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  camera->SetProjectionType(perspective ? Graphic3d_Camera::Projection_Perspective
                                        : Graphic3d_Camera::Projection_Orthographic);
  camera->SetAspect(1.5);
  camera->SetEyeAndCenter(target.Translated(gp_Vec(direction) * -1000.0), target);
  camera->SetUp(std::abs(direction.Z()) < 0.9 ? gp_Dir(0.0, 0.0, 1.0) : gp_Dir(0.0, 1.0, 0.0));
  camera->OrthogonalizeUp();
  camera->SetScale(height);
  return camera;
}

const gp_Dir kIsometric(-1.0, 1.0, -1.0);
const gp_Dir kFront(0.0, 1.0, 0.0);

void drawnSizeTests() {
  // A 100 mm cube from the front in a view 400 mm tall: a quarter of it.
  const Bnd_Box cube = box(-50.0, -50.0, -50.0, 100.0);
  const auto front = cameraAt(gp_Pnt(0.0, 0.0, 0.0), kFront, 400.0, false);
  CHECK(nearly(drawnBox(*front, cube, kHeight).pixels, 200.0));
  CHECK(drawnBox(*front, cube, kHeight).inView);
  // Beside the view, and nothing at all.
  CHECK(!drawnBox(*front, box(400.0, 0.0, 0.0, 100.0), kHeight).inView);
  CHECK(drawnBox(*front, Bnd_Box(), kHeight).pixels == 0.0);
  // In perspective the near face, 50 mm nearer, is drawn larger.
  const auto view = cameraAt(gp_Pnt(0.0, 0.0, 0.0), kFront, 400.0, true);
  const double pixels = drawnBox(*view, cube, kHeight).pixels;
  CHECK(pixels > 200.0 && pixels < 400.0);
  // Behind the eye it is not drawn; with the eye in it, it fills the view.
  CHECK(!drawnBox(*view, box(0.0, -1.0e6, 0.0, 10.0), kHeight).inView);
  const gp_Pnt eye = view->Eye();
  CHECK(drawnBox(*view, box(eye.X() - 5.0, eye.Y() - 5.0, eye.Z() - 5.0, 10.0), kHeight).pixels >= kHeight);
}

void depthFollowsTheGroupTests() {
  const std::vector<Bnd_Box> groups = {box(-1000.0, -1000.0, -1000.0, 2000.0), box(kFar, 0.0, 0.0, 100.0)};
  for (const bool perspective : {false, true}) {
    // Framed, zoomed in and turned: the near group's.
    for (const double height : {3000.0, 300.0, 3.0}) {
      for (int turn = 0; turn < 12; ++turn) {
        const gp_Dir direction =
            kIsometric.Rotated(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 0.5 * turn + 0.05);
        const auto camera = cameraAt(gp_Pnt(500.0, 0.0, 0.0), direction, height, perspective);
        CHECK(groupLookedAt(*camera, groups) == 0);
        const auto followed = depthGroup(*camera, groups, kHeight);
        CHECK(followed && *followed == 0);
      }
    }
    // The far one fitted: its own.
    const auto far = cameraAt(gp_Pnt(kFar + 50.0, 50.0, 50.0), kIsometric, 150.0, perspective);
    const auto followed = depthGroup(*far, groups, kHeight);
    CHECK(followed && *followed == 1);
    // Zoomed out until the group is too small to see: everything.
    const auto out = cameraAt(gp_Pnt(0.0, 0.0, 0.0), kIsometric, 1.0e6, perspective);
    CHECK(!depthGroup(*out, groups, kHeight));
  }
  // One group, none: everything, as always.
  const auto camera = cameraAt(gp_Pnt(0.0, 0.0, 0.0), kIsometric, 3000.0, false);
  CHECK(!depthGroup(*camera, {groups.front()}, kHeight));
  CHECK(!depthGroup(*camera, {}, kHeight));
  // Exactly along the line to the far one, an orthographic view shows it.
  const auto along = cameraAt(gp_Pnt(0.0, 50.0, 50.0), gp_Dir(1.0, 0.0, 0.0), 3000.0, false);
  CHECK(!depthGroup(*along, groups, kHeight));
}

void depthBoundsTests() {
  const Bnd_Box group = box(0.0, 0.0, 0.0, 100.0);
  const auto camera = cameraAt(gp_Pnt(50.0, 50.0, 50.0), kIsometric, 10.0, false);
  // Everything drawn: a helper 60 mm below the group, the far part.
  Bnd_Box graphic = group;
  graphic.Add(gp_Pnt(0.0, 0.0, -60.0));
  graphic.Add(gp_Pnt(kFar, 0.0, 0.0));
  const auto bounds = cornersOf(depthBounds(*camera, graphic, group));
  CHECK(nearly(bounds.low.Z(), -60.0)); // the helper stays in it
  CHECK(bounds.low.X() == 0.0);
  CHECK(nearly(bounds.high.X(), 100.0 + 100.0 * std::sqrt(3.0)));
  CHECK(nearly(bounds.high.Y(), 100.0));
  // Zoomed out, helpers as far as the view reaches.
  const auto wide = cameraAt(gp_Pnt(50.0, 50.0, 50.0), kIsometric, 1000.0, false);
  CHECK(nearly(cornersOf(depthBounds(*wide, graphic, group)).high.X(), 4100.0));
  // Nothing known of what is drawn: the group.
  CHECK(nearly(cornersOf(depthBounds(*camera, Bnd_Box(), group)).high.X(), 100.0));

  // The range that comes of it: a thousandth of a millimetre a step in a
  // depth buffer of 24 bits, where everything's is over a metre.
  const double steps = std::pow(2.0, 24.0);
  camera->ZFitAll(1.0, graphic, graphic);
  CHECK((camera->ZFar() - camera->ZNear()) / steps > 500.0);
  camera->ZFitAll(1.0, group, depthBounds(*camera, graphic, group));
  CHECK((camera->ZFar() - camera->ZNear()) / steps < 1.0e-3);
}

void renderedGroupTests() {
  const std::vector<Bnd_Box> groups = {box(-1000.0, -1000.0, -1000.0, 2000.0), box(kFar, 0.0, 0.0, 100.0)};
  const auto close = cameraAt(gp_Pnt(0.0, 0.0, 0.0), kIsometric, 3000.0, false);
  CHECK(!renderedGroup(*close, {groups.front()}, kHeight)); // one group: all bodies
  const auto framed = renderedGroup(*close, groups, kHeight);
  CHECK(framed && nearly(framed->box.low.X(), -1000.0) && nearly(framed->box.high.X(), 1000.0));
  CHECK(framed && framed->target.IsEqual(close->Center().XYZ(), 1e-9) && framed->eye.IsEqual(close->Eye().XYZ(), 1e-9));
  // Fitted along the line to the far one, an orthographic view looks at a
  // point halfway: the camera comes to the group, on the same axis.
  const auto along = cameraAt(gp_Pnt(kFar / 2.0, 50.0, 60.0), gp_Dir(-1.0, 0.0, 0.0), 3000.0, false);
  const auto beside = renderedGroup(*along, groups, kHeight);
  CHECK(beside && nearly(beside->box.high.X(), 1000.0));
  CHECK(beside && beside->target.IsEqual(gp_XYZ(0.0, 50.0, 60.0), 1e-3));
  CHECK(beside && beside->eye.IsEqual(gp_XYZ(1000.0, 50.0, 60.0), 1e-3));
  // Two small parts 2 m apart, seen one behind the other: both are rendered.
  // Of a view near one of them from the side only that one.
  const std::vector<Bnd_Box> parts = {box(0.0, 0.0, 0.0, 10.0), box(0.0, 2000.0, 0.0, 10.0)};
  const auto both = renderedGroup(*cameraAt(gp_Pnt(5.0, 5.0, 5.0), kFront, 30.0, false), parts, kHeight);
  CHECK(both && both->box.low.Y() == 0.0 && nearly(both->box.high.Y(), 2010.0));
  const auto one = renderedGroup(*cameraAt(gp_Pnt(5.0, 5.0, 5.0), kIsometric, 30.0, false), parts, kHeight);
  CHECK(one && nearly(one->box.high.Y(), 10.0));
}

} // namespace

int farGroupsTests() {
  failures = 0;
  drawnSizeTests();
  depthFollowsTheGroupTests();
  depthBoundsTests();
  renderedGroupTests();
  return failures;
}
MITCAD_UNIT_TEST(farGroupsTests);
