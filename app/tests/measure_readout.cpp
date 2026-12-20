// SPDX-License-Identifier: MIT
// Measure's live readout (mitcad#3551, framework/MeasureReadout.hpp): the 30 x
// 20 x 10 mm box's opposite corners give +30, -20 and -10 mm as a path
// along X, then Y, then Z from the first point to the second, the signs
// reversed with the picks; one retained component is the distance's own
// line with one callout of both rows; coincident points one callout and
// no marks; a near-tolerance component left out; a tiny retained one shown
// with more decimals, also in fractional inches. Callouts are placed
// inside the view, clear of each other, keep their offset as the anchors
// move, and a dragged one keeps its own; none covers another's anchor or
// leader (mitcad#5663).
// A callout's values on one decimal axis with the units in a column of
// their own (mitcad#4540), each under its name where the view is narrow.
// The Axis distance's own callout at its segment's middle (mitcad#5213).
// Callouts off the shown bodies' outlines where there is room, a body's
// outline the hull of its points on the screen (mitcad#5664).
#include "UnitTests.hpp"
#include "framework/AlignedValues.hpp"
#include "framework/MeasureReadout.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <optional>
#include <vector>

#include <QFont>
#include <QFontMetricsF>
#include <QHash>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "measure_readout.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(const gp_Pnt& a, const gp_Pnt& b) { return a.Distance(b) < 1e-9; }

const mitcad::LengthFormat kMillimetres{QStringLiteral("mm"), mitcad::LengthDisplay::Decimal};

mitcad::MeasureReadoutRow distanceRow(const QString& value) {
  mitcad::MeasureReadoutRow row;
  row.name = QStringLiteral("Minimum distance");
  row.value = value;
  row.key = row.name;
  return row;
}

const mitcad::MeasureCallout* callout(const mitcad::MeasureReadout& readout, const char* key) {
  for (const mitcad::MeasureCallout& c : readout.callouts) {
    if (c.key == QLatin1String(key)) {
      return &c;
    }
  }
  return nullptr;
}

// MC1: the box's opposite corners, in the order picked.
void boxCorners() {
  const gp_Pnt p(0, 20, 10);
  const gp_Pnt q(30, 0, 0);
  const auto components = mitcad::measureComponents(p, q, kMillimetres);
  CHECK(components[0].value == QStringLiteral("30 mm"));
  CHECK(components[1].value == QStringLiteral("-20 mm"));
  CHECK(components[2].value == QStringLiteral("-10 mm"));
  CHECK(mitcad::retainedComponents(components) == 3);
  // One connected path from p to q: X, then Y, then Z.
  CHECK(same(components[0].from, p));
  CHECK(same(components[0].to, gp_Pnt(30, 20, 10)));
  CHECK(same(components[1].from, components[0].to));
  CHECK(same(components[1].to, gp_Pnt(30, 0, 10)));
  CHECK(same(components[2].from, components[1].to));
  CHECK(same(components[2].to, q));
  CHECK(components[0].role == mitcad::ColorRole::AxisX);
  CHECK(components[1].role == mitcad::ColorRole::AxisY);
  CHECK(components[2].role == mitcad::ColorRole::AxisZ);
  mitcad::MeasureReadout readout;
  mitcad::addDistanceReadout(readout, p, q, distanceRow(QStringLiteral("37.417 mm")), components);
  CHECK(readout.segments.size() == 3);
  CHECK(readout.callouts.size() == 4);
  CHECK(readout.first && same(*readout.first, p));
  CHECK(readout.second && same(*readout.second, q));
  const mitcad::MeasureCallout* main = callout(readout, "distance");
  CHECK(main != nullptr && main->rows.size() == 1 && !main->component);
  CHECK(main != nullptr && same(main->anchor, gp_Pnt(15, 10, 5)));
  const mitcad::MeasureCallout* dy = callout(readout, "dy");
  CHECK(dy != nullptr && dy->component && dy->rows.size() == 1);
  CHECK(dy != nullptr && dy->rows.front().value == QStringLiteral("-20 mm"));
  CHECK(dy != nullptr && dy->rows.front().key == QStringLiteral("Δy"));
  CHECK(dy != nullptr && same(dy->anchor, gp_Pnt(30, 10, 10)));
  // The picks the other way round: the signs reversed.
  const auto reversed = mitcad::measureComponents(q, p, kMillimetres);
  CHECK(reversed[0].value == QStringLiteral("-30 mm"));
  CHECK(reversed[1].value == QStringLiteral("20 mm"));
  CHECK(reversed[2].value == QStringLiteral("10 mm"));
}

