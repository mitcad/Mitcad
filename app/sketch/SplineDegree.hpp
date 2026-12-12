// SPDX-License-Identifier: MIT
#pragma once

// The degree Control Point Spline draws with (mitcad#4358), in sketches and
// 3D sketches alike: chosen in the tool's Degree field from 1 to 5 (3 by
// default, a cubic), and lowered to the points' count less one while fewer
// points than the degree plus one are placed, as the model needs at least
// degree + 1 control points (core/sketch/src/def.rs).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <optional>

namespace mitcad::sketch {

inline constexpr int kSplineDegreeMin = 1;
inline constexpr int kSplineDegreeMax = 5;
inline constexpr int kSplineDegreeDefault = 3;

// A typed degree when it is a whole number from 1 to 5; none otherwise
// (the field then shows its error and the last degree stays).
inline std::optional<int> splineDegreeOf(double typed) {
  const double whole = std::round(typed);
  if (!std::isfinite(typed) || std::abs(typed - whole) > 1e-9 || whole < kSplineDegreeMin ||
      whole > kSplineDegreeMax) {
    return std::nullopt;
  }
  return static_cast<int>(whole);
}

// The degree a spline of `points` control points is made with when
// `chosen` is chosen: the chosen one (kept within 1 to 5), or the points'
// count less one when there are fewer than the chosen degree plus one.
inline int madeSplineDegree(int chosen, std::size_t points) {
  const int degree = std::clamp(chosen, kSplineDegreeMin, kSplineDegreeMax);
  if (points < 2) {
    return degree;
  }
  return std::min(degree, static_cast<int>(std::min<std::size_t>(points, 64)) - 1);
}

// Whether `points` control points make a lower degree than the chosen one.
inline bool splineDegreeLowered(int chosen, std::size_t points) {
  return points >= 2 && madeSplineDegree(chosen, points) < std::clamp(chosen, kSplineDegreeMin, kSplineDegreeMax);
}

} // namespace mitcad::sketch
