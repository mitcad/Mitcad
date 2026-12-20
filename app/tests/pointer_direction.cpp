// SPDX-License-Identifier: MIT
// The directions the sketch drawing tools infer, tested at the pointer
// (mitcad#5638, GitHub mitcad/Mitcad#1774): zoomed out with grid
// snapping on (a 50 mm step at 0.7 px per mm, 35 px), a Line (and a
// Midpoint Line, a straight slot) from a start off the grid, the pointer
// within 6 px of level or plumb, gets Horizontal or Vertical although the
// grid node the end snapped to lies 8.4 px off; the end goes level (plumb)
// with the start, its coordinate along the direction on the grid. Grid
// off, and with the end snapped onto something, nothing changes; a grid
// node that is level with a start on the grid still gives the direction.
#include "UnitTests.hpp"
#include "sketch/PointerDirection.hpp"
#include "sketch/SketchSnap.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QPointF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pointer_direction.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// Zoomed out: 35 px per 50 mm grid step, y up.
constexpr double kPixel = 50.0 / 35.0; // mm per pixel
QPointF screenOf(const V2& p) { return QPointF(p.x / kPixel, -p.y / kPixel); }

bool sameAt(const V2& a, const V2& b) { return dist(a, b) <= 1e-9; }

// Where the pointer at `raw` snaps on an empty sketch, grid on or off.
Snap pointerSnap(const SketchModel& model, const V2& raw, bool grid) {
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = grid;
  settings.gridStep = 50.0;
  return snap(settings, raw, screenOf(raw));
}

// The Line tool's test of one direction (DrawTools.cpp LineTool::infer):
// within 6 px.
bool lineInfers(const V2& from, const V2& dir, const Snap& s, bool forward = false) {
  const auto offset = directionOffset(from, dir, s.at, s.pointerAt(), kPixel, forward);
  return offset && *offset <= 6.0;
}

void snapTests() {
  SketchModel model;
  // Grid on: the end rounded to the node, the pointer's place kept.
  Snap s = pointerSnap(model, V2{180.0, 14.0}, true);
  CHECK(s.kind == Snap::Kind::Grid);
  CHECK(sameAt(s.at, V2{200.0, 0.0}));
  CHECK(sameAt(s.pointerAt(), V2{180.0, 14.0}));
  // Grid off: the pointer's place is the end.
  s = pointerSnap(model, V2{180.0, 14.0}, false);
  CHECK(s.kind == Snap::Kind::None);
  CHECK(sameAt(s.pointerAt(), V2{180.0, 14.0}));
}

void lineTests() {
  SketchModel model;
  const V2 right{1.0, 0.0};
  const V2 up{0.0, 1.0};
  // Horizontal from (0, 12), off the grid's rows: the pointer at (180, 14)
  // lies 1.4 px off level, the node it snaps to (200, 0) 8.4 px.
  const V2 start{0.0, 12.0};
  Snap s = pointerSnap(model, V2{180.0, 14.0}, true);
  Snap atNode = s;
  atNode.unrounded = s.at; // as before: tested at the node only
  CHECK(!lineInfers(start, right, atNode));
  CHECK(lineInfers(start, right, s));
  CHECK(!lineInfers(start, up, s));
  // The end level with the start, its x on the grid.
  CHECK(sameAt(onDirection(start, right, s.at), V2{200.0, 12.0}));
  // Vertical from (12, 0), off the grid's columns: the pointer at
  // (10, 160) 1.4 px off plumb, its node (0, 150) 8.4 px.
  const V2 start2{12.0, 0.0};
  s = pointerSnap(model, V2{10.0, 160.0}, true);
  CHECK(sameAt(s.at, V2{0.0, 150.0}));
  CHECK(lineInfers(start2, up, s));
  CHECK(!lineInfers(start2, right, s));
  CHECK(sameAt(onDirection(start2, up, s.at), V2{12.0, 150.0}));
  // The pointer 7 px off level: no direction, as the node is 8.4 px off.
  s = pointerSnap(model, V2{180.0, 22.0}, true);
  CHECK(sameAt(s.at, V2{200.0, 0.0}));
  CHECK(!lineInfers(start, right, s));
  // Grid off: the pointer's place, within 6 px as before.
  s = pointerSnap(model, V2{180.0, 14.0}, false);
  CHECK(lineInfers(start, right, s));
  CHECK(sameAt(onDirection(start, right, s.at), V2{180.0, 12.0}));
  // A start on the grid: a node level with it still gives Horizontal
  // with the pointer 9.8 px off level, as before.
  s = pointerSnap(model, V2{180.0, 14.0}, true);
  CHECK(lineInfers(V2{0.0, 0.0}, right, s));
  // A tangent (forward) direction: not behind the start.
  s = pointerSnap(model, V2{-180.0, 14.0}, true);
  CHECK(!lineInfers(start, right, s, true));
  CHECK(lineInfers(start, right * -1.0, s, true));
  // The node within 4 px of the start along the direction (the pointer
  // 14 px right of it): no direction, the end would have no length.
  s = pointerSnap(model, V2{20.0, 13.0}, true);
  CHECK(sameAt(s.at, V2{0.0, 0.0}));
  CHECK(!lineInfers(start, right, s));
}

