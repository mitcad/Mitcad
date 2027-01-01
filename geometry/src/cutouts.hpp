// SPDX-License-Identifier: MIT
#pragma once

// Roundings that run over cut-outs or protrusions of their faces
// (mitcad#311).
//
// A rounding's contact on one of its faces may cross a region where the
// face's surface is interrupted: a cut-out (a flat, slot or hole cut into
// the face after it was made: material missing on the face's material
// side) or a protrusion (a lug or rib standing out of the face: material on
// its outer side). OCCT's rolling ball fails there (it rolls on the
// region's sharp rim), where the bodies stored in .f3d files keep the
// rounding on the face's own surface across the region and trim it by the
// region's faces, which grow out to meet it. That is the rounding of the
// body with the cut-outs filled and the protrusions taken away, back to the
// face's surface, with the regions put back afterwards: each as the region
// on the region's side of every face of the body that bounds it (its
// walls), near it; a cut-out cut out again, a protrusion joined again with
// the body's material there.

#include <array>
#include <functional>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A body with the cut-outs and protrusions of its selected edges' faces
// cleared.
struct Cutouts {
  // The cleared body, its faces named after the input's.
  ShapePtr body;
  // The sets of the cleared body's edges (as `owner` of the input's).
  std::vector<int> owner;
  // The regions cut out again (one solid per cut-out) and the body's
  // material joined again (one solid per protrusion).
  TopoDS_Shape recut;
  TopoDS_Shape rejoin;
  // The input's faces whose surfaces the cleared body and the result merge
  // faces on: the selected edges' faces and the regions' walls.
  std::vector<int> faces;
  // A face of the result on none of their surfaces (a wall continued past
  // the face it stands on, its surface extrapolated, fill_overflow) takes
  // the name of the nearest of them (not of `spine`, the selected edges'
  // faces).
  bool nearest_names = false;
  std::vector<int> spine;
  // The walls fill_overflow took away (rising past a narrow face's far
  // edge), which put_walls_back puts back into `rejoin`.
  struct Wall {
    TopoDS_Shape solid;     // the wall's material taken away
    TopoDS_Shape continued; // with the body's material under it, its faces continued down
    int face = -1;          // the narrow face it rises from
    std::array<double, 6> within{}; // the box it was looked for in
    // Put back whole (`continued`), never cut by the dressup: a wall found
    // within its face's sector (fill_overflow's `sectors`, mitcad#1849).
    bool whole = false;
  };
  std::vector<Wall> rising;
  // Whether a region filled is the space past a chain's end where a face
  // ends in a point (fill_overflow, mitcad#4124): the booleans with such
  // regions, which touch one another along faces past a tooth's two sides,
  // leave solids of no volume beside the one body, which are dropped.
  bool past_pointed_ends = false;
  // Whether the regions are cut out again one after another (fill_openings,
  // mitcad#6249): the countersinks of a row of holes continued past their
  // face run into one another, and only in the open space, where the
  // dressup is not; in one cut the geometry kernel would work those
  // intersections out as well.
  bool one_by_one = false;
  // The flats the regions end on where a face keeps to its own stretch of a
  // chain that goes straight on past it (fill_overflow, mitcad#5873): the
  // plane square to the chain at that vertex, and the vertex's name. What
  // is left of such a flat in the result is a face the dressup made, its
  // corner at that vertex, named `corner_prefix` + vertex + ")" where the
  // prefix ("<feature>:corner(") is given, and not after the nearest face
  // of the input (mitcad#6450: named after the revolved top beside it, its
  // edges were taken for the top's).
  struct Flat {
    gp_Pln plane;
    std::string vertex;
  };
  std::vector<Flat> flats;
  std::string corner_prefix;
  // Points outside the input just over the space filled past the end of a
  // narrow face's far edge, on the inner side of the face beyond's surface,
  // beside the selected edges' other faces (fill_overflow, mitcad#7517):
  // a dressup of concave edges that ran on there would hold them. A result
  // with one of them inside is refused (cut_out_again).
  std::vector<gp_Pnt> open_space;
  // What the regions were measured by, for putting them back (fill_cutouts: by
  // the vertices about the edges, mitcad#8056); 0: twice the input's widest
  // vertex.
  double tolerance = 0.0;
};

