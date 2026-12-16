// SPDX-License-Identifier: MIT
#pragma once

// Dimension halos kept off the sketch curves (mitcad#4948, Cloud report
// #1912; app/COMMANDS.md "Sketch curves visible under dimensions"). A
// dimension's lines and arrowheads have a halo in the background's tone
// under them (mitcad#633), so that they read over bodies' faces and edges.
// Where a dimension's line crosses a sketch curve, or its extension line
// runs along one (a projected outline most of all), that halo erased the
// curve under it: the curve broke into pieces, or only the 1 px dimension
// line was left where a 2 to 4 px curve ran.
//
// A halo that reaches a sketch curve is painted into a layer of its own;
// the curves' strokes, each as wide as the view draws it and a pixel more
// for its anti-aliased edge, are cut out of that layer, and the layer is
// drawn over the view. The curve then stays in its own colour under the
// dimension, and the dimension's 1 px line is drawn on top of it as
// before; elsewhere (over a body's face, the background) the halo is as
// it was. A halo reaching no curve is painted straight on, as before.
// View pixels throughout. Qt Gui only (QImage, QPainter): the app's unit
// tests take this file alone.

#include <memory>
#include <vector>

#include <QImage>
#include <QLineF>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>

class QPainter;

namespace mitcad::sketch {

// A sketch curve as the view draws it: its path on the screen (view
// pixels) and the width of its stroke (logical pixels).
struct CurveStroke {
  QPolygonF path;
  double width = 2.0;
  QRectF bounds; // the path's bounds, grown by half the keep-out's width
};

// A plain sketch curve's width in logical pixels, as the view draws it
// (OcctViewer's sketch line width; mitcad#2063).
constexpr double kPlainCurveWidth = 2.0;
// How much wider than a curve's stroke the part cut out of a halo is: half
// a pixel on each side, for the stroke's anti-aliased edge.
constexpr double kCurveKeepOutMargin = 1.0;

// A curve's stroke with its bounds.
CurveStroke curveStroke(QPolygonF path, double width);

// Whether a halo made of `pieces`, `haloWidth` wide, reaches the part a
// curve of `curves` keeps clear (its stroke grown by kCurveKeepOutMargin).
bool haloMeetsCurves(const std::vector<QLineF>& pieces, double haloWidth, const std::vector<CurveStroke>& curves);

// The straight pieces of a polyline, appended to `pieces`.
void appendPieces(std::vector<QLineF>& pieces, const QPolygonF& polyline, bool closed = false);

// The halos that reach curves, painted into a picture of their own over
// `area` (view pixels, the part of the view they cover), at the device
// pixel ratio of `target`'s device; started at whole device pixels, so
// that what is aligned to them on the view is aligned in the picture too.
// Paint the halos with painter(), then keepOff() and drawOnto().
class HaloLayer {
public:
  HaloLayer(const QPainter& target, const QRectF& area);
  ~HaloLayer();
  HaloLayer(const HaloLayer&) = delete;
  HaloLayer& operator=(const HaloLayer&) = delete;

  // Nothing to paint on (an empty area).
  bool isNull() const { return m_painter == nullptr; }
  // Paints in view pixels, with `target`'s render hints.
  QPainter& painter() { return *m_painter; }
  // Cuts the curves' strokes, grown by kCurveKeepOutMargin, out of what
  // was painted, and ends the painting.
  void keepOff(const std::vector<CurveStroke>& curves);
  // Draws the picture over `target` at full opacity (the halos carry
  // their own).
  void drawOnto(QPainter& target);
  // The picture, for the tests.
  const QImage& image() const { return m_image; }

private:
  QImage m_image;
  QPointF m_origin; // the picture's top left corner, view pixels
  std::unique_ptr<QPainter> m_painter;
};

} // namespace mitcad::sketch
