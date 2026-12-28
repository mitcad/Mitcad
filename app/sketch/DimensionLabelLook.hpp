// SPDX-License-Identifier: MIT
#pragma once

// How a sketch dimension's value is drawn over the view (mitcad#6956): its
// text, its box and the box's frame. Light by default, as it always was:
// the dimension's colour in a nearly opaque light box, an inactive one's on
// pink (mitcad#721). Dark (`dark` true) only while Preferences › Sketch ›
// "Dark value fields on a dark view" is on and the view's background is
// dark, as the value fields are (SketchFieldStyle.hpp): the `Surface` and
// `Text` roles in their dark values, opaque. Every state keeps a look of its
// own there, its text at least kDimensionTextContrast against its box.
// Plain Qt Gui: the app's unit tests take this file alone with Theme.cpp.

#include <QColor>

namespace mitcad::sketch {

// The least contrast of a dark label's text against its box.
inline constexpr double kDimensionTextContrast = 4.5;

struct DimensionLabelState {
  bool driven = false;
  bool inactive = false;
  // Blocks a refused edit (mitcad#1566).
  bool conflicting = false;
  // Selected, hovered or previewed: drawn in that mark's own colour, over
  // whatever else the dimension is.
  bool marked = false;
};

struct DimensionLabelLook {
  QColor text;
  QColor box;
  QColor frame;
};

// `color`: the value's colour on its light box (the dimension's, its
// state's or its mark's). A dark label takes it for a mark alone, lighter
// where it does not read on the dark box.
DimensionLabelLook dimensionLabelLook(const QColor& color, const DimensionLabelState& state, bool dark);

} // namespace mitcad::sketch