// The body with the cut-outs filled and the protrusions taken away that a
// rounding of the selected edges (`owner`, by edge: the set index,
// negative for none) runs over: `contact` is the largest distance from an
// edge at which the rounding touches its faces, `reach` the largest from
// an edge at which it changes the body. A cut-out is a region outside the
// body on the material side of the surface of one of the edges' faces, a
// protrusion a region of the body on its outer side, within `reach` of the
// edges, that meets the face along one of its other edges, lies on that
// surface and comes within `contact` of the edges. Each is taken only
// where the region on its side of every face of the body that bounds it
// (planes, cylinders, cones, spheres and tori) holds all of it and, for a
// cut-out, none of the body, for a protrusion, no other part of the body
// past the face's surface; a protrusion that stands upright on a flat face
// also where it lies on no one side of a wall (a rib's rounded end), as the
// region over its foot (mitcad#8056). None when no region is found.
std::optional<Cutouts> fill_cutouts(const Shape& body, const std::vector<int>& owner, double contact,
                                    double reach);

// Holes opening on a planar face beside concave selected edges that a
// dressup of those edges runs over (mitcad#6249): the inner boundaries of
// the face, every edge of them convex, within `contact` of the face's
// selected edges. fill_cutouts takes a hole as the one side of every wall it
// is on, which a countersink running into a bore, or a hole through a plate
// with the open space under it, is not; and a countersink wide enough cuts
// a rounding right through to the wall it rises on, so that the geometry
// kernel, which ends the rounding on the hole's rim, cannot close it.
//
// Whether there is such a hole.
bool reaches_openings(const Shape& body, const std::vector<int>& owner, double contact);

// The body with those holes closed at their face, a plug as deep as half the
// hole's first step at most and a quarter of `contact`: a dressup of concave
// edges only adds material on the face's outer side, so how the hole goes on
// under the plug does not matter. `recut` is each hole's walls at the face
// continued out of it, less the body: what the dressup adds is cut by them
// (a countersink's cone goes on widening), and nothing the body had is
// taken away, also where the walls continued run into it. Walls square to
// the face (a bore, a slot of any outline) go on straight; others (one cone,
// the planes of a tapered pocket) along their own surfaces. A hole whose
// walls continued do not hold the space of its plug is left open. None
// when no hole is closed.
std::optional<Cutouts> fill_openings(const Shape& body, const std::vector<int>& owner, double contact);

// The body `made` (a dressup of `input` over holes, fill_openings) with its
// edges joined at the points left on them (mitcad#6249): a vertex where only
// two edges meet, both between the same two faces and going on in one curve,
// and where `input` had no such vertex. Two ways such points came about:
// - a corner of `input` is gone: at a wall's top end, once the rounding of
//   its foot has taken the wall away there, the flat top's edge along the
//   body's end ran on past it in two pieces;
// - a body used on the way touched an edge it leaves as it is: the box that
//   bounds the space filled past a narrow wall, a countersink's cone that
//   goes on over the wall, and the rounding cut away again inside that cone
//   (the curve where a tube meets the rounding at its end, left in pieces).
// A later rounding failed there: one that takes such an edge took one of its
// pieces, and the geometry kernel could not end it in the edge's middle; one
// whose contact reached past the point met the same face on both sides of
// it. Null where there is no such vertex or the joined body is not valid.
ShapePtr joined_at_points_left(const Shape& made, const Shape& input);

// Chamfers wider than a narrow face beside their edges (mitcad#1232): the
// body with the narrow faces continued past their far edges, so that the
// chamfer's contact stays on them. Next to each face of the selected edges
// (`owner`), within `contact` (the largest distance the chamfer reaches
// along a face) of the edges: a region outside the body on the face's
// material side that meets the face along one of its edges other than the
// selected ones and those meeting them, and does not touch the selected
// edges (the space past the narrow face's far edge, under its surface:
// filled, `recut` the region itself), and a region of the body on its
// outer side meeting it so (a wall rising past the far edge, mitcad#1238 on
// any of these faces: taken away, `rejoin` the body's material in the
// region continued into the material under the face's surface, the wall's
// faces grown down to the chamfer along their own surfaces). A far edge
// that meets a selected edge where the face ends in a point between them
// (a circular segment beside a chord whose ends lie on its arc,
// mitcad#1783) counts too, its regions touching the selected edges at those
// points only; for concave edges under a planar face only a slab a quarter
// of `contact` deep is filled. Near an end of a chain of the selected edges the regions
// are looked for only on the edges' side of the faces at that end, so that
// they do not run round the chain's end. The dressup of `body` (the
// chamfer at its full size) less the regions filled, with the walls put
// back, is the chamfer cut by the faces beyond the narrow faces, which
// vanish where the chamfer is wider. Any surface may lie beyond; the face
// itself is a plane, cylinder, cone, sphere or torus. Walls only with
// `walls_too` (else the geometry kernel cuts the chamfer by them where it
// can); `steepness` is the largest ratio of the chamfer's two distances,
// for how deep it can go under a narrow face past its far edge. With
// `at_corners` (mitcad#1238, where an overflowing chamfer meets others at a
// vertex) the regions are looked for for each selected edge of a face on
// its own, past the face's edges that do not meet that edge, on the edge's
// side of every other face at its ends; they may touch the other selected
// edges' ends, and edges running on there past a region are merged. None
// when no region is found.
// Where a far edge of a face meets a chain's end and the face at that end
// lies beyond it, the space past that face is looked for last, between the
// faces of the chain's end edge continued (GitHub #353: where the far edge is
// one for another selected edge of the face; mitcad#4124: where the face ends
// in a point between the chain's end edge and that far edge, a facet and a
// top meeting at a slant across a tooth's tip, each ending in a point on one
// of the tooth's sides). In the latter case each end's space is looked for
// within the usual reach of that end, so that it keeps off the chain's other
// edges: the dressup of the chain continued past its end runs on along it
// until the oblique face at the end cuts it.
// How far a dressup reaches along a face of an edge: (body, the edge's set,
// the edge, the face), each by index in `body` (mitcad#1819).
using OverflowReach = std::function<double(const Shape&, int, int, int)>;

