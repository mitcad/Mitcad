// SPDX-License-Identifier: MIT
// Dimension halos kept off the sketch curves (mitcad#4948, Cloud report
// #1912): a halo piece that crosses a curve, or runs along it, reaches
// the curve's keep-out (its stroke and a pixel more); one a few pixels
// beside it or far away does not. A halo painted into a HaloLayer over a
// view picture with a 4 px curve (Thick) leaves the curve's pixels in its
// colour where the halo crosses it and is the halo's colour on both sides
// of the curve, at device pixel ratios 1 and 2; with no curve the layer
// paints the same pixels as painting the halo straight on, also from an
// area that starts between pixels. View pixels, y down.
#include "UnitTests.hpp"
#include "sketch/DimensionHaloCurves.hpp"

#include <cstdio>
#include <cstdlib>
#include <vector>

#include <QColor>
#include <QImage>
#include <QLineF>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_dimension_halo_curves.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// As the overlay's dimension halo (SketchOverlay kDimensionHaloWidth).
constexpr double kHalo = 3.0;

CurveStroke upright(double x, double width) {
  QPolygonF path;
  path << QPointF(x, 0.0) << QPointF(x, 100.0);
  return curveStroke(path, width);
}

void meeting() {
  const std::vector<CurveStroke> curves{upright(50.0, 2.0)};
  // A dimension line across the curve.
  CHECK(haloMeetsCurves({QLineF(0, 50, 100, 50)}, kHalo, curves));
  // An extension line along it.
  CHECK(haloMeetsCurves({QLineF(50, 20, 50, 80)}, kHalo, curves));
  // Beside it: reached within half the halo, half the stroke and half the
  // margin (3 px), not 4 px away.
  CHECK(haloMeetsCurves({QLineF(52.9, 20, 52.9, 80)}, kHalo, curves));
  CHECK(!haloMeetsCurves({QLineF(54, 20, 54, 80)}, kHalo, curves));
  // A Thick projected curve keeps more clear.
  CHECK(haloMeetsCurves({QLineF(53.5, 20, 53.5, 80)}, kHalo, {upright(50.0, 4.0)}));
  // An arrow's tip ending on it.
  CHECK(haloMeetsCurves({QLineF(20, 50, 49, 50)}, kHalo, curves));
  // Far away, and no curves.
  CHECK(!haloMeetsCurves({QLineF(0, 10, 30, 10), QLineF(70, 10, 100, 10)}, kHalo, curves));
  CHECK(!haloMeetsCurves({QLineF(60, 10, 100, 10)}, kHalo, curves));
  CHECK(!haloMeetsCurves({QLineF(0, 50, 100, 50)}, kHalo, {}));
  // A polyline's pieces, a closed one with its closing piece.
  std::vector<QLineF> pieces;
  QPolygonF head;
  head << QPointF(0, 0) << QPointF(8, 3) << QPointF(8, -3);
  appendPieces(pieces, head, true);
  CHECK(pieces.size() == 3);
  appendPieces(pieces, head);
  CHECK(pieces.size() == 5);
}

QImage canvas(double ratio) {
  QImage image(static_cast<int>(100 * ratio), static_cast<int>(100 * ratio), QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::white);
  return image;
}

QColor at(const QImage& image, double x, double y) {
  const double ratio = image.devicePixelRatio();
  return image.pixelColor(static_cast<int>(x * ratio), static_cast<int>(y * ratio));
}

bool alike(const QColor& a, const QColor& b) {
  return std::abs(a.red() - b.red()) < 8 && std::abs(a.green() - b.green()) < 8 &&
         std::abs(a.blue() - b.blue()) < 8;
}

void paintHalo(QPainter& painter) {
  painter.setPen(QPen(Qt::red, kHalo, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
  painter.drawLine(QLineF(5.5, 50.5, 95.5, 50.5));
}

void layered(double ratio) {
  // The view: a Thick (4 px) blue curve, then the halo across it.
  QImage view = canvas(ratio);
  QPainter painter(&view);
  painter.setRenderHint(QPainter::Antialiasing);
  const CurveStroke curve = upright(50.0, 4.0);
  painter.setPen(QPen(Qt::blue, curve.width, Qt::SolidLine, Qt::FlatCap));
  painter.drawPolyline(curve.path);
  {
    HaloLayer layer(painter, QRectF(3.3, 47.6, 94.0, 6.0));
    CHECK(!layer.isNull());
    paintHalo(layer.painter());
    layer.keepOff({curve});
    layer.drawOnto(painter);
  }
  painter.end();
  // The curve under the halo in its colour, also at its edges.
  CHECK(alike(at(view, 50.5, 50.5), Qt::blue));
  CHECK(alike(at(view, 48.5, 50.5), Qt::blue));
  CHECK(alike(at(view, 51.5, 50.5), Qt::blue));
  // The halo on both sides of it, and the curve beyond the halo.
  CHECK(alike(at(view, 20.5, 50.5), Qt::red));
  CHECK(alike(at(view, 80.5, 50.5), Qt::red));
  CHECK(alike(at(view, 50.5, 20.5), Qt::blue));
  // Nothing outside the halo.
  CHECK(alike(at(view, 20.5, 40.5), Qt::white));
}

void sameAsStraight(double ratio) {
  QImage straight = canvas(ratio);
  {
    QPainter painter(&straight);
    painter.setRenderHint(QPainter::Antialiasing);
    paintHalo(painter);
  }
  QImage through = canvas(ratio);
  {
    QPainter painter(&through);
    painter.setRenderHint(QPainter::Antialiasing);
    HaloLayer layer(painter, QRectF(3.3, 47.6, 94.0, 6.0));
    paintHalo(layer.painter());
    layer.keepOff({});
    layer.drawOnto(painter);
  }
  int differing = 0;
  for (int y = 0; y < straight.height(); ++y) {
    for (int x = 0; x < straight.width(); ++x) {
      differing += alike(straight.pixelColor(x, y), through.pixelColor(x, y)) ? 0 : 1;
    }
  }
  CHECK(differing == 0);
  // An empty area paints nothing.
  QImage none = canvas(ratio);
  QPainter painter(&none);
  HaloLayer empty(painter, QRectF());
  CHECK(empty.isNull());
}

} // namespace

int sketchDimensionHaloCurvesTests() {
  meeting();
  for (const double ratio : {1.0, 2.0}) {
    layered(ratio);
    sameAsStraight(ratio);
  }
  return failures;
}
MITCAD_UNIT_TEST(sketchDimensionHaloCurvesTests);
