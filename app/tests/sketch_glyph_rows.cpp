// SPDX-License-Identifier: MIT
// Where a row of constraint symbols goes in the sketch overlay
// (mitcad#1594): clear of the curves, so that a symbol never covers a curve
// and takes its clicks. Two close parallel lines (a parallel's second
// symbol beside the lower line covered the upper one), a line through a
// row, a dimension's text over it, and no side clear near it. Crowded
// and diagonal rows must keep their individual symbols separate
// (mitcad#2775).
#include "UnitTests.hpp"
#include "sketch/GlyphRows.hpp"

#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

#include <QPointF>
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_glyph_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// The overlay's symbol size (view pixels).
constexpr double kSize = 15.0;
// A symbol's row is drawn this far beside its curve's middle.
constexpr double kBeside = 14.0;

QRectF symbolAt(const QPointF& center) {
  return QRectF(center.x() - kSize / 2, center.y() - kSize / 2, kSize, kSize);
}

QRectF pickBounds(const QRectF& symbol) { return symbol.adjusted(-1.0, -1.0, 1.0, 1.0); }

std::vector<QPointF> line(const QPointF& a, const QPointF& b) { return {a, b}; }

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }

// A level line through y, 200 px long, centred on x = 0.
std::vector<QPointF> level(double y) { return line(QPointF(-100.0, y), QPointF(100.0, y)); }

void distanceTests() {
  const QRectF rect(0.0, 0.0, 10.0, 10.0);
  CHECK(same(rectDistance(rect, {QPointF(13.0, 14.0)}), 5.0));
  CHECK(same(rectDistance(rect, {QPointF(5.0, 5.0)}), 0.0));
  // A segment across the rect, and one beside it.
  CHECK(same(rectDistance(rect, line(QPointF(-5.0, 5.0), QPointF(15.0, 5.0))), 0.0));
  CHECK(same(rectDistance(rect, line(QPointF(-5.0, -3.0), QPointF(15.0, -3.0))), 3.0));
  // A slanted one nearest to a corner.
  CHECK(same(rectDistance(rect, line(QPointF(22.0, 0.0), QPointF(0.0, 22.0))), std::sqrt(2.0)));
  CHECK(std::isinf(rectDistance(rect, {})));
  CHECK(rectTouches(rect, {QPointF(11.0, 5.0)}));
  CHECK(!rectTouches(rect, {QPointF(13.0, 5.0)}));
}

// Two parallel lines 12 px apart: the lower line's symbol, 14 px above its
// middle, covered the upper line's middle and took its clicks.
void parallelTests() {
  const std::vector<QPointF> lower = level(0.0);
  const std::vector<QPointF> upper = level(-12.0);
  const std::vector<GlyphCurve> curves{glyphCurve(lower), glyphCurve(upper)};
  const QRectF row = symbolAt(QPointF(0.0, -kBeside));
  CHECK(rectDistance(row, upper) <= kGlyphCurveClearance); // the case reported
  // Alone: up, just past the upper line.
  const QPointF up = glyphRowOffset(row, QPointF(0.0, -1.0), {}, {}, curves, lower);
  CHECK(same(up.x(), 0.0));
  CHECK(up.y() < 0.0);
  CHECK(rectDistance(row.translated(up), upper) > kGlyphCurveClearance);
  CHECK(rectDistance(row.translated(up), lower) > kGlyphCurveClearance);
  CHECK(up.y() > -kSize); // no farther than it must
  // With the upper line's own symbol 14 px above it (placed before): below
  // the lower line, the nearer side clear of both lines and that symbol.
  const QRectF upperRow = symbolAt(QPointF(0.0, -12.0 - kBeside));
  const QPointF down = glyphRowOffset(row, QPointF(0.0, -1.0), {}, {upperRow}, curves, lower);
  CHECK(same(down.x(), 0.0));
  CHECK(down.y() > 0.0);
  const QRectF below = row.translated(down);
  CHECK(rectDistance(below, upper) > kGlyphCurveClearance);
  CHECK(rectDistance(below, lower) > kGlyphCurveClearance);
  CHECK(!below.intersects(upperRow));
  CHECK(!rectTouches(below, lower));
  // The upper line farther away: nothing moves.
  const std::vector<GlyphCurve> apart{glyphCurve(lower), glyphCurve(level(-30.0))};
  const QPointF stays = glyphRowOffset(row, QPointF(0.0, -1.0), {}, {}, apart, lower);
  CHECK(same(stays.x(), 0.0) && same(stays.y(), 0.0));
}

