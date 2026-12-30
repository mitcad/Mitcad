// SPDX-License-Identifier: MIT
#pragma once

// Faces that are pieces of one surface joined into one face, and the edges
// that then run along one curve between the same two faces joined into one
// edge (mitcad#343): a thread's flanks, root and crest, cut a turn at a
// time, made one face each over all the turns, as the bodies stored in
// files keep threads. Unlike OCCT's face merge (ShapeUpgrade_UnifySameDomain)
// a face may run many periods of a periodic surface (a crest about a
// cylinder): its p-curves are unrolled over the periods. Internal to the
// geometry library.

#include <cstddef>
#include <string>
#include <utility>
#include <vector>

#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// `body` with those of the faces `faces` (indices) that share their surface
// (the same surface or copies of one, in the same location) and are
// connected through their edges each joined into one face holding all
// their names, and then each run of
// two or more edges of the joined faces that meet tangentially at vertices
// of no other edge, between the same two faces, joined into one edge. The
// other faces keep their geometry and names. Pieces of a periodic surface
// (copies of one periodic B-spline surface, or one cylinder) that go round
// a whole period, without a seam of their own (a loft's side round the
// whole section with Tangent Edges Keep, mitcad#2300), join into one face
// whose seam is the edge where they come round. Null where the result would
// not be valid; the shape unchanged where nothing is to be joined.
// `rational`: pieces of one rational B-spline surface are joined too (a
// rounded thread's arcs; same_surface's `rational`, mitcad#4964).
// `pieces_checked`: OCCT's checker has found every piece valid, its
// outline included (the modelled thread checks its pieces before it joins
// them, mitcad#5395). The faces that change are then checked as OCCT's
// checker does but for one step: whether each outline crosses itself
// (BRepCheck_Wire::SelfIntersect), which on a face over all the turns
// intersects its long curves with each other at 1e-10 (a tapped hole's
// crest of 14 turns, the cylinder it was bored to: 2 s, its pieces 0.03 s).
// The outlines of the joined faces are the pieces' own curves (moved by
// whole periods, joined end to end where they run along one curve): two
// of them that crossed would be two pieces' outlines crossing, which the
// pieces' check and the body they bound rule out. The edges' curves on
// the faces, the vertices, each outline's closure and orientation and
// how the outlines lie in each other are checked as before.
// `apart`: neighbours among `faces` (pairs of indices) that are not joined
// across the edge between them although they are pieces of one surface
// (mitcad#7254).
// Under MITCAD_IMPORT_TRACE each call gives `geometry: whole faces:` lines:
// each joined face's surface (its poles and the joints it keeps not
// smooth), the runs of edges joined and kept (rational, past their
// tolerance, on a seam), and the time of the faces, the edges and the check.
ShapePtr join_surface_pieces(const Shape& body, const std::vector<int>& faces, bool rational = false,
                             bool pieces_checked = false, const std::vector<std::pair<int, int>>& apart = {});

// The result of an operation on join_surface_pieces' body (of `body` with
// its faces `faces` joined) with its faces split again where the pieces
// met, so that it keeps the pieces as `body` did: the faces over the joined
// pieces and the faces the operation generated along their edges (named
// face_name(feature, role, <edge>)) split by the planes of the edges
// between the pieces, over them and `reach` round them. A piece of a face
// over the joined pieces is named as the piece of `body` it lies on, a
// piece of a generated face as the face generated from the piece's edge it
// runs along; the pieces of any other face it splits are joined again.
// Null where the result would not be valid.
ShapePtr split_joined_pieces(const Shape& result, const Shape& body, const std::vector<int>& faces,
                             const std::string& feature, const std::string& role, double reach);

// Whether two surfaces are one: the same, or copies of one (a cylinder of
// the same frame and radius, a B-spline of the same poles and knots), or
// pieces of one B-spline surface that is not rational (a rounded thread's
// arcs, rational, stay apart: mitcad#4833), or with `rational` of one
// rational one too (mitcad#4964: a rounded thread's arcs, which a thread
// joins by default since mitcad#5517; MITCAD_THREAD_JOIN_ARCS=0 leaves them
// apart, for comparisons).
bool same_surface(const occ::handle<Geom_Surface>& a, const occ::handle<Geom_Surface>& b, bool rational = false);

// How far apart two faces' surfaces may lie and still be one surface
// (join_same_surfaces): their parameters within 1e-6 mm, their axes and
// normals within 1e-9 rad. Two planes are judged without an angle
// (mitcad#5727): each face within 1e-6 mm of the other's plane over its
// bounds; sides of two sketch curves also need their normals within 1e-9
// rad (mitcad#5840).
inline constexpr double kOneSurface = 1.0e-6;
inline constexpr double kOneSurfaceAngle = 1.0e-9;

