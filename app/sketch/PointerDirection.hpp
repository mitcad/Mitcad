// SPDX-License-Identifier: MIT
#pragma once

// The directions the sketch drawing tools infer from the pointer
// (mitcad#5638, GitHub mitcad/Mitcad#1774): horizontal, vertical,
// perpendicular, parallel and tangent for the Line tool, horizontal and
// vertical for Midpoint Line and the straight slots. A direction is
// inferred when the end lies within 6 px of it, measured at the pointer's
// own place as well as at the snapped end: grid snapping rounds the end
// to the nearest grid node, which zoomed out (a grid step of 50 mm or
// more) lies up to half a step (about 17 px) off a level the pointer
// keeps to. The end inferred is then put on the direction with its
// coordinate along it from the snapped end, so that it keeps to the grid.
// Plain plane geometry, unit tested in app/tests/pointer_direction.cpp.

#include <optional>

#include <QString>

#include "SketchGeometry.hpp"

namespace mitcad::sketch {

// How many pixels (`pixel` mm each) the end lies off the direction `dir`
// (a unit vector) from `from`: the smaller of the snapped end `snapped`
// and the pointer's own place `pointer` (the same place unless the end
// snapped to the grid). Each one counts only when it lies at least 4 px
// from `from` along `dir` (ahead of it, for a `forward` direction such as
// a tangent); nullopt when neither does, or when the snapped end lies
// within 4 px of `from` along `dir` (or behind it, for `forward`), where
// the end on the direction would have no length.
std::optional<double> directionOffset(const V2& from, const V2& dir, const V2& snapped, const V2& pointer,
                                      double pixel, bool forward);

// The snapped end `snapped` put on the direction `dir` (a unit vector)
// from `from`: its coordinate along the direction kept, so a horizontal or
// vertical end keeps to the grid the end snapped to.
V2 onDirection(const V2& from, const V2& dir, const V2& snapped);

// "horizontal" or "vertical" for a two-click tool's second click from its
// first click `from`, or empty: the pointer's own place `pointer` within
// `tolerancePixels` of level (or plumb) with `from`, else the snapped end
// `snapped` (the same place unless the end snapped to the grid). Level
// when at most as far off level as off plumb; nothing within 4 px of
// `from`. The pointer's direction counts only when the snapped end's
// coordinate along it (which the end keeps) lies 4 px or more from
// `from`'s.
QString axisDirection(const V2& from, const V2& snapped, const V2& pointer, double pixel,
                      double tolerancePixels);

} // namespace mitcad::sketch
