// SPDX-License-Identifier: MIT
// Sketch curves' dashes laid on the curves (mitcad#3076,
// view/SketchDashes.hpp): the pieces a dashed construction line and a
// dash-dot centre line are drawn with, measured along the curve from its
// middle (the same pieces for the curve and its reverse), a closed curve
// in a whole number of periods with a dash over its seam, shortened at
// their inner ends for a core profile's wide lines, and cut out of
// polylines of the curve. Two polylines of one curve (the view's edge and
// the sketch overlay's samples) give the same pieces, so the overlay's
// highlight lies on the view's dashes.
#include "UnitTests.hpp"
#include "view/SketchDashes.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_dashes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

bool nearly(double a, double b, double tolerance = 1e-9) {
  return std::abs(a - b) <= tolerance * std::max(1.0, std::abs(b));
}

struct P {
  double x = 0.0;
  double y = 0.0;
};

P mix(const P& a, const P& b, double t) { return {a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t}; }
double distance(const P& a, const P& b) { return std::hypot(a.x - b.x, a.y - b.y); }

double drawn(const std::vector<mitcad::DashSpan>& spans) {
  double sum = 0.0;
  for (const mitcad::DashSpan& span : spans) {
    sum += span.to - span.from;
  }
  return sum;
}

// The spans of the reversed curve, back in the curve's direction.
std::vector<mitcad::DashSpan> reversed(const std::vector<mitcad::DashSpan>& spans, double length) {
  std::vector<mitcad::DashSpan> back;
  for (auto it = spans.rbegin(); it != spans.rend(); ++it) {
    back.push_back({length - it->to, length - it->from});
  }
  return back;
}

bool sameSpans(const std::vector<mitcad::DashSpan>& a, const std::vector<mitcad::DashSpan>& b,
               double tolerance = 1e-9) {
  if (a.size() != b.size()) {
    return false;
  }
  for (std::size_t i = 0; i < a.size(); ++i) {
    if (std::abs(a[i].from - b[i].from) > tolerance || std::abs(a[i].to - b[i].to) > tolerance) {
      return false;
    }
  }
  return true;
}

void solidTests() {
  // A solid line, or no period yet: the whole curve.
  const auto solid = mitcad::sketchDashSpans(mitcad::SketchDash::Solid, 42.0, 16.0, false);
  CHECK(solid.size() == 1 && solid[0].from == 0.0 && solid[0].to == 42.0);
  const auto early = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 42.0, 0.0, false);
  CHECK(early.size() == 1 && early[0].from == 0.0 && early[0].to == 42.0);
  // No length: nothing.
  CHECK(mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 0.0, 16.0, false).empty());
  CHECK(mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, std::nan(""), 16.0, false).empty());
}

void dashedTests() {
  // 100 mm, a period of 16: a 10 mm dash centred on the middle (45-55),
  // every 16 mm on both sides, cut at the ends: 0-7, 13-23, 29-39, 45-55,
  // 61-71, 77-87, 93-100.
  const auto spans = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 100.0, 16.0, false);
  const std::vector<mitcad::DashSpan> expected{{0, 7}, {13, 23}, {29, 39}, {45, 55}, {61, 71}, {77, 87}, {93, 100}};
  CHECK(sameSpans(spans, expected));
  // The reversed curve has the same pieces: both ends alike.
  CHECK(sameSpans(spans, reversed(spans, 100.0)));
  // A curve shorter than a dash is drawn whole.
  const auto tiny = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 6.0, 16.0, false);
  CHECK(tiny.size() == 1 && nearly(tiny[0].from, 0.0) && nearly(tiny[0].to, 6.0));
  // One a little longer than the dash: its middle drawn, its ends in gaps.
  const auto short_ = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 14.0, 16.0, false);
  CHECK(short_.size() == 1 && nearly(short_[0].from, 2.0) && nearly(short_[0].to, 12.0));
}

