// SPDX-License-Identifier: MIT
#pragma once

// Replace face for faces and targets of any surface type (P5): the region
// between the replaced faces and the target, closed by the neighbouring
// faces continued along their surfaces, is added to or removed from the
// body. Internal to the geometry library; faceops.cpp keeps its own path
// for planar faces and planar targets.

#include <exception>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <Bnd_Box.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"

#include "carried_past.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {

// Replaces the faces (indices into the body) with the target (a plane, a
// face of another body or another body's faces) and names the new face
// `name` (pieces "#k"); the neighbours keep their names. Faces already on
// the target stay as they are and take `name` (mitcad#5749: a modeled
// thread's crests on the plain hole replacing its grooves). Without
// `name_walls` the region's faces on the neighbours' continued surfaces
// get no names of their own: where the region's face merges with the
// neighbour it continues, the merged face has the neighbour's names, and
// one that faces the other way (the underside of an overhang) stays
// unnamed for the caller to name (mitcad#2548). With `trim_behind`, a
// region removed from the body ends at the faces the feature the faces end
// stands on (mitcad#2742): those that share edges with the neighbours on two
// or more of their surfaces, filled over the feature's foot, such as the
// curved wall a rib runs into. Of the region split by them only the pieces
// that hold a piece of the faces are removed; the material past them stays,
// and the region's faces on them take their names.
// With `whole_cells` (mitcad#3852) it throws, before the body changes,
// unless each region added or removed lies wholly outside or wholly inside
// the body (measured to a relative 1e-9 of its volume), none reaches past
// the body's other faces and none is divided by faces behind it.
// With `along_curves` (mitcad#6385) a neighbour on a surface of linear
// extrusion whose curve ends (a pad's or a pocket's side on a piece of a
// sketch spline) is continued along its curve too, past the curve's ends
// with matching tangents; without it such a neighbour ends where its curve
// does. With `cells_together` (mitcad#6822; not with `trim_behind`) the same
// region is found and joined with less work, for a target whose faces
// divide it into several cells (the drafted surfaces of a pocket's walls,
// crossing at its corners): a cell none of the body's faces beyond the
// division reaches is placed by one point instead of by a boolean operation
// with the whole body, one no piece of the faces can take is not placed at
// all, and the cells go into the join and the cut as one argument, those
// face to face as one solid. The division, the join and the cut run in
// parallel. Where no region lies between the faces and the target it throws
// NoRegion.
ShapePtr replace_by_slab(const Shape& body, const std::vector<int>& faces, const Tool& target,
                         const std::string& name, bool name_walls = true, bool trim_behind = false,
                         bool whole_cells = false, bool along_curves = false, bool cells_together = false);

// replace_by_slab's error where no region lies between the faces and the
// target ("the target does not meet the body where the faces are"), for a
// caller that tries again another way (mitcad#6385).
struct NoRegion : std::runtime_error {
  using std::runtime_error::runtime_error;
};

// replace_by_slab's error where the region between the faces and the target
// is the whole body, so that nothing is left of it ("the target removes the
// whole body"): Move Face, which has no target, says it in words of its own
// (mitcad#7151).
struct WholeBodyRemoved : std::runtime_error {
  using std::runtime_error::runtime_error;
};

// The face's surface continued past its edges until it crosses `around`, as
// replace_by_slab continues a target of one face and the neighbours (a
// B-spline that runs straight one way only half the way to where its
// straight lines come together, mitcad#5871); the face itself where the
// surface cannot be continued. For a target of several faces, which
// replace_by_slab takes as they are (mitcad#6032: the drafted surfaces of
// a parting line's chains that meet at corners, each continued past its
// chain's ends to cross its neighbours'). With `along_curve` as
// replace_by_slab continues a neighbour with `along_curves`.
TopoDS_Face continued_face(const TopoDS_Face& face, const Bnd_Box& around, bool along_curve = false);

