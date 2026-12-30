// SPDX-License-Identifier: MIT
#pragma once

// Extrusion of sketch profiles into solids with named faces.

#include <cstddef>
#include <optional>
#include <string>
#include <vector>

#include <gp_Dir.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/target.hpp"
#include "mitcad/geometry/wall_taper.hpp"

namespace mitcad::geometry {

// The regions swept along `direction` between the offsets `start` and `end`
// from the sketch plane (start < end; e.g. -d/2 and d/2 for a symmetric
// extent). Faces are named after `feature`:
//   <feature>:side(<segment>)  swept from a profile segment
//   <feature>:start(<region>)  the cap at `start`
//   <feature>:end(<region>)    the cap at `end`
// Several regions are fused; touching regions become one solid whose merged
// faces carry the names of all of them. The result may hold several solids.
struct ExtrudeSpec {
  std::string feature;
  Frame frame;
  std::vector<Region> regions;
  gp_Dir direction{0.0, 0.0, 1.0};
  double start = 0.0;
  double end = 0.0;
};

// Throws std::exception subclasses on invalid input or kernel failure, as do
// all operations of the geometry library.
ShapePtr extrude(const ExtrudeSpec& spec);

// Where a thin extrusion's wall lies relative to the profile curves: on
// side 1 (outside a region, away from its material), centred on them, on
// side 2 (inside), or on both sides (`thickness` on side 1, `thickness2` on
// side 2; mitcad#463).
enum class WallLocation { Side1, Center, Side2, Both };

struct ThinWall {
  WallLocation location = WallLocation::Center;
  double thickness = 0.0;
  double thickness2 = 0.0; // side 2 of a wall on both sides
};

// One side of an extrusion: a distance from the start, or up to a target.
struct ExtrudeSide {
  std::optional<Target> target;
  // Without a target; > 0. One side of two may be negative (mitcad#765):
  // it ends on the other side's side, the solid is the other side's from
  // there on (tapered from the start as without it), and its cap there is
  // named as this side's far cap. Two distances add up to more than zero.
  double distance = 0.0;
  // Radians. A positive taper widens the profile away from the start: every
  // loop moves outwards from the material by t tan(taper) at distance t, so
  // the outer boundary grows and holes shrink.
  double taper = 0.0;
  // A thin extrusion sweeps walls along the profile curves instead of the
  // regions. Both sides are thin or neither.
  std::optional<ThinWall> thin;
  // Walls leaned one by one (Taper Edges, mitcad#3910): only the walls
  // listed lean, each by its own angle (as `taper`), the others stay
  // straight and `taper` leans none. Unset: every wall leans by `taper`.
  std::optional<WallTapers> walls;
  // Side two only (mitcad#6958, a symmetric extent up to an object): it has
  // no distance or target of its own but goes as far as side one along every
  // line of the sweep, side one mirrored about the start. Side one then runs
  // up to a target, turned towards it whichever side of the start it lies
  // on, and both sides have the same taper and wall. A target parallel to
  // the start gives the extrusion of a symmetric distance. Not from a curved
  // start face.
  bool mirrored = false;
};

// The extrude feature. Side one runs along `direction`, side two (two
// sides or symmetric) against it, both from the start: the profile plane
// moved by `start_offset` along the sketch normal, or the plane of `start`
// (a plane or a planar face; the profile is projected onto it along the
// sketch normal and needs no taper). A curved face as `start` (mitcad#1848:
// a cylinder, cone, sphere, torus or any other surface; with `extend` its
// surface continued past its edges) takes the profile projected onto it
// along the extrusion's direction, where the projection first reaches it
// from the profile's side of the face, moved by the start's offset along
// the sketch normal: each side then runs from that surface by its distance
// (every line along the extrusion through the profile the same length) or
// up to its target, without a taper. The face must lie under the whole
// profile.
//
// Faces are named after `feature`:
//   side(<segment>)            swept from a profile segment
//   outer(<segment>), inner(<segment>)
//                              the wall faces of a thin extrusion, on side 1
//                              and side 2 of the curve
//   start(<region>)            one side: the cap at the start; two sides:
//                              the far cap of side one (`startFaces` in .f3d)
//   end(<region>)              the far cap (of side two with two sides); the
//                              faces of a target where it ends
//   mid(<region>)              what remains of the start cap between two
//                              sides of different shape
// A side face that a taper bends at the start is two pieces (#0, #1).
// Regions that fill holes of others are swept as one area (mitcad#6080): its
// caps hold the names of all of them, and the curves between them sweep no
// face. Regions that share a piece of a curve make the solid the one region
// of their outline makes, for every extent (mitcad#7819): a cap or a side in
// one piece holds the names of all its pieces, and where an object ends the
// regions at different faces each of those holds the names of the regions
// that end there.
struct ExtrudeFeatureSpec {
  std::string feature;
  Frame frame;
  std::vector<Region> regions;
  gp_Dir direction{0.0, 0.0, 1.0};
  double start_offset = 0.0;
  std::optional<Target> start;
  ExtrudeSide side1;
  std::optional<ExtrudeSide> side2;
  // A one-sided extrusion up to an object goes toward the object moved by
  // the target's offset, as before mitcad#6978, not toward the object where
  // it lies itself: an extrusion set to go away from the object, its offset
  // longer than the way back, keeps going away and ends the rest of the
  // offset ahead. For designs saved then (mitcad#7491).
  bool direction_by_offset = false;
  // Thin walls along chains of sketch curves (mitcad#463), beside the walls
  // of the regions' boundaries; only for a thin extrusion. Each chain holds
  // its curves in order, each running along it, open or closed;
  // `chain_keys` holds each chain's key for its caps (`r{c1,c2}`). A closed
  // chain's side 1 lies outside the area it encloses, as a region's; an
  // open chain's side 1 lies to its right as it runs (the sketch normal
  // up), side 2 to its left, and its ends are square to it. Faces along the
  // curves: outer(<curve>) on side 1, inner(<curve>) on side 2;
  // tip0(<curve>) and tip1(<curve>) at an open chain's start (on its first
  // curve) and its end (its last).
  std::vector<Path> chains;
  std::vector<std::string> chain_keys;
};

ShapePtr extrude_feature(const ExtrudeFeatureSpec& spec);

// The parts of one extrusion (each profile region's solid) in groups that
// may touch, as indices into `parts`: extrude_feature fuses the parts of a
// group and leaves the groups apart (mitcad#2719). Parts whose boxes meet
// share a group; with `straight` (walls along the direction alone, no
// taper and no thin walls: the parts lie over regions that share no area)
// only when their edges may meet as well: their boxes do, and two straight
// edges come within their tolerances of each other (mitcad#6127), so that
// the nested regions of a detailed drawing are not all fused (mitcad#5889).
std::vector<std::vector<std::size_t>> extrude_part_groups(const std::vector<ShapePtr>& parts, bool straight);

} // namespace mitcad::geometry
