// SPDX-License-Identifier: MIT
// The arrow of a marker that points (mitcad#6564, GitHub
// mitcad/Mitcad#1910: a construction plane's normal in the background's own
// dark on a dark view), painted as the 3D view's overlays paint it: on every
// view background preset the shaft, the head, the dot, the end-on ring with
// its dot or cross at least 3:1 against the background; over a body as light
// or as dark as the ink, a halo at least 3:1 against the ink beside the
// shaft; the caption's box beside the dot, away from the arrow. And when a
// command's own drag arrow stands for the marker: the same way through the
// marker's point, whatever the value dragged; not the other way (Reverse
// Normal), not beside it, not a ring.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/PointingMarker.hpp"
#include "framework/Theme.hpp"

#include <cstdio>
#include <vector>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPoint>
#include <QPointF>
#include <QString>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& what = QString()) {
  if (!condition) {
    std::fprintf(stderr, "pointing_marker.cpp:%d: check failed: %s %s\n", line, expression, qPrintable(what));
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_ON(expr, what) check((expr), #expr, __LINE__, what)

QImage painted(const QColor& behind, const PointingMarkerPlace& place, bool dark) {
  QImage image(240, 120, QImage::Format_RGB32);
  image.fill(behind);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  drawPointingMarker(painter, place, dark);
  painter.end();
  return image;
}

struct Background {
  QColor color;
  bool dark;
};

// The view background presets (ViewSettings::colors), tops and bottoms.
const std::vector<Background>& backgrounds() {
  static const std::vector<Background> all = {
      {QColor(0xf7, 0xf8, 0xfa), false}, {QColor(0xdf, 0xe3, 0xea), false}, {QColor(0xfc, 0xfc, 0xff), false},
      {QColor(0xde, 0xe3, 0xeb), false}, {QColor(0xff, 0xff, 0xff), false}, {QColor(0x3b, 0x42, 0x4d), true},
      {QColor(0x1c, 0x20, 0x27), true}};
  return all;
}

// The arrow to the right from (120, 60), its shaft over the pixel rows 59
// and 60.
const PointingMarkerPlace kArrow{QPointF(120, 60), QPointF(120 + kPointingMarkerLength, 60), false, QString()};

void contrastTests() {
  const PointingMarkerPlace towards{QPointF(120, 60), QPointF(120, 60), false, QString()};
  const PointingMarkerPlace away{QPointF(120, 60), QPointF(120, 60), true, QString()};
  for (const Background& view : backgrounds()) {
    const auto reads = [&view](const QImage& image, const QPoint& at) {
      return contrastRatio(image.pixelColor(at), view.color) >= 3.0;
    };
    const QString name = view.color.name();
    const QImage arrow = painted(view.color, kArrow, view.dark);
    CHECK_ON(reads(arrow, QPoint(135, 59)) && reads(arrow, QPoint(135, 60)), name); // the shaft
    CHECK_ON(reads(arrow, QPoint(152, 60)), name);                                  // the head
    CHECK_ON(reads(arrow, QPoint(119, 60)), name);                                  // the dot
    CHECK_ON(arrow.pixelColor(170, 60) == view.color, name);                        // nothing beyond the head
    // End-on: the ring's right edge, 7 px from its middle.
    for (const PointingMarkerPlace& place : {towards, away}) {
      const QImage ring = painted(view.color, place, view.dark);
      CHECK_ON(reads(ring, QPoint(126, 60)) || reads(ring, QPoint(127, 60)), name);
      CHECK_ON(reads(ring, QPoint(120, 60)), name); // the dot, or where the cross's lines meet
    }
    // Only the cross reaches (3, 3) px from the middle.
    CHECK_ON(reads(painted(view.color, away, view.dark), QPoint(123, 63)), name);
    CHECK_ON(!reads(painted(view.color, towards, view.dark), QPoint(123, 63)), name);
  }
}

void haloTests() {
  for (const bool dark : {false, true}) {
    // Over something as light, or as dark, as the ink itself.
    const QColor ink = pointingMarkerInk(dark);
    const QImage image = painted(ink, kArrow, dark);
    CHECK(contrastRatio(image.pixelColor(135, 58), ink) >= 3.0);
    CHECK(contrastRatio(image.pixelColor(135, 61), ink) >= 3.0);
    CHECK(image.pixelColor(135, 59) == ink);
  }
}

void captionTests() {
  PointingMarkerPlace place = kArrow;
  place.caption = QStringLiteral("Plane normal");
  const PointingMarkerPlace endOn{QPointF(120, 60), QPointF(120, 60), false, place.caption};
  for (const Background& view : backgrounds()) {
    const QString name = view.color.name();
    const QColor ink = viewColor(ColorRole::ViewInk, false);
    // Left of the dot, away from the arrow: the box's 5 px margin before the
    // text; the arrow itself as without a caption.
    const QImage arrow = painted(view.color, place, view.dark);
    CHECK_ON(contrastRatio(arrow.pixelColor(103, 60), ink) >= 4.5, name);
    CHECK_ON(arrow.pixelColor(135, 60) == painted(view.color, kArrow, view.dark).pixelColor(135, 60), name);
    CHECK_ON(arrow.pixelColor(170, 60) == view.color, name);
    // Right of the ring when seen end-on.
    CHECK_ON(contrastRatio(painted(view.color, endOn, view.dark).pixelColor(136, 60), ink) >= 4.5, name);
  }
}

void endOnTests() {
  const gp_Dir view(0, 0, -1);
  CHECK(pointingMarkerEndOn(gp_Dir(0, 0, 1), view));
  CHECK(pointingMarkerEndOn(gp_Dir(0, 0, -1), view));
  CHECK(!pointingMarkerEndOn(gp_Dir(1, 0, 0), view));
  CHECK(!pointingMarkerEndOn(gp_Dir(1, 0, 1), view));
}

void arrowTests() {
  // Offset Plane's Distance arrow from the middle of what the plane is
  // offset from, up.
  Manipulator distance;
  distance.kind = Manipulator::Kind::Arrow;
  distance.origin = gp_Pnt(20, 10, 30);
  distance.direction = gp_Dir(0, 0, 1);
  const gp_Dir up(0, 0, 1);
  CHECK(arrowShowsWay(distance, gp_Pnt(20, 10, 30), up));  // Distance 0
  CHECK(arrowShowsWay(distance, gp_Pnt(20, 10, 40), up));  // at another Distance: the arrow stands there
  CHECK(arrowShowsWay(distance, gp_Pnt(20, 10, 20), up));  // a negative one
  CHECK(!arrowShowsWay(distance, gp_Pnt(20, 10, 40), gp_Dir(0, 0, -1))); // Reverse Normal
  CHECK(!arrowShowsWay(distance, gp_Pnt(0, 0, 40), up));   // the plane's origin elsewhere
  Manipulator angle = distance;
  angle.kind = Manipulator::Kind::Ring;
  CHECK(!arrowShowsWay(angle, gp_Pnt(20, 10, 30), up));
  Manipulator marker = distance;
  marker.kind = Manipulator::Kind::Marker; // never stands for itself
  CHECK(!arrowShowsWay(marker, gp_Pnt(20, 10, 30), up));
}

} // namespace

int pointingMarkerTests() {
  failures = 0;
  contrastTests();
  haloTests();
  captionTests();
  endOnTests();
  arrowTests();
  return failures;
}
MITCAD_UNIT_TEST(pointingMarkerTests);
