// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <vector>

#include <gp_Pnt.hxx>

namespace mitcad {

// The dashes of the hidden-edge styles, laid on the edges themselves
// (mitcad#2661). Before, the edges behind faces were drawn with OCCT's dash
// pattern, which its line programs take from the pixel's place in the
// window: the pattern stayed on the screen while a pan or an orbit moved
// the edges under it, so the dashes slid along the edges. Now each dash is
// a piece of the edge, measured along it from its start in the body's own
// coordinates: a pan, an orbit and a component's placement carry the
// dashes with the body, in every OpenGL profile alike (the core profile on
// macOS, the compatibility profiles on Linux and Windows).
//
// The look stays the earlier pattern's: a period of 16 device pixels, 10 of
// them drawn. The period in model units follows the zoom in steps of a
// factor of the square root of 2 and is kept while the zoom stays within
// kHiddenDashKeep of its step (log2), so that a pan or an orbit never lays
// the dashes again, and a zoom only when it has changed the dashes' size
// on the screen by about a third.
constexpr double kHiddenDashPeriodPixels = 16.0;
constexpr double kHiddenDashOn = 10.0 / 16.0;
constexpr double kHiddenDashKeep = 0.4;
// At most so many periods along a body's edges (a deep zoom into a large
// body): beyond, the period grows by steps until they fit.
constexpr std::size_t kHiddenDashesMax = 200000;

// The period in model units for a view showing `modelPerPixel` model units
// a device pixel: `current` while it is within kHiddenDashKeep (log2) of
// kHiddenDashPeriodPixels pixels, else the nearest power of the square
// root of 2 to those pixels. `current` when the scale is not usable (no
// view size yet); 0 when there is no current period either.
double hiddenDashPeriod(double modelPerPixel, double current);
// The same for a period of `periodPixels` device pixels (the sketch
// curves' patterns, view/SketchDashes.hpp, mitcad#3076).
double anchoredDashPeriod(double modelPerPixel, double periodPixels, double current);

// `period` raised by factors of the square root of 2 until `length` takes
// at most `maxDashes` periods.
double cappedDashPeriod(double period, double length, std::size_t maxDashes);

// The length of a polyline.
double polylineLength(const std::vector<gp_Pnt>& polyline);

// Appends the dashes of a polyline to `segments` as pairs of points (the
// ends of each piece): dash k covers the arc length from k * period to
// (k + on) * period, measured along the polyline from its first point and
// cut at its end; a dash across a corner of the polyline is a piece on
// each side of it. A period that is not positive gives the whole polyline.
void appendAnchoredDashes(const std::vector<gp_Pnt>& polyline, double period, double on,
                          std::vector<gp_Pnt>& segments);

} // namespace mitcad
