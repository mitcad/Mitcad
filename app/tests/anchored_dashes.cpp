// SPDX-License-Identifier: MIT
// The hidden-edge styles' dashes on the edges themselves (mitcad#2661,
// view/AnchoredDashes.hpp): measured along a polyline from its start, cut
// at its corners and at its end, the same pieces wherever the polyline is
// placed (a component's occurrence) and whatever the camera does; the
// period in model units follows the zoom in steps of a factor of the square
// root of 2 and stays while the zoom is near its step, and a body's edges
// take at most so many periods.
#include "UnitTests.hpp"
#include "view/AnchoredDashes.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "anchored_dashes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool nearly(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }
bool same(const gp_Pnt& a, const gp_Pnt& b) { return a.Distance(b) <= 1e-9; }

std::vector<gp_Pnt> dashes(const std::vector<gp_Pnt>& polyline, double period, double on) {
  std::vector<gp_Pnt> segments;
  mitcad::appendAnchoredDashes(polyline, period, on, segments);
  return segments;
}

double drawnLength(const std::vector<gp_Pnt>& segments) {
  double length = 0.0;
  for (std::size_t i = 1; i < segments.size(); i += 2) {
    length += segments[i - 1].Distance(segments[i]);
  }
  return length;
}

void periodTests() {
  // 0.1 mm a pixel: 1.6 mm, the nearest step the square root of 2.
  const double first = mitcad::hiddenDashPeriod(0.1, 0.0);
  CHECK(nearly(first, std::sqrt(2.0)));
  // A zoom of a tenth keeps it (no new dashes)...
  CHECK(mitcad::hiddenDashPeriod(0.11, first) == first);
  CHECK(mitcad::hiddenDashPeriod(0.075, first) == first);
  // ...one of a third lays them again, at the step nearest the zoom.
  CHECK(nearly(mitcad::hiddenDashPeriod(0.13, first), 2.0));
  CHECK(nearly(mitcad::hiddenDashPeriod(0.06, first), 1.0));
  // Far in and far out: still a power of the square root of 2.
  for (const double perPixel : {1e-5, 3e-3, 0.7, 42.0, 9000.0}) {
    const double period = mitcad::hiddenDashPeriod(perPixel, 0.0);
    const double steps = 2.0 * std::log2(period);
    CHECK(nearly(steps, std::round(steps)));
    CHECK(std::abs(std::log2(period / (mitcad::kHiddenDashPeriodPixels * perPixel))) <= 0.25 + 1e-9);
  }
  // No view size yet: the period as it was.
  CHECK(mitcad::hiddenDashPeriod(0.0, first) == first);
  CHECK(mitcad::hiddenDashPeriod(-1.0, 0.0) == 0.0);
  CHECK(mitcad::hiddenDashPeriod(std::nan(""), first) == first);
}

void capTests() {
  // 1 000 mm of edges at 0.001 mm a period, at most 1 000 periods: raised
  // by steps to 1 mm or a little more.
  const double capped = mitcad::cappedDashPeriod(0.001, 1000.0, 1000);
  CHECK(1000.0 / capped <= 1000.0);
  CHECK(capped < 1.0 * std::sqrt(2.0) + 1e-9);
  const double steps = 2.0 * std::log2(capped / 0.001);
  CHECK(nearly(steps, std::round(steps)));
  // Within the limit: unchanged.
  CHECK(mitcad::cappedDashPeriod(2.0, 100.0, 1000) == 2.0);
  CHECK(mitcad::cappedDashPeriod(0.0, 100.0, 1000) == 0.0);
}

void straightTests() {
  // 10 mm, a period of 4 with half of it drawn: 0-2, 4-6, 8-10.
  const std::vector<gp_Pnt> line{gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0)};
  CHECK(nearly(mitcad::polylineLength(line), 10.0));
  const std::vector<gp_Pnt> pieces = dashes(line, 4.0, 0.5);
  CHECK(pieces.size() == 6);
  if (pieces.size() == 6) {
    CHECK(same(pieces[0], gp_Pnt(0, 0, 0)) && same(pieces[1], gp_Pnt(2, 0, 0)));
    CHECK(same(pieces[2], gp_Pnt(4, 0, 0)) && same(pieces[3], gp_Pnt(6, 0, 0)));
    CHECK(same(pieces[4], gp_Pnt(8, 0, 0)) && same(pieces[5], gp_Pnt(10, 0, 0)));
  }
  // Cut at the end: 9 mm ends in the third dash.
  const std::vector<gp_Pnt> shorter = dashes({gp_Pnt(0, 0, 0), gp_Pnt(9, 0, 0)}, 4.0, 0.5);
  CHECK(shorter.size() == 6 && same(shorter.back(), gp_Pnt(9, 0, 0)));
  // An edge shorter than a dash is drawn whole.
  const std::vector<gp_Pnt> tiny = dashes({gp_Pnt(0, 0, 0), gp_Pnt(0.5, 0, 0)}, 4.0, 0.5);
  CHECK(tiny.size() == 2 && nearly(drawnLength(tiny), 0.5));
  // No period yet: the whole polyline.
  const std::vector<gp_Pnt> whole = dashes({gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0), gp_Pnt(1, 1, 0)}, 0.0, 0.5);
  CHECK(whole.size() == 4 && nearly(drawnLength(whole), 2.0));
  // Fewer than two points: nothing.
  CHECK(dashes({gp_Pnt(0, 0, 0)}, 4.0, 0.5).empty());
}

