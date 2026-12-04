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

// Preferences › Display › Hidden edge style (mitcad#3313,
// view/HiddenEdgeStylePreference.hpp): how the hidden-edge styles draw the
// edges behind faces. Wide Dashes and Close Dashes lengthen and shorten
// both the dash and the gap of Normal Dashes by 15 %; Solid Line draws them
// continuous, in a colour of their own.
enum class HiddenEdgeStyle { WideDashes, NormalDashes, CloseDashes, SolidLine };
constexpr double kHiddenDashWideFactor = 1.15;
constexpr double kHiddenDashCloseFactor = 0.85;

// The style's period in device pixels: kHiddenDashPeriodPixels times its
// factor (18.4, 16 and 13.6); 0 for Solid Line.
double hiddenDashPeriodPixels(HiddenEdgeStyle style);

// The period in model units for a view showing `modelPerPixel` model units
// a device pixel: `current` while it is within kHiddenDashKeep (log2) of
// kHiddenDashPeriodPixels pixels, else the nearest power of the square
// root of 2 to those pixels. `current` when the scale is not usable (no
// view size yet); 0 when there is no current period either.
double hiddenDashPeriod(double modelPerPixel, double current);
// The same for a hidden edge style: the step of Normal Dashes' period
// times the style's factor, so that at the same zoom (and a period laid
// anew, `current` 0) Wide Dashes are 15 % longer and Close Dashes 15 %
// shorter than Normal Dashes, which the step's rounding to powers of the
// square root of 2 would otherwise swallow. Always 0 (no dashes) for Solid
// Line.
double hiddenDashPeriod(double modelPerPixel, double current, HiddenEdgeStyle style);
// The same for a period of `periodPixels` device pixels (the sketch
// curves' patterns, view/SketchDashes.hpp, mitcad#3076).
double anchoredDashPeriod(double modelPerPixel, double periodPixels, double current);
// A period of `periodPixels` device pixels laid on the steps of one of
// `stepPixels`: the nearest power of the square root of 2 to `stepPixels`
// pixels, times periodPixels / stepPixels; `current` kept while the zoom
// stays within kHiddenDashKeep (log2) of it, as above.
double anchoredDashPeriod(double modelPerPixel, double periodPixels, double current, double stepPixels);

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
