// SPDX-License-Identifier: MIT
#pragma once

// Surface modelling, surface sweeps (mitcad#455): surface bodies swept from
// chains of sketch curves (straight, about an axis, along a path, through
// sections) and a sweep's walls without its caps. None changes its inputs.
// Lengths are millimetres, angles radians.

#include <optional>
#include <string>
#include <vector>

#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The shape's faces but those of `feature` in one of the `roles` (a face
// named "<feature>:<role>", with a key or split pieces), as a surface body:
// one shell per shell of the shape (a compound of several), faces oriented
// as they were. The faces keep their names. Throws when no face is left.
ShapePtr open_faces(const Shape& shape, const std::string& feature, const std::vector<std::string>& roles);

// The chains (each one or more curves end to end in order, open or closed)
// moved by `shift` and swept straight from `-two` to `one` along
// `direction` (one + two > 0; either may be negative: 10 and -4 sweep from
// 4 to 10). Faces "<feature>:side(<curve>)".
ShapePtr extrude_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Vec& shift,
                       const gp_Dir& direction, double one, double two);

// A tapered surface extrusion of chains (mitcad#6980): extrude_sheet's with
// leaning walls. `one` runs along `direction`, `two` against it, from where
// the chains (moved by `shift`) lie; one of them may be negative (it ends on
// the other side's side), together they add up to more than zero. At the
// distance t along a side the curves lie moved sideways by t tan(taper), in
// the plane across `view`, seen against which left and right are told: the
// sketch normal for curves in a plane, the direction for curves that leave
// one. A chain's `left` says whether a positive taper moves it to its left
// as it runs (else to its right). Lines give planes; arcs across the view
// cones (extruded along it), other curves the surfaces ruled to their
// offsets. A wall that two sides bend is two pieces (#0, #1); two tapers
// that lean straight through the chains' plane give one. The angles in
// radians, less than a quarter turn. Throws in words where a wall folds, the
// walls cross each other, or a corner cannot be made.
struct SheetTaper {
  double one = 0.0;
  double two = 0.0;
  gp_Dir view{0.0, 0.0, 1.0};
  std::vector<bool> left; // one per chain
};
ShapePtr extrude_leaning_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Vec& shift,
                               const gp_Dir& direction, double one, double two, const SheetTaper& taper);

// The chains turned about `axis` by `angle1` (right hand about the axis
// direction) and `angle2` the other way; at most a full turn together.
// Faces "<feature>:side(<curve>)".
ShapePtr revolve_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Ax1& axis,
                       double angle1, double angle2);

// The chains swept along the path from where it crosses `plane` (the
// sketch's): `extent1` of the path after that point and `extent2` of the
// path before it (fractions; of the whole length on a closed path). The
// perpendicular orientation keeps the chains' angle to the path, the
// parallel one their direction. With a fixed `binormal` (mitcad#6994) the
// chains keep their angles to it and to the path's tangent, as a solid
// sweep's profile (SweepSpec::binormal): the perpendicular orientation only,
// along a path without corners that never runs along the binormal; anything
// else throws. Faces "<feature>:side(<curve>)" (#k pieces along the path's
// curves).
ShapePtr sweep_sheet(const std::string& feature, const std::vector<Path>& chains, const Path& path,
                     const gp_Pln& plane, double extent1, double extent2, SweepOrientation orientation,
                     const std::optional<gp_Dir>& binormal = std::nullopt);

// The chains swept with a sweep's options (mitcad#6975): `spec`'s path,
// extents, orientation, guide rails, guide surfaces, twist, taper and end
// scale, by the solid sweep's laws and rules (SweepSpec); `spec.frame` is the
// plane the chains lie in, its regions are not used, and a frame, a body face
// and points as profiles are not taken; a fixed binormal (mitcad#6994) only
// without the guides, twist, taper and end scale. A closed chain
// that bounds an area gives the walls the same profile's sweep has; an open
// one's copies are turned and sized as a profile's and lofted, one sheet per
// chain. An open chain's taper moves it out square to itself by
// s tan(taper) at distance s, away from the area between it and the line
// that joins its ends (from the path, for a chain that bounds none). Round a
// corner of the path (mitcad#7216) the taper carries on as a solid sweep's
// and the walls end in the plane that halves the corner, joined inside it by
// a step in that plane. Without any of the options: the sweep above. Faces
// "<feature>:side(<curve>)" (#k pieces).
ShapePtr sweep_sheet(const SweepSpec& spec, const std::vector<Path>& chains);

// A surface through the sections in order (each one chain; all open or all
// closed), smooth or `ruled`; `closed` runs on from the last section back
// to the first. Faces "<feature>:side(<curve>)" after the first section's
// curves. `merge_tangent` (Tangent Edges: Merge, mitcad#2162): each
// section's runs of tangent curves joined first, as a loft's (loft.hpp),
// a face per run named after its first curve.
ShapePtr loft_sheet(const std::string& feature, const std::vector<Path>& sections, bool ruled, bool closed,
                    bool merge_tangent = false);

// A surface helix's growth and flat ends (mitcad#1797), as the solid
// helix's (HelixSweepSpec): `growth` moves the chains out per turn along
// the direction from the axis towards their middle (a line from the axis
// gives a conical helicoid). Over a `*_transition` (radians) the pitch
// changes linearly between zero at the outer end and the full pitch, over
// a `*_flat` the chains turn without rising: the start's flat comes first,
// then its transition, the `revolutions` at the full pitch, the end's
// transition and flat. With ends the growth follows the rise.
struct HelixSheetOptions {
  double growth = 0.0;
  double start_flat = 0.0;
  double start_transition = 0.0;
  double end_transition = 0.0;
  double end_flat = 0.0;
};

// The chains (each open or closed) moved by the screw motion about `axis`
// that turns `revolutions` times right-handed about the axis direction
// (left-handed with `left_handed`) while it rises `pitch` per turn along
// it (mitcad#1777: a line gives a helicoid), with `options`' growth and
// ends (mitcad#1797: then by the solid helix's motion). Faces
// "<feature>:side(<curve>)".
ShapePtr helix_sheet(const std::string& feature, const std::vector<Path>& chains, const gp_Ax1& axis, double pitch,
                     double revolutions, bool left_handed, const HelixSheetOptions& options = HelixSheetOptions());

} // namespace mitcad::geometry