// `body` with the faces that lie on one plane, cylinder, cone, sphere or
// torus (within kOneSurface and kOneSurfaceAngle, whatever their surfaces'
// frames: coplanar planes, coaxial cylinders of one radius, ...), facing
// the same way, and meet along an edge joined into one face that holds all
// their names, the edges between them gone (mitcad#1261): a cut's wall
// from the arcs of one sketch circle, its pieces' surfaces a few 1e-7 mm
// apart as a solved sketch leaves them, which OCCT's merge after a boolean
// (exact without a fuzzy value) leaves apart, and the rim it goes on from.
// OCCT's face merge (ShapeUpgrade_UnifySameDomain) joins them, on a copy
// of the body and only across the edges between such faces, with that
// tolerance, each piece first put on its group's first piece's surface;
// pieces of a cylinder or cone that do not go round it together and end on
// its seam (within 1e-3 rad) on that surface turned so that its seam lies
// in the middle of the angle none covers (mitcad#5207). A
// face closed round its axis whose seam is in pieces (pieces joined with
// their seams at other angles) is made anew with one seam. The faces of a
// group whose joined faces would not be valid stay apart, each such group
// named in an info of the result (its reason); a group that would make a
// face winding round its axis more than once (a thread's turns) stays
// apart; but pieces on one cylinder among which a face winds round the
// axis and that together tile a band round it (a coil cut's groove bottom
// cut into whole turns by a later bore's seam, the bore's wall between
// them) are made one face closed round the axis anew from their outer
// edges, where it has their area and the body stays valid (mitcad#4611);
// such pieces that tile a patch of the cylinder, none of their outer loops
// going round the axis (a coil's side running into a later cut's wall over
// part of a turn), are made one face without a seam the same way, but a
// modelled thread's turns stay apart (mitcad#4692).
// Faces on surfaces of revolution about one axis whose points lie on each
// other's surface with its meridian made the whole curve it was trimmed
// from are joined the same way, the first piece put on that surface first
// (mitcad#4831: a mirror's copy of a swept arc beside the arc's own sweep).
// A group with a face closed round its surface that OCCT's merge
// leaves apart from the group's open pieces (a pin's ring whose seam runs
// on along the edge of the strip of its cylinder below it) is joined with
// every closed face cut in two first, the merge then joining the open
// pieces into one face closed round it (mitcad#1336). `body` itself where
// nothing changes. B-spline pieces (a thread's flanks) are
// join_surface_pieces' and are left as they are. Two pieces of a rounding
// (each with a name `…:fillet(…)`) stay apart where, at an end of the edge
// between them, two other faces meet that do not lie on one surface: the
// rounding's contact passes from one face of the body onto another there,
// where the geometry kernel and the bodies the files store start a new
// face of the rounding (mitcad#4542); but where the contact runs on past
// that vertex, a face only cut short there (contact_runs_on, mitcad#4927),
// or where the new face there is the one the rounding runs beside on both
// pieces, which only comes round and cuts its end (a groove's floor
// rounded past the groove's lips, mitcad#6284).
// Not where the edge between them runs
// along the rounding (a line along a cylinder's axis, a circle round a
// torus's axis): the two quarter cylinders of a full round, meeting along
// the middle line of the strip it used up, are joined into the half
// cylinder the files have also where that line ends between two faces
// (mitcad#4762; the halves of an arm's full round by two chains, one face
// per piece, mitcad#4702). Only pieces of one rounding feature
// (the same feature before `:fillet(` on both faces) stay apart; roundings
// of two features that continue one another on one surface are joined.
// Two faces the body marks as kept apart (Shape::kept_apart: pieces of one
// chamfer the walked faces' conversion put on one cone, mitcad#4927) stay
// apart; the result carries the mark on (copy_notes).
ShapePtr join_same_surfaces(const ShapePtr& body);

// join_same_surfaces for an extrusion's parts in one compound (no roundings
// among them): where the parts share nothing, only those that hold faces on
// one surface go into the join, on a copy of them, and the others stay the
// very shapes they were. No face of one part meets a face of another along
// an edge, so the groups, the joined faces and the names are those of the
// join over the whole body (mitcad#6127: 9 of the 28 000 walls of a dense
// drawing's outline set had a neighbour in their plane, and the merge and
// the copy of all 271 parts for them took some 5 s of the raise). A body
// that is no such compound is joined as a whole.
ShapePtr join_same_surfaces_of_parts(const ShapePtr& body);

