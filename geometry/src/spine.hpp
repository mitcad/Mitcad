// SPDX-License-Identifier: MIT
#pragma once

// Paths and what is swept along them in the sweep family (F3): wires from
// path curves, positions and parts by arc length, frames that follow a path
// without twisting, and named pipe shells and section lofts. Internal to
// the geometry library.

#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <Geom_Curve.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

class DistanceTo; // (measured_distance.hpp)

// The edge of a curve in model space.
TopoDS_Edge model_edge(const ModelCurve& curve);

// The path's curves joined into a wire; throws when they do not join.
TopoDS_Wire path_wire(const Path& path);

// A wire measured along its length.
class Spine {
public:
  explicit Spine(const TopoDS_Wire& wire);

  const TopoDS_Wire& wire() const { return m_wire; }
  double length() const { return m_length; }
  bool closed() const { return m_closed; }
  int edge_count() const { return static_cast<int>(m_pieces.size()); }

  // The point and the unit tangent at arc length s (clamped to the wire).
  gp_Pnt point(double s) const;
  gp_Dir tangent(double s) const;

  // The normal of the plane the wire lies in; none for a straight or a
  // twisted wire.
  std::optional<gp_Dir> plane_normal() const;

  // The arc length where the wire crosses the plane (the crossing nearest
  // to `near`), or of its point nearest to `near` when it does not cross.
  double locate(const gp_Pln& plane, const gp_Pnt& near) const;

  // The arc length of the wire's point nearest to `near`.
  double nearest(const gp_Pnt& near) const;
  // (mitcad#8169) The same in its steps, for many points: a point at an arc
  // length is measured along the whole of its edge, tenths of a millisecond on a
  // helix of many turns, and `nearest` takes hundreds of them. Points evenly
  // along the wire, once for all; between which arc lengths the nearest lies, by
  // these; and where it lies between them.
  std::vector<gp_Pnt> samples() const;
  std::pair<double, double> around_nearest(const gp_Pnt& near, const std::vector<gp_Pnt>& samples) const;
  double nearest_between(const gp_Pnt& near, const std::pair<double, double>& ends) const;

  // The arc lengths where the wire crosses the plane, in order along it
  // (mitcad#469). An end of an open wire within `tolerance` of the plane
  // counts as a crossing there (a rail drawn to end where a path ends),
  // unless a crossing is found within `tolerance` of it. A closed wire that
  // crosses where it closes crosses at 0 (mitcad#6896); without `closing`
  // that crossing is left out, as it was missed before MitCad 0.97
  // (mitcad#7741; a wire whose start lies on the plane crosses there still).
  std::vector<double> crossings(const gp_Pln& plane, double tolerance, bool closing = true) const;

  // A part of the wire. One that starts on a closed wire may end past its
  // length (mitcad#7001): it runs on through the wire's start.
  // The part between arc lengths `from` < `to`; on a closed wire `from`
  // may be negative and the part runs on through the wire's start, or with
  // `to` negative too ends before it.
  TopoDS_Wire part(double from, double to) const;

  // The wire's edges in order (mitcad#1697), `i` from 0 to edge_count():
  // the arc length where each starts and its length; its point and unit
  // tangent (along the wire) at `local` along it from its start; its
  // curvature there with the unit normal towards the centre of the
  // curvature, none where it runs straight; and its circle when it is a
  // circular arc, the circle's axis turned so that the wire runs round it
  // counter-clockwise.
  double edge_start(int i) const { return m_pieces.at(static_cast<std::size_t>(i)).start; }
  double edge_length(int i) const { return m_pieces.at(static_cast<std::size_t>(i)).length; }
  gp_Pnt edge_point(int i, double local) const;
  gp_Dir edge_tangent(int i, double local) const;
  std::optional<std::pair<double, gp_Dir>> edge_bend(int i, double local) const;
  std::optional<gp_Circ> edge_circle(int i) const;
  bool edge_straight(int i) const;

  // (mitcad#1709) The edge's curve and its parameter range, and whether
  // the wire runs along it the way its parameter grows.
  struct EdgeCurve {
    occ::handle<Geom_Curve> curve;
    double first = 0.0;
    double last = 0.0;
    bool forward = true;
  };
  EdgeCurve edge_curve(int i) const;
  // (mitcad#7739) That curve's parameter `local` along the edge from its start.
  double edge_parameter(int i, double local) const;

private:
  struct Piece {
    TopoDS_Edge edge;
    occ::handle<Geom_Curve> curve;
    double first = 0.0; // the edge's parameter range
    double last = 0.0;
    bool forward = true;
    double start = 0.0; // arc length along the wire where it starts
    double length = 0.0;
  };

