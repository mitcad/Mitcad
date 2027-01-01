// SPDX-License-Identifier: MIT
#pragma once

// Building blocks of the profile features (extrude, revolve, hole): profile
// faces with the names of the faces their edges sweep, named prisms, tapers,
// trimming by a target and fusing named solids. Internal to the geometry
// library.

#include <functional>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <Bnd_Box.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/target.hpp"

namespace mitcad::geometry {
struct HelixSweepSpec;
struct SweepSpec;
}

namespace mitcad::geometry::detail {

// A planar face to sweep, the full names of the faces its edges sweep (an
// edge may have several), and the keys of the profile regions it covers.
struct SweepFace {
  TopoDS_Face face;
  std::vector<std::pair<TopoDS_Edge, std::string>> edges;
  NameList regions;
};

// <feature>:<role>(<region>) for each region of the face, e.g. the names
// of its start cap.
NameList cap_names(const std::string& feature, const std::string& role, const SweepFace& face);

// The regions' faces; edges sweep <feature>:side(<segment>).
std::vector<SweepFace> region_faces(const std::string& feature, const Frame& frame,
                                    const std::vector<Region>& regions);

// Touching faces merged into one, as when several profiles of a sketch
// are swept together; the edges they shared disappear. With `join_edges`
// the edges that then continue each other in their tangents are joined
// too; without it (mitcad#5615) every edge left stays as it was, for the
// caller to join what it should.
std::vector<SweepFace> merged(const std::vector<SweepFace>& faces, bool join_edges = true);

// The walls of a thin extrusion along the regions' loops: one face per loop,
// edges sweeping <feature>:outer(<segment>) on side 1 and
// <feature>:inner(<segment>) on side 2 (see WallLocation).
std::vector<SweepFace> wall_faces(const std::string& feature, const Frame& frame,
                                  const std::vector<Region>& regions, const ThinWall& wall);

// The walls of a thin extrusion along chains of sketch curves (mitcad#463;
// see ExtrudeFeatureSpec::chains): one face per open chain, one per wall
// of a closed one, keyed by `keys`.
std::vector<SweepFace> chain_wall_faces(const std::string& feature, const Frame& frame,
                                        const std::vector<Path>& chains, const NameList& keys,
                                        const ThinWall& wall);

// The face moved or turned; the edge names follow.
SweepFace transformed(const SweepFace& face, const gp_Trsf& trsf);

// The prism of the face along `vector`: side faces named after the edges,
// the cap at the face `near` and the opposite cap `far`.
ShapePtr named_prism(const SweepFace& face, const gp_Vec& vector, const NameList& near,
                     const NameList& far);

// Names the faces a revolution by `angle` about `axis` swept from the
// edges where its history has none (OCCT reports no face for an edge at
// right angles to the axis): the face through the edge's middle turned by
// half the angle.
ShapePtr with_swept_names(const Shape& solid,
                          const std::vector<std::pair<TopoDS_Edge, std::string>>& edges,
                          const gp_Ax1& axis, double angle);

// Leans every face of the solid except the named caps about its line on
// the neutral plane, by `angle` away from the material (see
// ExtrudeSide::taper) as it runs along `pull`.
ShapePtr tapered(const Shape& solid, const gp_Pln& neutral, const gp_Dir& pull, double angle,
                 const NameList& caps);

// Leans only the walls `walls` names, each by its own angle (Taper Edges,
// mitcad#3910; wall_taper.cpp), as `tapered` leans all of them; every
// other face but the caps stays straight. Walls that all lean by one angle
// are `tapered`'s with the others left straight. A leaned wall that is no
// plane, cylinder or cone, a draft that fails or one whose walls cross
// into an invalid solid is refused in words.
ShapePtr tapered_walls(const Shape& solid, const gp_Pln& neutral, const gp_Dir& pull, const WallTapers& walls,
                       const NameList& caps);

// Whether a side leans any wall: by `taper`, or by the angles of `walls`
// when given (Taper Edges, mitcad#3910).
bool leans(double taper, const WallTapers* walls);

// One side of an extrusion by a distance (extrude.cpp): the planar face's
// prism along `along`, tapered by `taper` (see ExtrudeSide::taper; along
// a direction off the face's normal the face grows in its plane by
// t tan(taper) at distance t, mitcad#539), the cap at the face `near` and
// the far one `far`. With `walls` only those walls lean, each by its own
// angle, and `taper` leans none (mitcad#3910).
ShapePtr distance_side(const SweepFace& face, double distance, double taper, const gp_Dir& along,
                       const NameList& near, const NameList& far, const WallTapers* walls = nullptr);

// The upright shape, tapered along `normal` from the plane through `origin`,
// sheared so that it runs along `along` (along . normal > 0; extrude.cpp,
// mitcad#539): x -> x + ((x - origin) . normal) (along / c - normal), c the
// cosine between the two. Its planes and cones are analytic again where
// they stay such; the faces keep their names.
ShapePtr sheared_along(const Shape& upright, const gp_Pnt& origin, const gp_Dir& normal, const gp_Dir& along);

// One side of an extrusion up to its target (extrude.cpp): the face's prism
// along `along` past the target, tapered by `taper` (a planar face along its
// normal only; an untapered face may be curved, mitcad#2033), then trimmed
// where it reaches the target (see `trimmed`, `straight`), or an untapered
// one straight to a plane parallel to the face (`even_reach`); the cap at the
// face `near`, the target's faces in the result `far`. Throws when the
// target lies behind the face. With `walls` only those walls lean, each by
// its own angle (mitcad#3910).
ShapePtr target_side(const std::string& feature, const SweepFace& face, const Target& target, double taper,
                     const gp_Dir& along, const NameList& near, const NameList& far,
                     const WallTapers* walls = nullptr);

// A side's solid past `distance` along `along` from the plane `start` it
// starts on (extrude.cpp, mitcad#765: the other side of two ends there, on
// this side's side): split by `start` moved that far, the part away from
// the face named `near` kept, the cut face named `cut`. The side keeps its
// taper as built from the start. Throws when nothing lies past it.
ShapePtr past_other_end(const Shape& solid, const gp_Pln& start, const gp_Dir& along, double distance,
                        const std::string& near, const NameList& cut);

// The plane of a plane target or of a planar face target, offset, with its
// normal turned along `along`.
gp_Pln target_plane(const Target& target, const gp_Dir& along);

// Whether the target is a plane, or a planar face continued past its edges.
bool is_planar_target(const Target& target);

// The faces of a face target (all pieces); throws when there are none.
std::vector<TopoDS_Face> target_faces(const Target& target);

// How far a sweep along `along` from the start (whose bounds are `start`)
// must run to pass the target completely. Throws when the target lies
// behind the start.
double reach(const Target& target, const gp_Dir& along, const Bnd_Box& start);

// The distance along `along` from the planar face `start` to a plane target
// (or a planar face continued past its edges) that is parallel to it and
// lies ahead of it: every line of the sweep ends there after the same length
// (mitcad#6080). None for any other target, or one not parallel to the face
// within the modelling tolerance over the face.
std::optional<double> even_reach(const Target& target, const gp_Dir& along, const TopoDS_Face& start);

// Whether a sweep along `along` from the start (whose bounds are `start`)
// finds the target wholly behind it, where `reach` throws (mitcad#2118). A
// sweep parallel to a target plane is not behind it.
bool lies_behind(const Target& target, const gp_Dir& along, const Bnd_Box& start);

// The shape a sweep is split with to end at the target, large enough to
// cross everything within `around` and the target's own faces (planes and
// extended faces are bounded).
TopoDS_Shape target_tool(const Target& target, const gp_Dir& along, const Bnd_Box& around);

// A bounded face of the plane, wide enough to cross everything in `around`.
TopoDS_Face plane_tool(const gp_Pln& plane, const Bnd_Box& around);

// Splits a sweep with the tool of its target and keeps the part next to
// the face named `near`: up to the first face of the target reached, or to
// the far side of a body target run through. The tool's faces in the result
// are named `far`. Throws when the target does not cut across the whole
// sweep (the kept part would still hold the face named `unreached`), or
// when the target cuts the face named `near`, unless the sweep is
// `straight` (along `along`, as an extrusion) and the target is a body's
// first face or a curved face: then each part of the profile (one starting
// inside the body or on its faces) is swept up to the first face beyond it.
// `turn` (mitcad#539): the sweep turns about this axis (a revolution), and
// its pieces come in the order of their angles from the face named `near`
// about it instead of along `along`.
ShapePtr trimmed(const Shape& sweep, const Target& target, const TopoDS_Shape& tool,
                 const gp_Dir& along, const std::string& near, const NameList& far,
                 const std::string& unreached, bool straight = false, const gp_Ax1* turn = nullptr);

// Splits the solid with a tool and keeps the pieces for which `keep` is
// true; tool faces in them are named `tool_names`. Unfinished names.
ShapePtr split_keep(const Shape& solid, const TopoDS_Shape& tool, const NameList& tool_names,
                    const std::function<bool(const Shape&)>& keep, const char* what);

// Fuses the solids into one shape (several solids if they do not touch),
// merging the faces that end up in one plane or surface unless `merge` is
// false; names carry. `fuzzy`: how far apart faces still count as one
// (the parts' own tolerance; 0: exact).
ShapePtr fused(const std::vector<ShapePtr>& parts, const char* what, bool merge = true, double fuzzy = 0.0);

// The shape with its split names numbered (FaceNamer::finish) and checked.
ShapePtr finished(const Shape& shape, const char* what);

// A point the classifier finds inside the solid (its centre of mass, or one
// behind a face: a small step, or halfway to the next face where the solid is
// thinner); none where none is found, a solid thinner than the kernel tells
// its inside from its faces (mitcad#8038).
std::optional<gp_Pnt> interior_point(const TopoDS_Shape& solid);

// A point inside the face, near the middle of its parameters.
gp_Pnt point_inside_face(const TopoDS_Face& face);

// The bounding box of a shape, not enlarged by tolerances.
Bnd_Box bounds_of(const TopoDS_Shape& shape);

// True when the shape has a face carrying exactly this name.
bool has_face_named(const Shape& shape, const std::string& name);

// A wire (open or closed) moved by Mitcad's helix motion (path_sweep.cpp,
// mitcad#1797): the spec's axis, pitch, revolutions, hand, growth (out
// along the direction from the axis towards the wire's middle) and ends;
// its regions, bodies and seam shift are not used. The faces swept, without
// caps, and the faces each of the wire's edges swept.
struct ScrewedWire {
  TopoDS_Shape shape;
  std::vector<std::pair<TopoDS_Edge, std::vector<TopoDS_Shape>>> faces;
};
ScrewedWire screwed_wire(const TopoDS_Wire& wire, const HelixSweepSpec& spec);

// A chain of curves joined into a wire, each edge with its curve's name, in
// order along the wire.
struct SweptChain {
  TopoDS_Wire wire;
  std::vector<std::pair<TopoDS_Edge, std::string>> edges;
};

// The walls each chain sweeps by the spec's guide rails, guide surfaces,
// twist, taper or end scale (path_sweep.cpp, mitcad#6975; its regions are not
// used, its frame places the chains' plane), without caps, by the solid
// sweep's laws: a closed chain that bounds an area is swept as a profile and
// loses its caps; an open one's copies are placed as the profile's
// (placed_copies) and lofted into a sheet, or a pipe shell turns it with the
// guide surfaces' normal. An open chain's taper offsets it as a profile's
// sides lean, away from the area between it and the line joining its ends,
// or from the path where it bounds none, its ends square to it; round a
// corner of the path the walls are cut by the plane halving it (mitcad#7216).
// A twist once round a whole closed path closes the walls on the curves or is
// refused (mitcad#8200). Faces "<feature>:side(<curve>)".
std::vector<ShapePtr> swept_walls(const SweepSpec& spec, const std::vector<SweptChain>& chains);

// An open chain moved `distance` (> 0) in `plane` to its left (seen against
// the plane's normal, along the chain) or right (sweep.cpp): one edge per
// curve in the chain's order, running as it does, corners sharp, the ends
// square to it. Throws where a curve or the chain folds up.
SweptChain offset_chain(const gp_Pln& plane, const SweptChain& chain, double distance, bool left);

// True when the target is a face that is not planar: an extrusion's start
// the profile is projected onto (mitcad#1848).
bool is_curved_face(const Target& target);

// One side of an extrusion that starts from the curved face `start`
// (extrude.cpp, mitcad#1848). The profile is projected onto the face (all
// its pieces; its surface continued past its edges with `extend`), moved by
// the start's offset along the sketch `normal`, along `scan`: the
// extrusion's direction or its reverse, whichever runs from the profile's
// side of the face towards it, so that each part of the profile meets the
// face where `scan` first reaches it. The side's solid lies between that
// surface moved `from` along `along` (0, or where the other side of two
// ends: mitcad#765) and the surface moved by the side's distance along it,
// or up to the side's target (along `scan` only, from the face itself):
// every line along the extrusion through the profile runs the same length
// in it. Faces on the near surface are named `near`, on the far one `far`.
// Throws, naming the face in its places, when the face does not lie under
// the whole profile.
ShapePtr curved_start_side(const std::string& feature, const SweepFace& face, const Target& start,
                           const gp_Dir& normal, const gp_Dir& scan, const ExtrudeSide& side,
                           const gp_Dir& along, double from, const NameList& near, const NameList& far);

// The planar face's edges whose 3D curve is an offset curve in its plane
// (OCCT's wire offset gives a B-spline's or an ellipse's offset edge an
// exact Geom_OffsetCurve) given the exact 2D offset curve that matches it
// on the face's surface (mitcad#2594). A face without stored 2D curves (a
// band made on a new plane, or a copy of one moved by
// BRepBuilderAPI_Transform, which keeps no 2D curves on a plane) has them
// projected from the 3D offset curves, only approximately, beyond the
// edges' tolerance: the band, or the prism of it, was refused
// (InvalidCurveOnSurface, a face that cannot be oriented) or its volume
// wrong. Edges in another location, or whose curve is no offset curve,
// keep theirs. Returns how many edges it set.
int exact_offset_pcurves(const TopoDS_Face& face);

// The outlines of the planar face's loops offset in its plane by
// `distance` (positive: away from the material, so the face grows and its
// holes shrink), as a thin wall's along a profile offsets them: sharp
// corners where the moved curves meet, a corner next to a curve other than
// a line or a circle made sharp again after a round join (mitcad#2730).
// Each outline with the index in `loops` (the face's wires, the outer one
// first) of the loop its first offset edge comes from; a loop the offset
// closes up has none, one it splits several. `offset_edges` and `origin`
// map each offset edge to the loop edge it comes from. Throws when the
// offset cannot be made.
std::vector<std::pair<int, TopoDS_Wire>> offset_outlines(const TopoDS_Face& face,
                                                         const std::vector<TopoDS_Wire>& loops, double distance,
                                                         ShapeMap& offset_edges, std::vector<TopoDS_Shape>& origin);

// A profile offset of one planar area (mitcad#3211, profile_offset.cpp):
// the outline its outer loop's offset makes and the holes, each offset
// edge mapped to the edge of the face it comes from (`offset_edges` and
// `origin`, as offset_outlines maps them). A hole the outward offset
// closes is left out; one the inward offset grows into the outline is
// refused (mitcad#4079).
struct OffsetArea {
  TopoDS_Wire outer;
  std::vector<TopoDS_Wire> holes;
  ShapeMap offset_edges;
  std::vector<TopoDS_Shape> origin;
};

// The planar face's area offset in its plane by `distance` (positive:
// the area grows, its holes shrink), as a profile offset makes it. Throws
// std::invalid_argument saying in words what is wrong: nothing left of an
// inward offset, the offset not made, `split` when the offset splits the
// area into pieces, or that a hole would reach the outline of the `area`
// (the word for it: "profile" or "face") when the inward offset grows a
// hole into the outline, from the size where that starts when it can be
// told (mitcad#4079).
OffsetArea offset_area(const TopoDS_Face& face, double distance, const char* split, const char* area);

// The planar sweep face offset in its plane by `distance` as offset_area
// makes it (mitcad#3903: a body face's profile offset): a face on the same
// plane facing the same way, each of its edges sweeping the names of the
// edge it comes from (an edge the offset made of none, the names of the
// edge before it), its regions as they were. Throws as offset_area does.
SweepFace offset_sweep_face(const SweepFace& face, double distance);

// A profile across the revolve axis (revolve.cpp, mitcad#5888), shared by
// the revolutions of sketch profiles and of body faces (face_revolve.cpp).

// How far a planar face reaches to each side of the axis line in its
// plane (mm, `low` on one side as a negative number, `high` on the other;
// both 0 when the axis is not parallel to the plane). It straddles the
// axis when it reaches past it on both sides by more than 1e-6 mm; its
// overhang is then the smaller reach (0 otherwise), the sliver a turn
// would sweep through the rest.
struct AxisSides {
  double low = 0.0;
  double high = 0.0;
  bool straddles() const { return low < -1.0e-6 && high > 1.0e-6; }
  double overhang() const;
  // For agents and the log: the overhang and both reaches in mm.
  std::string describe() const;
};
AxisSides axis_sides(const TopoDS_Face& face, const gp_Pln& plane, const gp_Ax1& axis);

// Whether the axis is square to a plane with this normal (mitcad#5352,
// mitcad#6472): every point of a face on the plane then turns within the
// plane, so the turn sweeps no volume. Its "solid" is flat (all its faces
// in one plane, the sides built from circles about the axis), and a boolean
// with one did not return: both revolutions refuse such an axis.
bool square_to_plane(const gp_Dir& normal, const gp_Ax1& axis);

// A length for a message with its unit, a no-break space between them: two
// decimals at most, trailing zeros dropped ("0.64 mm", "5 mm"); a length
// below 0.005 mm with two digits, never an exponent ("0.00001 mm").
std::string overhang_text(double millimetres);

// The faces (on `plane`) that straddle the axis parted at its line, the
// others as they are: each part on one side, swept apart from the others
// (a face that crosses the axis would sweep through itself), looking the
// way its face does, its edges keeping the names of the edges they come
// from (the cut along the axis line has none). Only sound while each part
// turns less than half a turn: the sides then sweep different halves of
// the space. Throws when a face cannot be parted, in the words of a body's
// face (`body_face`, the face painted) or of a sketch profile.
std::vector<SweepFace> split_across_axis(const std::vector<SweepFace>& faces, const gp_Pln& plane,
                                         const gp_Ax1& axis, bool body_face);

// How far (radians, from 0 below a full turn) the solid turned from the
// planar `part` about the axis reaches the right-hand way, from the
// half-plane through the axis and the part: the largest angle of the
// solid's edges (sampled) about the axis from there.
double reached_turn(const TopoDS_Shape& solid, const TopoDS_Face& part, const gp_Ax1& axis);

} // namespace mitcad::geometry::detail
