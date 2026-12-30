// SPDX-License-Identifier: MIT
#pragma once

// Where a sweep that turns or sizes its profile along the path (a twist, a
// taper, an end scale, guide rails) passes through itself (mitcad#7054). Such
// a sweep is lofted through copies of the profile, each in a plane of its
// own, and its solid is what the copies sweep over: it passes through itself
// exactly where two of them meet. In a bend that is where a copy reaches past
// the bend's center; elsewhere, where the path comes back to itself or turns
// at a corner. The kernel's check of the finished solid does not see it: one
// swept face may cross itself, and a solid turned inside out over most of its
// extent is valid. Internal to the geometry library.

#include <cstddef>
#include <optional>
#include <vector>

#include <TopoDS_Edge.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Quaternion.hxx>

#include "bend_reach.hpp"
#include "spine.hpp"

namespace mitcad::geometry::detail {

// The copies of a profile's outline along a spine, in order: the arc length
// of each, the path's frame there (z along the path, x carried along it
// without twisting), how far the copy is turned in it about the path (one
// copy to the next, without jumps of a whole turn) and the copy's edges; none
// where the profile has shrunk to a point, which is the spine's point there.
struct ProfileCopies {
  const Spine* spine = nullptr;
  std::vector<double> stations;
  std::vector<gp_Ax3> frames;
  std::vector<double> angles;
  std::vector<std::vector<TopoDS_Edge>> edges;
  // The copy the others are made from, and the normal of its plane.
  std::size_t own = 0;
  gp_Dir normal;
  // (mitcad#7059) Where the copies' plane does not keep its angle to the path
  // (a frame that is not the path's own): how each copy is turned out of its
  // frame, turned by its angle, in that frame's axes; nothing at `own`. Empty:
  // no copy is. crossings_between() takes none.
  std::vector<gp_Quaternion> tilts;
  // How far (mm) past the center of a bend a copy still only touches it.
  double touch = kAxisTouch;
};

// The worst place where the copies run backwards in a bend, looked for at the
// copies and between them; none where the copies stay clear of the bends'
// centers or only touch one (`touch`).
std::optional<BendFold> fold_in_bend(const ProfileCopies& copies);

// (mitcad#7059) The worst bend whose center one of the copies reaches (within
// kAxisTouch) or reaches past; none where all stay clear.
std::optional<BendReach> bend_reached(const ProfileCopies& copies);

// (mitcad#7561) No point of any copy is farther than this from the path's
// point at the copy.
double widest_reach(const ProfileCopies& copies);

// Where the stretch from one copy to another passes through itself, or may.
struct CopyCrossings {
  // The copies to cut the stretch at so that no piece between two cuts
  // passes through itself. None: the stretch does not.
  std::vector<std::size_t> cuts;
  // Two copies meet: the stretch does pass through itself. Without it parts
  // of it only come near each other.
  bool proven = false;
  // Two copies next to each other meet (at a sharp corner of the path): no
  // cut helps.
  bool neighbours = false;
  // The path's point there.
  gp_Pnt at;
};

// The same for the stretch from copy `first` to copy `last`, which has no
// fold in a bend.
CopyCrossings crossings_between(const ProfileCopies& copies, std::size_t first, std::size_t last);

} // namespace mitcad::geometry::detail