// A line from the row's own line's middle upwards, through the row: never
// clear above within the limit, so below the own line.
void throughTests() {
  const std::vector<QPointF> own = level(0.0);
  const std::vector<QPointF> rising = line(QPointF(0.0, 0.0), QPointF(0.0, -200.0));
  const std::vector<GlyphCurve> curves{glyphCurve(own), glyphCurve(rising)};
  const QRectF row = symbolAt(QPointF(0.0, -kBeside));
  CHECK(!clearDistance(row, QPointF(0.0, -1.0), {}, curves, kGlyphMoveLimit).has_value());
  const QPointF offset = glyphRowOffset(row, QPointF(0.0, -1.0), {}, {}, curves, own);
  CHECK(same(offset.x(), 0.0));
  CHECK(offset.y() > 0.0);
  CHECK(rectDistance(row.translated(offset), own) > kGlyphCurveClearance);
  CHECK(rectDistance(row.translated(offset), rising) > kGlyphCurveClearance);
}

// A dimension's text over the row: up past the text (the move down would
// put it over its own line, and further down is farther), as before.
void textTests() {
  const std::vector<QPointF> own = level(0.0);
  const std::vector<GlyphCurve> curves{glyphCurve(own)};
  const QRectF row = symbolAt(QPointF(0.0, -kBeside));
  const QRectF text(-20.0, -25.0, 40.0, 15.0);
  const QPointF offset = glyphRowOffset(row, QPointF(0.0, -1.0), {text}, {}, curves, own);
  // The text's top (-25) less the row's bottom (-6.5), and a pixel to spare.
  CHECK(same(offset.x(), 0.0));
  CHECK(same(offset.y(), -19.5));
  // Clear of everything at once: no move.
  const QPointF none = glyphRowOffset(row, QPointF(0.0, -1.0), {QRectF(50.0, -25.0, 40.0, 15.0)}, {}, curves, own);
  CHECK(same(none.x(), 0.0) && same(none.y(), 0.0));
}

// No side clear within the limit (a line across both sides): only the texts
// move it, to the side not over its own line.
void blockedTests() {
  const std::vector<QPointF> own = level(0.0);
  const std::vector<GlyphCurve> curves{glyphCurve(own), glyphCurve(line(QPointF(0.0, 200.0), QPointF(0.0, -200.0)))};
  const QRectF row = symbolAt(QPointF(0.0, -kBeside));
  const QPointF stays = glyphRowOffset(row, QPointF(0.0, -1.0), {}, {}, curves, own);
  CHECK(same(stays.x(), 0.0) && same(stays.y(), 0.0));
  const QRectF text(-20.0, -25.0, 40.0, 15.0);
  const QPointF moved = glyphRowOffset(row, QPointF(0.0, -1.0), {text}, {}, curves, own);
  CHECK(same(moved.x(), 0.0));
  CHECK(same(moved.y(), -19.5));
  // A null normal is up.
  const QPointF up = glyphRowOffset(row, QPointF(), {text}, {}, curves, own);
  CHECK(same(up.y(), -19.5));
}

void crowdedRowsTest() {
  const QPointF normal(0.0, -1.0);
  const QRectF row = symbolAt(QPointF(12.0, -12.0));
  const std::vector<QRectF> texts{QRectF(-6.0, -85.0, 36.0, 18.0)};
  std::vector<QRectF> placed;
  for (double y : {-60.0, -44.0, -28.0, -12.0, 4.0, 20.0, 36.0}) {
    placed.push_back(symbolAt(QPointF(12.0, y)));
  }
  CHECK(!clearDistance(row, normal, placed, {}, kGlyphMoveLimit).has_value());
  CHECK(!clearDistance(row, -normal, placed, {}, kGlyphMoveLimit).has_value());

  const std::vector<QPointF> own{QPointF(0.0, 0.0)};
  for (int i = 0; i < 3; ++i) {
    const QRectF at = row.translated(glyphRowOffset(row, normal, texts, placed, {}, own));
    CHECK(!at.intersects(texts.front()));
    for (const QRectF& previous : placed) {
      CHECK(!pickBounds(at).intersects(pickBounds(previous)));
    }
    CHECK(!rectTouches(at, own));
    placed.push_back(at);
  }
}

