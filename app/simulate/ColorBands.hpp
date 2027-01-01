// SPDX-License-Identifier: MIT
// The Bands field of the Results panels (Results, External Flow Results,
// Loudspeaker Results): how many flat colors the legend and the bodies have,
// 0 for smooth ones.
#pragma once

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QString>

#include "../framework/Command.hpp"

namespace mitcad::simulate {

inline constexpr int kMostBands = 64;

// Why the typed number is none of the legend's (mitcad#8158: -1 looked as if it
// were taken and drew smooth colors); empty when it is, and while it is no
// number, which the panel says itself.
inline QString bandsProblem(const CommandState& state) {
  const double bands = state.value(QStringLiteral("bands"));
  if (!std::isfinite(bands) || (std::round(bands) >= 0.0 && std::round(bands) <= kMostBands)) {
    return QString();
  }
  return QCoreApplication::translate("SimulationResults", "Type a number of bands from 0 to %1.").arg(kMostBands);
}

// The number the picture is drawn with.
inline int bandsOf(const CommandState& state) {
  const double bands = state.value(QStringLiteral("bands"));
  return std::isfinite(bands) ? static_cast<int>(std::lround(std::clamp(bands, 0.0, static_cast<double>(kMostBands))))
                              : 0;
}

} // namespace mitcad::simulate
