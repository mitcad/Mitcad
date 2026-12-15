// SPDX-License-Identifier: MIT
#pragma once

// Where a row of constraint symbols goes in the sketch overlay (mitcad#1594).
// A row starts beside its point or curve; only a collision moves it, along
// its normal to the nearer side that is clear: clear of the dimensions'
// texts, of the symbol rows placed before it and of every curve, its own
// included, so that a symbol never covers a curve and takes the clicks
// meant for it (a parallel's second symbol beside the other line of two
// close parallel lines covered the first line's middle). The points the
// view lets the user pick are curves of a single point here (mitcad#4564: an
// Equal symbol inside a small circle lay on its centre and took the
// centre's clicks and drags). In dense sketches there may be no room near
// the anchor. The row then still clears dimension texts and every earlier
// row, and preferably the points. Such a crowded row of several symbols
// collapses into its first symbol in a frame where that fits nearby
// (mitcad#4575, compactMarkOffset).
// View pixels throughout. Plain Qt Core: the app's unit tests take this
// file alone.

#include <optional>
#include <vector>

#include <QPointF>
#include <QRectF>

namespace mitcad::sketch {

constexpr double kGlyphSize = 15.0;
// Separation along a unit row direction for axis-aligned square symbols.
double glyphRowStep(const QPointF& along);

// How far (view pixels) a symbol keeps from a curve: a click on a curve's
// line, or this near it, reaches the curve and not a symbol beside it.
constexpr double kGlyphCurveClearance = 3.0;
// How far to look for a place clear of every curve and the other rows.
constexpr double kGlyphMoveLimit = 45.0;

// A curve as the rows keep clear of it: a polyline (or a single point) and
// its bounds.
struct GlyphCurve {
  std::vector<QPointF> outline;
  QRectF bounds;
};
GlyphCurve glyphCurve(std::vector<QPointF> outline);

// Whether `rect`, with a 2 px margin, holds a point of `outline` (a single
// point, or a polyline) or crosses one of its segments.
bool rectTouches(const QRectF& rect, const std::vector<QPointF>& outline);

// The shortest distance from `rect` to `outline` (a single point, or a
// polyline): 0 where they meet, infinity for an empty outline.
double rectDistance(const QRectF& rect, const std::vector<QPointF>& outline);

// How far `row` moves along `direction` (a unit vector) until it is clear
// of `boxes` (each left behind with a pixel to spare) and keeps
// kGlyphCurveClearance from each of `curves`; none when that takes more
// than `limit`. Boxes are handled in order along the sweep and curves
// are checked one pixel at a time up to the finite limit.
std::optional<double> clearDistance(const QRectF& row, const QPointF& direction, const std::vector<QRectF>& boxes,
                                    const std::vector<GlyphCurve>& curves, double limit);

// The offset that moves a row of symbols (`row`, its bounds) along
// `normal` (a unit vector; up when null): none while it is clear; else to
// the nearer side clear of `texts`, `rows` (the rows placed before it) and
// `curves` (every curve, its own included, and every pickable point as a
// single-point curve), within kGlyphMoveLimit. When neither side is, always
// clear of the texts and rows, preferably clear of the points (within a
// move limit past the texts and rows; a row that moves farther gets its
// leader) and then of `own` (its point or curve). A move along the row can
// keep it close to its anchor when both normal directions are crowded.
QPointF glyphRowOffset(const QRectF& row, const QPointF& normal, const std::vector<QRectF>& texts,
                       const std::vector<QRectF>& rows, const std::vector<GlyphCurve>& curves,
                       const std::vector<QPointF>& own);

// glyphRowOffset's offset, and whether the row found a place clear of
// everything within kGlyphMoveLimit (`nearby`); false when it was displaced
// past the curves or points it could not clear (mitcad#4575).
struct GlyphRowPlace {
  QPointF offset;
  bool nearby = false;
};
GlyphRowPlace glyphRowPlace(const QRectF& row, const QPointF& normal, const std::vector<QRectF>& texts,
                            const std::vector<QRectF>& rows, const std::vector<GlyphCurve>& curves,
                            const std::vector<QPointF>& own);

// A crowded row's compact mark (mitcad#4575): its first symbol in a square
// frame this far (view pixels) round the symbol's box.
constexpr double kGlyphMarkFrame = 2.5;

// Where a row of symbols collapses into its compact mark (mitcad#4575): the
// offset that moves `mark` (the mark's bounds with its frame, where a lone
// symbol of the row would start) to its place, when the row (`symbols`,
// each symbol's box before the move; placed at `full` by glyphRowPlace
// with the same `texts`, `rows` and `curves`) found no place nearby and
// the mark does, clear of the texts, the rows placed before, each symbol
// where the row was displaced (they are drawn there when the row is
// revealed; a slanted row's bounds would cover more) and the curves and
// points. None to keep the row as it is: a single symbol, a row that fits
// nearby, or a mark that does not.
std::optional<QPointF> compactMarkOffset(const GlyphRowPlace& full, const std::vector<QRectF>& symbols,
                                         const QRectF& mark, const QPointF& normal,
                                         const std::vector<QRectF>& texts, const std::vector<QRectF>& rows,
                                         const std::vector<GlyphCurve>& curves, const std::vector<QPointF>& own);

} // namespace mitcad::sketch