// What join_same_surfaces_near found (traces and tests, mitcad#3628).
struct JoinNearCounts {
  // The body's faces on one surface that meet along edges, in groups.
  int groups = 0;
  // The groups it joins: those holding a face not among `kept` (and none
  // winding round its axis, as join_same_surfaces leaves those).
  int near_groups = 0;
  // The faces not `kept`'s whose seam is in pieces.
  int seams = 0;
};

// The work of the joins of rings on one cylinder (join_same_surfaces: faces
// closed round it, stacked along whole circles, and the sectors of one ring)
// so far in the process, for tests (mitcad#6506): the rings tried, and the
// times a whole body was made anew with rings joined. All rings of a body
// are joined in one pass; a pass whose body is not valid is followed by one
// without the rings the checker blames, or by one for each half of them.
struct BandJoinCounts {
  std::size_t rings = 0;
  std::size_t passes = 0;
};
BandJoinCounts band_join_counts();

// join_same_surfaces for a body that a local boolean made from a body of
// many faces (boolean(): a hole cut into a rod threaded over a metre,
// about 16 000 faces): only the groups that hold a face not among `kept`
// (the faces of the operation's input, which the local boolean keeps as
// they were away from its tool) are joined, and only such faces' seams in
// pieces made anew. The faces away from the change stay as the input had
// them, joined or not, as the local boolean leaves them (mitcad#3628: the
// join over the whole body took 18 to 24 s after every hole of a pattern).
// `body` itself where nothing near the change is to be joined.
ShapePtr join_same_surfaces_near(const ShapePtr& body, const ShapeMap& kept, JoinNearCounts* counts = nullptr);

// Whether, at `vertex` of `edge` between two pieces `a` and `b` of one
// rounding, the rounding's contact runs on although the other faces there
// do not lie on one surface: each piece's other edge from the vertex lies
// within `tolerance` (and its own tolerance) on the surface of the face
// beyond the other piece's, both those faces elementary. The rounding
// rolls on one surface on both sides of the vertex, and a face only cut
// short there (mitcad#4927: a ring's rounding at the foot of a wall,
// where a slot cut through the wall comes down to the rounding's contact
// circle: the piece under the slot ends on the slot's floor, the pieces
// beside it on the wall, the floor and the wall meeting on that circle;
// the bodies the files store have the rounding as one face). Not where
// the contact truly passes from one face onto another (a rail's end
// rounded where its contact runs onto the wall the rail stands on,
// mitcad#4542): there each piece's edge lies on its own face only.
// `edge_faces`: the body's edges and their faces.
bool contact_runs_on(
    const NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>& edge_faces,
    const TopoDS_Edge& edge, const TopoDS_Face& a, const TopoDS_Face& b, const TopoDS_Vertex& vertex,
    double tolerance);

// (mitcad#5334) How far (mm) the outer edges of a band or patch of pieces on
// one cylinder that join_same_surfaces makes one face (mitcad#4611,
// mitcad#4692) may lie from where the pieces have them: the import's
// geometric tolerance (mitcad#224).
inline constexpr double kBandAreaReach = 0.01;

// (mitcad#5334) Whether the one face made from such pieces' outer edges has
// their area: within 1e-6 of it, or within the strip kBandAreaReach wide
// along the outer edges (`outer_length`, mm). The face is made on the first
// piece's surface with the edges' curves on it found anew, which may lie a
// little off the curves the pieces had (a tube's wall of 3807.75 mm2 in
// two pieces, made one face of 0.016 mm2 less, 0.0004 %, the area the file
// stores for the face); a face that covers another part of the cylinder
// than the pieces (the healing taking the other side of a loop) is off by
// far more.
inline bool band_area_matches(double face_area, double pieces_area, double outer_length) {
  const double gap = face_area > pieces_area ? face_area - pieces_area : pieces_area - face_area;
  const double relative = 1.0e-6 * pieces_area;
  const double strip = kBandAreaReach * outer_length;
  return gap <= (relative > strip ? relative : strip);
}

// (mitcad#5334) How far apart (rad) the normals of two faces may be at a
// vertex for them to meet tangentially there: two pieces of a rounding
// whose contact passes at an end of their edge from a face of the body
// onto a tangent face of the same rounding feature are joined
// (join_same_surfaces, the rule of mitcad#4542). Faces a rounding makes
// tangent meet within 1e-11 rad; a corner is far past it.
inline constexpr double kTangentAtVertex = 1.0e-6;

} // namespace mitcad::geometry::detail
