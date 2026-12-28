// SPDX-License-Identifier: MIT
#include "DimensionLabelLook.hpp"

#include "../framework/Theme.hpp"

namespace mitcad::sketch {
namespace {

// `share` (0 to 1) of `over` on `under`, opaque.
QColor mixed(const QColor& under, const QColor& over, double share) {
  const auto channel = [share](int from, int to) { return qRound(from + (to - from) * share); };
  return QColor(channel(under.red(), over.red()), channel(under.green(), over.green()),
                channel(under.blue(), over.blue()));
}

// `color` made lighter just far enough to read on the dark `box`: its hue
// tells a mark (the selection, the hover) from the others.
QColor readableOn(const QColor& color, const QColor& box) {
  constexpr int kSteps = 20;
  const QColor white(Qt::white);
  for (int step = 0; step < kSteps; ++step) {
    const QColor lighter = mixed(color, white, static_cast<double>(step) / kSteps);
    if (contrastRatio(lighter, box) >= kDimensionTextContrast) {
      return lighter;
    }
  }
  return white;
}

DimensionLabelLook lightLook(const QColor& color, const DimensionLabelState& state) {
  QColor box = viewColor(ColorRole::SketchInactiveFill, false);
  if (!state.inactive) {
    box = viewColor(ColorRole::Surface, false);
    box.setAlpha(235);
  }
  return {color, box, color.lighter(state.driven ? 130 : 160)};
}

} // namespace

DimensionLabelLook dimensionLabelLook(const QColor& color, const DimensionLabelState& state, bool dark) {
  if (!dark) {
    return lightLook(color, state);
  }
  // An inactive one on a dark pink, as it is on a light pink in its light
  // look; one that blocks an edit on the error's fill, as a field whose
  // value is not valid.
  constexpr double kInactiveTint = 0.2;
  constexpr double kFrameShare = 0.5;
  const QColor surface = viewColor(ColorRole::Surface, true);
  const QColor inactive = viewColor(ColorRole::SketchInactive, true);
  if (state.conflicting && !state.marked) {
    return {themeColor(ColorRole::ErrorText, true), themeColor(ColorRole::ErrorFill, true),
            themeColor(ColorRole::ErrorBorder, true)};
  }
  const QColor box = state.inactive ? mixed(surface, inactive, kInactiveTint) : surface;
  const QColor text = state.marked     ? readableOn(color, box)
                      : state.inactive ? inactive
                      : state.driven   ? viewColor(ColorRole::SketchDriven, true)
                                       : viewColor(ColorRole::Text, true);
  return {text, box, mixed(box, text, kFrameShare)};
}

} // namespace mitcad::sketch