void dashDotTests() {
  // A centre line of 64 mm, a period of 16: dashes of 8 centred on 32 + 16k,
  // dots of 2 halfway between them (3 apart on each side).
  const auto spans = mitcad::sketchDashSpans(mitcad::SketchDash::DashDot, 64.0, 16.0, false);
  const std::vector<mitcad::DashSpan> expected{{0, 4},   {7, 9},   {12, 20}, {23, 25}, {28, 36},
                                               {39, 41}, {44, 52}, {55, 57}, {60, 64}};
  CHECK(sameSpans(spans, expected));
  CHECK(sameSpans(spans, reversed(spans, 64.0)));
  // The pattern's share: 10 of 16 drawn.
  const auto longer = mitcad::sketchDashSpans(mitcad::SketchDash::DashDot, 1600.0, 16.0, false);
  CHECK(std::abs(drawn(longer) - 1000.0) <= 16.0);
}

void closedTests() {
  // A circle of 100 mm around at a period of 16: 6 periods of 16.67, a dash
  // over the seam (its two halves at the start and the end).
  const double length = 100.0;
  const auto spans = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, length, 16.0, true);
  const double step = length / 6.0;
  CHECK(spans.size() == 7);
  CHECK(nearly(spans.front().from, 0.0) && nearly(spans.front().to, step * 5.0 / 16.0));
  CHECK(nearly(spans.back().from, length - step * 5.0 / 16.0) && nearly(spans.back().to, length));
  CHECK(nearly(drawn(spans), length * 10.0 / 16.0));
  // A closed curve shorter than a period: one period around.
  const auto little = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 5.0, 16.0, true);
  CHECK(nearly(drawn(little), 5.0 * 10.0 / 16.0));
}

void capTests() {
  // A long line at a deep zoom: at most kSketchDashesMax periods (and the
  // pieces of a couple more cut at the ends).
  const auto spans = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 1e6, 1e-3, false);
  CHECK(!spans.empty() && spans.size() <= mitcad::kSketchDashesMax + 2);
  CHECK(std::abs(drawn(spans) / 1e6 - 10.0 / 16.0) < 0.01);
}

void insetTests() {
  // Shortened at the inner ends only: the curve's ends stay.
  const std::vector<mitcad::DashSpan> spans{{0, 7}, {13, 23}, {93, 100}};
  const auto inset = mitcad::insetDashSpans(spans, 1.0, 100.0);
  CHECK(inset.size() == 3);
  if (inset.size() == 3) {
    CHECK(nearly(inset[0].from, 0.0) && nearly(inset[0].to, 6.0));
    CHECK(nearly(inset[1].from, 14.0) && nearly(inset[1].to, 22.0));
    CHECK(nearly(inset[2].from, 94.0) && nearly(inset[2].to, 100.0));
  }
  // A dot shorter than the width keeps a twentieth of itself about its
  // middle (the quad's ends give it the width).
  const auto dot = mitcad::insetDashSpans({{40, 42}}, 2.0, 100.0);
  CHECK(dot.size() == 1 && nearly(dot[0].from, 40.95) && nearly(dot[0].to, 41.05));
  // No inset: unchanged.
  CHECK(sameSpans(mitcad::insetDashSpans(spans, 0.0, 100.0), spans));
}

void cutTests() {
  // 2 mm along X, then 8 mm along Y; the piece from 1 to 5 bends at the
  // corner.
  const std::vector<P> bent{{0, 0}, {2, 0}, {2, 8}};
  const std::vector<double> along{0, 2, 10};
  std::vector<std::vector<P>> pieces;
  mitcad::cutAlong(bent, along, {{1, 5}, {7, 10}}, mix, pieces);
  CHECK(pieces.size() == 2);
  if (pieces.size() == 2) {
    CHECK(pieces[0].size() == 3);
    if (pieces[0].size() == 3) {
      CHECK(distance(pieces[0][0], {1, 0}) < 1e-12 && distance(pieces[0][1], {2, 0}) < 1e-12 &&
            distance(pieces[0][2], {2, 3}) < 1e-12);
    }
    CHECK(pieces[1].size() == 2);
    if (pieces[1].size() == 2) {
      CHECK(distance(pieces[1][0], {2, 5}) < 1e-12 && distance(pieces[1][1], {2, 8}) < 1e-12);
    }
  }
  // Scaled to a curve's own length.
  std::vector<double> scaled{0, 1, 2};
  mitcad::scaleAlong(scaled, 4.0);
  CHECK(nearly(scaled[1], 2.0) && nearly(scaled[2], 4.0));
}

