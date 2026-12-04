// SPDX-License-Identifier: MIT
#include "view/AnchoredDashes.hpp"

#include <algorithm>
#include <cmath>

namespace mitcad {

namespace {

gp_Pnt along(const gp_Pnt& a, const gp_Pnt& b, double t) {
  return gp_Pnt(a.XYZ() + (b.XYZ() - a.XYZ()) * t);
}

} // namespace

double hiddenDashPeriodPixels(HiddenEdgeStyle style) {
  switch (style) {
  case HiddenEdgeStyle::WideDashes:
    return kHiddenDashPeriodPixels * kHiddenDashWideFactor;
  case HiddenEdgeStyle::NormalDashes:
    return kHiddenDashPeriodPixels;
  case HiddenEdgeStyle::CloseDashes:
    return kHiddenDashPeriodPixels * kHiddenDashCloseFactor;
  case HiddenEdgeStyle::SolidLine:
    break;
  }
  return 0.0;
}

double hiddenDashPeriod(double modelPerPixel, double current) {
  return anchoredDashPeriod(modelPerPixel, kHiddenDashPeriodPixels, current);
}

double hiddenDashPeriod(double modelPerPixel, double current, HiddenEdgeStyle style) {
  const double pixels = hiddenDashPeriodPixels(style);
  if (!(pixels > 0.0)) {
    return 0.0; // Solid Line: the edges drawn whole
  }
  return anchoredDashPeriod(modelPerPixel, pixels, current, kHiddenDashPeriodPixels);
}

double anchoredDashPeriod(double modelPerPixel, double periodPixels, double current) {
  return anchoredDashPeriod(modelPerPixel, periodPixels, current, periodPixels);
}

double anchoredDashPeriod(double modelPerPixel, double periodPixels, double current, double stepPixels) {
  if (!(modelPerPixel > 0.0) || !std::isfinite(modelPerPixel) || !(periodPixels > 0.0) ||
      !std::isfinite(periodPixels) || !(stepPixels > 0.0) || !std::isfinite(stepPixels)) {
    return current;
  }
  const double ideal = periodPixels * modelPerPixel;
  if (current > 0.0 && std::abs(std::log2(ideal / current)) <= kHiddenDashKeep) {
    return current;
  }
  // The nearest step of the step period, a power of the square root of 2,
  // scaled to this period.
  const double step = std::exp2(std::round(2.0 * std::log2(stepPixels * modelPerPixel)) / 2.0);
  return stepPixels == periodPixels ? step : step * (periodPixels / stepPixels);
}

double cappedDashPeriod(double period, double length, std::size_t maxDashes) {
  if (!(period > 0.0) || !(length > 0.0) || maxDashes == 0 || !std::isfinite(length)) {
    return period;
  }
  const double most = static_cast<double>(maxDashes);
  double capped = period;
  // At most a few hundred steps: each is a factor of 1.41.
  for (int step = 0; step < 400 && length / capped > most; ++step) {
    capped *= std::sqrt(2.0);
  }
  return capped;
}

double polylineLength(const std::vector<gp_Pnt>& polyline) {
  double length = 0.0;
  for (std::size_t i = 1; i < polyline.size(); ++i) {
    length += polyline[i - 1].Distance(polyline[i]);
  }
  return length;
}

void appendAnchoredDashes(const std::vector<gp_Pnt>& polyline, double period, double on,
                          std::vector<gp_Pnt>& segments) {
  if (polyline.size() < 2) {
    return;
  }
  if (!(period > 0.0) || !std::isfinite(period)) {
    for (std::size_t i = 1; i < polyline.size(); ++i) {
      segments.push_back(polyline[i - 1]);
      segments.push_back(polyline[i]);
    }
    return;
  }
  const double dash = std::min(std::max(on, 0.0), 1.0) * period;
  if (!(dash > 0.0)) {
    return;
  }
  double start = 0.0; // the arc length at the piece's first point
  for (std::size_t i = 1; i < polyline.size(); ++i) {
    const gp_Pnt& a = polyline[i - 1];
    const gp_Pnt& b = polyline[i];
    const double length = a.Distance(b);
    if (!(length > 0.0)) {
      continue;
    }
    const double end = start + length;
    // The periods that reach into [start, end].
    for (double k = std::floor(start / period); k * period < end; k += 1.0) {
      const double from = std::max(k * period, start);
      const double to = std::min(k * period + dash, end);
      if (to > from) {
        segments.push_back(along(a, b, (from - start) / length));
        segments.push_back(along(a, b, (to - start) / length));
      }
    }
    start = end;
  }
}

} // namespace mitcad
