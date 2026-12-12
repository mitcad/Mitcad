// SPDX-License-Identifier: MIT
// The sketch snap markers (mitcad#4442; sketch/SnapMarkers.hpp):
// - the marker per snap kind: a square for a point (the origin, a body
//   vertex, a section curve's end), a small x on a curve (a body edge, a
//   section curve, one alignment guide), an x inside the square at an
//   intersection (and where two guides cross), a circle for a centre, a
//   triangle for a midpoint, a diamond for a quadrant, none for the grid;
// - their outlines: the point's square 19 px across its outer edges,
//   centred on the point's pixel, the on-curve x 17 px, the others of the
//   same scale;
// - painted at device ratio 1 and 2: 1 px lines at ratio 1, 2 device
//   pixels at ratio 2 (the line scaled with the ratio), on whole pixels;
//   the point inside the square left clear; an intersection told apart
//   from a point on a curve and from a point.
#include "UnitTests.hpp"
#include "sketch/SketchSnap.hpp"
#include "sketch/SnapMarkers.hpp"

#include <cstdio>
#include <cstring>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_snap_markers.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// The pointer's place in the tests: the marker's centre is the middle of
// its pixel, 20.5, 20.5.
const QPointF kAt(20.3, 20.7);

SnapMarker markerOf(Snap::Kind kind, bool twoGuides = false) {
  Snap snap;
  snap.kind = kind;
  if (twoGuides) {
    snap.level = QStringLiteral("p1");
    snap.plumb = QStringLiteral("p2");
  } else if (kind == Snap::Kind::Aligned) {
    snap.level = QStringLiteral("p1");
  }
  return snapMarkerOf(snap);
}

void kindTests() {
  CHECK(markerOf(Snap::Kind::None) == SnapMarker::None);
  CHECK(markerOf(Snap::Kind::Grid) == SnapMarker::None);
  for (const Snap::Kind kind :
       {Snap::Kind::Point, Snap::Kind::Origin, Snap::Kind::BodyVertex, Snap::Kind::BodySectionVertex}) {
    CHECK(markerOf(kind) == SnapMarker::Point);
  }
  for (const Snap::Kind kind : {Snap::Kind::OnCurve, Snap::Kind::BodyOnEdge, Snap::Kind::BodySection}) {
    CHECK(markerOf(kind) == SnapMarker::OnCurve);
  }
  // One alignment guide: on a curve; two crossing: an intersection.
  CHECK(markerOf(Snap::Kind::Aligned) == SnapMarker::OnCurve);
  CHECK(markerOf(Snap::Kind::Aligned, true) == SnapMarker::Intersection);
  CHECK(markerOf(Snap::Kind::Intersection) == SnapMarker::Intersection);
  for (const Snap::Kind kind :
       {Snap::Kind::Center, Snap::Kind::BodyEdgeCenter, Snap::Kind::BodySectionCenter}) {
    CHECK(markerOf(kind) == SnapMarker::Center);
  }
  CHECK(markerOf(Snap::Kind::Midpoint) == SnapMarker::Midpoint);
  CHECK(markerOf(Snap::Kind::BodyMidpoint) == SnapMarker::Midpoint);
  CHECK(markerOf(Snap::Kind::Quadrant) == SnapMarker::Quadrant);
  CHECK(std::strcmp(snapMarkerName(SnapMarker::Point), "point") == 0);
  CHECK(std::strcmp(snapMarkerName(SnapMarker::OnCurve), "on curve") == 0);
  CHECK(std::strcmp(snapMarkerName(SnapMarker::Intersection), "intersection") == 0);
  CHECK(std::strcmp(snapMarkerName(SnapMarker::None), "none") == 0);
}

void outlineTests() {
  const QPointF c = snapMarkerCentre(kAt);
  CHECK(c == QPointF(20.5, 20.5));
  CHECK(snapMarkerCentre(QPointF(-3.2, 7.0)) == QPointF(-3.5, 7.5));
  // The point's square: its lines' middles 9 px from the centre, 19 px
  // across their outer edges with the 1 px line.
  CHECK(snapMarkerPath(SnapMarker::Point, kAt).boundingRect() == QRectF(11.5, 11.5, 18.0, 18.0));
  // The on-curve x: 8 px from the centre along each axis.
  CHECK(snapMarkerPath(SnapMarker::OnCurve, kAt).boundingRect() == QRectF(12.5, 12.5, 16.0, 16.0));
  // The intersection: the point's square with an x inside it.
  CHECK(snapMarkerPath(SnapMarker::Intersection, kAt).boundingRect() == QRectF(11.5, 11.5, 18.0, 18.0));
  CHECK(snapMarkerPath(SnapMarker::Intersection, kAt).elementCount() >
        snapMarkerPath(SnapMarker::Point, kAt).elementCount());
  // The others at the same scale.
  for (const SnapMarker marker : {SnapMarker::Center, SnapMarker::Midpoint, SnapMarker::Quadrant}) {
    const QRectF box = snapMarkerPath(marker, kAt).boundingRect();
    CHECK(box.width() >= 16.0 && box.width() <= 20.0);
    CHECK(box.height() >= 15.0 && box.height() <= 20.0);
    CHECK(box.contains(c));
  }
  CHECK(snapMarkerPath(SnapMarker::None, kAt).isEmpty());
  // 1 px, so that a thin marker shows what is under it.
  const QPen pen = snapMarkerPen(Qt::black);
  CHECK(pen.widthF() == kSnapMarkerLine && kSnapMarkerLine == 1.0);
  CHECK(pen.color() == QColor(Qt::black));
}