// Along one axis: the distance's line is the component's.
void oneAxis() {
  const gp_Pnt p(5, 30, 0);
  const gp_Pnt q(5, 0, 0);
  const auto components = mitcad::measureComponents(p, q, kMillimetres);
  CHECK(mitcad::retainedComponents(components) == 1);
  CHECK(components[0].value == QStringLiteral("0 mm"));
  CHECK(components[1].value == QStringLiteral("-30 mm"));
  mitcad::MeasureReadout readout;
  mitcad::addDistanceReadout(readout, p, q, distanceRow(QStringLiteral("30 mm")), components);
  CHECK(readout.segments.empty());
  CHECK(readout.callouts.size() == 1);
  const mitcad::MeasureCallout* main = callout(readout, "distance");
  CHECK(main != nullptr && main->rows.size() == 2);
  CHECK(main != nullptr && !main->rows[0].component && main->rows[1].component);
  CHECK(main != nullptr && main->rows[1].name == QStringLiteral("Δy"));
  CHECK(readout.first && readout.second);
}

// Coincident points: the zero at the point, no line, no marks.
void coincident() {
  const gp_Pnt p(1, 2, 3);
  const auto components = mitcad::measureComponents(p, p, kMillimetres);
  CHECK(mitcad::retainedComponents(components) == 0);
  mitcad::MeasureReadout readout;
  mitcad::addDistanceReadout(readout, p, p, distanceRow(QStringLiteral("0 mm")), components);
  CHECK(readout.segments.empty());
  CHECK(readout.callouts.size() == 1);
  CHECK(same(readout.callouts.front().anchor, p));
  CHECK(!readout.first && !readout.second);
}

// Near the tolerance: under 1e-6 mm left out and 0, at it kept and shown.
void nearTolerance() {
  const gp_Pnt p(0, 0, 0);
  const auto under = mitcad::measureComponents(p, gp_Pnt(10, 0.0000009, 4), kMillimetres);
  CHECK(!under[1].retained && under[1].value == QStringLiteral("0 mm"));
  CHECK(mitcad::retainedComponents(under) == 2);
  // The path goes on from the X segment's end straight to Z.
  CHECK(same(under[2].from, under[0].to));
  const auto tiny = mitcad::measureComponents(p, gp_Pnt(10, -0.0004, 4), kMillimetres);
  CHECK(tiny[1].retained && tiny[1].value == QStringLiteral("-0.0004 mm"));
  const mitcad::LengthFormat fractional{QStringLiteral("in"), mitcad::LengthDisplay::FractionalInches};
  const auto inches = mitcad::measureComponents(p, gp_Pnt(25.4, 0.01016, 0), fractional);
  CHECK(inches[0].value == QStringLiteral("1\""));
  CHECK(inches[1].value == QStringLiteral("0.0004 in"));
}

// Placed inside the view, clear of each other; kept as the anchors move;
// a dragged one where it was dragged.
void placement() {
  const QRectF view(0, 0, 400, 300);
  QHash<QString, QPointF> kept;
  const QHash<QString, QPointF> none;
  std::vector<mitcad::CalloutBox> boxes{{QStringLiteral("a"), QPointF(200, 150), QSizeF(120, 40)},
                                        {QStringLiteral("b"), QPointF(205, 152), QSizeF(120, 40)},
                                        {QStringLiteral("c"), QPointF(395, 20), QSizeF(120, 40)}};
  const std::vector<QRectF> placed = mitcad::placeCallouts(boxes, view, QPointF(100, 100), kept, none);
  CHECK(placed.size() == 3);
  for (const QRectF& box : placed) {
    CHECK(view.contains(box));
  }
  CHECK(!placed[0].intersects(placed[1]));
  CHECK(!placed[0].intersects(placed[2]) && !placed[1].intersects(placed[2]));
  // Away from (100, 100): below and to the right of its anchor.
  CHECK(placed[0].center().x() > 200.0 || placed[0].center().y() > 150.0);
  CHECK(kept.contains(QStringLiteral("a")));
  // The anchors moved a little: the same offsets.
  for (mitcad::CalloutBox& box : boxes) {
    box.anchor += QPointF(-10, -5);
  }
  const QPointF offset = placed[0].center() - QPointF(200, 150);
  const std::vector<QRectF> again = mitcad::placeCallouts(boxes, view, QPointF(90, 95), kept, none);
  CHECK(std::abs((again[0].center() - QPointF(190, 145) - offset).x()) < 1e-9);
  CHECK(std::abs((again[0].center() - QPointF(190, 145) - offset).y()) < 1e-9);
  // Dragged: its own offset, pushed inside the view.
  QHash<QString, QPointF> dragged;
  dragged.insert(QStringLiteral("a"), QPointF(-60, -70));
  const std::vector<QRectF> moved = mitcad::placeCallouts(boxes, view, QPointF(90, 95), kept, dragged);
  CHECK(std::abs(moved[0].center().x() - 130.0) < 1e-9 && std::abs(moved[0].center().y() - 75.0) < 1e-9);
  dragged.insert(QStringLiteral("a"), QPointF(-500, 0));
  const std::vector<QRectF> pushed = mitcad::placeCallouts(boxes, view, QPointF(90, 95), kept, dragged);
  CHECK(view.contains(pushed[0]));
}