// A circle of `radius` about the origin as the overlay samples it.
std::vector<QPointF> circle(double radius) {
  std::vector<QPointF> outline;
  constexpr int kSamples = 64;
  for (int i = 0; i <= kSamples; ++i) {
    const double t = 2.0 * 3.14159265358979323846 * i / kSamples;
    outline.emplace_back(radius * std::cos(t), radius * std::sin(t));
  }
  return outline;
}

// mitcad#4564: a small circle's row with its outside crowded by a
// dimension's text moved into the circle, where it lay on the centre point
// and took the clicks and drags meant for it. With the centre among the
// obstacles the row keeps clear of it.
void centrePointTest() {
  const std::vector<QPointF> small = circle(20.0);
  const std::vector<QPointF> centre{QPointF(0.0, 0.0)};
  // The row 14 px above the circle's top, under a text too tall to pass
  // within the move limit.
  const QRectF row = symbolAt(QPointF(0.0, -20.0 - kBeside));
  const QRectF text(-60.0, -80.0, 120.0, 54.0);
  const QPointF up(0.0, -1.0);
  // Without the point: into the circle, over its centre (the case reported).
  const QPointF before = glyphRowOffset(row, up, {text}, {}, {glyphCurve(small)}, small);
  CHECK(rectDistance(row.translated(before), centre) <= kGlyphCurveClearance);
  // With it: never within the clearance of the centre, nor over the text
  // or the circle; moved past the text, so it gets its leader.
  const std::vector<GlyphCurve> curves{glyphCurve(small), glyphCurve(centre)};
  const QPointF offset = glyphRowOffset(row, up, {text}, {}, curves, small);
  const QRectF at = row.translated(offset);
  CHECK(rectDistance(at, centre) > kGlyphCurveClearance);
  CHECK(rectDistance(at, small) > kGlyphCurveClearance);
  CHECK(!at.intersects(text));
  CHECK(std::hypot(offset.x(), offset.y()) > kGlyphMoveLimit);
  // A larger circle has room inside clear of both: within the limit.
  const std::vector<QPointF> large = circle(30.0);
  const QRectF largeRow = symbolAt(QPointF(0.0, -30.0 - kBeside));
  const QRectF largeText(-60.0, -90.0, 120.0, 54.0);
  const QPointF inside =
      glyphRowOffset(largeRow, up, {largeText}, {}, {glyphCurve(large), glyphCurve(centre)}, large);
  const QRectF in = largeRow.translated(inside);
  CHECK(std::hypot(inside.x(), inside.y()) <= kGlyphMoveLimit);
  CHECK(rectDistance(in, centre) > kGlyphCurveClearance);
  CHECK(rectDistance(in, large) > kGlyphCurveClearance);
  CHECK(!in.intersects(largeText));
  // A point's own row starts 12 px off it and stays: clear of its point.
  const QRectF pointRow = symbolAt(QPointF(12.0, -12.0));
  const QPointF stays = glyphRowOffset(pointRow, up, {}, {}, {glyphCurve(centre)}, centre);
  CHECK(same(stays.x(), 0.0) && same(stays.y(), 0.0));
}