// Midpoint Line and the straight slots (DrawTools.cpp stepAxisInference).
QString stepInfers(const V2& from, const Snap& s, double tolerancePixels = 6.0) {
  return axisDirection(from, s.at, s.pointerAt(), kPixel, tolerancePixels);
}

void stepTests() {
  SketchModel model;
  const QString horizontal = QStringLiteral("horizontal");
  const QString vertical = QStringLiteral("vertical");
  // Level: the middle at (0, 12), the pointer 1.4 px off level, its node
  // 8.4 px; before, tested at the node, nothing.
  Snap s = pointerSnap(model, V2{180.0, 14.0}, true);
  CHECK(axisDirection(V2{0.0, 12.0}, s.at, s.at, kPixel, 6.0).isEmpty());
  CHECK(stepInfers(V2{0.0, 12.0}, s) == horizontal);
  // Plumb: the first click at (12, 0).
  s = pointerSnap(model, V2{10.0, 160.0}, true);
  CHECK(axisDirection(V2{12.0, 0.0}, s.at, s.at, kPixel, 6.0).isEmpty());
  CHECK(stepInfers(V2{12.0, 0.0}, s) == vertical);
  // 7 px off level: nothing.
  s = pointerSnap(model, V2{180.0, 22.0}, true);
  CHECK(stepInfers(V2{0.0, 12.0}, s).isEmpty());
  // Grid off: as before.
  s = pointerSnap(model, V2{180.0, 14.0}, false);
  CHECK(stepInfers(V2{0.0, 12.0}, s) == horizontal);
  s = pointerSnap(model, V2{180.0, 22.0}, false);
  CHECK(stepInfers(V2{0.0, 12.0}, s).isEmpty());
  // A node level with a start on the grid: still Horizontal.
  s = pointerSnap(model, V2{180.0, 14.0}, true);
  CHECK(stepInfers(V2{0.0, 0.0}, s) == horizontal);
  // Snapped onto something (the pointer's place is the end): exactly
  // level only.
  CHECK(axisDirection(V2{0.0, 12.0}, V2{180.0, 12.0}, V2{180.0, 12.0}, kPixel, 1e-6) == horizontal);
  CHECK(axisDirection(V2{0.0, 12.0}, V2{180.0, 13.0}, V2{180.0, 13.0}, kPixel, 1e-6).isEmpty());
  // Within 4 px of the first click: nothing.
  CHECK(axisDirection(V2{0.0, 12.0}, V2{2.0, 12.0}, V2{2.0, 12.0}, kPixel, 6.0).isEmpty());
  // The pointer level but the node's x within 4 px of the start's: not
  // Horizontal (the end would lie on the start).
  s = pointerSnap(model, V2{20.0, 13.0}, true);
  CHECK(stepInfers(V2{0.0, 12.0}, s) != horizontal);
}

} // namespace

int pointerDirectionTests() {
  failures = 0;
  snapTests();
  lineTests();
  stepTests();
  return failures;
}
MITCAD_UNIT_TEST(pointerDirectionTests);
