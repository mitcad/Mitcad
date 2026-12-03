// SPDX-License-Identifier: MIT
#include "view/SketchDashes.hpp"

#include <algorithm>
#include <cmath>

namespace mitcad {

namespace {

// `period` raised by factors of the square root of 2 until `length` takes
// at most kSketchDashesMax periods (as AnchoredDashes' cappedDashPeriod,
// here without OCCT, so that the overlay's unit tests take this file
// alone).
double cappedPeriod(double period, double length) {
  const double most = static_cast<double>(kSketchDashesMax);
  double capped = period;
  for (int step = 0; step < 400 && length / capped > most; ++step) {
    capped *= std::sqrt(2.0);
  }
  return capped;
}

// The drawn parts of one period about its long dash's centre, in periods.
struct PatternPart {
  double from;
  double to;
};

std::vector<PatternPart> patternParts(SketchDash dash) {
  switch (dash) {
  case SketchDash::Dashed:
    return {{-5.0 / 16.0, 5.0 / 16.0}};
  case SketchDash::DashDot:
    return {{-4.0 / 16.0, 4.0 / 16.0}, {7.0 / 16.0, 9.0 / 16.0}};
  case SketchDash::Solid:
    break;
  }
  return {};
}

} // namespace

std::vector<DashSpan> sketchDashSpans(SketchDash dash, double length, double period, bool closed) {
  std::vector<DashSpan> spans;
  if (!(length > 0.0) || !std::isfinite(length)) {
    return spans;
  }
  const std::vector<PatternPart> parts = patternParts(dash);
  if (parts.empty() || !(period > 0.0) || !std::isfinite(period)) {
    spans.push_back({0.0, length});
    return spans;
  }
  double step = cappedPeriod(period, length);
  // A long dash centred on the middle of an open curve; a closed one
  // takes a whole number of periods with one centred on its seam.
  double centre = length / 2.0;
  if (closed) {
    step = length / std::max(1.0, std::round(length / step));
    centre = 0.0;
  }
  // The periods that reach into [0, length].
  const double first = std::floor((0.0 - centre) / step) - 1.0;
  const double last = std::ceil((length - centre) / step) + 1.0;
  for (double k = first; k <= last; k += 1.0) {
    const double middle = centre + k * step;
    for (const PatternPart& part : parts) {
      const double from = std::max(middle + part.from * step, 0.0);
      const double to = std::min(middle + part.to * step, length);
      if (to > from) {
        spans.push_back({from, to});
      }
    }
  }
  return spans;
}

std::vector<DashSpan> insetDashSpans(const std::vector<DashSpan>& spans, double inset, double length) {
  if (!(inset > 0.0) || !std::isfinite(inset)) {
    return spans;
  }
  std::vector<DashSpan> shortened;
  shortened.reserve(spans.size());
  for (const DashSpan& span : spans) {
    const double from = span.from > 0.0 ? span.from + inset : span.from;
    const double to = span.to < length ? span.to - inset : span.to;
    const double keep = (span.to - span.from) / 20.0;
    if (to - from >= keep) {
      shortened.push_back({from, to});
    } else {
      const double middle = (span.from + span.to) / 2.0;
      shortened.push_back({middle - keep / 2.0, middle + keep / 2.0});
    }
  }
  return shortened;
}

void scaleAlong(std::vector<double>& along, double length) {
  if (along.empty() || !(along.back() > 0.0) || !(length > 0.0) || !std::isfinite(length)) {
    return;
  }
  const double factor = length / along.back();
  for (double& s : along) {
    s *= factor;
  }
  along.back() = length;
}

} // namespace mitcad