// How far a dressup reaches along a face of an edge at one place of the
// edge: (body, the edge's set, the edge, the face, the place's relative
// parameter on the edge, 0 to 1), each by index in `body` (mitcad#5447: a
// rounding reaches r tan(a / 2) along its faces where they meet at the
// angle a between their normals, which changes along an edge).
using OverflowReachAt = std::function<double(const Shape&, int, int, int, double)>;

// With `reach`, a face counts as narrow only where its far edge is nearer
// its edges than the dressup reaches along that face (a two-distance
// chamfer's short leg on the face it lies on) rather than `contact`
// (mitcad#1819: a face narrower than the long leg only is no narrow face);
// the regions are looked for within `contact` as before.
//
// With `sectors` (mitcad#1849) each face's regions are looked for only in
// its own part of the chain: on the face's side of a plane through each of
// its edges that runs from a corner of the chain (a vertex where the face's
// selected edge meets the next selected edge), the plane parting the two
// edges' directions there (at a tangent corner the plane across the chain,
// at a sharp one the mitre). A face round a corner of a rounded chain (a
// cylinder segment) then finds the step past it within its own sector,
// where its surface, continued, would take in the next faces' material too,
// and the walls are put back whole, the faces beyond grown out to meet the
// dressup (the step past the narrow face of a closed chain lies wholly
// within the regions' reach, where put_walls_back would else cut it by the
// dressup). A face without such a plane is left out; none when no face has
// one.
//
// In every try, a face that ends in a point (a far edge running into its
// selected edge) at a vertex from which the chain goes straight on along
// one other selected edge that is not the face's but lies on its surface
// keeps its regions on its own side of the plane square to its edge there,
// and the faces at that vertex do not clip its regions at corners
// (mitcad#5873: a pocket's wall
// narrowing to nothing where a slanted floor crosses the top, the boss's
// wall below the same edge line going on past the crossing; the space past
// the wall's far edge, bounded by its plane, ran on along the next edge,
// which lies in that plane, and was never taken). The overhang cut out with
// such a region (what a concave rounding adds over the face beyond) keeps to
// that side too.
//
// Beside concave edges the space filled past a far edge may lie in part on
// the inner side of the face beyond's surface (mitcad#7517: an arm whose side
// walls end tangentially at a boss: past the arm's end the walls' planes lie
// outside the boss again, with a sliver of open space between them). What the
// dressup adds over that part is on the inner side of the wall, so the wall's
// overhang does not hold it, and it stayed as a spur of the wall past the
// arm's end. That space is cut out again too, where the faces beside it stand
// square to the narrow face; elsewhere a dressup that reaches into it is
// refused (Cutouts::open_space).
//
// Where a chain of convex edges ends at a vertex its own two faces run on past,
// no other face there to clip the space, the space past a face's far edges
// is looked for last on the outer sides of the faces beyond them alone
// (mitcad#8019): under the face's surface it runs on over the edge's other face,
// which falls away, and along the selected edge, and was never taken.
//
// `report`, where given, tells after the search what it found
// (OverflowFound), for the tries of one body (over_narrow_faces,
// mitcad#4855). With `past_known_empty` the spaces past the far edges are
// not looked for again, only the walls: a try without walls on the same
// body with the same arguments found none (OverflowFound::nothing_past).
// The walls try looks for those spaces just as the try without walls does,
// so they would come out empty again.
//
// A wall is cut out of the body within the box it is looked for in. Where
// the body goes on past that box (a base deeper than the rim under a band
// bevelled across the strip beside the rim, mitcad#5284), the material past
// the box's floor holds on only through the wall, and the cleared body falls
// apart: each such piece, holding none of the selected edges and touching a
// wall, is taken away with the walls and put back whole with them
// (put_walls_back), the dressup built on the piece holding the edges. Only
// a piece that reaches past the box of a wall it touches and lies farther
// from the selected edges than `contact` (mitcad#4855): one the dressup
// reaches would be put back over it, and one within the box is a piece the
// cut left inside the space searched, not the body going on past it. And
// only where the face such a wall rises from is a plane that parts the two
// pieces, the one holding the edges on the face's material side, the one
// apart past it (mitcad#5988: a thread's turns apart, which passed the two
// checks before, had the rounding on the rest run to the time limit).
//
// `parts`, where given, keeps the parts of the body cut out round the
// regions (OverflowParts) for the next search of the same body.
struct OverflowFound;
struct OverflowParts;
std::optional<Cutouts> fill_overflow(const Shape& body, const std::vector<int>& owner, double contact,
                                     double steepness, bool walls_too, bool at_corners = false,
                                     const OverflowReach* reach = nullptr, bool sectors = false,
                                     bool short_ends = false, bool past_known_empty = false,
                                     OverflowFound* report = nullptr, OverflowParts* parts = nullptr);

