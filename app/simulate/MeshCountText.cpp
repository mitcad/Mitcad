// SPDX-License-Identifier: MIT
// How many elements a mesh has or will have, in words: see MeshCountText.hpp.
#include "MeshCountText.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>

namespace mitcad::simulate {

namespace {

// Qt's plural forms take an int: a larger count is cut here, and "more than"
// stays true of it.
constexpr int kMostCounted = 2000000000;

// An estimate is read by its first two digits (as aboutCount in
// MeshingText.hpp).
double twoDigits(double count) {
  if (!(count > 0.0)) {
    return 0.0;
  }
  const double step = std::pow(10.0, std::max(0.0, std::floor(std::log10(count)) - 1.0));
  return std::round(count / step) * step;
}

} // namespace

QString meshEstimateText(double elements, bool atLeast, bool firstMesh) {
  const double rounded = twoDigits(elements);
  const bool cut = rounded > static_cast<double>(kMostCounted);
  const int count = cut ? kMostCounted : static_cast<int>(rounded);
  if (atLeast || cut) {
    return firstMesh
               ? QCoreApplication::translate("SimulationMesh", "More than %Ln element(s) in the first mesh", nullptr,
                                             count)
               : QCoreApplication::translate("SimulationMesh", "More than %Ln element(s)", nullptr, count);
  }
  return firstMesh
             ? QCoreApplication::translate("SimulationMesh", "About %Ln element(s) in the first mesh", nullptr, count)
             : QCoreApplication::translate("SimulationMesh", "About %Ln element(s)", nullptr, count);
}

QString meshedText(const QString& study, qint64 elements) {
  const int count = static_cast<int>(std::clamp<qint64>(elements, 0, kMostCounted));
  //: %1 the study, %Ln the elements of its mesh.
  return QCoreApplication::translate("SimulationMesh", "%1 is meshed: %Ln element(s). Solve uses this mesh.", nullptr,
                                     count)
      .arg(study);
}

} // namespace mitcad::simulate
