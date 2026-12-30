// SPDX-License-Identifier: MIT
#pragma once

// A planar face of a body extruded as a profile (mitcad#535): Extrude
// with a body face instead of sketch regions.

#include <optional>
#include <string>

#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/target.hpp"
#include "mitcad/geometry/wall_taper.hpp"

namespace mitcad::geometry {

// The face `face` of the body (one face, planar, with a surface) swept
// along its outward normal (against it when `reversed`): its bounded area
// with its holes, from the face moved `start_offset` along the outward
// normal, `distance1` along the sweep and, with `distance2`, that much
// against it (both > 0, or one of the two negative, as an extrusion's two
// sides may be, mitcad#765: the solid then lies between the two ends only;
// `distance1 + distance2 > 0`). The body is left as it is: the prism shares
// none of its sub-shapes.
//
// mitcad#541: with `direction` the sweep goes along it (against it when
// `reversed`) instead of the normal, the distances measured along it; it
// may not lie in the face's plane. `taper1` and `taper2` (radians, each
// side's) lean the sides as an extrusion's taper does: positive widens the
// face away from it (its outside grows, its holes shrink), along a
// direction by t tan(taper) in the face's plane at distance t. A face that
// is not planar (a curved face) needs a direction, and takes no taper and
// no start offset: its prism along the direction.
//
// mitcad#2033: with `target1` side one runs up to that target instead of
// `distance1` (which is then not used), and with `target2` side two (two
// sides: `distance2` or `target2`) up to its own, as a side of an extrusion
// of sketch profiles does (see Target: a plane, a face or a body, moved by
// its offset): the face's prism past the target, trimmed where it reaches
// it. One side alone of a planar face goes toward its target: a target
// wholly behind the start, where it lies without its offset, turns the sweep
// round (mitcad#6987). The other side may be a distance, negative too (it ends on the
// target's side). A side up to a target takes a taper only along the face's
// normal; a curved face's side has no taper and no start offset.
//
// mitcad#6958: with `mirrored` (two sides; `distance2` and `target2` unset)
// side one runs up to `target1`, turned towards it whichever side of the
// face it lies on, and side two as far along every line of the sweep, as
// ExtrudeSide::mirrored. Only a planar face.
//
// Faces are named after `feature`, as an extrusion's:
//   side(<edge>)   swept from an edge of the face, by the edge's name in
//                  the body; an edge without a name (a surface body's free
//                  edge) by its index among the face's edges
//   start(<key>)   one side: the cap at the start; two sides: the far cap
//                  of side one
//   end(<key>)     the far cap (of side two with two sides); the faces of a
//                  target where a side ends are named as its far cap
//   mid(<key>)     two sides built apart (a taper or a target): what
//                  remains of the face between them
// `key` is the face reference the feature stores (`face` is that reference
// as found in the body now).
//
// mitcad#3903: with `profile_offset` the face's area is offset in its plane
// before it is swept, as a sketch profile's profile offset is
// (profile_offset.hpp): positive grows it (its outside moves out, its holes
// shrink, a hole it closes goes), negative shrinks it (its outside moves in,
// its holes grow), sharp corners where the moved edges meet. Each side is
// named after the edge of the face it comes from, as without an offset, so
// the names stay. Only a planar face; an inward offset that leaves nothing
// of the face or splits it into pieces is refused in words. A target and
// To Next reach the offset face.
struct FaceExtrudeSpec {
  std::string feature;
  std::string face;
  std::string key;
  bool reversed = false;
  double start_offset = 0.0;
  double distance1 = 0.0;
  std::optional<double> distance2;
  std::optional<gp_Dir> direction;
  double taper1 = 0.0;
  double taper2 = 0.0;
  // Each side's walls leaned one by one (Taper Edges, mitcad#3910): only
  // the walls listed (`side(<edge>)`) lean, each by its own angle, the
  // others stay straight and `taper1` or `taper2` leans none. A planar
  // face's only.
  std::optional<WallTapers> walls1;
  std::optional<WallTapers> walls2;
  std::optional<Target> target1;
  std::optional<Target> target2;
  double profile_offset = 0.0;
  bool mirrored = false;
  // One side alone keeps the way it is set to go and never turns round to
  // its target, as before mitcad#6987: up to a target behind the face with
  // an offset longer than the way to it, it ends the rest of the offset in
  // front of the face. For designs saved then (mitcad#7495).
  bool direction_by_offset = false;
};

ShapePtr extrude_face(const Shape& body, const FaceExtrudeSpec& spec);

} // namespace mitcad::geometry
