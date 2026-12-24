// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QStringList>

namespace mitcad::sketch {

class SketchModel;

// A point of the sketch and a point a derived offset computes at one place
// (mitcad#6428, GitHub mitcad/Mitcad#1896; app/COMMANDS.md "Constraints at
// an offset's computed point"): a line's end held on the end of an
// ellipse's offset. The model holds the offset's point only in a Coincident
// with a point of the sketch, so every other constraint, and Sketch
// Dimension (mitcad#6435), picks the sketch's own point there. Only the sketch model's data: the app's unit tests take
// this file alone (sketch_offset_point_pick).

// How far apart, in view pixels, two points a press finds are one place to
// it.
inline constexpr double kSamePlacePixels = 0.5;

// Whether `id` is a curve or a point that a derived offset computes.
bool madeByDerivedOffset(const SketchModel& model, const QString& id);

// Whether a pick of the constraint tool of `type` stays the offset's
// computed point where a point of the sketch lies at the same place;
// `offsetPicked`: the first pick is one of madeByDerivedOffset.
// - Coincident: yes, as it holds the sketch's points there; not after a
//   pick the offset computes too, as it holds no two of those together.
// - Tangent: yes, its pick of a curve's end point names that curve.
// - The others: no.
bool takesOffsetPoint(const QString& type, bool offsetPicked);

// The sketch's own point at the place of `point`, which a derived offset
// computes: for a selection, which has no place in the view. The first one
// not projected, else the first projected one; empty without one, and when
// `taken` (the selection's other picks) has it already.
QString ownPointAt(const SketchModel& model, const QString& point, const QStringList& taken);

} // namespace mitcad::sketch
