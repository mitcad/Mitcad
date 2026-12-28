// SPDX-License-Identifier: MIT
// The Jog panel's figure (mitcad#7240): see JogFigure.hpp.
#include "JogFigure.hpp"

#include <cmath>
#include <vector>

#include <QObject>

namespace mitcad::cmd {
namespace {

// The sheet 10 thick, its bends of inside radius 6, the moved part 34 above
// the fixed one.
constexpr double kBottom = 10;
constexpr double kTop = 20;
constexpr double kMovedBottom = 44;
constexpr double kMovedTop = 54;
constexpr double kInner = 6;
constexpr double kOuter = 16;

// An arc about `center` from `start` to `end` degrees as points.
void arc(std::vector<QPointF>& outline, const QPointF& center, double radius, double start, double end) {
  constexpr int kSteps = 8;
  for (int i = 0; i <= kSteps; ++i) {
    const double angle = (start + (end - start) * i / kSteps) * 3.14159265358979323846 / 180.0;
    outline.emplace_back(center.x() + radius * std::cos(angle), center.y() + radius * std::sin(angle));
  }
}

} // namespace

NoteFigure jogFigure(const QString& measure) {
  const bool inside = measure == QStringLiteral("inside");
  const bool overall = measure == QStringLiteral("overall");
  if (!inside && !overall && measure != QStringLiteral("outside")) {
    return {};
  }
  const QPointF first(44, kTop + kInner);
  const QPointF second(66, kMovedBottom - kInner);
  std::vector<QPointF> step;
  arc(step, first, kOuter, -90, 0);
  arc(step, second, kInner, 180, 90);
  step.emplace_back(110, kMovedBottom);
  step.emplace_back(110, kMovedTop);
  arc(step, second, kOuter, 90, 180);
  arc(step, first, kInner, 0, -90);
  NoteFigure figure;
  figure.id = measure;
  figure.title = inside    ? QObject::tr("The step from the side: the offset is the clear step between the faces")
                 : overall ? QObject::tr("The step from the side: the offset is the whole height with both thicknesses")
                           : QObject::tr("The step from the side: the offset is from outer side to outer side");
  figure.bounds = QRectF(0, 4, 160, 62);
  figure.areas = {{{QPointF(0, kBottom), QPointF(44, kBottom), QPointF(44, kTop), QPointF(0, kTop)}, false},
                  {step, true}};
  // The fixed face's surface it is measured from, continued to the right.
  const double from = overall ? kBottom : kTop;
  const double to = inside ? kMovedBottom : kMovedTop;
  figure.dashed = {{QPointF(62, from), QPointF(112, from)}};
  figure.sizes = {{QPointF(112, from), QPointF(110, to), QPointF(8, 0), QObject::tr("Offset"), QPointF(140, (from + to) / 2)}};
  figure.names = {{QObject::tr("Fixed"), QPointF(20, 28)}, {QObject::tr("Moved"), QPointF(88, 61)}};
  return figure;
}

} // namespace mitcad::cmd
