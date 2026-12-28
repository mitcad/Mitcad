// SPDX-License-Identifier: MIT
#pragma once

// Where the profile of a sweep that follows a frame of its own (guide
// surfaces, the path's Frenet frame, an auxiliary curve, a fixed or constant
// binormal) lies along the path (mitcad#7059): as the kernel's pipe shell
// places it, so that fold_in_bend() can look at its copies. Internal to the
// geometry library.

#include <functional>
#include <optional>
#include <vector>

#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Trsf.hxx>

#include "spine.hpp"
#include "varied_folds.hpp"

namespace mitcad::geometry::detail {

// A profile as a frame places it along a spine.
struct FramedProfile {
  ProfileCopies copies;
  // The profile keeps its angle to the plane of the path, within the sweep's
  // tolerance: what the plane's normal as a constant binormal sweeps.
  bool steady = false;
};

// The profile's size at an arc length of the spine, about the path: 1 where
// it lies, 0 where it has shrunk to a point. None: 1 all along.
using SizeAlong = std::function<double(double)>;

// The motion that takes the profile from where it lies to an arc length.
using MotionAlong = std::function<gp_Trsf(double)>;

// The profile (its loops, the first the outer one), which lies at arc length
// `at` of the spine, placed along it by `mode` as pipe_shell() sweeps it
// within `tolerance`. None where no copy can fold in a bend (the profile
// square to the path everywhere and well inside every bend), where the mode's
// frames cannot be told, and for a profile at a corner of the spine.
std::optional<FramedProfile> framed_profile(const Spine& spine, double at, const PipeMode& mode,
                                            const std::vector<NamedWire>& loops, double tolerance,
                                            const SizeAlong& size = {});

// The same for a profile moved along the spine by `motion`, which keeps its
// angle to the path (the screw motion along a helix).
std::optional<FramedProfile> moved_profile(const Spine& spine, double at, const MotionAlong& motion,
                                           const std::vector<NamedWire>& loops, double tolerance);

// (mitcad#7407) The motion that takes a section of a loft from where it lies
// to the end of the spine, as the kernel's pipe shell in `mode` carries it
// there within `tolerance`. None where the frames cannot be told.
std::optional<gp_Trsf> carried_to_end(const Spine& spine, const PipeMode& mode, const TopoDS_Wire& section,
                                      double tolerance);

// Whether the mode's frames keep the profile's angle to the path all along
// (their main direction is the path's own).
bool keeps_angle(const PipeMode& mode);

// (mitcad#7065) Where a solid loft through `sections` (wires, or a vertex
// first or last) along the spine passes through itself in a bend: looked for
// at the sections square to the spine (where the mode keeps their angle to
// it), and between the sections at copies of their outline as the kernel's
// pipe shell in `mode`, within `tolerance`, blends and places them. The bend
// is the worst whose center a section or such a copy reaches past there. None
// where they go on along the spine everywhere, and where the copies cannot be
// told.
std::optional<BendFold> fold_between_sections(const Spine& spine, const PipeMode& mode,
                                              const std::vector<TopoDS_Shape>& sections, double tolerance);

// Where the profile so placed folds in a bend of the path (fold_in_bend); none
// where it does not, or was not placed.
std::optional<BendFold> fold_of(const std::optional<FramedProfile>& framed);

} // namespace mitcad::geometry::detail
