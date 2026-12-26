// SPDX-License-Identifier: MIT
#include "LibraryWindowSize.hpp"

#include <algorithm>

namespace mitcad {
namespace {

constexpr double kShare = 0.8;
constexpr QSize kLeast(1180, 680);
constexpr QSize kMost(1600, 1000);
constexpr int kDetails = 360;

} // namespace

QSize libraryWindowSize(const QSize& available, const QSize& frame, const QSize& kept) {
  const QSize room(std::max(1, available.width() - frame.width()), std::max(1, available.height() - frame.height()));
  if (kept.isValid() && !kept.isEmpty()) {
    return kept.boundedTo(room);
  }
  const QSize share(static_cast<int>(available.width() * kShare), static_cast<int>(available.height() * kShare));
  return share.boundedTo(kMost).expandedTo(kLeast).boundedTo(room);
}

int libraryDetailsWidth(int across, int least, int extra, int besideLeast) {
  return std::max(least, std::min(kDetails + extra, across - besideLeast));
}

} // namespace mitcad
