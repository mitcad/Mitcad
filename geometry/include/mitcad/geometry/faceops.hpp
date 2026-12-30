// SPDX-License-Identifier: MIT
#pragma once

// Operations on named faces of a body: shell, draft, offset (press pull),
// delete and replace. Failures that come from an option the
// geometry kernel lacks throw with a message starting "unsupported:".

#include <array>
#include <optional>
#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"

namespace mitcad::geometry {

// A face whose wall has a thickness of its own (mitcad#2443): `inside` and
// `outside` in place of the shell's, each greater than zero exactly where
// the shell's is.
struct ShellFace {
  std::string face;
  double inside = 0.0;
  double outside = 0.0;
};

// Removed faces (none: a closed void), and the wall thickness inside and
// outside the body's surface (one may be zero). Rounded joins outer corners
// with arcs (a rounded offset), else they stay sharp. `own` are faces whose
// wall has a thickness of its own; the rest keep the shell's.
struct ShellSpec {
  std::vector<std::string> faces;
  double inside = 0.0;
  double outside = 0.0;
  bool tangent_chain = true;
  bool rounded = false;
  std::vector<ShellFace> own;
};

// Hollows the body. The outside of the wall keeps the names of the body's
// faces; the new faces are named after `feature`:
//   <feature>:offset(<face>)      the inside of the wall along a face
//   <feature>:offset_cap(<face>)  the end of the wall where a removed face was
//                                 (offset_cap(<edge>) when it comes from an edge)
//   <feature>:offset(<edge>), <feature>:offset(<vertex>)  rounded joins
// Where the faces left fall apart into groups once the removed faces are
// gone (blind holes cut into a removed top: no edge joins their faces to
// the sides), the geometry kernel's wall of each group is built on its own,
// the other groups' faces left out without closing the wall there (port
// patch 3991), and the walls are joined and kept within the body (outside
// it for an outside wall); walls that do not meet in one piece are refused
// in words, the body would come apart (mitcad#2968). A boss standing on a
// removed face is such a group; its inside wall ends inside its rim
// (mitcad#3991; sharp joins only).
// Where the geometry kernel's offset fails (a crash inside it counts as a
// failure, mitcad#2968; where the kernel fails or crashes inside the cavity
// too, its first failure stands, in words), the inside wall is the body less
// a cavity (mitcad#1233): the parts of the body no thicker than the wall
// (under a face no further from a removed face than the wall, a plate
// between two faces no further apart than twice the wall) stay solid with
// their own faces, and roundings tighter than the wall are run past. The
// result's notes name the faces whose inside of the wall is missing: "the
// wall does not fit under face …; it is left solid there", or "the inside
// of the wall runs past face …". Where the wall fits under no face, the
// shell fails with that message. Where the offsets of faces that do not
// meet cross each other (the walls of holes nearer to each other than twice
// the wall), the cavity is the part of the offset on the inside of all its
// faces (mitcad#2968), also where the kernel's closed offset itself
// succeeds with its faces crossing (a closed shell); a cavity that leaves the body solid further than
// twice the wall from every face whose wall it has is no shell, and the
// kernel's failure stands.
//
// A wall built any way whose faces cross each other away from their edges is
// not kept, although the kernel's checker passes it (mitcad#6761,
// wall_crossing.hpp): the kernel's own wall gives way to the cavity, and
// where that is no sound wall either the shell is refused, the faces whose
// walls they are painted. A wall with faces that cannot be drawn (no
// triangles can be made of them) is kept with a note on those faces, and so
// is one whose check did not finish, with a note that says so (mitcad#7333).
//
// Faces with a thickness of their own (mitcad#2443) are offset by it in the
// geometry kernel's own offset (a thickness for each face). The kernel
// offsets faces that meet smoothly as one, and in a rounded shell also the
// faces a rounding joins where the rounding cannot run from one thickness
// to the other (it can along a straight edge where neither face turns,
// along a circle about whose axis both turn, and round a corner of three
// faces square to each other; mitcad#2488): such faces take one thickness.
// With the tangent chain the faces tangent to one with its own thickness
// take it too; a face joined so to one of another thickness is refused,
// the faces painted. The
// cavity above is not built for such a shell (it has one thickness): where
// the kernel's offset fails, the shell fails, and where it succeeds at the
// shell's thickness alone, the error paints the faces whose own thickness
// the neighbouring walls cannot meet.
//
// With `tangent_chain`, a chain that reaches every face of the body is
// refused in words that name it; one that removes more than half of the
// body's faces makes a failure of the shell say so, the faces left painted
// and the shell's own failure in the detail (mitcad#3070). Where such a
// chain leaves many groups of faces that share no edge, a group no larger
// than twice the wall, or a face that meets one it took almost smoothly, the
// cavity above is not tried once the geometry kernel's wall fails: the shell
// says so at once (mitcad#7190).
ShapePtr shell(const std::string& feature, const Shape& body, const ShellSpec& spec);

// Tilts the faces about their intersection with the fixed plane by `angle`.
// The pull direction is the plane's normal, or for a face of a body the
// direction into the material (against the face's outward normal), reversed
// by `flip`; a positive angle removes material on the pull side. With
// `angle2` the faces are split at the fixed plane and their other side
// tilts by `angle2` against the pull direction (symmetric and two-angle
// drafts). The faces keep their names; split pieces get "#k".
// With `fixed_edges` (one straight edge per face reference, in their order,
// mitcad#2834) each face turns about its own fixed edge instead, so that it
// makes `angle` with the pull direction; the plane then gives only the pull
// direction (no `angle2`).
// With `parting_edges` (mitcad#4618: a parting line, one or more edges,
// curved and non-planar ones too) the faces are drafted from the parting
// line: each is replaced by the surface through its parting edges whose
// ruled surface makes `angle` with the pull direction (leaning into the material
// along it for a positive angle: material is removed on the pull side of
// the parting line and added on the other), trimmed by its neighbours as
// Replace Face trims. `faces` empty: at each edge the face on its pull side,
// or with `other_side` the face on the other side; given, each face must
// border the parting line. Tangent Chain (faces not given) carries the
// parting line on along the edges that continue it smoothly. Where every
// face is planar and its parting edges straight and on one line, the draft
// is the one about those edges (as `fixed_edges` drafts). The plane, or
// `pull` where given, gives only the pull direction (no `angle2`, no
// `fixed_edges`).
// With `pull` (mitcad#4619: an axis, an edge or a plane picked for it) the
// pull direction is that vector, before `flip`, whatever the plane's normal;
// the faces still turn about the plane or their fixed edges, or are drafted
// from their parting line. A draft on
// both sides of the plane needs it to cross the plane.
// With `move_parting_line` (mitcad#5972: the Draft command's Move Parting
// Line; about the plane only, refused with `fixed_edges` or
// `parting_edges`) the faces of each side turn about the plane parallel to
// the fixed plane through their farthest point along that side's pull
// direction (measured over all the side's drafted faces, their tangent
// chain with them, so that they stay flush): they keep their size at that
// far end and lean out towards the fixed plane by the angle. One-sided,
// about the faces' far end along the pull direction. On both sides, where
// the sides grow by different amounts (unequal lengths either side of the
// plane, or two angles), they meet at the fixed plane with a step face
// lying in it, named `<feature>:step`.
struct DraftSpec {
  std::vector<std::string> faces;
  Tool plane; // Plane or Face
  double angle = 0.0;
  std::optional<double> angle2;
  bool flip = false;
  bool tangent_chain = true;
  std::vector<std::string> fixed_edges;
  std::vector<std::string> parting_edges;
  bool other_side = false;
  std::optional<std::array<double, 3>> pull;
  bool move_parting_line = false;
};

ShapePtr draft(const std::string& feature, const Shape& body, const DraftSpec& spec);

// Moves the faces along their normals by `distance` (positive out of the
// material); neighbouring faces extend or shorten along their own surfaces.
// The faces keep their names. Where a moved face continues smoothly into a
// face that stays (a piece of a split face beside the other pieces, or a
// face tangent to it) and the neighbours cannot follow, the seam becomes a
// step (mitcad#1928): the faces it runs into smoothly are offset with it,
// and only the region at the moved faces, cut off at the seams along their
// normals, is removed from the body or added to it. The step's faces are
// <feature>:step(<moved face>) ("#k" for several); where the step cannot
// be made the offset fails saying so. With `tangent_chain` (mitcad#2438)
// the faces joined to the listed ones through smooth edges move with them,
// grown as replace_faces grows its faces. Planar faces in one plane
// (mitcad#2548) end on the level of another planar face of the body where
// they come within 1e-6 mm of it and cross the body's other faces as Move
// Face's do (move_faces_rigidly): flush with the side of the base under a
// raised block's end, or past it, the overhang's underside named
// <feature>:step(<moved face>). A face on the offset of a surface continuous
// only in its first derivative, which the kernel counts as only C0 (a
// shelled merged loft's inner wall), is split at its creases first and
// comes out in those pieces ("#k"; mitcad#2546). Planar faces moved so
// are checked in the result (mitcad#2981): a body whose moved face is not
// in its plane moved by the distance (or, moved out, is gone where the body
// had no material) is refused in words, never returned. A planar face moved
// out past the furthest point of a ball beside it (or of a ring whose axis
// is its normal) is refused in words before the offset (mitcad#2968): that
// face cannot be extended to meet it (a ball's flat cap moved out past the
// ball's top). Where the offset of the body (and, for planar faces, the
// move across a step) cannot keep the body's topology, the regions the
// faces enclose with the faces around them follow them (mitcad#3469): a
// chamfer offset past the round wall it meets is taken away and the hole
// filled where it was; a slanted wall offset past a small notch beside its
// end takes the notch's faces away.
ShapePtr offset_faces(const std::string& feature, const Shape& body,
                      const std::vector<std::string>& faces, double distance,
                      bool tangent_chain = false);

// Removes the faces and heals the body by extending the neighbouring faces
// until they close the gap; fails when they cannot.
ShapePtr delete_faces(const std::string& feature, const Shape& body,
                      const std::vector<std::string>& faces);

// Replaces the faces with the target (a plane, a face of a body or all
// faces of a body): the neighbours extend or shorten along their own
// surfaces to it. Planar faces onto a plane or a planar face move there;
// otherwise the region between the faces and the target, closed by the
// neighbours continued along their surfaces and by the target continued
// along its own (one face), is added to the body or removed from it. The
// new face is <feature>:replace(<face>) (pieces "#k"); the neighbours keep
// their names.
//
// Mitcad's own rules: a face between the
// target on both sides goes to the nearer side (the smaller region), and a
// region that would reach past the body's other faces does not count.
ShapePtr replace_faces(const std::string& feature, const Shape& body,
                       const std::vector<std::string>& faces, const Tool& target,
                       bool tangent_chain = true);

// Solid offsets (mitcad#2928): the solid body grown by `distance` (mm,
// greater than zero) on every side, as a Combine cut's clearance grows its
// tools. Every face moves along its normal out of the material by the
// distance and the faces beside it extend along their own surfaces, so the
// edges stay sharp (a 10 mm pin grown by 0.15 mm is a 10.3 mm pin 0.3 mm
// longer); each solid of a body of several is grown on its own. The faces
// keep their names; a face the offset makes from an edge or a vertex is
// <feature>:offset(<edge or vertex>). A body without a solid and an offset
// whose faces do not close up are errors. The body is left as it is.
ShapePtr offset_solid(const std::string& feature, const Shape& body, double distance);

// Replace face whose tangent chain is carried along (mitcad#4429): the
// faces replaced (flat, in one plane parallel to the target: a plane, a
// flat face or a body whose faces are all in one plane) move onto the
// target, and the faces joined to them through smooth edges (the tangent
// chain of replace_faces) move with them by the same translation instead
// of being replaced by the target: a block's top with its long edges
// rounded, replaced by a plane above it, comes out with its rounds raised
// with the top and the sides tangent to the rounds extended up to them
// (a side parallel to the motion moved along itself is the same side,
// longer). The neighbours outside the chain extend or shorten as Move
// Face's do (move_faces_rigidly). The faces replaced are named
// <feature>:replace(<face>) as replace_faces names them; the chain's other
// faces and the neighbours keep their names. Where the chain adds no face,
// the result is replace_faces' without the chain. Faces replaced that are
// not flat, not parallel to the target or not in one plane are refused in
// words.
ShapePtr replace_faces_carrying_tangent(const std::string& feature, const Shape& body,
                                        const std::vector<std::string>& faces, const Tool& target);

// Offset of faces carrying its tangent chain (mitcad#4531): the faces move
// as offset_faces moves them, and with them the faces joined to them
// through smooth edges that run along the direction every chosen face runs
// along (a plane through it, a cylinder about an axis along it, a side
// extruded along it), grown on through such faces: the walls of an
// outline's pocket round its corners, beside a chosen wall and its corner
// roundings. The faces beyond the chain's smooth edges that run across
// that direction (the roundings along a pocket's rim and at its foot)
// stay roundings of their own radius between the moved face and the face
// on their other side, which stays (the top, the floor): they are taken
// away first (their neighbours grown until they meet, as Delete Face
// does), the chain is offset, and the edges where they were are rounded
// again at their radius, the new faces named as they were. The faces keep
// their names. Where the chosen faces share no direction they run along
// (planes all parallel, a sphere), they move alone, as offset_faces moves
// them; where the chain adds no face and no rounding is beside it, the
// result is offset_faces'. A face beside the chain that runs across the
// direction and is no rounding of one radius between two faces, and
// roundings that cannot be taken away or made again, are refused in words.
ShapePtr offset_faces_carrying_tangent(const std::string& feature, const Shape& body,
                                       const std::vector<std::string>& faces, double distance);

// Offset of faces alone with the roundings beside them kept (mitcad#7919,
// Linear Dimension and Radial Dimension): the faces move as offset_faces
// moves them without the tangent chain, a cylinder's together with the faces
// on the same cylinder it is joined to (the two halves a file may store a
// bore's wall as). The roundings they run smoothly into (round a flat face,
// along a bore's rim, at a boss's foot) stay roundings of their own radius
// between the moved face and the face on their other side, taken away and
// made again as offset_faces_carrying_tangent does. The faces keep their
// names. A piece of a flat face beside its other piece in the same plane
// moves alone, a step between them. A round face joined smoothly to faces
// that run along its axis (a rounding of an edge, a slot's end) is refused in
// words: it keeps its axis only if those move too.
ShapePtr offset_faces_keeping_rounds(const std::string& feature, const Shape& body,
                                     const std::vector<std::string>& faces, double distance);

} // namespace mitcad::geometry
