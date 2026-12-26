// SPDX-License-Identifier: MIT
// The pixels a UI test step reads for a line at one of its points
// (expect-view-line-solid and expect-view-line-color, TestDriver.hpp).
#pragma once

#include <array>
#include <cmath>

#include <QPoint>
#include <QPointF>

namespace mitcad {

// The pixel the point `at` lies in, then the ones one step of `across` (a
// unit vector across the line) before and after it, in device pixels. The
// coordinates are first rounded to 1/1024 pixel, so that the steps are
// exact: a point a rounding error short of a pixel's border lies in the
// pixel before the border, but one added to it rounds up to the pixel after
// the next, and the pixel at the border, where the line is, was left out.
inline std::array<QPoint, 3> pixelsAcrossLine(const QPointF& at, const QPointF& across) {
  const auto snapped = [](double value) { return std::round(value * 1024.0) / 1024.0; };
  const QPointF point(snapped(at.x()), snapped(at.y()));
  const QPointF step(snapped(across.x()), snapped(across.y()));
  const auto pixelAt = [](const QPointF& place) {
    return QPoint(static_cast<int>(std::floor(place.x())), static_cast<int>(std::floor(place.y())));
  };
  return {pixelAt(point), pixelAt(point - step), pixelAt(point + step)};
}

} // namespace mitcad
