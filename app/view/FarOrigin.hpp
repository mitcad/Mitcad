// SPDX-License-Identifier: MIT
#pragma once

// The place something far from the design's origin is drawn and rendered
// about (mitcad#7093, mitcad#7853): the graphics card and the renderer take
// single precision places, whose steps are 2 m at 26 000 km. In double
// precision everything is moved by that place first
// (OcctViewer::followViewGroup, render::originOf, render::meshOf).

#include <gp_XYZ.hxx>

namespace mitcad {

// What is farther than this from the design's origin has a place of its own
// (mm): single precision steps are 0.06 mm there.
inline constexpr double kFarOrigin = 1.0e6;

// The corners of a box that is not void.
struct BoxCorners {
  gp_XYZ low;
  gp_XYZ high;
};

// The box's middle where that is more than kFarOrigin from the design's
// origin, else the design's origin.
inline gp_XYZ farOrigin(const BoxCorners& box) {
  const gp_XYZ middle = (box.low + box.high) * 0.5;
  return middle.Modulus() > kFarOrigin ? middle : gp_XYZ(0.0, 0.0, 0.0);
}

} // namespace mitcad