  const Piece& piece_at(double s, double& local) const;
  // The curve parameter `local` along the piece from its start in the
  // wire's direction.
  double parameter(const Piece& piece, double local) const;
  void add_part(std::vector<TopoDS_Edge>& edges, double from, double to) const;

  TopoDS_Wire m_wire;
  std::vector<Piece> m_pieces;
  double m_length = 0.0;
  bool m_closed = false;
};

// Frames at arc lengths `stations` that follow the spine without twisting
// about it (rotation minimizing): z along the tangent, x turned from
// `normal` at arc length `s0`, where the frames start.
std::vector<gp_Ax3> follow_frames(const Spine& spine, double s0, const gp_Dir& normal,
                                  const std::vector<double>& stations);

// A loop of a profile and the names of the faces its edges sweep.
struct NamedWire {
  TopoDS_Wire wire;
  std::vector<std::pair<TopoDS_Edge, std::string>> edges;
};

// The loops of a face, the outer one first, with the names of their edges.
std::vector<NamedWire> face_loops(const TopoDS_Face& face,
                                  const std::vector<std::pair<TopoDS_Edge, std::string>>& names);

// (mitcad#6957) What pipe_shell throws where OCCT's pipe shell is not made,
// which says no reason: sweep() and pipe() add where the profile and the
// path lie.
inline constexpr const char* kNotSwept = "the profile could not be swept along the path";

// How a pipe shell turns its section along the spine. `Support`: with the
// normal of the faces of `support` the spine's edges lie on (each edge
// carries its curve on one of them; see `on_faces`).
// `Auxiliary` (mitcad#161): with the normal towards `auxiliary`, a curve
// beside the spine (see `normal_spine`), its point where it crosses the
// plane square to the spine, or with `curvilinear` (mitcad#539) at the same
// fraction of its length as the spine's point. `Frenet` (mitcad#539): the
// spine's Frenet frame. `ClosedCircularFrenet` also checks the surface fit
// for a circular section on a closed spatial spline. `Carried`
// (mitcad#3489): the frames carried along the spine without twisting
// (`carried_mode`), turned by the plane rule towards `auxiliary`, the curve
// beside the spine through them. `max_segments` (none: 0) bounds how many
// pieces approximate the swept surfaces at most (OCCT's default: 100).
// `check_fit` (mitcad#6788) checks the surface fit in the other modes too,
// with as many pieces allowed as in `ClosedCircularFrenet`. `fit_within`
// (mitcad#7887; mm, none: 0) refuses a sweep whose surfaces lie farther than
// that from the section's motion: where the pieces run out, OCCT keeps the
// last of them however far off it is, and says the pipe is done. `place`
// (mitcad#7887): the vertex of the spine the section lies at, wherever its
// plane is; none: where the spine crosses the section's plane nearest to it,
// as OCCT finds it. `discrete` (mitcad#8094), of `CorrectedFrenet`: the frame
// carried from point to point along the spine instead (OCCT's discrete
// trihedron), which needs no normal of the spine (`normal_turns_over`).
struct PipeMode {
  enum class Kind { CorrectedFrenet, Binormal, Fixed, Support, Auxiliary, Frenet, ClosedCircularFrenet, Carried };
  Kind kind = Kind::CorrectedFrenet;
  gp_Dir binormal;
  gp_Ax2 fixed;
  TopoDS_Shape support;
  TopoDS_Wire auxiliary;
  bool curvilinear = false;
  int max_segments = 0;
  bool check_fit = false;
  double fit_within = 0.0;
  TopoDS_Vertex place;
  bool discrete = false;
};

// (mitcad#7887) What a helix with more turns than its sides can follow is
// refused with, a surface helix too. A test of sweep.rs reads it
// (GEOMETRY_REFUSALS), and the next.
inline constexpr const char* kHelixTooLong = "the helix is too long for this profile: use fewer revolutions";
// (mitcad#7890) What pipe_shell throws where the swept surfaces lie farther
// from the section's motion than `PipeMode::fit_within`.
inline constexpr const char* kTooManyTurns =
    "the path has too many turns for this profile: shorten the path or give it fewer turns";

// How far a helix's sides may lie from the profile's motion, mm, where it has
// more turns than OCCT's pieces are enough for (mitcad#7887), and how far the
// sides of a sweep along a path of as many turns may (mitcad#7890: ten times
// the tolerance they are approximated within).
inline constexpr double kHelixFit = 1.0e-4;
inline constexpr double kTurnsFit = 1.0e-3;