// mitcad#5504: a callout keeps off the view's own controls. Its anchor
// under a corner's buttons (as a pick's under the cube's Pan and Zoom):
// the way off the part runs up and right, into them, so it goes another
// way; an offset kept from before that now lands on them is placed afresh.
void placementClearOfControls() {
  const QRectF view(0, 0, 700, 500);
  const QHash<QString, QPointF> none;
  const std::vector<QRectF> controls{QRectF(520, 0, 180, 170), QRectF(500, 140, 30, 60)};
  const std::vector<mitcad::CalloutBox> boxes{{QStringLiteral("pick2"), QPointF(580, 190), QSizeF(140, 50)}};
  // Without the controls it would go up into the corner.
  QHash<QString, QPointF> unaware;
  const std::vector<QRectF> before = mitcad::placeCallouts(boxes, view, QPointF(300, 300), unaware, none);
  CHECK(before.size() == 1);
  CHECK(before[0].intersects(controls[0]) || before[0].intersects(controls[1]));
  QHash<QString, QPointF> kept;
  const std::vector<QRectF> placed = mitcad::placeCallouts(boxes, view, QPointF(300, 300), kept, none, controls);
  CHECK(placed.size() == 1);
  CHECK(view.contains(placed[0]));
  for (const QRectF& control : controls) {
    CHECK(!placed[0].intersects(control));
  }
  // The offset kept without the controls is given up where it covers them.
  const std::vector<QRectF> again = mitcad::placeCallouts(boxes, view, QPointF(300, 300), unaware, none, controls);
  for (const QRectF& control : controls) {
    CHECK(!again[0].intersects(control));
  }
  // A dragged callout stays where the user put it.
  QHash<QString, QPointF> dragged;
  dragged.insert(QStringLiteral("pick2"), QPointF(0, -100));
  const std::vector<QRectF> moved = mitcad::placeCallouts(boxes, view, QPointF(300, 300), kept, dragged, controls);
  CHECK(std::abs(moved[0].center().x() - 580.0) < 1e-9 && std::abs(moved[0].center().y() - 90.0) < 1e-9);
}

// mitcad#5663: two callouts whose anchors lie close together, as the
// Minimum distance's at its line's middle and the Axis distance's at its
// dashed segment's middle just above it, the part below. Placed only by
// the way off the part, the Minimum distance's callout went up over the
// Axis distance's anchor, and that callout's leader ran down through it.
// Now neither box covers the other's anchor or lies across its leader; an
// offset kept from before that covers the new anchor is placed afresh.
void placementClearOfAnchorsAndLeaders() {
  const QRectF view(0, 0, 600, 400);
  const QHash<QString, QPointF> none;
  const QPointF distanceAnchor(300, 250);
  const QPointF axisAnchor(300, 200);
  const std::vector<mitcad::CalloutBox> boxes{{QStringLiteral("distance"), distanceAnchor, QSizeF(160, 40)},
                                              {QStringLiteral("axis"), axisAnchor, QSizeF(150, 40)}};
  // What the old places were: found in the way.
  const std::vector<QRectF> before{QRectF(220, 182, 160, 40), QRectF(225, 132, 150, 40)};
  CHECK(mitcad::calloutsInTheWay(boxes, before) == std::vector<std::size_t>{0});
  // The leader meets its box at the outline's point nearest the anchor.
  CHECK(mitcad::calloutLeaderEnd(axisAnchor, before[1]) == QPointF(300, 172));
  // Alone, the Minimum distance's callout goes up, off the part.
  QHash<QString, QPointF> kept;
  const std::vector<QRectF> alone = mitcad::placeCallouts({boxes[0]}, view, QPointF(300, 350), kept, none);
  CHECK(alone.size() == 1 && alone[0].contains(axisAnchor));
  // With the Axis distance's callout: that offset is given up.
  const std::vector<QRectF> placed = mitcad::placeCallouts(boxes, view, QPointF(300, 350), kept, none);
  QHash<QString, QPointF> fresh;
  const std::vector<QRectF> afresh = mitcad::placeCallouts(boxes, view, QPointF(300, 350), fresh, none);
  for (const std::vector<QRectF>* rects : {&placed, &afresh}) {
    CHECK(rects->size() == 2);
    if (rects->size() != 2) {
      continue;
    }
    const QRectF& distance = (*rects)[0];
    const QRectF& axis = (*rects)[1];
    CHECK(view.contains(distance) && view.contains(axis));
    CHECK(!distance.intersects(axis));
    CHECK(mitcad::calloutsInTheWay(boxes, *rects).empty());
    CHECK(!distance.contains(axisAnchor) && !axis.contains(distanceAnchor));
    // Each leader, point by point, outside the other callout.
    const QPointF axisEnd = mitcad::calloutLeaderEnd(axisAnchor, axis);
    const QPointF distanceEnd = mitcad::calloutLeaderEnd(distanceAnchor, distance);
    for (int i = 0; i <= 100; ++i) {
      const double t = i / 100.0;
      CHECK(!distance.contains(axisAnchor + (axisEnd - axisAnchor) * t));
      CHECK(!axis.contains(distanceAnchor + (distanceEnd - distanceAnchor) * t));
    }
  }
}