// Planar faces moved along their normal across the body's other faces
// (mitcad#2548): a raised block's end moved flush with the side of the
// base it stands on, or past it. The faces' own rebuild (Move Face's
// move_faces_rigidly, Offset Face's offset of the body) keeps the body's
// topology: the neighbour under the block would have to lose a boundary
// there, so it cannot. Here the region between the faces and their new
// place, closed by the neighbouring faces continued along their surfaces
// (replace_by_slab's cells), is added to the body (a move out of the
// material) or removed from it (into it), and the faces around are
// trimmed where they meet or cross. Moved into the material past the faces
// the feature they end stands on (a rib's end moved into the curved wall
// the rib joins, mitcad#2742), the feature ends at those faces: the region
// removed stops there (replace_by_slab's `trim_behind`), the faces behind
// stay whole, and what is left of the moved faces is where they were moved
// to (nothing where all of them pass behind those faces).

// How near two parallel planes must lie to be one level (mm): a face moved
// within this of the level of another planar face of the body lands on it
// (a typed distance rounded in its last digits).
constexpr double kPlanarLevel = 1.0e-6;

// The plane the faces lie in when the move along their normal applies:
// all planar, in one plane (within kPlanarLevel), facing one way, and
// `motion` along that plane's normal (either way). Null otherwise.
std::optional<gp_Pln> movable_plane(const Shape& body, const std::vector<int>& faces, const gp_Vec& motion);

// `motion` made to end exactly on the level of a planar face of the body
// (not one of `faces`) parallel to `plane` where it ends within
// kPlanarLevel of it (exactly there too); null where it ends on no such
// level. Faces that land on another face's level may join it, which their
// own rebuild cannot do: the callers try move_planar_faces first there.
std::optional<gp_Vec> landing_motion(const Shape& body, const std::vector<int>& faces, const gp_Pln& plane,
                                     const gp_Vec& motion);

// The faces, all in `plane` (movable_plane), moved by `motion` along its
// normal through the region they sweep. The moved faces keep their names
// (a face that joins a coplanar face of the body holds both faces' names;
// pieces "#k"); the neighbours keep theirs; a face of the region that
// continues no face of the body (the underside of an overhang) is
// "<feature>:step(<face>)" after the first moved face. Throws when the
// region cannot be built or added, or the result is not a valid solid.
// With `whole_region` (mitcad#3852) only a region wholly inside or wholly
// outside the body is removed or added (replace_by_slab's whole cells): it
// throws, before the body changes, where the region reaches past the
// body's other faces or faces behind it divide it.
ShapePtr move_planar_faces(const Shape& body, const std::vector<int>& faces, const gp_Pln& plane,
                           const gp_Vec& motion, const std::string& feature, bool whole_region = false);

// The faces of a feature (a boss, a pocket, a rib) moved rigidly as a whole
// where the faces around cannot follow them along their surfaces
// (mitcad#2632, GitHub mitcad/Mitcad#769): a boss slid partly over the edge
// of the plate it stands on, whose top would have to lose a boundary there.
// The faces are removed (the faces around extended over where they were,
// as Delete Face does), the region between them and those extended faces
// (the boss above the plate's top, or a pocket's hollow below it) is moved
// by `motion` and added to the body again (or removed from it), and the
// faces around are trimmed where they meet. The moved faces and the faces
// around keep their names; a face of the moved region that is no face of
// the body (the underside of the part of a boss that overhangs) is
// "<feature>:step(<face>)" after the first moved face. A moved region that
// no longer touches the body (a boss carried off the concave face it stood
// on, over a flat that lies lower) is continued along its own faces'
// surfaces up to the body, as an extrusion up to the next face ends there,
// and a moved pocket that would close inside the body is continued up to
// its surface the same way (feature_joined, mitcad#5887). A boss whose
// continued faces meet the body over part of its foot only (moved partly
// over the body's edge) is continued down to the faces they meet there and
// ended on those faces' continuation past the edge (mitcad#5934). A
// floating boss with roundings is continued from its faces without them,
// a rounded foot rounded again where its walls meet the body (mitcad#5941).
// Throws NotAFeature where the faces around cannot close over the faces
// (they bound no feature), and a reason in words where the moved region,
// so continued, would still not meet the rest of the body (also where a
// rounded foot's faces cannot be continued or the foot cannot be rounded
// again), a moved pocket would still
// close inside the body, a moved face would end up inside it, or the
// result is not one valid solid.
class NotAFeature : public std::runtime_error {
public:
  using std::runtime_error::runtime_error;
};
ShapePtr move_feature_faces(const Shape& body, const std::vector<int>& faces, const gp_Trsf& motion,
                            const std::string& feature);

