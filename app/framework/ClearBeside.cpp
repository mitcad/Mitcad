// SPDX-License-Identifier: MIT
#include "ClearBeside.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

namespace mitcad {
namespace {

// Past what it stands beside, so that rounding leaves no overlap.
constexpr double kGap = 0.5;

} // namespace

std::optional<QRectF> clearBeside(const QRectF& box, const std::vector<QRectF>& taken, const QRectF& area) {
  std::optional<QRectF> best;
  for (const bool right : {true, false}) {
    QRectF moved = box;
    // Each step goes past one of them for good.
    for (std::size_t step = 0; step <= taken.size(); ++step) {
      const auto met = std::find_if(taken.begin(), taken.end(),
                                    [&moved](const QRectF& other) { return other.intersects(moved); });
      if (met == taken.end()) {
        const bool inside = moved.left() >= area.left() && moved.right() <= area.right();
        if (inside && (!best || std::abs(moved.left() - box.left()) < std::abs(best->left() - box.left()))) {
          best = moved;
        }
        break;
      }
      moved.translate(right ? met->right() - moved.left() + kGap : met->left() - moved.right() - kGap, 0.0);
    }
  }
  return best;
}

} // namespace mitcad
