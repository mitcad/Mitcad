// SPDX-License-Identifier: MIT
#pragma once

// The filling of the corner patches (setback and blend corners, corner.cpp;
// the patches over a dressup's remnants, remnant_patch.cpp) and the
// tolerances it keeps to. Internal to the geometry library.

#include <BRepOffsetAPI_MakeFilling.hxx>

namespace mitcad::geometry::detail {

// How closely a corner patch must meet the faces around it: position (mm)
// and the angle between the normals (radians).
constexpr double kPatchGap = 1.0e-4;
constexpr double kPatchAngle = 1.0e-2;

// The most the approximation of a corner patch's plate may turn the plate's
// normal along a boundary where the patch is tangent to the face beside it
// (mitcad#4222): half of kPatchAngle, the other half the plate's own.
constexpr double kPatchApproxAngle = kPatchAngle / 2.0;

// A corner patch's filling: degree 3, 15 points on each curve, 2
// iterations, the plate solved to kPatchGap and kPatchAngle, approximated
// by at most 9 patches of degree 8. The approximation is checked for
// distance only; next to a sharp turn of a tangent boundary (two tangent
// edges meeting in line and bending opposite ways) it turned the normal by
// up to 0.02 rad within a patch of the joint. Port patch 4214: where it
// turns the plate's normal by more than kPatchApproxAngle along a G1
// boundary, it is made again with patches cut there; a patch that keeps
// its tangency is approximated as before.
class CornerFilling : public BRepOffsetAPI_MakeFilling {
public:
  CornerFilling() : BRepOffsetAPI_MakeFilling(3, 15, 2, false, 1.0e-5, kPatchGap, kPatchAngle, 0.1, 8, 9) {
    SetApproxG1Tolerance(kPatchApproxAngle);
  }
};

} // namespace mitcad::geometry::detail