// A helix this steep (its radius to its rise a radian) is swept along a wider
// one: the section's frame turns with the part of the path's direction that
// lies across the axis, and a path fitted within 1e-7 mm says that direction
// poorly where it is a small part. Only for a profile square to the axis: OCCT
// places the profile where the path crosses its plane nearest to it, and such
// a plane is crossed once, at the start. The wider path would start off a
// tilted plane, or cross one along the axis again nearer to the profile, and
// the whole body would lie turned and shifted along the axis.
inline constexpr double kSteepHelix = 0.1;

// Room in `mode` for a path whose longest edge makes `turns` turns
// (mitcad#7887): OCCT's pipe shell approximates the sides along an edge in at
// most 100 pieces, and where they run out the last one takes all the turns
// that are left. Where the turns may need more, as many as they need are
// allowed, and sides farther than `fit_within` mm from the motion are
// refused. Whether there are that many turns; else the mode stays as it is.
bool allow_turns(PipeMode& mode, double turns, double fit_within);

// (mitcad#7890) The turns the spine's Frenet frame makes along its edges, the
// most along one of them: those of a helix, whatever its pitch.
double frame_turns(const Spine& spine);

// A copy of the wire whose edges each carry their curve on the first of
// the faces they lie on, within `tolerance`, and in `support` the faces to
// give a pipe shell's `Support` mode with it: those faces, or where there are
// several, in place of a plane a face with its normal along the edge
// (mitcad#7059). Throws when an edge lies on none of them.
TopoDS_Wire on_faces(const TopoDS_Wire& wire, const std::vector<TopoDS_Face>& faces, double tolerance,
                     TopoDS_Compound& support);

// How far (radians) a path along a fixed binormal may turn where its
// curves meet (mitcad#397).
inline constexpr double kBinormalKink = 1.0e-6;

// Whether a section can keep its angles to a fixed `binormal` along the
// wire (mitcad#397): throws, saying so in words, where the wire runs along
// the binormal (the frames below have no normal there) or turns at a corner
// (the frames on either side do not meet in a mitre).
void require_binormal_frames(const TopoDS_Wire& wire, const gp_Dir& binormal);

// The support of a fixed binormal (mitcad#397; shared by solid sweeps and
// surface sweeps of curves, mitcad#6994): the surfaces the path's curves
// sweep moved along the binormal, each curve's own (a surface of linear
// extrusion, moved the other way along a curve reversed in the wire, so
// that every normal is the path's tangent x the binormal), and as `spine` a
// copy of the path whose curves carry their curves on them (v = 0), for a
// pipe shell's `Support` mode: its frames are then the tangent, the level
// normal tangent x binormal and the binormal made square to the tangent.
// Throws at a corner.
TopoDS_Compound binormal_support(const TopoDS_Wire& wire, const gp_Dir& binormal, TopoDS_Wire& spine);

// Whether every edge of the wire lies on one of the faces within
// `tolerance` (as `on_faces` takes them).
bool lies_on_faces(const TopoDS_Wire& wire, const std::vector<TopoDS_Face>& faces, double tolerance);

// A curve beside a wire that runs beside faces (mitcad#161: a sweep along
// a thread's crest guided by its flank): through the points `offset` off
// the wire's points along the normal of the faces at their points nearest
// to them, taken at right angles to the wire. A pipe shell's `Auxiliary`
// mode then turns its section with the faces' normal, as `Support` does
// for a wire on the faces.
TopoDS_Wire normal_spine(const TopoDS_Wire& wire, const std::vector<TopoDS_Face>& faces, double offset);

// The unit normal of the faces (a compound; with their orientation) at
// their point nearest to `point`, or nothing where none is found.
std::optional<gp_Dir> guide_normal(const TopoDS_Shape& faces, const gp_Pnt& point);

// The same for one point after another: `to_faces` measures to `faces`,
// loaded once (mitcad#7190).
std::optional<gp_Dir> guide_normal(const TopoDS_Shape& faces, DistanceTo& to_faces, const gp_Pnt& point);

// Keeps a section at its angle to the spine: a fixed binormal along the
// normal of a planar spine, else the corrected Frenet frame.
PipeMode perpendicular_mode(const Spine& spine);

// The same for the spine of a path: along a lone helix (mitcad#385) the
// helix's axis as the fixed binormal, so the section turns with the helix
// about its axis (a screw motion) and keeps its angle to the axis.
PipeMode perpendicular_mode(const Spine& spine, const Path& path);

// (mitcad#3489) Whether a curve of the spine (not a line or a circle) runs
// straight at a point while it bends elsewhere: its curvature vanishes
// there (at an end of a Blend Curve that starts straight, along a line or
// at a Tangent end of one of degree 5), where the Frenet frame is not
// defined. OCCT's frame there (from the fourth derivative where the second
// vanishes) is turned from the frame just beside it, so the corrected
// Frenet frame jumps and the swept surfaces cannot be approximated.
bool frenet_undefined(const Spine& spine);