// The parts of a body within the boxes fill_overflow looks for its regions
// in (mitcad#4396), kept for all the faces of a search and, passed on, for
// the next tries of the same body (mitcad#4855): with each edge at a corner
// apart every edge of every face is looked for in one and the same box, and
// the part was cut out of the whole body again for each. A part is taken
// where its box holds the box asked for; a region lies wholly within that, so
// its boolean with the part is that with the body. Kept for one body, its
// working copies (the same faces and edges in the same order) included, and
// one `reach` and owner of its edges.
struct OverflowParts {
  struct Part {
    // (Min x, y, z, max x, y, z.)
    std::array<double, 6> within;
    TopoDS_Shape part;
  };
  std::vector<Part> parts;
  // How many times a part was asked for, and found among those kept (for
  // the tests).
  int asked = 0;
  int kept = 0;

  // The other steps of the search that come again with the same input,
  // kept so too (mitcad#6557). Each is told by all it is made from, a box
  // by its exact numbers, so a kept one is what would be made again.

  // A box's part on one side of a face's surface. The faces at the chains'
  // ends bound the regions of every face there, in the same box where each
  // edge at a corner is apart.
  struct Side {
    int face;
    bool outer;
    std::array<double, 6> within;
    // (None where the surface has no sides, side_of.)
    std::optional<TopoDS_Shape> shape;
  };
  std::vector<Side> sides;
  // Which side of a face holds a point; none where neither does.
  struct Holding {
    int face;
    std::array<double, 3> point;
    std::array<double, 6> within;
    std::optional<bool> outer;
  };
  std::vector<Holding> holdings;
  // What several sides have in common, by their faces and sides in order
  // (2 * face, one more for the outer side): both faces of an edge at a
  // corner have the same.
  struct Clip {
    std::vector<int> sides;
    std::array<double, 6> within;
    TopoDS_Shape shape;
  };
  std::vector<Clip> clips;
  // The spaces past a face's far edges that one way of looking found: a try
  // with walls looks for them just as the try without walls before it did.
  struct Spaces {
    int face;
    // (The selected edge looked at alone at a corner, or -1.)
    int edge;
    bool sectors;
    bool short_ends;
    double contact;
    // (Which of the face's ways.)
    std::size_t way;
    // (None where the way has no region to look in.)
    std::optional<TopoDS_Shape> found;
  };
  std::vector<Spaces> spaces;
  // A wall found in a region (below), by its number among the region's solids,
  // continued `depth` under the narrow face (mitcad#6440).
  struct Continued {
    int solid;
    double depth;
    TopoDS_Shape shape;
  };
  // What the body has in, or leaves of, a region on one side of a face,
  // whichever try or edge looked there (mitcad#6440): with each edge at a
  // corner apart the region of an edge is often the one the try with all the
  // edges looked in, or another edge's. Told by the face, whether a wall is
  // looked for (the region then lies on the face's outer side), whether it
  // keeps to the slab under the face's plane (concave edges: at a corner an
  // edge may be concave where the face's edges together are not), the
  // dressup's reach, the box and the sides that clip it (as in Clip, but
  // sorted, each once: their order does not change what they have in common).
  struct Region {
    int face;
    bool wall;
    bool slab;
    double contact;
    std::array<double, 6> within;
    std::vector<int> sides;
    // (None where the face gives no region.)
    std::optional<TopoDS_Shape> found;
    std::vector<Continued> continued;
  };
  std::vector<Region> regions;
  // The body's volume and each face's box, measured by the first search.
  std::optional<double> body_volume;
  std::vector<std::array<double, 6>> face_boxes;
  // How many times each was asked for, and found among those kept (for the
  // tests).
  int sides_asked = 0;
  int sides_kept = 0;
  int clips_asked = 0;
  int clips_kept = 0;
  int spaces_asked = 0;
  int spaces_kept = 0;
  int regions_asked = 0;
  int regions_kept = 0;
  int continued_asked = 0;
  int continued_kept = 0;
};