void cornerTests() {
  // A dash across a corner is a piece on each side of it, meeting there:
  // 1 mm along X, then 5 mm along Y; 0-2 and 4-6 drawn.
  const std::vector<gp_Pnt> bent{gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0), gp_Pnt(1, 5, 0)};
  const std::vector<gp_Pnt> pieces = dashes(bent, 4.0, 0.5);
  CHECK(pieces.size() == 6);
  if (pieces.size() == 6) {
    CHECK(same(pieces[0], gp_Pnt(0, 0, 0)) && same(pieces[1], gp_Pnt(1, 0, 0)));
    CHECK(same(pieces[2], gp_Pnt(1, 0, 0)) && same(pieces[3], gp_Pnt(1, 1, 0)));
    CHECK(same(pieces[4], gp_Pnt(1, 3, 0)) && same(pieces[5], gp_Pnt(1, 5, 0)));
  }
}

void curvedTests() {
  // A circle of radius 10 in 360 pieces: the drawn share is the pattern's,
  // give or take one period, and every piece lies on the polyline.
  std::vector<gp_Pnt> circle;
  for (int i = 0; i <= 360; ++i) {
    const double angle = 2.0 * 3.14159265358979323846 * i / 360.0;
    circle.emplace_back(10.0 * std::cos(angle), 10.0 * std::sin(angle), 0.0);
  }
  const double length = mitcad::polylineLength(circle);
  const double period = 1.5;
  const std::vector<gp_Pnt> pieces = dashes(circle, period, mitcad::kHiddenDashOn);
  CHECK(!pieces.empty() && pieces.size() % 2 == 0);
  CHECK(std::abs(drawnLength(pieces) - length * mitcad::kHiddenDashOn) <= period);
  for (const gp_Pnt& point : pieces) {
    CHECK(std::abs(std::hypot(point.X(), point.Y()) - 10.0) < 1e-3);
  }
}

void placementTests() {
  // The pieces of a placed polyline are the polyline's pieces placed: a
  // component's occurrence (and the camera, which is not an input at all)
  // carries the dashes with the edge.
  const std::vector<gp_Pnt> edge{gp_Pnt(0, 0, 0), gp_Pnt(3, 1, 0), gp_Pnt(4, 4, 2), gp_Pnt(9, 4, 2)};
  gp_Trsf placement;
  placement.SetRotation(gp_Ax1(gp_Pnt(1, 2, 3), gp_Dir(1, 1, 1)), 0.7);
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(120.0, -35.0, 8.0));
  placement = shift * placement;
  std::vector<gp_Pnt> placed;
  for (const gp_Pnt& point : edge) {
    placed.push_back(point.Transformed(placement));
  }
  const std::vector<gp_Pnt> own = dashes(edge, 1.25, mitcad::kHiddenDashOn);
  const std::vector<gp_Pnt> moved = dashes(placed, 1.25, mitcad::kHiddenDashOn);
  CHECK(own.size() == moved.size() && !own.empty());
  for (std::size_t i = 0; i < std::min(own.size(), moved.size()); ++i) {
    CHECK(own[i].Transformed(placement).Distance(moved[i]) <= 1e-9);
  }
}

