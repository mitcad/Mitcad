// SPDX-License-Identifier: MIT
#pragma once

// The Interference panel's result of a check over a motion (mitcad#7238,
// app/command-notes/interference-motion.md): the model's `interference`
// answer with a `motion` (reference/construction-measure.md, "Interference
// over a motion") as rows of the pairs that collide or come closer than
// wanted, worst first, those that overlap from the start and the spans that
// were not checked, each apart; and the ranges the position's slider marks.
// Positions are the answer's: mm, radians, or a study's steps. Plain Qt Core
// and OCCT shapes: the command (InspectCommands.cpp) and the unit tests
// share it.

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <TopoDS_Shape.hxx>

#include "../framework/Command.hpp"

namespace mitcad {

// What a motion's positions are measured in: the answer's `motion.unit`.
enum class MotionUnit { Length, Angle, Step };
MotionUnit motionUnitOf(const QJsonObject& motion);

// A position as the rows say it: "41.23°", "12.5 mm" in the design's length
// unit, "step 12.5".
QString motionPositionText(MotionUnit unit, double position, const QString& lengthUnit);

// The same as the Position field takes it: "41.23 deg", "12.5 mm", "12.5".
QString motionPositionField(MotionUnit unit, double position, const QString& lengthUnit);

// Whether the position the view shows is a row's: as near as a field's text
// keeps it.
bool sameMotionPosition(MotionUnit unit, double a, double b);

// Where a pair of the answer's `pairs` collides or is closer than wanted,
// all pairs' ranges joined, in order: what the slider marks.
std::vector<std::pair<double, double>> badMotionRanges(const QJsonObject& answer);

// What the panel shows with the answer.
struct InterferenceMotionView {
  QString lengthUnit = QStringLiteral("mm");
  // The Position input: a chosen row writes its worst position into it.
  QString positionInput;
  // The position the view shows; none: the design as it is.
  std::optional<double> at;
  // The shape of an `analysis_shape` request (a pair's overlap at the
  // position shown); a null one draws nothing.
  std::function<TopoDS_Shape(const QJsonObject& request)> overlapOf;
  // The query's `motion`, for those requests.
  QJsonObject motion;
  // The kept check the panel opened was made of the design before a change.
  bool changed = false;
};

// The panel's result. Only the rows whose worst position the view shows
// draw something: the overlap there, or the shortest distance.
Inspection interferenceMotionInspection(const QJsonObject& answer, const InterferenceMotionView& view);

} // namespace mitcad