// mitcad#5664: a callout keeps off the shown bodies where there is room.
// A body's outline beside the anchor, on the way off the part: the callout
// goes another way instead of over the body; an anchor on a body (a pick
// on its face): the callout beside the body, farther out; a body over all
// the view: placed as without it; a kept offset stays where a body turned
// under it.
void placementOffBodies() {
  const QRectF view(0, 0, 700, 500);
  const QHash<QString, QPointF> none;
  const std::vector<QRectF> controls;
  const std::vector<mitcad::CalloutBox> boxes{{QStringLiteral("pick2"), QPointF(300, 250), QSizeF(140, 50)}};
  // Right of the anchor, where the way from (200, 250) through it runs.
  const QPolygonF beside = mitcad::screenOutline(
      {QPointF(320, 150), QPointF(520, 150), QPointF(520, 350), QPointF(320, 350), QPointF(400, 260)});
  CHECK(beside.size() == 4);
  QHash<QString, QPointF> unaware;
  const std::vector<QRectF> over = mitcad::placeCallouts(boxes, view, QPointF(200, 250), unaware, none);
  CHECK(over.size() == 1 && mitcad::areaOver(over[0], beside) > 0.0);
  QHash<QString, QPointF> kept;
  const std::vector<QRectF> placed =
      mitcad::placeCallouts(boxes, view, QPointF(200, 250), kept, none, controls, {beside});
  CHECK(placed.size() == 1);
  CHECK(view.contains(placed[0]));
  CHECK(mitcad::areaOver(placed[0], beside) == 0.0);
  // Still near its anchor: the first ring's place to the left.
  CHECK(std::hypot(placed[0].center().x() - 300.0, placed[0].center().y() - 250.0) < 120.0);
  CHECK(placed[0].center().x() < 300.0);

  // The anchor on a face of a body 160 x 100 pixels: beside the body.
  const QPolygonF under =
      mitcad::screenOutline({QPointF(220, 200), QPointF(380, 200), QPointF(380, 300), QPointF(220, 300)});
  QHash<QString, QPointF> onFace;
  const std::vector<QRectF> off =
      mitcad::placeCallouts(boxes, view, QPointF(100, 250), onFace, none, controls, {under});
  CHECK(off.size() == 1 && view.contains(off[0]));
  CHECK(mitcad::areaOver(off[0], under) == 0.0);
  QHash<QString, QPointF> onFaceUnaware;
  const std::vector<QRectF> onIt = mitcad::placeCallouts(boxes, view, QPointF(100, 250), onFaceUnaware, none);
  CHECK(mitcad::areaOver(onIt[0], under) > 0.0);

  // A body over all the view: no room off it, placed as without it.
  const QPolygonF all =
      mitcad::screenOutline({QPointF(-10, -10), QPointF(710, -10), QPointF(710, 510), QPointF(-10, 510)});
  const std::vector<mitcad::CalloutBox> middle{{QStringLiteral("pick1"), QPointF(350, 250), QSizeF(140, 50)}};
  QHash<QString, QPointF> plain;
  QHash<QString, QPointF> covered;
  const std::vector<QRectF> without = mitcad::placeCallouts(middle, view, QPointF(300, 300), plain, none);
  const std::vector<QRectF> with =
      mitcad::placeCallouts(middle, view, QPointF(300, 300), covered, none, controls, {all});
  CHECK(without.size() == 1 && with.size() == 1 && without[0] == with[0]);

  // Placed before without the body beside it: the kept offset stays.
  const std::vector<QRectF> again =
      mitcad::placeCallouts(boxes, view, QPointF(200, 250), unaware, none, controls, {beside});
  CHECK(again.size() == 1 && again[0] == over[0]);
}