// mitcad#4575: a small circle's row of three symbols between two close
// lines that run past it on both sides finds no place nearby, so it
// collapses into its first symbol in a frame, which fits between the
// lines, clear of the circle, its centre and the row's displaced place.
// The same row with room keeps its symbols, as does a single symbol, and
// a mark with no room either keeps the displaced row.
void compactRowTest() {
  const std::vector<QPointF> small = circle(10.0);
  const std::vector<QPointF> centre{QPointF(0.0, 0.0)};
  const std::vector<QPointF> left = line(QPointF(-14.0, -200.0), QPointF(-14.0, 200.0));
  const std::vector<QPointF> right = line(QPointF(14.0, -200.0), QPointF(14.0, 200.0));
  const std::vector<GlyphCurve> crowded{glyphCurve(small), glyphCurve(centre), glyphCurve(left),
                                        glyphCurve(right)};
  const QPointF up(0.0, -1.0);
  // Three symbols 14 px above the circle's top, centred on it.
  const double step = glyphRowStep(QPointF(1.0, 0.0));
  std::vector<QRectF> symbols;
  for (int i = -1; i <= 1; ++i) {
    symbols.push_back(symbolAt(QPointF(i * step, -10.0 - kBeside)));
  }
  const QRectF row = symbols.front().united(symbols.back());
  const QRectF mark = symbolAt(QPointF(0.0, -10.0 - kBeside))
                          .adjusted(-kGlyphMarkFrame, -kGlyphMarkFrame, kGlyphMarkFrame, kGlyphMarkFrame);

  const GlyphRowPlace full = glyphRowPlace(row, up, {}, {}, crowded, small);
  CHECK(!full.nearby);
  const QPointF sameOffset = glyphRowOffset(row, up, {}, {}, crowded, small);
  CHECK(same(sameOffset.x(), full.offset.x()) && same(sameOffset.y(), full.offset.y()));
  const std::optional<QPointF> offset = compactMarkOffset(full, symbols, mark, up, {}, {}, crowded, small);
  CHECK(offset.has_value());
  if (offset) {
    const QRectF at = mark.translated(*offset);
    CHECK(std::hypot(offset->x(), offset->y()) <= kGlyphMoveLimit);
    for (const GlyphCurve& curve : crowded) {
      CHECK(rectDistance(at, curve.outline) > kGlyphCurveClearance);
    }
    // Apart from each symbol of the displaced row, which the reveal draws,
    // so that each keeps its own click.
    for (const QRectF& symbol : symbols) {
      CHECK(!pickBounds(at).intersects(pickBounds(symbol.translated(full.offset))));
    }
  }
  // A single symbol is never collapsed.
  CHECK(!compactMarkOffset(full, {symbols.front()}, mark, up, {}, {}, crowded, small).has_value());
  // Without the lines the row fits nearby and keeps its symbols.
  const std::vector<GlyphCurve> sparse{glyphCurve(small), glyphCurve(centre)};
  const GlyphRowPlace roomy = glyphRowPlace(row, up, {}, {}, sparse, small);
  CHECK(roomy.nearby);
  CHECK(!compactMarkOffset(roomy, symbols, mark, up, {}, {}, sparse, small).has_value());
  // A dimension's text over the gap between the lines leaves the mark no
  // place nearby either: the displaced row is kept.
  const std::vector<QRectF> text{QRectF(-30.0, -120.0, 60.0, 85.0)};
  const GlyphRowPlace covered = glyphRowPlace(row, up, text, {}, crowded, small);
  CHECK(!covered.nearby);
  CHECK(!compactMarkOffset(covered, symbols, mark, up, text, {}, crowded, small).has_value());
}

void slantedRowTest() {
  const double diagonal = std::sqrt(0.5);
  for (const QPointF& along : {QPointF(1.0, 0.0), QPointF(0.0, 1.0), QPointF(diagonal, diagonal),
                               QPointF(diagonal, -diagonal), QPointF(0.8, 0.6)}) {
    const QRectF first = symbolAt(QPointF());
    const QRectF second = symbolAt(along * glyphRowStep(along));
    CHECK(!pickBounds(first).intersects(pickBounds(second)));
  }
}

} // namespace

int sketchGlyphRowsTests() {
  failures = 0;
  distanceTests();
  parallelTests();
  throughTests();
  textTests();
  blockedTests();
  crowdedRowsTest();
  centrePointTest();
  compactRowTest();
  slantedRowTest();
  return failures;
}
MITCAD_UNIT_TEST(sketchGlyphRowsTests);