// Why a wall is not continued under a narrow face where its rounded side only
// touches the face's plane (OverflowFound::WallDropped, mitcad#7909).
inline constexpr const char* kWallOnlyTouches =
    "a rounded side of a wall past a narrow face's far edge only touches the face's plane: continued, it parts nothing";

// What fill_overflow found on a body (mitcad#4855). Each try past the
// narrow faces costs a search; most of a chamfer's tries found nothing
// (110 of 116 in an imported design: 187 s). The next tries of the same
// body use this to leave out what cannot find anything. The defaults are
// the cautious ones, kept where the search did not run to its end (an
// error), so that nothing is left out then.
struct OverflowFound {
  // Whether some face beside the edges counted: narrow (a far edge within
  // the dressup's reach across it) or ending on a rim a chain ends on.
  // Where none counts, no try with the same grouping (`at_corners`) finds
  // anything, with or without walls, in sectors or not.
  bool faces = true;
  // Whether some face counted as narrow (walls are looked for only past
  // those).
  bool narrow = true;
  // Whether the spaces past the far edges (not the walls) gave no region
  // and no corner point.
  bool nothing_past = false;
  // Whether any region was found (filled or taken away): where one was,
  // the search came to nothing only because the body filled was not one
  // valid solid or a selected edge was split.
  bool regions = true;
  // Whether the search ran to its end, so that the fields above are what it
  // found.
  bool searched = false;
  // Where regions were found and nothing is returned: whether a selected
  // edge was split or gone in the body filled (told before that body is
  // checked), else the body filled was not one valid solid.
  bool edges_split = false;
  // Where the body filled was refused (not `edges_split`): how many solids
  // it is, and, where it is one, that OCCT's checker rejects it; for the
  // try's line in the trace (mitcad#5284: the try with walls of a bevel
  // across a strip above a rim said only "not one valid solid").
  int filled_solids = -1;
  // Of a search with walls (`walls_too`): whether the search for the walls
  // took anything, a wall taken away or a point where a wall's region
  // touched the selected edges' vertices (mitcad#5445). Where it took
  // nothing, the body filled is the very body the same search without walls
  // fills (the same spaces past the far edges, nothing taken away, no end
  // plane carried), so the dressup built on it is the one that try built:
  // the try with walls is left out after it.
  bool walls = true;
  // Where the body filled fell apart with walls taken away (mitcad#5284,
  // mitcad#4855), for the try's line in the trace: how many pieces lie
  // apart from the one holding the selected edges, whether one was refused
  // as lying wholly within the box of the walls it touches or within the
  // dressup's reach of the selected edges (each counts the piece that
  // ended the check), and how many went with the walls.
  int apart_pieces = 0;
  int apart_within_box = 0;
  int apart_reached = 0;
  int apart_taken = 0;
  // (A piece refused as not parted from the selected edges' piece by the
  // plane of the face its wall rises from, mitcad#5988.)
  int apart_across_face = 0;
  // Where the search's time went, in seconds, for the try's line in the
  // trace (mitcad#4855): the regions looked for, the body filled and the
  // walls taken away, its faces joined, and the rest (the pieces apart, the
  // checker). A step not reached is 0.
  double seconds_regions = 0.0;
  // (Of the regions' time: the body cut with them, and the walls found
  // continued under the narrow face, mitcad#6440.)
  double seconds_regions_cut = 0.0;
  double seconds_walls_continued = 0.0;
  // (Also of the regions' time: which side of the faces at the ends holds the
  // edges, and where what was found lies to the edges, mitcad#7571.)
  double seconds_sides_told = 0.0;
  double seconds_near = 0.0;
  double seconds_booleans = 0.0;
  double seconds_joined = 0.0;
  double seconds_checked = 0.0;
  // What was not looked for because it cannot be there (mitcad#6557), for
  // the try's line in the trace and the tests: the walls past narrow faces
  // under whose plane the whole body near by lies, and the clipped regions
  // of faces whose region unclipped holds nothing within reach.
  int walls_left_out = 0;
  int clips_left_out = 0;
  // The parts of the body past a far edge that were touching the selected
  // edges, or that the geometry kernel failed on, and so were not taken away
  // as walls, each with its face and why (mitcad#6423), for the try's line in
  // the trace. (`walls` may be true all the same: it is told before a wall is
  // continued under the face.)
  struct WallDropped {
    // (The body's narrow face, the way it was looked in for walls, the part
    // of what that way found, each counted from 0.)
    int face;
    std::size_t way;
    int part;
    std::string why;
    // (Where the wall was to be continued under the face: a compound of the
    // material it was to be split from and then of the continued faces that
    // split it, for MITCAD_DRESSUP_DUMP; else null.)
    TopoDS_Shape operands;
  };
  std::vector<WallDropped> walls_dropped;
  // The walls taken whose continuation the geometry kernel did not split off
  // by all its faces at once, but by one after the other: `why` is its error.
  std::vector<WallDropped> walls_split_in_turn;
};