// The hidden edge styles (mitcad#3313): at the same zoom, with a period laid
// anew, Wide Dashes are 15 % longer and Close Dashes 15 % shorter than
// Normal Dashes, which stay as before; the zoom's steps and their
// hysteresis are Normal Dashes' own; the dash's share of the period stays;
// Solid Line has no period (the edges whole).
void styleTests() {
  using mitcad::HiddenEdgeStyle;
  CHECK(nearly(mitcad::hiddenDashPeriodPixels(HiddenEdgeStyle::WideDashes), 18.4));
  CHECK(mitcad::hiddenDashPeriodPixels(HiddenEdgeStyle::NormalDashes) == mitcad::kHiddenDashPeriodPixels);
  CHECK(nearly(mitcad::hiddenDashPeriodPixels(HiddenEdgeStyle::CloseDashes), 13.6));
  CHECK(mitcad::hiddenDashPeriodPixels(HiddenEdgeStyle::SolidLine) == 0.0);
  // At several zooms, far in to far out.
  for (const double perPixel : {1e-5, 3e-3, 0.06, 0.1, 0.13, 0.7, 42.0, 9000.0}) {
    const double normal = mitcad::hiddenDashPeriod(perPixel, 0.0, HiddenEdgeStyle::NormalDashes);
    CHECK(normal == mitcad::hiddenDashPeriod(perPixel, 0.0)); // as before
    const double wide = mitcad::hiddenDashPeriod(perPixel, 0.0, HiddenEdgeStyle::WideDashes);
    const double close = mitcad::hiddenDashPeriod(perPixel, 0.0, HiddenEdgeStyle::CloseDashes);
    CHECK(nearly(wide, 1.15 * normal));
    CHECK(nearly(close, 0.85 * normal));
    CHECK(mitcad::hiddenDashPeriod(perPixel, 0.0, HiddenEdgeStyle::SolidLine) == 0.0);
  }
  // Rounded to the steps by their own size, 13.6 pixels would give Normal
  // Dashes' period at this zoom: the factor is applied after the step.
  CHECK(mitcad::anchoredDashPeriod(0.1, 13.6, 0.0) == mitcad::hiddenDashPeriod(0.1, 0.0));
  // 0.1 mm a pixel: Normal Dashes' step is the square root of 2.
  const double wide = mitcad::hiddenDashPeriod(0.1, 0.0, HiddenEdgeStyle::WideDashes);
  const double close = mitcad::hiddenDashPeriod(0.1, 0.0, HiddenEdgeStyle::CloseDashes);
  CHECK(nearly(wide, 1.15 * std::sqrt(2.0)));
  CHECK(nearly(close, 0.85 * std::sqrt(2.0)));
  // A zoom of a tenth keeps them, one of a third lays them again, as Normal
  // Dashes do (periodTests).
  CHECK(mitcad::hiddenDashPeriod(0.11, wide, HiddenEdgeStyle::WideDashes) == wide);
  CHECK(mitcad::hiddenDashPeriod(0.075, wide, HiddenEdgeStyle::WideDashes) == wide);
  CHECK(mitcad::hiddenDashPeriod(0.11, close, HiddenEdgeStyle::CloseDashes) == close);
  CHECK(mitcad::hiddenDashPeriod(0.075, close, HiddenEdgeStyle::CloseDashes) == close);
  CHECK(nearly(mitcad::hiddenDashPeriod(0.13, wide, HiddenEdgeStyle::WideDashes), 1.15 * 2.0));
  CHECK(nearly(mitcad::hiddenDashPeriod(0.06, close, HiddenEdgeStyle::CloseDashes), 0.85 * 1.0));
  // Normal Dashes' kept period is within Wide Dashes' hysteresis at this
  // zoom: a new style must lay its period anew (the view drops the kept
  // one, OcctViewer::setHiddenEdgeStyle), else nothing would change.
  const double normal = mitcad::hiddenDashPeriod(0.1, 0.0);
  CHECK(mitcad::hiddenDashPeriod(0.1, normal, HiddenEdgeStyle::WideDashes) == normal);
  // No view size yet: the period as it was; Solid Line none at all.
  CHECK(mitcad::hiddenDashPeriod(0.0, wide, HiddenEdgeStyle::WideDashes) == wide);
  CHECK(mitcad::hiddenDashPeriod(-1.0, 0.0, HiddenEdgeStyle::CloseDashes) == 0.0);
  CHECK(mitcad::hiddenDashPeriod(0.1, normal, HiddenEdgeStyle::SolidLine) == 0.0);
  // The dash keeps its share: the first dash on a straight edge is 10/16
  // of the period, 15 % longer and shorter than Normal Dashes' one.
  const std::vector<gp_Pnt> line{gp_Pnt(0, 0, 0), gp_Pnt(100, 0, 0)};
  const std::vector<gp_Pnt> normalDashes = dashes(line, normal, mitcad::kHiddenDashOn);
  const std::vector<gp_Pnt> wideDashes = dashes(line, wide, mitcad::kHiddenDashOn);
  const std::vector<gp_Pnt> closeDashes = dashes(line, close, mitcad::kHiddenDashOn);
  CHECK(normalDashes.size() >= 2 && wideDashes.size() >= 2 && closeDashes.size() >= 2);
  if (normalDashes.size() >= 2 && wideDashes.size() >= 2 && closeDashes.size() >= 2) {
    const double normalDash = normalDashes[0].Distance(normalDashes[1]);
    CHECK(nearly(normalDash, mitcad::kHiddenDashOn * normal));
    CHECK(nearly(wideDashes[0].Distance(wideDashes[1]), 1.15 * normalDash));
    CHECK(nearly(closeDashes[0].Distance(closeDashes[1]), 0.85 * normalDash));
  }
  // Solid Line: a period of 0 draws the edge whole.
  const std::vector<gp_Pnt> solid = dashes(line, 0.0, mitcad::kHiddenDashOn);
  CHECK(solid.size() == 2 && nearly(drawnLength(solid), 100.0));
}

} // namespace

int anchoredDashesTests() {
  periodTests();
  styleTests();
  capTests();
  straightTests();
  cornerTests();
  curvedTests();
  placementTests();
  return failures;
}
MITCAD_UNIT_TEST(anchoredDashesTests);