// A body's outline (mitcad#5664): the hull of its points, inner and
// repeated points and points that are not finite left out; how much of a
// box lies over it.
void bodyOutline() {
  const QPolygonF square = mitcad::screenOutline({QPointF(0, 0), QPointF(10, 0), QPointF(5, 5), QPointF(10, 10),
                                                  QPointF(10, 10), QPointF(0, 10),
                                                  QPointF(std::numeric_limits<double>::quiet_NaN(), 1)});
  CHECK(square.size() == 4);
  CHECK(std::abs(mitcad::areaOver(QRectF(5, 5, 10, 10), square) - 25.0) < 1e-9);
  CHECK(std::abs(mitcad::areaOver(QRectF(-5, -5, 30, 30), square) - 100.0) < 1e-9);
  CHECK(mitcad::areaOver(QRectF(20, 20, 5, 5), square) == 0.0);
  // A box's corners seen along its diagonal: a hexagon.
  const QPolygonF hexagon = mitcad::screenOutline({QPointF(0, -10), QPointF(8.66, -5), QPointF(8.66, 5),
                                                   QPointF(0, 10), QPointF(-8.66, 5), QPointF(-8.66, -5),
                                                   QPointF(0, 0), QPointF(0, 0.5)});
  CHECK(hexagon.size() == 6);
  // The part of a triangle under a box over its left half: 37.5 of its 50.
  const QPolygonF triangle = mitcad::screenOutline({QPointF(0, 0), QPointF(10, 0), QPointF(0, 10)});
  CHECK(std::abs(mitcad::areaOver(QRectF(0, 0, 5, 10), triangle) - 37.5) < 1e-9);
  // On one line: its two ends, no area.
  const QPolygonF line = mitcad::screenOutline({QPointF(0, 0), QPointF(1, 1), QPointF(2, 2)});
  CHECK(line.size() == 2);
  CHECK(mitcad::areaOver(QRectF(0, 0, 5, 5), line) == 0.0);
}

void segmentDistance() {
  CHECK(std::abs(mitcad::distanceToSegment(QPointF(5, 3), QPointF(0, 0), QPointF(10, 0)) - 3.0) < 1e-12);
  CHECK(std::abs(mitcad::distanceToSegment(QPointF(-4, 3), QPointF(0, 0), QPointF(10, 0)) - 5.0) < 1e-12);
  CHECK(std::abs(mitcad::distanceToSegment(QPointF(1, 1), QPointF(0, 0), QPointF(0, 0)) - std::sqrt(2.0)) < 1e-12);
}

// mitcad#3702: the components along a sketch's axes (a plane turned 30
// degrees about X): a step along the sketch's Y reads Δy only, with Δz 0,
// its segment along the sketch's Y in the design; the signs reverse with
// the picks.
void sketchAxes() {
  const double c = std::cos(3.141592653589793 / 6.0);
  const double s = std::sin(3.141592653589793 / 6.0);
  const std::array<gp_Vec, 3> axes = {gp_Vec(1, 0, 0), gp_Vec(0, c, s), gp_Vec(0, -s, c)};
  const gp_Pnt p(5, 0, 0);
  const gp_Pnt q(8, 20 * c, 20 * s);
  const auto components = mitcad::measureComponents(p, q, kMillimetres, axes, true);
  CHECK(components[0].value == QStringLiteral("3 mm"));
  CHECK(components[1].value == QStringLiteral("20 mm"));
  CHECK(!components[2].retained && components[2].value == QStringLiteral("0 mm"));
  CHECK(components[1].retained && same(components[1].from, gp_Pnt(8, 0, 0)) && same(components[1].to, q));
  CHECK(components[1].tip.contains(QStringLiteral("sketch")));
  const auto reversed = mitcad::measureComponents(q, p, kMillimetres, axes, true);
  CHECK(reversed[0].value == QStringLiteral("-3 mm") && reversed[1].value == QStringLiteral("-20 mm"));
  // The design's axes give what the plain call gives.
  const auto design = mitcad::measureComponents(p, q, kMillimetres);
  CHECK(design[2].retained && std::abs(design[2].millimetres - 20 * s) < 1e-12);
}

