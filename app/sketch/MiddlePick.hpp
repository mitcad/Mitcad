// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad::sketch {

// Whether a constraint tool picks the line or arc itself rather than its
// midpoint where the pointer is at the curve's middle and the constraint
// takes both there as its next pick (mitcad#3403, mitcad#4629;
// sketch/EditTools.cpp ConstraintTool::curveBeforeMidpoint). `type` is the
// tool's constraint type; `curveCompletes` whether the curve with the picks
// so far completes the constraint.
// - Coincident: always the midpoint (GitHub mitcad/Mitcad#1605), so an end
//   point or a midpoint picked first goes to the other curve's midpoint as
//   a midpoint picked first goes to a point; away from the middle the click
//   picks the curve, for a point on it.
// - The others (Horizontal/Vertical, Symmetry): the curve when it completes
//   the constraint (a line picked first with Horizontal/Vertical is made
//   horizontal or vertical, Symmetry's last pick is the line to mirror
//   about), else the midpoint.
// Plain Qt Core, read by the unit test sketch_middle_pick.
bool middlePicksCurve(const QString& type, bool curveCompletes);

} // namespace mitcad::sketch
