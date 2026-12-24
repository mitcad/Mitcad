// SPDX-License-Identifier: MIT
#pragma once

// Move/Copy's motion as its inputs give it (mitcad#838), for its
// provisional drag motion (CommandDef::dragMotion): the same motion as the
// transform its definition gives the model, worked out without the model;
// and the axis Rotate's ring runs about, Move/Copy's and Move Face's
// (mitcad#854).

#include <functional>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_XYZ.hxx>

#include "../framework/Command.hpp"

namespace mitcad::cmd {

// A free move's rotation: about X, then Y, then Z (radians).
gp_Trsf freeRotation(double rx, double ry, double rz);

// The motion of Move/Copy's inputs: Free Move turns about `pivot` (the
// middle of what moves, or an edit's kept pivot) and then moves by its X,
// Y and Z distances; Translate moves by its distances. None for the other
// move types, whose motions depend on picked geometry, and while a value
// is not a number.
std::optional<gp_Trsf> moveMotion(const CommandState& state, const gp_Pnt& pivot);

// Free Move's handles (mitcad#1580): its rings turn about the moved
// middle, `pivot` moved by the X, Y and Z distances; none while one of them
// is not a number (a minus sign typed alone). An arrow along `axis` (0, 1,
// 2: X, Y, Z) starts from that middle without its own distance, so that its
// knob, at the start plus its value, is at the moved middle as well, where
// all three arrows and the rings meet; none while a distance is not a
// number. `pivot` and the points are in the design; the distances are
// along the axes of the move's component, `frame` its placement in the
// design (moveFrame, mitcad#2305: a component inside a turned parent moves
// along the parent's axes), so they go along moveAxisOf(frame, …).
std::optional<gp_Pnt> freeMovedMiddle(const CommandState& state, const gp_Pnt& pivot,
                                      const gp_Trsf& frame = gp_Trsf());
std::optional<gp_Pnt> freeArrowOrigin(const CommandState& state, const gp_Pnt& pivot, int axis,
                                      const gp_Trsf& frame = gp_Trsf());

// The direction of the move's axis `axis` (0, 1, 2: X, Y, Z; Z for any
// other) in the design: the axis of the component the move works in,
// `frame` its placement (moveFrame; the identity in the root). Free Move's
// and Translate's distances run along these axes and its angles about
// them, so their arrows and rings are drawn along them (mitcad#2305).
gp_Dir moveAxisOf(const gp_Trsf& frame, int axis);

// A free move as the panel holds it (mitcad#1583): its X, Y and Z
// distances (mm) and its angles about X, then Y, then Z (radians), about a
// pivot. The model's matrix (`free`'s three rows of a rotation and a
// translation, reference/solid-features.md) is p -> R (p - c) + c + t about the pivot c.
struct FreeMove {
  gp_XYZ moved{0.0, 0.0, 0.0};
  double rx = 0.0;
  double ry = 0.0;
  double rz = 0.0;
};
// The matrix split about a pivot: any pivot gives the same matrix back
// (freeMatrixOf), but the handles sit at the pivot moved by `moved`, so an
// edit splits it about the middle of what moves as the feature finds it.
FreeMove freeMoveOf(const QJsonArray& rows, const gp_Pnt& pivot);
QJsonArray freeMatrixOf(const FreeMove& move, const gp_Pnt& pivot);

// The motion of Rotate, Point to Point and Point to Position (mitcad#838)
// from what the model worked it out of, an exact preview's `motion`
// (reference/solid-features.md): Rotate turns right-handed about the reported axis by its
// Angle, Point to Point moves from the reported point to the other (with
// Along X, Y or Z only that distance, mitcad#2339), Point
// to Position the reported point to its X, Y and Z. None when the basis is
// of another type than the inputs, or a value is not a number.
std::optional<gp_Trsf> basisMotion(const CommandState& state, const QJsonObject& basis);

// Rotate's axis as the model turned a shown preview about it, kept for its
// ring (mitcad#838): `kept` is {"basis": the preview's `motion`, "axis":
// the Axis input's reference, "occurrence": the occurrence it was picked
// in}. The reported axis taken into the design by `frame` (the placement of
// the move's component) while `kept` is of a Rotate and of the axis picked
// now (`axis`, `occurrence`); none otherwise, when the ring takes the
// picked geometry's own axis until a preview reports one. The ring's angle
// then runs right-handed about the axis the result turns about.
std::optional<gp_Ax1> keptRotateAxis(const QJsonObject& kept, const QJsonValue& axis, const QString& occurrence,
                                     const gp_Trsf& frame);

// What Move/Copy and Move Face keep of a preview's report for Rotate's ring
// (CommandDef::previewReported, mitcad#838, mitcad#854): `kept` for
// keptRotateAxis, the report's `motion` with the Axis input's reference
// (`axis`) and the occurrence it was picked in; empty unless the inputs
// are a Rotate (`type`) and the report has a rotate `motion`.
QJsonObject rotateBasisToKeep(const QJsonObject& report, const QString& type, const QJsonValue& axis,
                              const QString& occurrence);

// The axis Rotate's ring runs about, Move/Copy's and Move Face's alike
// (mitcad#838, mitcad#854), through the foot of `center` (the middle of
// what moves) on it: the axis kept from a preview's report
// (keptRotateAxis) while it is of the axis picked now, else `picked()`,
// the picked geometry's own axis (asked only then); none without either.
std::optional<gp_Ax1> rotateRingAxis(const QJsonObject& kept, const QJsonValue& axis, const QString& occurrence,
                                     const gp_Trsf& frame, const std::function<std::optional<gp_Ax1>()>& picked,
                                     const gp_Pnt& center);

// Free Move's angles after a drag of its ring about `axis` (0, 1, 2: X, Y,
// Z) by `angle` (radians, right-handed about the ring) from the angles
// `start` had when the drag began (mitcad#4553). The rings stay on the
// move's axes (moveAxisOf) through the moved middle, so the drag turns
// what moves about that axis after the turn it had: R' = Raxis(angle) R,
// the distances kept. The X, Y and Z Angles then read R' back in the
// X-then-Y-then-Z order (freeRotation) as they follow from `start` when the
// ring turns there without a break (mitcad#6118), worked out from `start`
// and `angle` alone: they never swap to the other set of three angles that
// makes the same turn, and a whole turn brings each back to its start but
// the one that went round with the ring, which reads on past 180 deg. That
// one is the dragged angle where it alone makes the turn (all other angles
// 0, any Z ring drag, a Y ring drag with the Z Angle 0), else the X Angle,
// or the Y Angle where the ring's axis is the one it turns about (the X
// ring with the Z Angle 90 deg). Before mitcad#4553, the dragged angle
// alone changed, which turns about X only while the Y and Z Angles are 0
// (the X ring after a Z turn turned about Y).
FreeMove freeRingTurn(const FreeMove& start, int axis, double angle);

// The X, Y and Z Angles (R = Rz Ry Rx) of a rotation matrix by the angles
// of `wanted`: of the two sets that give it (a Y Angle past 90 deg with the
// X and Z Angles half a turn on), the one whose Y Angle lies on the same
// side of ±90 deg as the wanted one (its cosine's sign), however far the
// X and Z Angles are from theirs, each angle then the whole turns more or
// less that bring it nearest its wanted one. At a Y Angle of
// exactly ±90 deg, where only the sum or the difference of the X and Z
// Angles counts, the Z Angle stays as `wanted` has it. `wanted.moved` is kept.
FreeMove freeAnglesNear(const gp_Mat& rotation, const FreeMove& wanted);

// A drag of Free Move's ring about `axis` (0, 1, 2: X, Y, Z; mitcad#4553),
// the X, Y and Z Angles' InputDef::onHandleDrag (Move/Copy, Pose Component
// and Move Face): `state` holds the dragged angle as the drag set it,
// `atStart` the inputs when the drag began. The drag's turn (the dragged
// angle less its angle at the start) about the ring's axis after the turn
// the inputs had (freeRingTurn), read back into the three angles, each
// rounded to 0.01 deg as a drag writes its value (text and value). An
// angle the turn leaves as it was at the drag's start has its value and
// text of then (a parameter, an expression), also after steps of the drag
// that changed it. Nothing changes while an angle is no number. It asks
// nothing of the model, so the drag's provisional motion, its exact
// previews and OK all take the same angles.
void freeRingDragged(int axis, const CommandState& atStart, CommandState& state);

} // namespace mitcad::cmd
