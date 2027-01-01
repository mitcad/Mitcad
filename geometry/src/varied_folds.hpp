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

#include <array>
#include <cstddef>
#include <optional>
#include <vector>

#include <TopoDS_Edge.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Quaternion.hxx>
#include <gp_XYZ.hxx>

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
  // (mitcad#8102) Once round a closed path: the last copy lies on the first.
  bool around = false;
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

// (mitcad#8093) The normal of the plane the edges of open curves lie in: that
// of `plane` where they lie in it, else `along`, the path's direction where
// they are swept from.
gp_Dir normal_of_curves(const std::vector<TopoDS_Edge>& edges, const gp_Pln& plane, const gp_Dir& along);

// (mitcad#8093) Where open curves that keep their size and their angle to the
// spine, from where they lie at arc length `at` of it, run backwards in one of
// its bends. `normal`: normal_of_curves().
std::optional<BendFold> fold_of_curves(const Spine& spine, double at, const std::vector<TopoDS_Edge>& edges,
                                       const gp_Dir& normal);

// (mitcad#8093) The walls that open curves sweep, as triangles between points
// of one copy of the curves and of the next. Open curves bound no area, so
// two of their copies need not meet where the walls pass through each other
// (crossings_between() looks at the areas inside the copies' outlines).
class WallTriangles {
public:
  // The walls through the copies. Walls added later may go on from any copy of
  // those before.
  void add(const ProfileCopies& copies);

  // The path's point where two stretches of the walls pass through each other;
  // none where no two do. Stretches that share a copy are not compared:
  // fold_in_bend() tells whether the walls turn back at one.
  std::optional<gp_Pnt> crossing() const;

private:
  struct Box {
    gp_XYZ low;
    gp_XYZ high;
  };
  struct Triangle {
    std::array<gp_Pnt, 3> corners;
    Box box;
  };
  // The walls from one copy to the next: the points of the two copies, the
  // path's point between them and the triangles.
  struct Slab {
    std::vector<gp_Pnt> from;
    std::vector<gp_Pnt> to;
    gp_Pnt at;
    std::vector<Triangle> triangles;
    Box box;
    // (mitcad#8200) Once round a closed path: the stretch that the last one ends
    // on, whatever curve of it each curve meets.
    std::optional<std::size_t> closes;
  };

  static Box box_of(const std::array<gp_Pnt, 3>& corners);
  static bool apart(const Box& a, const Box& b);
  static bool share_copy(const Slab& a, const Slab& b);
  static bool pierces(const gp_Pnt& p, const gp_Pnt& q, const Triangle& triangle);
  static bool cross(const Slab& a, const Slab& b);

  std::vector<Slab> m_slabs;
};

} // namespace mitcad::geometry::detail