// Whether two bodies are the same one for a build (mitcad#6557): as many
// vertices, edges and faces, each the same as the other's of its number (its
// place, its curve or surface, its tolerance, the edges round a face) and
// named the same. The same build on both, of edges of the same numbers, ends
// the same way. Two bodies alike but for the order of their parts do not
// count. Never throws.
bool same_in_order(const Shape& a, const Shape& b);

// Where a chamfer (or a fillet: `role`) of the selected edges (`owner`)
// reaching `contact` along its faces is wider than a face beside an edge (a
// far edge of the face, not at the selected edges' vertices, nearer the
// edge than `contact`): the face it would take away and the faces beyond
// it, which it cannot meet, as placed_error() gives it: in words for the
// person ("the chamfer is wider than the face beside its edge and would
// take that face away, but cannot meet the face beyond it"), the edge and
// faces as its places, "the chamfer of edge E{…} is wider than face F…,
// which it would take away, and cannot meet face F… beyond it" for agents,
// for the first such edge and face (with how many more), for an error when
// the dressup cannot be built so (mitcad#1232, mitcad#1819). Empty when
// there is none. `cause`, where given, follows in both texts: why the faces
// beyond cannot meet it (kFreeformCause, mitcad#1849). kFreeformCause
// follows only where the face named is a B-spline or Bezier surface; where
// it is not (another face beside the edges is free-form), it gives way to
// the words that the face narrows to nothing where the chain goes on past
// it and that dressing that face's far edges in the same feature too can
// build it, where the face ends in a point there (ends_in_point) at an end
// of its edge that another selected edge goes on from, else to nothing
// (mitcad#5873).
//
// With `reach_at` (a fillet's, mitcad#5447) a face counts as narrow only
// where a far edge lies within the reach at its nearest place of the edge
// (reach_at there, never more than `contact` or `reach`), not within the
// largest reach of the whole selection: a rounding whose faces meet at a
// sharp angle at one spot of its chain reaches far along them only there,
// and the faces along the rest of the chain, wider than the rounding
// reaches beside them, are not named. Where that reach changes along the
// edge, the place of the edge where it reaches past the far edge is one of
// the places too.
//
// `freeform_words`, where given, becomes what the same call with the cause
// kFreeformCause gives, from the one search (mitcad#6377: whether the cause
// applies is known only after the ways past the narrow face have run, and
// the search was made again for it).
std::string overflow_failure(const Shape& body, const std::vector<int>& owner, double contact,
                             const char* role = "chamfer", const OverflowReach* reach = nullptr,
                             const char* cause = nullptr, const OverflowReachAt* reach_at = nullptr,
                             std::string* freeform_words = nullptr);

// How many times fill_overflow and overflow_failure have measured a far edge
// of a face against the selected edges in this process (for the tests,
// mitcad#6377): each pair once, whatever the try, the copy of the body or
// the dressup's size, and none farther apart than the dressup reaches.
long rim_measures();

// overflow_failure's cause where a face beside the edges is a free-form
// B-spline surface (no plane, cylinder, cone, sphere or torus within 1e-4),
// which the dressup past narrow faces cannot continue past its far edge
// (mitcad#1849). In words, no names. overflow_failure gives it only where
// the face it names is such a face (mitcad#5873).
inline constexpr const char* kFreeformCause =
    ": the face beside its edge is a free-form surface, which cannot be continued past its far edge";

// Where a chamfer of the selected edges (`owner`) reaches exactly to a far
// edge of a face beside them, its contact on the face touching that edge
// at a tangent (mitcad#1260: the face would end in a point there, between
// the parts the chamfer runs over and those it leaves): "the chamfer
// reaches exactly to the far edge of the narrow face beside its edge: …",
// in plain words (mitcad#1613), for an error where the chamfer built so is
// not sound; as placed_error() gives it (mitcad#1617), its places the
// chamfered edge, the far edge and the point where the contact touches it,
// its detail naming them, the face and the face beyond, and the point, for
// agents. `reach(e, f)` is how far
// the chamfer of selected edge `e` reaches along its face `f` (the faces'
// far edges are those overflow_failure looks at). Empty when there is none.
std::string overflow_tangent(const Shape& body, const std::vector<int>& owner,
                             const std::function<double(int, int)>& reach);

