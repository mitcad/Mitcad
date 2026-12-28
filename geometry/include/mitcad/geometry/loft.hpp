// SPDX-License-Identifier: MIT
#pragma once

// Lofts (F3): solids through sections in order, smooth or ruled, open or
// closed, optionally along a centre line or through rails, with end
// conditions at the first and the last section. Lengths are millimetres,
// angles radians.

#include <optional>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// A sketch region, a face of a
// body (its outer loop, also of a face with holes, mitcad#1183) or a point
// (only first or last). Regions with holes (mitcad#3207) make a hollow loft:
// exactly two regions of one hole each, a solid with free ends, no rails, no
// centre line, open; the outer loops are lofted into the outside, the holes
// into the opening, which is cut out of it (its sides side(<segment>) after
// the holes' segments, the caps the rings left of the outside's); refused
// ("sections 1 and 2: unsupported: ...") through more sections, closed, along
// a centre line, through rails or with end conditions, and where the opening
// runs through the outer wall between the sections. Holes that cannot make a
// hollow loft (beside a region without one, a face or a point, two holes in
// a region, a surface loft) are left out (mitcad#5245): each region lofts its
// outer loop, solid across its holes. A chain (mitcad#2345): curves joined end to end,
// open or closed, a surface loft's section; a loft of chains has only
// chains, all open or all closed, and is a surface (`solid` false), its
// faces side(<curve>) after the first chain's curves as loft_sheet's. A
// loose chain of a body's edges (mitcad#2377) comes as a chain of their
// curves (curves_of), each named after its edge: side(E{...}).
struct LoftSection {
  enum class Kind { Region, Face, Point, Chain };
  Kind kind = Kind::Region;
  Frame frame;   // Region
  Region region; //
  ShapePtr body; // Face: a face name reference on the body
  std::string face;
  gp_Pnt point; // Point
  Path chain;   // Chain
  // Chain: the normal of the plane its curves lie in (a planar sketch's),
  // none for curves in space (a 3D sketch's, a curved face's sketch).
  std::optional<gp_Dir> normal;
  // Face: the face's one hole instead of its outer boundary, its edges
  // named as the boundary's are (Keep Opening, mitcad#5928: loft() sets it
  // for the opening's own loft); refused in words naming the section where
  // the face has no hole or several.
  bool opening = false;
};

// How the loft leaves its first section or reaches its last one. The
// "takeoff" is the derivative of the surface across the section, pointing
// from the section into the loft; over the span to the next section it is
// `weight` times a length (the stored bodies of the reference models
// follow the same measure):
// - Direction (a sketch region): at `angle` (|angle| < pi/2) from the
//   region's normal, tilted out of the region for a positive angle; the
//   distance between the sections' centres.
// - Tangent, Smooth (a face of a body): continuing each face next to the
//   section across its edge, tangent (G1) or also with its curvature (G2);
//   the mean distance between the sections' corresponding vertices.
// - PointTangent (a point): a rounded tip whose tangent plane is at right
//   angles to the line from the point to the next section's centre; each
//   point of that section's distance from the line.
// - Free and PointSharp impose nothing; with two sections the far end of
//   a condition follows Mitcad's rule for it (loft_skin.cpp, reference/sweeps-surfaces.md).
// - Perpendicular (mitcad#2345; a region, a face or a chain): at right
//   angles to a face the section lies on, the face `face` of `body`, or
//   without one the face the section lies on: a face section's own face,
//   a region's or a chain's plane. At every point of the section the
//   takeoff runs along the face's normal there, to the side of the next
//   section; at the section's corners as Direction's and Tangent's. On a
//   plane without a face it is Direction at angle 0 (the distance between
//   the sections' centres); on a face the mean distance between the
//   sections' corresponding vertices, as Tangent's. The section must lie on
//   the face within 0.01 mm; the surface meets the face at right angles
//   within 1e-6 rad all along the section. With rails (mitcad#2377) the
//   takeoff is as long as each rail's speed at its point (the rail's
//   point's derivative by the loft's parameter) and in between shared out
//   as the rails' bends are, the weight setting nothing (a side between two
//   points the sections share, with different edges between them, turns with
//   the rails about the line through the points, mitcad#7078); every rail must
//   leave the section along the face's normal (within 5e-7 rad), else the
//   loft is refused in words ("rail 1 leaves the start section 36.9
//   degrees off the face's normal; ...").
// - Tangent with rails (mitcad#2884): each rail eased into the takeoff
//   over the first third of the span to the next section (the rail plus
//   delta s t (1 - 3t)^2, delta the rail's velocity turned into the
//   takeoff's direction, as long as it, less the velocity), the rail
//   exactly after that; so the loft leaves the section tangent at the
//   rails too (loft_skin.cpp, reference/sweeps-surfaces.md).
// - Tangent at a chain of curves (mitcad#4438, Surface Loft's Tangent to
//   Face at a chain of a body's edges): `face` of `body`, along whose
//   boundary edges the chain runs (within 0.01 mm), continued across them:
//   at every point of the section the takeoff runs in the face's tangent
//   plane at right angles to the edge, out of the face; the mean distance
//   between the sections' corresponding vertices, as a face section's.
//   Without a face a chain's Tangent end is refused as a region's is (it
//   needs a face of a body as the section).
struct LoftEnd {
  enum class Kind { Free, Direction, Tangent, Smooth, PointSharp, PointTangent, Perpendicular };
  Kind kind = Kind::Free;
  double angle = 0.0;
  double weight = 1.0;
  // Perpendicular: the body of `face`; none: the section's own face or
  // plane. Tangent at a chain (mitcad#4438): the face to continue.
  ShapePtr body;
  std::string face;
  // (mitcad#2794) Direction at a section that is one whole circle: the
  // takeoff, and with two sections whose far one is a whole circle too and
  // free the far end's derivative, cubic in the angle between each two of
  // the circle's quarter points from its start, as the `.f3d` files' lofts
  // store them (loft_skin.cpp, by_quarters). False: the fields themselves,
  // so that round sections give a round loft.
  bool quarters = false;
};

