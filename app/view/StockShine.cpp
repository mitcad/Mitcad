// SPDX-License-Identifier: MIT
#include "StockShine.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>

namespace mitcad {
namespace {

using Vec = std::array<double, 3>;

double smooth(double from, double to, double at) {
  const double t = std::clamp((at - from) / (to - from), 0.0, 1.0);
  return t * t * (3.0 - 2.0 * t);
}

double between(double at, double from, double to, double soft) {
  return smooth(from - soft, from + soft, at) * (1.0 - smooth(to - soft, to + soft, at));
}

// The studio's light from the direction `r`: a dark floor, a light
// ceiling, a large soft box overhead and a strip at either side. As the
// screen shows it, 1 white.
Vec studio(const Vec& r) {
  constexpr double kSoft = 0.16;
  const double up = smooth(-0.76, 0.81, r[1]);
  Vec light{0.30 + 0.38 * up, 0.31 + 0.40 * up, 0.335 + 0.415 * up};
  const double box = between(r[0], -0.50, 0.40, kSoft) * between(r[1], 0.30, 0.86, kSoft);
  const double left = between(r[0], -0.98, -0.70, kSoft) * between(r[1], -0.60, 0.80, kSoft);
  const double right = between(r[0], 0.72, 0.96, kSoft) * between(r[1], -0.35, 0.70, kSoft);
  for (std::size_t k = 0; k < 3; ++k) {
    light[k] += 0.62 * box + (0.42 + 0.03 * static_cast<double>(k)) * left + 0.30 * right;
  }
  return light;
}

} // namespace

std::vector<std::uint8_t> stockShine(int size) {
  std::vector<std::uint8_t> out(static_cast<std::size_t>(size) * static_cast<std::size_t>(size) * 4);
  const auto byte = [](double shown) {
    return static_cast<std::uint8_t>(std::lround(std::clamp(shown / kStockShineTop, 0.0, 1.0) * 255.0));
  };
  for (int j = 0; j < size; ++j) {
    for (int i = 0; i < size; ++i) {
      double x = ((i + 0.5) / size - 0.5) / kStockShineDisc;
      double y = ((j + 0.5) / size - 0.5) / kStockShineDisc;
      constexpr double kRim = 0.995;
      const double r = std::hypot(x, y);
      if (r > kRim) {
        x *= kRim / r;
        y *= kRim / r;
      }
      const double z = std::sqrt(1.0 - x * x - y * y);
      // Mirrored in the normal, from the eye straight on.
      const Vec light = studio({2.0 * z * x, 2.0 * z * y, 2.0 * z * z - 1.0});
      const double rim = 0.35 * std::pow(1.0 - z, 5.0);
      std::uint8_t* to = &out[(static_cast<std::size_t>(j) * static_cast<std::size_t>(size) + static_cast<std::size_t>(i)) * 4];
      for (std::size_t k = 0; k < 3; ++k) {
        const double metal = light[k] * (1.0 + rim);
        // Bright metal nears a light grey instead of clipping to a white
        // patch that would hide the tool's marks.
        constexpr double kKnee = 0.66;
        constexpr double kRoom = 0.24;
        to[k] = byte(metal <= kKnee ? metal : kKnee + kRoom * (1.0 - std::exp((kKnee - metal) / kRoom)));
      }
      to[3] = byte(0.46 + 0.36 * z + 0.20 * std::clamp(0.8 * y + 0.4 * z - 0.2 * x, 0.0, 1.0));
    }
  }
  return out;
}

} // namespace mitcad