// move_feature_faces in its two steps, for a feature whose faces do not all
// move rigidly (move_faces.cpp: a single curved face of a boss moved past
// the edge of the plate it stands on, mitcad#2667, the boss stretched and
// not slid).
//
// The feature the faces bound, split off the body: `base` the body
// without it (the faces around extended over where the faces were, named
// as the body's), `added` the region of the body outside those extended
// faces (a boss; null where there is none) and `removed` the region
// inside them the body leaves empty (a pocket's hollow; null where there
// is none). Of these two only the faces' own faces carry names; their
// faces on the extended faces have none. `none` is the volume below which
// a region counts as none. Throws NotAFeature as move_feature_faces does.
struct FeatureRegion {
  ShapePtr base;
  ShapePtr added;
  ShapePtr removed;
  double none = 0.0;
};
FeatureRegion feature_region(const Shape& body, const std::vector<int>& faces);

// The region's base with `added` joined to it and `removed` cut from it
// (the region's parts as moved; either may be null): the faces around
// trimmed where they meet them. A face that is no face of the body (the
// underside of the part of a boss that overhangs) is
// "<feature>:step(<face>)" after the face `first_face`. Where `added` would
// not touch the base, or `removed` would leave a hollow closed inside it,
// the part is continued along its named faces' surfaces up to the base
// (mitcad#5887): the faces continued past the old foot (a pocket's opening)
// until they meet it, the base and the continued faces trimmed where they
// meet, the continued faces carrying the names of the faces they continue;
// a part that still meets the base is joined as it is. Where the continued
// faces of `added` meet the base over part of its foot only, the part past
// the base's edge ends on the continuation of the faces they meet, its
// underside a step face (mitcad#5934). Where `added` has roundings (faces
// other than planes that meet two faces tangentially, their normal turning
// from one to the other), its column is built from its faces without them;
// a rounding of its foot is made again where the continued walls meet the
// base, with the radius read from its face and its names, and roundings
// away from the foot are kept as they are (mitcad#5941). Throws a reason in
// words where the moved parts would no longer meet the rest of the body
// (the continued faces meet no face of it; with their own reason where a
// rounded foot's faces, continued, bound no column, or the foot cannot be
// rounded again), where `removed` would still leave a
// hollow closed inside the body (never kept), where one of `faces` would
// end up inside it, or where the result is not one valid solid.
ShapePtr feature_joined(const Shape& body, const FeatureRegion& region, const ShapePtr& added,
                        const ShapePtr& removed, const std::vector<int>& faces, int first_face,
                        const std::string& feature);

// Faces moved rigidly (`motion`) or offset along their normals (`offset`,
// out of the material; without a motion) where the faces around cannot
// follow them along their surfaces with the body's topology kept
// (mitcad#3469): a hole's wall and its chamfer moved away from a flat
// that cut into the hole, which leaves the wall a whole round and the flat
// a small face below it; a chamfer offset past the wall it meets, which
// takes the chamfer away and fills it. The faces and the faces around them
// (each continued along its surface) enclose regions of the body (a boss)
// or of its hollows (a hole, a pocket): those closed by them alone, with a
// moved face among their sides. Each such region is described by the side
// of each of these surfaces it lies on; at the faces' new place, the region
// on the same sides of the moved surfaces and of the surfaces around is the
// region's new place. The old regions are taken out (a hollow filled, a
// boss removed) and the new ones put in. The moved faces and the faces
// around keep their names (a moved face may vanish: the chamfer offset
// away); a face of no face's surface is "<feature>:step(<face>)" after the
// first moved face. Throws a reason in words where the faces enclose no
// such region, the result would split the body or leave none, or is not a
// valid solid. With `steps` (mitcad#5946), one line through it when the
// move ends, built or failed: each of its steps with its seconds and what it
// counted (the regions, the boolean operations with the body).
struct FaceMotion {
  std::optional<gp_Trsf> motion;
  double offset = 0.0;
};
ShapePtr move_through_region(const Shape& body, const std::vector<int>& faces, const FaceMotion& how,
                             const std::string& feature, void (*steps)(const std::string&) = nullptr);