// Also show in inches|millimetres (mitcad#4288): each length, area and
// volume with the other unit after the design's, in the panel's rows and
// the view's callouts alike; unticked as before; Copy's text without it.
void otherUnit() {
  using mitcad::LengthDisplay;
  using mitcad::LengthFormat;
  const LengthFormat mm{QStringLiteral("mm"), LengthDisplay::Decimal, true};
  const LengthFormat inch{QStringLiteral("in"), LengthDisplay::Decimal, true};
  const LengthFormat plainInch{QStringLiteral("in"), LengthDisplay::Decimal};
  // The ticket's 25.4 mm, in a mm design and in an inch design.
  CHECK(mitcad::lengthInUnit(25.4, mm) == QStringLiteral("25.4 mm (1.000 in)"));
  CHECK(mitcad::lengthInUnit(25.4, inch) == QStringLiteral("1.000 in (25.4 mm)"));
  // Unticked: as before.
  CHECK(mitcad::lengthInUnit(25.4, kMillimetres) == QStringLiteral("25.4 mm"));
  CHECK(mitcad::lengthInUnit(25.4, plainInch) == QStringLiteral("1 in"));
  CHECK(mitcad::areaInUnit(645.16, kMillimetres) == QStringLiteral("645.16 mm²"));
  CHECK(mitcad::componentLengthInUnit(-12.7, kMillimetres) == QStringLiteral("-12.7 mm"));
  // A half-inch hole's diameter, an axis distance; inches with 3 decimals,
  // an inch design's own decimals kept where it shows more.
  CHECK(mitcad::lengthInUnit(12.7, mm) == QStringLiteral("12.7 mm (0.500 in)"));
  CHECK(mitcad::lengthInUnit(95.25, mm) == QStringLiteral("95.25 mm (3.750 in)"));
  CHECK(mitcad::lengthInUnit(0.8, inch) == QStringLiteral("0.0315 in (0.8 mm)"));
  CHECK(mitcad::lengthInUnit(25.4, LengthFormat{QStringLiteral("cm"), LengthDisplay::Decimal, true}) ==
        QStringLiteral("2.54 cm (1.000 in)"));
  CHECK(mitcad::lengthInUnit(304.8, LengthFormat{QStringLiteral("ft"), LengthDisplay::Decimal, true}) ==
        QStringLiteral("1 ft (304.8 mm)"));
  CHECK(mitcad::lengthInUnit(12.7, LengthFormat{QStringLiteral("in"), LengthDisplay::FractionalInches, true}) ==
        QStringLiteral("1/2\" (12.7 mm)"));
  // Areas and volumes in the other unit's square and cube.
  CHECK(mitcad::areaInUnit(645.16, mm) == QStringLiteral("645.16 mm² (1 in²)"));
  CHECK(mitcad::volumeInUnit(16387.064, mm) == QStringLiteral("16387.064 mm³ (1 in³)"));
  CHECK(mitcad::areaInUnit(645.16, inch) == QStringLiteral("1 in² (645.16 mm²)"));
  // Signed components: the sign in both, a zero never "-0".
  CHECK(mitcad::componentLengthInUnit(-12.7, mm) == QStringLiteral("-12.7 mm (-0.500 in)"));
  CHECK(mitcad::componentLengthInUnit(0.0, mm) == QStringLiteral("0 mm (0.000 in)"));
  CHECK(mitcad::componentLengthInUnit(-1e-9, mm) == QStringLiteral("0 mm (0.000 in)"));
  CHECK(mitcad::componentLengthInUnit(-0.0001, mm) == QStringLiteral("-0.0001 mm (0.000 in)"));
  CHECK(mitcad::componentLengthInUnit(-25.4, inch) == QStringLiteral("-1.000 in (-25.4 mm)"));
  // Coordinates stay in the design's unit alone.
  CHECK(mitcad::coordinateInUnit(25.4, mm) == QStringLiteral("25.4"));
  // The other unit of each design unit.
  CHECK(mitcad::otherLengthUnit(QStringLiteral("mm")) == QStringLiteral("in"));
  CHECK(mitcad::otherLengthUnit(QString()) == QStringLiteral("in"));
  CHECK(mitcad::otherLengthUnit(QStringLiteral("m")) == QStringLiteral("in"));
  CHECK(mitcad::otherLengthUnit(QStringLiteral("in")) == QStringLiteral("mm"));
  CHECK(mitcad::otherLengthUnit(QStringLiteral("ft")) == QStringLiteral("mm"));
  CHECK(mitcad::otherLengthUnit(QStringLiteral("mil")) == QStringLiteral("mm"));
  // The panel's rows and the view's callouts show the same text.
  const gp_Pnt p(0, 0, 0);
  const gp_Pnt q(25.4, 0, 0);
  const auto components = mitcad::measureComponents(p, q, mm);
  CHECK(components[0].value == QStringLiteral("25.4 mm (1.000 in)"));
  CHECK(components[1].value == QStringLiteral("0 mm (0.000 in)"));
  mitcad::MeasureReadout readout;
  mitcad::addDistanceReadout(readout, p, q, distanceRow(mitcad::lengthInUnit(q.Distance(p), mm)), components);
  const mitcad::MeasureCallout* main = callout(readout, "distance");
  CHECK(main != nullptr && main->rows.size() == 2);
  CHECK(main != nullptr && main->rows[0].value == QStringLiteral("25.4 mm (1.000 in)"));
  CHECK(main != nullptr && main->rows[1].value == QStringLiteral("25.4 mm (1.000 in)"));
  // Copy: the design's unit only; other texts as they are.
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("25.4 mm (1.000 in)")) == QStringLiteral("25.4 mm"));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("1.000 in (25.4 mm)")) == QStringLiteral("1.000 in"));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("-0.0001 mm (0.000 in)")) == QStringLiteral("-0.0001 mm"));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("Area 645.16 mm² (1 in²)")) == QStringLiteral("Area 645.16 mm²"));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("1/2\" (12.7 mm)")) == QStringLiteral("1/2\""));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("Position (1, 2, 3)")) == QStringLiteral("Position (1, 2, 3)"));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("25.4 mm")) == QStringLiteral("25.4 mm"));
  CHECK(mitcad::withoutOtherUnit(QStringLiteral("90°")) == QStringLiteral("90°"));
}