// (mitcad#8094) Whether an open, smooth spine in no plane has a curve (not a
// line or a circle) that bends the other way at a place where it hardly bends
// at all, or whose bend jumps (at a fit point with a tangent of its own), so
// fast that its normal turns by a quarter turn or more within a tenth of the
// curve. OCCT makes the corrected Frenet frame by a law of the angle
// through stations that far apart, which knows nothing of a turn between two:
// the frame ripples there or stays turned, and the swept surface is cut into
// spans of some 0.001 mm, or is wrong although it checks valid. A section that
// is a circle about the spine sweeps the same solid in any frame and is swept
// with `PipeMode::discrete` there. One that is not round keeps its frame: the
// law's steps turn it by some 0.01 rad along such a path against frames
// carried without twisting, and saved designs hold it so.
bool normal_turns_over(const Spine& spine);

// (mitcad#3489) The mode that keeps a section at its angle to an open,
// smooth spine in no plane whose Frenet frame is not defined somewhere
// (`frenet_undefined`): the frames carried along it without twisting
// (`follow_frames`, which need no curvature, as a varied sweep's), passed
// to the pipe shell as a curve beside the spine through the frames'
// normals (`PipeMode::Kind::Carried`). None for any other spine (its
// perpendicular mode is as it was).
std::optional<PipeMode> carried_mode(const Spine& spine);

// Sets the pipe shell's mode (its trihedron) to `mode` (mitcad#543: shared
// by sweeps and lofts along a centre line). Throws for a `Support` the
// spine does not lie on.
void set_mode(BRepOffsetAPI_MakePipeShell& pipe, const PipeMode& mode);

// The mode of a frame of a sweep or of a loft along a centre line
// (mitcad#539, mitcad#543): the Frenet frame, an auxiliary curve (by the
// plane rule, or the fraction rule with `curvilinear`) or a constant
// binormal; none of them set: `fallback`.
PipeMode frame_mode(bool frenet, const Path& auxiliary, bool curvilinear,
                    const std::optional<gp_Dir>& constant_binormal, const PipeMode& fallback);

// The loop swept along the spine into a solid: sides named after its edges,
// the cap at the spine's start `first` and at its end `last`. `tolerance`
// bounds the approximation of the swept surfaces. The spine's corners are
// joined as `corners` asks (mitcad#1448: a pipe's Corners); where that
// cannot be built, the other kind, then the loop turned through them.
// (mitcad#7243) Turned through a corner the loop keeps its frame and leans
// from square by the corner's angle along the next edge: a valid solid, but
// a thinner one. `leaning` false: that last try is not made, and what comes
// back is the first try's solid, sound or not, or its error.
ShapePtr pipe_shell(const NamedWire& loop, const TopoDS_Wire& spine, const PipeMode& mode,
                    const NameList& first, const NameList& last, double tolerance = 1.0e-4,
                    PipeCorners corners = PipeCorners::Mitered, bool leaning = true);

// The solid through the sections (wires, or vertices first and last), side
// faces named after the edges of `named` (one of the sections), caps
// `first` and `last`. `compatible` lets the algorithm match the wires' edges
// and starts; a closed loft repeats its first section at the end. `solid`
// false: the side faces only (a shell, no caps).
ShapePtr through_sections(const std::vector<TopoDS_Shape>& sections, const NamedWire& named,
                          const NameList& first, const NameList& last, bool ruled, bool compatible,
                          bool solid = true);

// The outer solid with the holes' solids cut out; the names carry.
ShapePtr with_holes(const ShapePtr& outer, const std::vector<ShapePtr>& holes, const char* what);

// The same for sweeps of one law whose holes lie inside the outer sweep
// apart from it (a wall between them), the outer's caps named `first` and
// `last` and the holes' caps without names: the faces joined into one
// solid without a boolean, the caps with the holes' caps as their holes;
// where they do not join, with_holes.
ShapePtr with_holes_joined(const ShapePtr& outer, const std::vector<ShapePtr>& holes, const NameList& first,
                           const NameList& last, const char* what);

class FaceNamer;

// Names the unnamed faces of the namer's result that the section bounds or
// is (the caps of a sweep), else the unnamed face nearest to the section.
void name_caps(FaceNamer& namer, const TopoDS_Shape& section, const NameList& names);

// Makes a closed shell or solid a solid with its material inside.
TopoDS_Shape oriented_solid(const TopoDS_Shape& shape, const char* what);

// A unit vector at right angles to `direction`.
gp_Dir any_normal(const gp_Dir& direction);

} // namespace mitcad::geometry::detail