QImage render(SnapMarker marker, int ratio) {
  QImage image(40 * ratio, 40 * ratio, QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::transparent);
  {
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing); // as the overlays paint
    paintSnapMarker(painter, marker, kAt, Qt::black);
  }
  return image.convertToFormat(QImage::Format_ARGB32);
}

int alpha(const QImage& image, int x, int y) { return image.pixelColor(x, y).alpha(); }

// The drawn pixels' extent, in device pixels (the faintest antialiased
// edge pixels of a slanted line left out).
QRect drawn(const QImage& image) {
  QRect box;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      if (alpha(image, x, y) > 8) {
        box |= QRect(x, y, 1, 1);
      }
    }
  }
  return box;
}

void paintTests() {
  for (const int r : {1, 2}) {
    std::fprintf(stderr, "snap markers at ratio %d\n", r);
    // The point's square: the left line on logical column 11, the right on
    // 29 (19 px across), each one logical pixel wide: r device pixels,
    // full, with clear pixels beside them.
    const QImage point = render(SnapMarker::Point, r);
    const int row = 20 * r; // the square's middle row
    for (int i = 0; i < r; ++i) {
      CHECK(alpha(point, 11 * r + i, row) > 200);
      CHECK(alpha(point, 29 * r + i, row) > 200);
      CHECK(alpha(point, 20 * r, 11 * r + i) > 200); // the top line
      CHECK(alpha(point, 20 * r, 29 * r + i) > 200); // the bottom line
    }
    CHECK(alpha(point, 11 * r - 1, row) < 40);
    CHECK(alpha(point, 12 * r, row) < 40);
    CHECK(alpha(point, 29 * r - 1, row) < 40);
    CHECK(alpha(point, 30 * r, row) < 40);
    CHECK(drawn(point) == QRect(11 * r, 11 * r, 19 * r, 19 * r));
    // The point inside stays clear.
    CHECK(alpha(point, 20 * r, 20 * r) == 0);

    // On a curve: a small x through the point, no square.
    const QImage curve = render(SnapMarker::OnCurve, r);
    CHECK(alpha(curve, 20 * r, 20 * r) > 100);
    CHECK(alpha(curve, 11 * r, row) == 0);
    CHECK(alpha(curve, 20 * r, 11 * r) == 0);
    const QRect x = drawn(curve);
    CHECK(x.width() >= 16 * r && x.width() <= 19 * r);
    CHECK(x.height() >= 16 * r && x.height() <= 19 * r);
    // Its arms thin: across an arm's middle (along a row) about one
    // logical pixel, two or three device pixels at ratio 2 with the
    // antialiasing at a slant.
    int across = 0;
    for (int i = 0; i < 40 * r; ++i) {
      across += alpha(curve, i, 16 * r) > 100 ? 1 : 0;
    }
    CHECK(across >= 2 && across <= 4 * r); // two arms cross the row

    // An intersection: the square and an x inside it, told apart from both.
    const QImage intersection = render(SnapMarker::Intersection, r);
    CHECK(alpha(intersection, 11 * r, row) > 200);
    CHECK(alpha(intersection, 20 * r, 20 * r) > 100);
    CHECK(drawn(intersection) == drawn(point));
    CHECK(intersection != point);
    CHECK(intersection != curve);

    // The others: the same scale, thin.
    for (const SnapMarker marker : {SnapMarker::Center, SnapMarker::Midpoint, SnapMarker::Quadrant}) {
      const QRect box = drawn(render(marker, r));
      CHECK(box.width() >= 16 * r && box.width() <= 22 * r);
      CHECK(box.height() >= 15 * r && box.height() <= 22 * r);
    }
    CHECK(drawn(render(SnapMarker::None, r)).isEmpty());
  }
}

} // namespace

int sketchSnapMarkerTests() {
  failures = 0;
  kindTests();
  outlineTests();
  paintTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchSnapMarkerTests);