QString u8(const char* text) { return QString::fromUtf8(text); }

// A value split for a card's decimal axis (mitcad#4540, AlignedValues).
bool alignedSplit(const QString& text, const QString& integer, const QString& fraction, const QString& unit,
                  const QString& suffix) {
  const std::optional<mitcad::AlignedParts> parts = mitcad::splitAlignedValue(text);
  return parts.has_value() && parts->integer == integer && parts->fraction == fraction && parts->unit == unit &&
         parts->suffix == suffix;
}

void alignedValues() {
  CHECK(alignedSplit(u8("-5 mm"), u8("-5"), QString(), u8("mm"), QString()));
  CHECK(alignedSplit(u8("6.843 mm"), u8("6"), u8(".843"), u8("mm"), QString()));
  CHECK(alignedSplit(u8("770 mm\xc2\xb2"), u8("770"), QString(), u8("mm\xc2\xb2"), QString()));
  // A degree or percent sign stays against its number, as written.
  CHECK(alignedSplit(u8("180\xc2\xb0"), u8("180"), u8("\xc2\xb0"), QString(), QString()));
  CHECK(alignedSplit(u8("45.5 %"), u8("45"), u8(".5 %"), QString(), QString()));
  // The other unit follows the unit.
  CHECK(alignedSplit(u8("25.4 mm (1.000 in)"), u8("25"), u8(".4"), u8("mm"), u8(" (1.000 in)")));
  // Not one number with a unit: a point, a word, a share in parentheses.
  CHECK(!mitcad::splitAlignedValue(u8("(1, 2, 3)")).has_value());
  CHECK(!mitcad::splitAlignedValue(u8("Yes")).has_value());
  CHECK(!mitcad::splitAlignedValue(u8("12.3 mm\xc2\xb2 (45.6 %)")).has_value());

  // Ten pixels a character: a block of 0, -5, 6.843 and a point.
  const auto number = [](double integer, double fraction, double unit) {
    mitcad::AlignedWidths widths;
    widths.number = true;
    widths.integer = integer;
    widths.fraction = fraction;
    widths.unit = unit;
    return widths;
  };
  mitcad::AlignedWidths point;
  point.whole = 90.0;
  const std::vector<mitcad::AlignedWidths> values{number(10, 0, 20), number(20, 0, 20), number(10, 40, 20), point};
  const mitcad::AlignedBlock block = mitcad::layoutAlignedBlock(values, 5.0);
  CHECK(block.axis == 20.0);
  CHECK(block.unitStart == 20.0 + 40.0 + 5.0);
  CHECK(block.width == 90.0); // the point is the widest
  const mitcad::AlignedPlace zero = mitcad::placeAlignedValue(block, values[0]);
  const mitcad::AlignedPlace minus = mitcad::placeAlignedValue(block, values[1]);
  const mitcad::AlignedPlace text = mitcad::placeAlignedValue(block, point);
  CHECK(zero.integerX == 10.0 && minus.integerX == 0.0);
  CHECK(zero.axisX == minus.axisX && zero.unitX == minus.unitX);
  CHECK(!text.number && text.end == 90.0);
}