// The result of `a`, or where `a` fails, of `b`: the faces' own rebuild and
// move_planar_faces, in the order that suits the motion. Where both fail,
// the failure of `a` (reported 0) or of `b` (1) is thrown, a refusal as
// carried past a smooth edge (CarriedPast) before either. A cancel request
// is never caught.
template <class A, class B>
ShapePtr first_of(A&& a, B&& b, int reported) {
  std::exception_ptr failures[2];
  try {
    return a();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception&) {
    failures[0] = std::current_exception();
  }
  try {
    // (mitcad#7098) Said where the operation is given up in `b`: `a`'s
    // failure stands where `b` fails too.
    const FailureSoFar so_far(reported == 0 || is_carried_past(failures[0]) ? failures[0]
                                                                                : std::exception_ptr());
    return b();
  } catch (const Cancelled&) {
    throw;
  } catch (const std::exception&) {
    failures[1] = std::current_exception();
  }
  // A way refused because it carried a face past the edge where it runs
  // smoothly into the next face: that reason first (mitcad#5838).
  for (const std::exception_ptr& failure : failures) {
    if (is_carried_past(failure)) {
      std::rethrow_exception(failure);
    }
  }
  std::rethrow_exception(failures[reported == 0 ? 0 : 1]);
}

// Move Face's rigid motion of faces given by their indices in the body
// (move_faces_rigidly in move_faces.hpp, which resolves names to them):
// replace_faces_carrying_tangent moves a tangent chain with it (mitcad#4429).
ShapePtr move_faces_rigidly(const std::string& feature, const Shape& body, const std::vector<int>& chosen,
                            const gp_Trsf& motion);

// A feature's faces moved or offset past the edge where the face the
// feature stands on runs smoothly into the next face (mitcad#5843, GitHub
// mitcad/Mitcad#1832; the refusal before it: carried_past.hpp).

// The features the faces `chosen` belong to, smallest first: for each face
// around them, the faces reached from them across their edges without
// crossing that face (a boss's faces from its end, not crossing the face
// the boss stands on), where those are not every other face of the body.
// (move_faces.cpp's stretched feature, mitcad#2667.)
std::vector<std::vector<int>> features_moving_with(const Shape& body, const std::vector<int>& chosen);

// How the faces move in the feature split off the body: `faces` (indices
// into `part`) moved or offset as the body's would be, the faces around
// them continued along their surfaces.
using PartFaceMotion = std::function<ShapePtr(const Shape& part, const std::vector<int>& faces)>;

// The faces `chosen` moved by `move` in the feature they end, and the
// feature trimmed by the body below it, as an extrusion up to the next face
// ends: a block standing on a curved face whose end is moved past the
// tangent edge where that face runs into a flat one meets the flat face
// there and follows the curved face before it. The feature (a boss:
// features_moving_with, split off by feature_region) gets its foot, the
// faces it has on the body's faces, replaced by a plane past it (the faces
// around the foot continued along their surfaces down to that plane,
// replace_by_slab), so that no face of the body is continued along its
// surface past its edge; then the faces are moved in it. Of that column the
// part outside the rest of the body that holds the feature as it was is
// joined to the body (feature_joined); it ends on the body's faces. Where
// it reaches the plane instead (the feature moved off the body's edge, over
// nothing), a plane further down is tried, down past the whole body. The
// feature's faces keep their names, its foot is the body's faces. Throws
// where the faces end no such feature, the column cannot be built or no
// face of the body closes it below.
ShapePtr feature_trimmed_by_body(const Shape& body, const std::vector<int>& chosen, const PartFaceMotion& move,
                                 const std::string& feature);

// The planar faces (indices into `part`) translated by `shift`, as Offset
// Face's offset of the body moves faces (faceops.cpp): each plane offset by
// the shift along its normal out of the material, the faces around
// continued to meet it. Move Face's way in the feature's column where the
// faces' rebuild gives no body the trim takes (mitcad#5843). Throws where a
// face is not flat or the offset fails.
ShapePtr planes_offset_by(const Shape& part, const std::vector<int>& faces, const gp_Vec& shift);

} // namespace mitcad::geometry::detail