// Puts the walls fill_overflow took away (`cutouts.rising`) into
// `cutouts.rejoin`, given the chamfer of the cleared body (`chamfered`,
// its new faces named `generated` and more): where the chamfer's surface
// comes out of a wall again near the narrow face's far edge, the wall cuts
// the chamfer there (the wall less its part on the chamfer's open side
// next to the far edge); where it does not, the chamfer is cut at the far
// edge, the wall continued down to it. A part on the open side that the
// chamfer's surface meets only along the far edge (the chamfer reaching
// exactly to it, its contact running over none of the wall's foot) is not
// cut away: the wall stands as it is there (mitcad#4440). False when that
// fails.
bool put_walls_back(Cutouts& cutouts, const Shape& chamfered, const std::string& generated, const Shape& input);

// The dressup of the cleared body (`rounded`) with the regions put back,
// its faces named after the dressup's and, where a region's face is new,
// after the input's face it lies on; the pieces of one face of the input,
// or of one selected edge's face, on one surface merged. Null when that is
// not one valid solid; then, where only the merge made it invalid,
// `unmerged` (when given and still null) gets the result with those pieces
// apart (mitcad#1613), for the caller to take when nothing else builds.
// The dressup's vertices whose tolerance reaches across a gap of 1e-5 mm or
// more to a region's edge are first cut down, on a copy, to what their
// edges need (vertices_reaching_across, mitcad#6087), where that builds.
// `times`, where given, gets the seconds of its steps (for the trace).
struct CutAgainTimes {
  double booleans = 0.0;
  double merged = 0.0; // (the faces of one surface merged, the body checked)
  double named = 0.0;
  // Of `named`: by the face each lies in, by the surfaces they lie on, by
  // the nearest face.
  double named_within = 0.0;
  double named_by_surface = 0.0;
  double named_by_distance = 0.0;
};
ShapePtr cut_out_again(const ShapePtr& rounded, const Cutouts& cutouts, const Shape& input,
                       ShapePtr* unmerged = nullptr, CutAgainTimes* times = nullptr);

// A rounding of a concave edge wider than a narrow face beside it whose far
// edge goes on tangentially into a convex face beyond (a step's riser that
// runs into a round face, mitcad#2208): the ball takes the narrow face away
// and rolls on over the face beyond, touching it and the edge's other face.
// Continuing the narrow face past its far edge (fill_overflow) would keep
// the ball on the narrow face's surface instead, and the space filled
// between that surface and the face beyond, cut out again, would leave the
// rounding hanging beside the face beyond as a sheet. The body here has the
// narrow face replaced by the face beyond continued along its own surface
// until it meets the edge's other face (the material between the narrow
// face, the face beyond continued and the other face's surface taken away),
// so that the rounding of the new edge between the other face and the face
// beyond, at the same size, is that rounding; the material taken away lies
// inside what the rounding adds where it takes the whole narrow face away
// (the caller checks that its result holds the whole input). Where the face
// beyond bends away from the material instead (a hole's round wall, the
// narrow face a short straight stretch tangent to it before a corner,
// mitcad#2419), the face beyond continued runs out of the material under
// the narrow face: the space between the narrow face, the face beyond
// continued and the other face's surface (between the walls at the strip's
// ends) is filled instead, and it too lies inside what the rounding adds.
struct FacesBeyondGrown {
  // The body with the narrow faces replaced, its faces named after the
  // input's.
  ShapePtr body;
  // The sets of its edges (as `owner` of the input's): the new edges
  // between the other faces and the faces beyond in place of the picked
  // edges beside the narrow faces.
  std::vector<int> owner;
  // The names of the new edges and of their vertices, each with the name
  // of the input's edge or vertex it stands for.
  std::vector<std::pair<std::string, std::string>> renames;
  // The picked edges beside the narrow faces replaced, each with its other
  // face (the face the ball touches beside the narrow one), as edge and
  // face indices of the input (mitcad#2330: added_past_walls).
  std::vector<std::pair<int, int>> replaced;
  // Whether the space past every narrow face was filled (its faces beyond
  // bending away from the material, mitcad#2419) and no material taken
  // away.
  bool filled = false;
  // Whether a narrow face replaced has sharp far edges beside its tangent
  // ones (`partly`, mitcad#6249).
  bool partly = false;
};

// Whether a face beside a concave selected edge goes on only partly into a
// face beyond (mitcad#6249): within `contact` of the edge, one of its far
// edges goes on tangentially into a round face and another is a convex
// corner (a wall under a tube cut shorter than the wall is long).
bool partly_tangent_far_edges(const Shape& body, const std::vector<int>& owner, double contact);

