// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QStringList>

#include "../framework/Selection.hpp"
#include "SketchModel.hpp"

namespace mitcad::sketch {

// The points a derived offset computes (of an ellipse or a spline,
// mitcad#2278) and the sketch's own points held on them (mitcad#6424,
// GitHub mitcad/Mitcad#1898). A line drawn from such an offset's end gets a
// point of its own there, held by a Coincident, so that two points lie at
// one place. The model takes only a Coincident of a point of the sketch on
// the computed one; every other constraint and dimension there is meant for
// the sketch's own point. Plain Qt Core on the sketch model's data, read by
// the unit test sketch_offset_points.

// The sketch's own point held at the place of `point`, which an offset
// computes: one an active Coincident holds on that point, else one held on
// a curve that ends there and lying at that end. Empty when `point` is not
// computed or no point of the sketch is held there.
QString ownPointAt(const SketchModel& model, const QString& point);

// A selection for a command that takes no computed point: each point an
// offset computes in the sketch `sketch` as the sketch's own one held there
// (ownPointAt), once when both are selected; every other item as it is, in
// its order.
Selection withOwnPoints(const SketchModel& model, const QString& sketch, const Selection& selection);

// A Coincident's two picks as the model takes them: a computed point stays
// where the other pick is a point of the sketch, which it then holds; with
// anything else (a curve, a midpoint, another computed point) the sketch's
// own point held there stands for it.
QStringList coincidentPicks(const SketchModel& model, QStringList picks);

} // namespace mitcad::sketch