// A circle's polyline of `count` even pieces, its arc lengths scaled to
// the circle's.
void circle(double radius, int count, std::vector<P>& points, std::vector<double>& along) {
  points.clear();
  along.clear();
  for (int i = 0; i <= count; ++i) {
    const double angle = 2.0 * kPi * i / count;
    points.push_back({radius * std::cos(angle), radius * std::sin(angle)});
    along.push_back(i == 0 ? 0.0 : along.back() + distance(points[points.size() - 2], points.back()));
  }
  mitcad::scaleAlong(along, 2.0 * kPi * radius);
}

void layersAgreeTests() {
  // The view's edge of a circle (90 pieces, the view's 4 degree step) and
  // the overlay's samples of it (720 pieces): the pieces' ends at the same
  // angles, to well under a pixel of a period of 1 mm.
  std::vector<P> coarse;
  std::vector<P> fine;
  std::vector<double> coarseAlong;
  std::vector<double> fineAlong;
  circle(25.0, 90, coarse, coarseAlong);
  circle(25.0, 720, fine, fineAlong);
  const double length = 2.0 * kPi * 25.0;
  const auto spans = mitcad::sketchDashSpans(mitcad::SketchDash::DashDot, length, 1.0, true);
  std::vector<std::vector<P>> viewPieces;
  std::vector<std::vector<P>> overlayPieces;
  mitcad::cutAlong(coarse, coarseAlong, spans, mix, viewPieces);
  mitcad::cutAlong(fine, fineAlong, spans, mix, overlayPieces);
  CHECK(viewPieces.size() == overlayPieces.size() && !viewPieces.empty());
  // Along the circle (a point on a chord lies inside it, by up to the
  // coarse chord's sagitta, 0.015 mm here).
  const auto apart = [](const P& a, const P& b) {
    return std::abs(std::remainder(std::atan2(a.y, a.x) - std::atan2(b.y, b.x), 2.0 * kPi)) * 25.0;
  };
  for (std::size_t i = 0; i < std::min(viewPieces.size(), overlayPieces.size()); ++i) {
    CHECK(apart(viewPieces[i].front(), overlayPieces[i].front()) < 0.01);
    CHECK(apart(viewPieces[i].back(), overlayPieces[i].back()) < 0.01);
  }
  // A line placed anywhere: the same pieces, so a pan (which moves no
  // model point) cannot move them, and a curve drawn from its other end
  // has them too.
  const std::vector<P> line{{3, 4}, {3 + 60, 4 + 80}};
  const std::vector<P> back{line[1], line[0]};
  const std::vector<double> lineAlong{0, 100};
  const auto lineSpans = mitcad::sketchDashSpans(mitcad::SketchDash::Dashed, 100.0, 16.0, false);
  std::vector<std::vector<P>> forward;
  std::vector<std::vector<P>> backward;
  mitcad::cutAlong(line, lineAlong, lineSpans, mix, forward);
  mitcad::cutAlong(back, lineAlong, lineSpans, mix, backward);
  CHECK(forward.size() == backward.size());
  for (std::size_t i = 0; i < std::min(forward.size(), backward.size()); ++i) {
    const std::vector<P>& other = backward[backward.size() - 1 - i];
    CHECK(distance(forward[i].front(), other.back()) < 1e-9 && distance(forward[i].back(), other.front()) < 1e-9);
  }
}

} // namespace

int sketchDashesTests() {
  solidTests();
  dashedTests();
  dashDotTests();
  closedTests();
  capTests();
  insetTests();
  cutTests();
  layersAgreeTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchDashesTests);