// Faces: side(<key>) from the edges of the first section that is not a
// point (#k pieces), keyed by segment for a region and by edge name for a
// face; caps start(<key>) and end(<key>) keyed by the region or the face
// name. With merge_tangent a joined run of edges names its face after the
// run's first edge. A closed loft has no caps. Rails split the sections' edges where
// they meet them (their pieces #k); every rail must meet every section and
// run through them in order. End conditions and rails need an open, smooth
// loft without a centre line; rails need sections that are not points.
// Open chains take rails too (mitcad#3822): each rail meets every chain at
// the same vertex (an end too), the chains turned round to match.
// Along rails the loft stays at the points all its sections share
// (mitcad#7061: a wingtip's tip profile standing on the airfoil's trailing
// edge): the rails' bends fade out towards them, and an edge that all the
// sections share has no side face, the caps meeting along it. A point or an
// edge that only some neighbouring sections share holds the loft between
// those (mitcad#7066): the side along such an edge starts (or ends) at the
// last section that has it, and every side face is cut at that section, its
// pieces going on with one tangent plane. Between two shared points whose
// sections' edges differ the side has a face, which runs through every inner
// section with one tangent plane too (mitcad#7072).
struct LoftSpec {
  std::string feature;
  std::vector<LoftSection> sections;
  bool ruled = false;
  bool closed = false;
  bool solid = true; // false: a surface through the sections, the side faces only (a shell)
  Path centerline;   // empty: none
  std::vector<Path> rails;
  LoftEnd start;
  LoftEnd end;
  // Along a centre line (mitcad#543): how the sections turn along it, as a
  // sweep's frame (path_sweep.hpp, SweepSpec): the Frenet frame, towards an
  // auxiliary curve (the fraction rule with `curvilinear`) or about a
  // constant binormal; none: the sections keep their angle to the centre
  // line. Framed lofts are approximated within 1e-7 mm.
  bool frenet = false;
  Path auxiliary;
  bool curvilinear = false;
  std::optional<gp_Dir> constant_binormal;
  // Along a centre line (mitcad#547): the sections do not turn, they only
  // move along it (a sweep's parallel orientation); not with a frame.
  bool parallel = false;
  // Tangent Edges: Merge (mitcad#2162). Each section's runs of edges that
  // meet tangentially (within the model's angular tolerance, 1e-6 rad) are
  // joined into one edge each, by arc length within 1e-8 mm, so that the
  // side between them is one face, tangent-continuous across the former
  // joins; a section smooth all round becomes one closed edge, started at
  // the point matching the neighbouring section's start. Each joined edge
  // names its face after the first edge of its run (side(<key>); a closed
  // smooth one after its edge whose name sorts first). Edges
  // that meet at a corner stay as they are. False: every edge its own face.
  bool merge_tangent = false;
  // Reverse Edge Pairing (mitcad#4438): open chains of curves without rails
  // are matched as OCCT matches open wires (each started at the end its
  // rule pairs with the previous section's start: for straight sections the
  // pairing whose ends are nearer in all, else the one whose chords point
  // the same way), then every chain after the first is turned round, so
  // that the first two sections meet at their other ends; such a loft is
  // skinned (loft_skin.hpp, free ends the Hermite surfaces, ruled between
  // two sections). Rails keep their own matching; closed sections and a
  // ruled loft through more than two sections are refused with it.
  bool reverse_pairing = false;
  // Keep Opening (mitcad#5928): two face sections, each a planar face of a
  // body with one hole, in a solid loft that is open, without rails or a
  // centre line, with free ends or a Tangent end at one of them. The faces'
  // outer boundaries are lofted into the outside and their holes into the
  // opening, and the opening is cut out of the outside, as a hollow loft's
  // (its walls named side(<edge>) after the holes' edges, the caps the
  // rings left of the outside's). Both lofts are skinned with their walls
  // (loft_skin.hpp, SkinSection::walls): a Tangent end's takeoff at every
  // point as long as that point is from its corresponding point on the
  // other section, so that the walls of a bend about an edge the faces
  // share keep their gap all the way and vanish along the shared edge, no
  // face left there. Refused in words: other sections or options, a face
  // that is not planar or has no hole or several (naming the section), and
  // an opening that runs through the outer wall between the sections.
  // False: a face section lofts its outer boundary (mitcad#1183).
  bool keep_opening = false;
  // Empty, without rails or a centre line: the sections say themselves which
  // points meet; closed ones the kernel cannot match from their centres (thin
  // curved strips) meet at their corners (loft_corners.hpp, mitcad#7369).
  // Matching points (mitcad#4669): each match one point per section, in
  // the sections' order (a point section's own point), the points of one
  // match meeting along one line of the loft. Each section that is not a
  // point is split where a match's point lies on it (within 0.01 mm), and
  // the sections are matched from the first match's point the same way
  // round, between each two neighbouring points by arc length, as rails
  // match them (the points are the vertices the lines run through; nothing
  // bends the loft towards them). Such a loft is skinned (loft_skin.hpp),
  // free ends the Hermite surfaces, ruled between two sections; a ruled
  // loft through more sections, or a closed one, is OCCT's ruled loft of the
  // sections so matched (mitcad#6198). Not with rails (which match the
  // sections themselves) nor a centre line (whose sweep matches the
  // sections itself).
  // Open sections (mitcad#6198): nothing goes round; the points say which
  // ends meet, two matches or more by their order along the sections, one
  // at an end of them by that end (a point at an end meets ends only; one
  // within 0.01 mm of an end is the end). One match between the ends leaves
  // that to OCCT's matching of open wires, which reverse_pairing turns
  // round; with the others reverse_pairing changes nothing. The stretches
  // before the first point and after the last one are matched by arc
  // length too.
  // A hollow loft and Keep Opening (mitcad#6198): each match lies on both
  // outer outlines or on both openings, which are matched on their own.
  std::vector<std::vector<gp_Pnt>> matches;
  // Inner sections crossed at right angles (mitcad#4669): the indices of
  // sections, not the first or the last, where the loft runs through the
  // section along its plane's normal, towards the next section: at every
  // point of the section the derivative across it is the one the loft
  // would have there without the condition, turned onto the normal (its
  // part along the normal kept). The section must lie in a plane (a
  // region, a planar face, a chain with its plane). Such a loft is skinned;
  // not ruled, not along a centre line. Along rails (mitcad#6198) the rails
  // carry the loft through its inner sections, so it crosses one at right
  // angles exactly where every rail crosses it along the normal (within
  // 5e-7 rad); a rail that does not is named in the refusal.
  std::vector<std::size_t> perpendicular_at;
};

ShapePtr loft(const LoftSpec& spec);

// The connection lines of a loft built from `spec` (mitcad#4669): the edges
// of `loft` that run from section to section (between side faces, a seam
// of a side too), not those that lie on a section (its caps' and the
// sections' own edges, all along within 0.01 mm of one section; a line may
// cross an inner section at its middle), each as points along
// it from one end to the other (17 points, ends included). Read only.
std::vector<std::vector<gp_Pnt>> loft_connections(const LoftSpec& spec, const Shape& loft);

} // namespace mitcad::geometry
