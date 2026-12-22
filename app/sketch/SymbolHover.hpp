// SPDX-License-Identifier: MIT
#pragma once

// The geometry of a hovered constraint symbol (mitcad#5820, GitHub
// mitcad/Mitcad#1821): the points and curves the one constraint under the
// pointer holds, which the sketch overlay highlights in the hover's colour
// while the pointer is on its symbol (or on its row in the sketch's step
// list, or on a Sketch Palette notice about it). The reverse of the hover's
// reveal (HoverReveal.hpp), which shows a curve's or point's constraints.
// Only the sketch model's data: the app's unit tests take this file alone
// (sketch_symbol_hover).

#include <QString>
#include <QStringList>

namespace mitcad::sketch {

class SketchModel;

// The points and curves the symbol `annotation` stands for, as the
// overlay's hit names it (SketchOverlay::Hit::id), each once, in the
// definition's order:
//  - a constraint's id ("k12"): the entities it refers to (an equal
//    spacing's anchors), of a control polygon segment ("c7:p3-p4") its two
//    control points, not the whole spline (the overlay draws the segment's
//    own cue);
//  - a fixed point's or curve's id (its Fix symbol): that point or curve;
//  - a joint's symbol ("joint:p3"): the shared point and the curves that
//    meet there.
// Empty for a dimension, for an id the sketch has no constraint, fixed
// entity or joint of, and for an empty id. Only the sketch's own points and
// curves are listed: what a constraint names that the sketch lacks is left
// out.
QStringList symbolParticipants(const SketchModel& model, const QString& annotation);

} // namespace mitcad::sketch
