// SPDX-License-Identifier: MIT
// The standard views fitted to the bodies (mitcad#5432,
// render::fittedCamera and render::standardViewAxes): moved out of
// mitcad-cli render so that the Render workspace's Render All Shots shares
// them, and giving `mitcad-cli render --view` the cameras it gave before:
// along the View menu's directions, the eye four bounding-sphere radii from
// the box's centre, orthographic, half the height the radius with a 5 %
// margin (a portrait image fits the width), about the origin with a radius
// of 50 mm when there is no box.
#include "UnitTests.hpp"
#include "render/RenderBatch.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>

#include <Bnd_Box.hxx>
#include <gp_Dir.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "render_standard_views.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool sameAs(double a, double b) { return std::abs(a - b) < 1e-9 * std::max(1.0, std::abs(b)); }

bool sameAs(const std::array<double, 3>& a, const std::array<double, 3>& b) {
  return sameAs(a[0], b[0]) && sameAs(a[1], b[1]) && sameAs(a[2], b[2]);
}

} // namespace

int renderStandardViewsTests() {
  failures = 0;
  using mitcad::render::Camera;
  using mitcad::render::fittedCamera;
  using mitcad::render::standardViewAxes;

  // The View menu's directions (from the eye to the design) and ups.
  gp_Dir direction;
  gp_Dir up;
  CHECK(standardViewAxes(QStringLiteral("front"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, 1, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("back"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, -1, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("left"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(1, 0, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("right"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(-1, 0, 0), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("top"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, 0, -1), 1e-12) && up.IsEqual(gp_Dir(0, 1, 0), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("bottom"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(0, 0, 1), 1e-12) && up.IsEqual(gp_Dir(0, -1, 0), 1e-12));
  CHECK(standardViewAxes(QStringLiteral("iso"), direction, up));
  CHECK(direction.IsEqual(gp_Dir(-1, 1, -1), 1e-12) && up.IsEqual(gp_Dir(0, 0, 1), 1e-12));
  CHECK(!standardViewAxes(QStringLiteral("Front"), direction, up));
  CHECK(!standardViewAxes(QStringLiteral("home"), direction, up));

  // A box of 60 x 80 x 0 mm about (10, 20, 5): radius 50 mm.
  Bnd_Box box;
  box.Update(-20.0, -20.0, 5.0, 40.0, 60.0, 5.0);
  box.SetGap(0.0);
  const double radius = std::sqrt(box.SquareExtent()) / 2.0;
  CHECK(sameAs(radius, 50.0));
  standardViewAxes(QStringLiteral("front"), direction, up);
  const Camera front = fittedCamera(direction, up, box, 16.0 / 9.0);
  CHECK(sameAs(front.target, {10.0, 20.0, 5.0}));
  CHECK(sameAs(front.eye, {10.0, 20.0 - 200.0, 5.0}));
  CHECK(sameAs(front.up, {0.0, 0.0, 1.0}));
  CHECK(!front.perspective);
  CHECK(sameAs(front.aspect, 16.0 / 9.0));
  CHECK(sameAs(front.halfHeight, 50.0 * 1.05));
  // Top: from above, Y up on the image.
  standardViewAxes(QStringLiteral("top"), direction, up);
  const Camera top = fittedCamera(direction, up, box, 1.0);
  CHECK(sameAs(top.eye, {10.0, 20.0, 5.0 + 200.0}));
  CHECK(sameAs(top.up, {0.0, 1.0, 0.0}));
  // A portrait image fits the width.
  const Camera portrait = fittedCamera(direction, up, box, 0.5);
  CHECK(sameAs(portrait.halfHeight, 50.0 * 1.05 * 2.0));
  // The isometric view: along the normalized diagonal.
  standardViewAxes(QStringLiteral("iso"), direction, up);
  const Camera iso = fittedCamera(direction, up, box, 1.0);
  const double step = 200.0 / std::sqrt(3.0);
  CHECK(sameAs(iso.eye, {10.0 + step, 20.0 - step, 5.0 + step}));
  // No box: about the origin, radius 50 mm.
  standardViewAxes(QStringLiteral("right"), direction, up);
  const Camera empty = fittedCamera(direction, up, Bnd_Box(), 1.0);
  CHECK(sameAs(empty.target, {0.0, 0.0, 0.0}));
  CHECK(sameAs(empty.eye, {200.0, 0.0, 0.0}));
  CHECK(sameAs(empty.halfHeight, 50.0 * 1.05));
  return failures;
}
MITCAD_UNIT_TEST(renderStandardViewsTests);
