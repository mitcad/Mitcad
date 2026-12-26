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

struct ConstraintData;

// The two curves of an ordinary Tangent between two curves (mitcad#5894,
// GitHub mitcad/Mitcad#1839), in the definition's order: the constraint
// shows a symbol of its own beside each of them, also where the curve
// already shows another Tangent's symbol (an arc tangent to two lines shows
// two, one picked as each pair), so that each tangency is seen on both of
// its curves. The sketch overlay (SketchOverlay::glyphEntries) and File ›
// Print (printing/SketchPicture.cpp) place them alike. Empty for any other
// constraint: a Tangent at a point (`at`, beside that point), a spline
// handle's or a control polygon segment's, a Smooth, one naming a curve the
// sketch lacks, or a curve tangent to itself.
QStringList tangentPairCurves(const SketchModel& model, const ConstraintData& constraint);

// The entities a constraint between two points (Horizontal, Vertical) shows
// its symbols at: its refs, but where one of the two is the tip of a Fit
// Point Spline's tangent handle (`c4:p3:after`, mitcad#6707) the tip itself
// by the handle's id, not the spline and the fit point refs lists for it.
// Any other constraint: its refs. The overlay and File › Print place them
// alike.
QStringList symbolPlaces(const ConstraintData& constraint);

} // namespace mitcad::sketch
