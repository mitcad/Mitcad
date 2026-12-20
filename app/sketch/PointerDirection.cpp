// SPDX-License-Identifier: MIT
#include "PointerDirection.hpp"

#include <algorithm>
#include <cmath>

namespace mitcad::sketch {

namespace {

// How many pixels `p` lies off the direction `dir` from `from`; none when
// it lies within 4 px of `from` along it (or behind it, `forward`).
std::optional<double> offsetOf(const V2& from, const V2& dir, const V2& p, double pixel, bool forward) {
  const double along = dot(p - from, dir);
  if (std::abs(along) < 4.0 * pixel || (forward && along <= 0.0)) {
    return std::nullopt;
  }
  return dist(from + dir * along, p) / pixel;
}

QString axisOf(const V2& d, double pixel, double tolerancePixels) {
  if (norm(d) < 4.0 * pixel) {
    return QString();
  }
  const double tolerance = tolerancePixels * pixel;
  if (std::abs(d.y) <= tolerance && std::abs(d.y) <= std::abs(d.x)) {
    return QStringLiteral("horizontal");
  }
  if (std::abs(d.x) <= tolerance) {
    return QStringLiteral("vertical");
  }
  return QString();
}

} // namespace

std::optional<double> directionOffset(const V2& from, const V2& dir, const V2& snapped, const V2& pointer,
                                      double pixel, bool forward) {
  const auto atEnd = offsetOf(from, dir, snapped, pixel, forward);
  if (!atEnd) {
    return std::nullopt;
  }
  const auto atPointer = offsetOf(from, dir, pointer, pixel, forward);
  return atPointer ? std::min(*atEnd, *atPointer) : *atEnd;
}

V2 onDirection(const V2& from, const V2& dir, const V2& snapped) { return from + dir * dot(snapped - from, dir); }

QString axisDirection(const V2& from, const V2& snapped, const V2& pointer, double pixel,
                      double tolerancePixels) {
  const QString atPointer = axisOf(pointer - from, pixel, tolerancePixels);
  // The end level (plumb) keeps the snapped end's coordinate along the
  // axis: not when that puts it within 4 px of `from`.
  const V2 d = snapped - from;
  const double along = atPointer == QStringLiteral("horizontal") ? d.x : d.y;
  if (!atPointer.isEmpty() && std::abs(along) >= 4.0 * pixel) {
    return atPointer;
  }
  return axisOf(d, pixel, tolerancePixels);
}

} // namespace mitcad::sketch