// One callout's rows on one decimal axis (mitcad#4540): Distance 5 mm and
// Δy -5 mm share the axis and the units' column, the sign left of its
// digit; where the view is too narrow, each value under its name as plain
// text, the box as wide as the wider of a tag and a value, as before.
void calloutAxis() {
  std::vector<mitcad::MeasureReadoutRow> rows(2);
  rows[0].name = u8("Distance");
  rows[0].value = u8("5 mm");
  rows[1].name = u8("\xce\x94y");
  rows[1].value = u8("-5 mm");
  const QFont font;
  const double pad = 4.0;
  const double gap = 2.0;
  const mitcad::CalloutRowsLayout wide = mitcad::layoutCalloutRows(rows, font, 10000.0, pad, gap);
  CHECK(!wide.stacked);
  const mitcad::AlignedPlace five =
      mitcad::placeAlignedValue(wide.block, mitcad::measureAlignedValue(rows[0].value, font));
  const mitcad::AlignedPlace minus =
      mitcad::placeAlignedValue(wide.block, mitcad::measureAlignedValue(rows[1].value, font));
  CHECK(five.number && minus.number);
  CHECK(five.axisX == minus.axisX);
  CHECK(five.unitX == minus.unitX);
  CHECK(five.unitX > five.axisX);
  CHECK(minus.integerX < five.integerX);
  CHECK(wide.valueWidth == wide.block.width + 2.0 * pad);
  CHECK(wide.size.width() == wide.tagWidth + wide.valueWidth);
  CHECK(wide.size.height() == 2.0 * wide.line + gap);

  const mitcad::CalloutRowsLayout narrow = mitcad::layoutCalloutRows(rows, font, wide.size.width() - 1.0, pad, gap);
  CHECK(narrow.stacked);
  const QFontMetricsF metrics(font);
  const double plain =
      std::max(metrics.horizontalAdvance(rows[0].value), metrics.horizontalAdvance(rows[1].value)) + 2.0 * pad;
  CHECK(narrow.tagWidth == wide.tagWidth);
  CHECK(narrow.valueWidth == plain);
  CHECK(narrow.size.width() == std::max(narrow.tagWidth, plain));
  CHECK(narrow.size.height() == 4.0 * narrow.line + gap);
}

// The Axis distance's callout (mitcad#5213): two parallel holes 100 mm
// apart on axis, their walls 82 mm apart along X. Beside the distance's
// callout (the main value, first), keyed "axis", its row as given (the
// panel row's key), at the dashed segment's middle, not a component; with
// coaxial axes at the one point.
void axisCallout() {
  const gp_Pnt p(9, 0, 5);
  const gp_Pnt q(91, 0, 5);
  const auto components = mitcad::measureComponents(p, q, kMillimetres);
  mitcad::MeasureReadout readout;
  mitcad::addDistanceReadout(readout, p, q, distanceRow(QStringLiteral("82 mm")), components);
  mitcad::MeasureReadoutRow axis;
  axis.name = QStringLiteral("Axis distance");
  axis.value = QStringLiteral("100 mm (3.937 in)");
  axis.key = axis.name;
  mitcad::addAxisReadout(readout, gp_Pnt(0, 0, 10), gp_Pnt(100, 0, 10), axis);
  CHECK(readout.callouts.size() == 2);
  CHECK(readout.callouts.front().key == QStringLiteral("distance"));
  const mitcad::MeasureCallout* shown = callout(readout, "axis");
  CHECK(shown != nullptr && !shown->component && shown->rows.size() == 1);
  CHECK(shown != nullptr && same(shown->anchor, gp_Pnt(50, 0, 10)));
  CHECK(shown != nullptr && shown->rows.front().key == QStringLiteral("Axis distance"));
  CHECK(shown != nullptr && shown->rows.front().value == QStringLiteral("100 mm (3.937 in)"));
  CHECK(shown != nullptr && !shown->rows.front().component);
  // Coaxial: the zero at the one point.
  mitcad::MeasureReadout coaxial;
  axis.value = QStringLiteral("0 mm");
  mitcad::addAxisReadout(coaxial, gp_Pnt(1, 2, 3), gp_Pnt(1, 2, 3), axis);
  CHECK(coaxial.callouts.size() == 1 && same(coaxial.callouts.front().anchor, gp_Pnt(1, 2, 3)));
  CHECK(!coaxial.first && !coaxial.second && coaxial.segments.empty());
}

int measureReadoutTests() {
  axisCallout();
  otherUnit();
  sketchAxes();
  boxCorners();
  oneAxis();
  coincident();
  nearTolerance();
  placement();
  placementClearOfControls();
  placementClearOfAnchorsAndLeaders();
  placementOffBodies();
  bodyOutline();
  segmentDistance();
  alignedValues();
  calloutAxis();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(measureReadoutTests);
