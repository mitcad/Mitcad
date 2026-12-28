// SPDX-License-Identifier: MIT
// Putting the model space on a sheet (mitcad#5584, drawings/ViewportPlacing):
// the scales offered and typed, a typed point, a viewport's frame from its
// window, scale and place in a millimetre and an inch drawing, a window
// fitted into a frame, the window a frame shows about the model's middle,
// and the frame's resize handles. The model's side is tested in
// core/model-tests/api/src/drafting_viewport_5584_tests.rs.
#include "UnitTests.hpp"
#include "drawings/ViewportPlacing.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "viewport_placing.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool same(double a, double b) { return std::abs(a - b) < 1e-9; }
bool same(const QPointF& a, const QPointF& b) { return same(a.x(), b.x()) && same(a.y(), b.y()); }
bool same(const QRectF& a, const QRectF& b) {
  return same(a.left(), b.left()) && same(a.top(), b.top()) && same(a.width(), b.width()) &&
         same(a.height(), b.height());
}

using namespace mitcad::drawings;

int viewportPlacingTests() {
  failures = 0;
  // The list: Fit first, then the ratios of the ticket, in order.
  const QList<QPair<QString, QString>> scales = viewportScaleChoices(QStringLiteral("Fit"));
  CHECK(scales.size() == 13);
  CHECK(scales.first().first == QStringLiteral("fit"));
  CHECK(scales.at(4).first == QStringLiteral("1:10"));
  CHECK(scales.last().first == QStringLiteral("5:1"));
  // The sheet's scale after Fit where there is one (mitcad#6965).
  const QList<QPair<QString, QString>> sheets =
      viewportScaleChoices(QStringLiteral("Fit"), QStringLiteral("The Sheet's (1:2)"));
  CHECK(sheets.size() == 14);
  CHECK(sheets.at(1).first == QStringLiteral("sheet"));
  CHECK(sheets.at(1).second == QStringLiteral("The Sheet's (1:2)"));

  // Ratios written and read.
  CHECK(viewportScaleText(0.1) == QStringLiteral("1:10"));
  CHECK(viewportScaleText(2.0) == QStringLiteral("2:1"));
  CHECK(viewportScaleText(1.0) == QStringLiteral("1:1"));
  CHECK(viewportScaleText(0.4) == QStringLiteral("1:2.5"));
  CHECK(viewportScaleText(0.0).isEmpty());
  bool fit = false;
  CHECK(same(viewportScaleOf(QStringLiteral(" 1:5 "), &fit).value_or(-1.0), 0.2) && !fit);
  CHECK(same(viewportScaleOf(QStringLiteral("2:1"), &fit).value_or(-1.0), 2.0));
  CHECK(viewportScaleOf(QStringLiteral("Fit"), &fit).has_value() && fit);
  CHECK(!viewportScaleOf(QStringLiteral("10"), &fit).has_value());
  CHECK(!viewportScaleOf(QStringLiteral("1:0"), &fit).has_value());
  CHECK(!viewportScaleOf(QStringLiteral("a:b"), &fit).has_value());

  // Points typed.
  CHECK(same(typedPoint(QStringLiteral("200,100")).value_or(QPointF(-1, -1)), QPointF(200, 100)));
  CHECK(same(typedPoint(QStringLiteral("-2.5, 7")).value_or(QPointF(-1, -1)), QPointF(-2.5, 7)));
  CHECK(same(typedPoint(QStringLiteral("3 4")).value_or(QPointF(-1, -1)), QPointF(3, 4)));
  CHECK(!typedPoint(QStringLiteral("1:10")).has_value());
  CHECK(!typedPoint(QStringLiteral("extents")).has_value());

  // Units.
  CHECK(same(millimetresPerUnit(QJsonObject{{QStringLiteral("unit"), QStringLiteral("millimeters")}}), 1.0));
  CHECK(same(millimetresPerUnit(QJsonObject{{QStringLiteral("unit"), QStringLiteral("inches")}}), 25.4));
  CHECK(same(millimetresPerUnit(QJsonObject{{QStringLiteral("unit"), QStringLiteral("unitless")}}), 1.0));
  CHECK(same(millimetresPerUnit(QJsonObject()), 1.0));

  // The ticket's case: a 200 x 100 rectangle at 1:10 is a 20 x 10 frame
  // about its place.
  const QRectF rectangle(QPointF(0, 0), QPointF(200, 100));
  CHECK(same(viewportFrame(rectangle, 0.1, 1.0, QPointF(150, 150)), QRectF(QPointF(140, 145), QPointF(160, 155))));
  // In an inch drawing a unit is 25.4 mm on the model's side too.
  CHECK(same(viewportFrame(QRectF(0, 0, 10, 10), 0.1, 25.4, QPointF(0, 0)).width(), 25.4));
  // The model's points on the sheet and back.
  const ViewportPlacement placed{rectangle, 0.1, QPointF(150, 150)};
  CHECK(same(viewportToSheet(placed, 1.0, QPointF(200, 100)), QPointF(160, 155)));
  CHECK(same(viewportToModel(placed, 1.0, QPointF(140, 145)), QPointF(0, 0)));

  // Turned to the left with its view (mitcad#6837): the frame stands, the
  // rectangle's right end up, and a drag up moves the window to the left.
  const ViewportPlacement turned{rectangle, 0.1, QPointF(150, 150), 90.0};
  CHECK(same(viewportFrame(turned, 1.0), QRectF(QPointF(145, 140), QPointF(155, 160))));
  CHECK(same(viewportToSheet(turned, 1.0, QPointF(200, 50)), QPointF(150, 160)));
  CHECK(same(viewportToSheet(turned, 1.0, QPointF(100, 100)), QPointF(145, 150)));
  CHECK(same(viewportToModel(turned, 1.0, QPointF(150, 160)), QPointF(200, 50)));
  CHECK(same(viewportPan(QPointF(0, 5), 90.0, 0.1), QPointF(-50, 0)));
  CHECK(same(viewportPan(QPointF(0, 5), 0.0, 0.1), QPointF(0, -50)));
  CHECK(viewportSidesSwapped(-90.0) && !viewportSidesSwapped(180.0) && !viewportSidesSwapped(0.0));
  const ViewportPlacement right{rectangle, 0.1, QPointF(150, 150), -90.0};
  CHECK(same(viewportToSheet(right, 1.0, QPointF(200, 50)), QPointF(150, 140)));

  // Fitted: the largest scale at which the window fits, the frame's middle.
  const ViewportPlacement fitted = fittedViewport(rectangle, QRectF(QPointF(20, 20), QPointF(400, 277)), 1.0);
  CHECK(same(fitted.scale, 1.9));
  CHECK(same(fitted.place, QPointF(210, 148.5)));
  CHECK(same(fittedViewport(QRectF(), QRectF(0, 0, 10, 10), 1.0).scale, 0.0));

  // At a scale chosen the whole window is shown, never a frame-sized crop
  // of it (mitcad#5593): its frame is the window at the scale about the
  // place, however small the frame drawn was.
  CHECK(same(viewportFrame(QRectF(QPointF(-16, 52), QPointF(51, 76)), 1.0, 1.0, QPointF(100, 100)),
             QRectF(QPointF(66.5, 88), QPointF(133.5, 112))));

  // Handles: corners before sides; nothing away from the frame.
  const QRectF frame(QPointF(140, 145), QPointF(160, 155));
  CHECK(frameHandleAt(frame, QPointF(140.5, 145.5), 1.0) == FrameHandle::BottomLeft);
  CHECK(frameHandleAt(frame, QPointF(160, 155), 1.0) == FrameHandle::TopRight);
  CHECK(frameHandleAt(frame, QPointF(150, 155.4), 1.0) == FrameHandle::Top);
  CHECK(frameHandleAt(frame, QPointF(139.5, 150), 1.0) == FrameHandle::Left);
  CHECK(frameHandleAt(frame, QPointF(150, 150), 1.0) == FrameHandle::None);
  CHECK(frameHandleAt(frame, QPointF(100, 150), 1.0) == FrameHandle::None);
  CHECK(same(frameHandlePoint(frame, FrameHandle::Right), QPointF(160, 150)));
  CHECK(frameHandleName(FrameHandle::TopRight) == QStringLiteral("top right"));
  // Dragged: the handle's sides follow, never past `least` across.
  CHECK(same(draggedFrame(frame, FrameHandle::TopRight, QPointF(170, 160), 1.0),
             QRectF(QPointF(140, 145), QPointF(170, 160))));
  CHECK(same(draggedFrame(frame, FrameHandle::Left, QPointF(200, 0), 1.0),
             QRectF(QPointF(159, 145), QPointF(160, 155))));
  CHECK(same(draggedFrame(frame, FrameHandle::Bottom, QPointF(0, 140), 1.0),
             QRectF(QPointF(140, 140), QPointF(160, 155))));

  // Corners as the model takes and gives them.
  const QJsonArray corners = rectCornersJson(QRectF(QPointF(10, 20), QPointF(0, 5)));
  CHECK(corners.at(0).toArray().at(0).toDouble() == 0.0 && corners.at(1).toArray().at(1).toDouble() == 20.0);
  CHECK(same(rectOfCorners(corners).value_or(QRectF()), QRectF(QPointF(0, 5), QPointF(10, 20))));
  const QJsonObject minMax{{QStringLiteral("min"), QJsonArray{-5, -5}}, {QStringLiteral("max"), QJsonArray{105, 25}}};
  CHECK(same(rectOfCorners(minMax).value_or(QRectF()), QRectF(QPointF(-5, -5), QPointF(105, 25))));
  CHECK(!rectOfCorners(QJsonArray{1, 2}).has_value());
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(viewportPlacingTests);