// The body for the rounding of the selected edges (`owner`, by edge: the
// set index, negative for none) reaching `contact` along their faces, with
// each narrow face beside a concave selected edge replaced as above: a face
// of one selected edge whose far edges (its edges that do not meet that
// edge) are all nearer the edge than `contact` and all go on tangentially
// into faces beyond, convex ones (material taken away) or ones bending
// away from the material (space filled, between the walls at the strip's
// ends, mitcad#2419). The edge's faces, the faces beyond and those walls
// are planes, cylinders, cones, spheres or tori. None when there is no such
// face, or the material to take away (the space to fill) is not bounded by
// the narrow face, the face beyond and the other face's surface (and those
// walls) near the edge.
//
// `partly` (mitcad#6249): a narrow face with a tangent far edge may have
// convex ones too, where the face beyond ends before the narrow one does (a
// tube on a longer wall). The face beyond's surface takes the narrow face's
// place along the whole edge, so that the ball keeps to one surface all
// along; past the convex far edges the new face is as narrow as the old
// one was, continued and cut by the faces there (over_narrow_faces).
//
// `rising` (mitcad#2352, GitHub #620): instead, a narrow face beside a
// convex selected edge whose far edges across it (those wholly nearer the
// edge than `contact`; the face's other far edges lie past the rounding)
// all go on concavely into one face beyond that rises from it (a ledge
// before a spike's foot): the narrow face is taken away there with the
// material between it, the edge's other face's surface and the face beyond
// continued down along its own surface, so that the rounding of the new
// edge between the other face and the face beyond, at the same size, is
// the rounding tangent to both that the ball rolling past the ledge makes;
// the material taken away lies outside that rounding (the caller checks
// that its result lies within the input). Continued along its own surface
// instead (over_narrow_faces), the ledge's plane held the ball, and the
// face beyond grown down to meet it buried the rounding (a 4 mm rounding
// beside a ledge 1 wide before a face rising at 55 degrees left a sharp
// edge, with no error).
std::optional<FacesBeyondGrown> faces_beyond_grown(const Shape& body, const std::vector<int>& owner,
                                                   double contact, bool rising = false, bool partly = false);

// The material that a rounding of a concave picked edge (`edge` of `body`,
// a straight line) adds under the edge's other face (`face`, a plane: the
// face the ball touches) past that face's side walls (mitcad#2330). The
// rounding `made` (of `body`, faces_beyond_grown's or the kernel's) adds
// material under the face, between its surface and the ball; along the
// edge that material ends where the face does, at the faces standing on
// the face's other edges (an end face, a cut face, a rounding an earlier
// fillet made of a corner there), continued down past the face along
// their own surfaces. Where such a wall does not reach across the
// rounding's section (an earlier rounding of the corner took part of the
// end face away, so that the rounding's contact on the face runs off it
// onto that rounding), the kernel ends the rounding on the end face's
// plane alone and leaves a lip standing out past the earlier rounding, a
// step at its foot. That lip is the material `made` holds past the face's
// walls continued: outside the body, outside the prism of the face along
// its outward normal and on the face's side of the edge (the plane
// through the edge along that normal; past it the rounding lies under the
// edge's narrow face, taken away, and the face beyond). The walls must
// stand at right angles to the face where the lip touches them (then the
// prism's sides are the walls continued); elsewhere this throws a
// std::runtime_error: the rounding cannot be ended on such a wall here.
// Returns the lip, its faces on a wall's surface named after that wall,
// null where `made` holds nothing past the walls; none where it cannot be
// told (the face is no plane, the edge no line, a boolean fails).
std::optional<ShapePtr> added_past_walls(const Shape& body, int edge, int face, const Shape& made);

// The region a dressup took away from `body` (`dressed`: body less it)
// continued past a plane it ends on (mitcad#2330): each of that region's
// faces on `plane` swept `length` along `out` (the way past the plane), its
// faces named after the dressed body's faces on whose surfaces they lie (the
// rounding's, the end faces'). Where a dressup of edges at right angles to
// the plane ends on it with the material past the plane taken off and put
// back afterwards (ended_on_end_planes), the material put back less this
// region is what the dressup leaves where its walls run on down through
// that material. Null where the dressup took nothing away there (it only
// adds); none where it cannot be built.
std::optional<ShapePtr> removal_continued(const Shape& body, const Shape& dressed, const gp_Pln& plane,
                                          const gp_Dir& out, double length);

// The face a wall's face `face` is split with where the wall is continued
// under a narrow face (fill_overflow): its surface continued `reach` past the
// face, a plane over `box` (min x, y, z, max x, y, z). A direction in which
// the surface closes on itself, by its own word or measured, is not continued
// and has one seam (W-355). None where it cannot be made.
std::optional<TopoDS_Face> continued_wall_face(const TopoDS_Face& face, const std::array<double, 6>& box,
                                               double reach);

} // namespace mitcad::geometry::detail
