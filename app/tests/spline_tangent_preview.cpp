// SPDX-License-Identifier: MIT
// The Fit Point Spline tool's preview with fit points of their own tangent
// (mitcad#2627): through every point, the own tangent kept at its point,
// and without tangents the curves the model makes (a closed one the same
// as the closed preview's).
#include "UnitTests.hpp"
#include "sketch/SketchGeometry.hpp"

#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "spline_tangent_preview.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::V2;

bool near(const V2& a, const V2& b, double tolerance = 1e-9) {
  return mitcad::sketch::dist(a, b) <= tolerance;
}

const std::vector<V2> kPoints{{0.0, 0.0}, {10.0, 10.0}, {20.0, 0.0}, {30.0, 10.0}};
constexpr int kSamples = 16;

void throughThePoints() {
  const std::vector<std::optional<V2>> tangents{V2{1.0, 0.0}, std::nullopt, V2{0.0, -2.0}, std::nullopt};
  const std::vector<V2> curve = mitcad::sketch::tangentFitSplinePreview(kPoints, tangents, false, kSamples);
  CHECK(curve.size() == 3 * kSamples + 1);
  for (std::size_t i = 0; i < kPoints.size(); ++i) {
    CHECK(near(curve[i * kSamples], kPoints[i]));
  }
  // Leaving the third point downwards, its own tangent's way.
  const V2 leaving = curve[2 * kSamples + 1] - curve[2 * kSamples];
  CHECK(std::abs(leaving.x) < 0.2 * std::abs(leaving.y) && leaving.y < 0.0);
  // Leaving the first point along +x.
  const V2 first = curve[1] - curve[0];
  CHECK(std::abs(first.y) < 0.2 * first.x);
}

void closedAsTheModelMakesIt() {
  const std::vector<V2> square{{0.0, 0.0}, {20.0, 0.0}, {20.0, 15.0}, {0.0, 15.0}};
  const std::vector<V2> plain = mitcad::sketch::closedFitSplinePreview(square, kSamples);
  const std::vector<V2> none =
      mitcad::sketch::tangentFitSplinePreview(square, std::vector<std::optional<V2>>(4), true, kSamples);
  CHECK(plain.size() == none.size());
  for (std::size_t i = 0; i < plain.size() && i < none.size(); ++i) {
    CHECK(near(plain[i], none[i], 1e-7));
  }
  // With a tangent at its first point it still closes there.
  std::vector<std::optional<V2>> own(4);
  own[0] = V2{1.0, -1.0};
  const std::vector<V2> shaped = mitcad::sketch::tangentFitSplinePreview(square, own, true, kSamples);
  CHECK(near(shaped.front(), square[0]) && near(shaped.back(), square[0]));
  for (std::size_t i = 0; i < square.size(); ++i) {
    CHECK(near(shaped[i * kSamples], square[i]));
  }
}

} // namespace

int splineTangentPreviewTests() {
  throughThePoints();
  closedAsTheModelMakesIt();
  return failures;
}
MITCAD_UNIT_TEST(splineTangentPreviewTests);
