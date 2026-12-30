// SPDX-License-Identifier: MIT
#pragma once

// How far a swept profile reaches towards the center of a bend of its path
// (mitcad#6957): exactly, so that a profile that ends on the axis of a
// circular bend is told from one that reaches past it, and the refusal of a
// sweep or pipe that could not be built because of that, with its numbers.
// Internal to the geometry library.

#include <optional>
#include <string>
#include <vector>

#include <TopoDS_Edge.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "mitcad/geometry/shape.hpp"
#include "spine.hpp"

namespace mitcad::geometry::detail {

// A profile this near (mm) to the axis of a bend, short of it or past it,
// touches the axis, as a Revolve's profile does (AxisSides::straddles).
inline constexpr double kAxisTouch = 1.0e-6;

// The point of a curve farthest along a direction: its parameter, and how
// far it lies from the point measured from.
struct Farthest {
  double parameter = 0.0;
  double height = 0.0;
};

// The edge's point farthest from `from` along the unit vector `direction`:
// a line's end; of another curve the best of evenly spaced points, refined
// between its neighbors (a circle that touches an axis between two of the
// points is found to touch it).
Farthest farthest_on(const TopoDS_Edge& edge, const gp_Pnt& from, const gp_Vec& direction);

// The same over several edges: how far they reach.
double farthest_along(const std::vector<TopoDS_Edge>& edges, const gp_Pnt& from, const gp_Vec& direction);

// (mitcad#7065) Whether the edges lie in one plane square to `along`: a
// profile square to the path runs backwards in a bend exactly where it
// reaches past the bend's center; one that leans to the path may sooner or
// later, or nowhere.
bool square_to(const std::vector<TopoDS_Edge>& edges, const gp_Dir& along);

// (mitcad#7561) No point of the edges is farther than this from `from`, by
// their box.
double reach_within(const std::vector<TopoDS_Edge>& edges, const gp_Pnt& from);

// (mitcad#7561) Whether the spine is known to be smooth with no bend tighter
// than `radius` (infinite: a straight one): a profile square to it that
// reaches less far than that runs forwards all along, so its solid cannot be
// turned inside out. Looked at span by span; false also where that does not
// tell (a corner, a curve that turns fast between two of the points looked
// at, an offset curve).
bool bends_wider_than(const Spine& spine, double radius);

// (mitcad#7561) Whether the spine is known to run one way through the planes
// square to `normal`, never near along them: a profile in such a plane,
// moved along it without turning, passes no place twice.
bool runs_one_way(const Spine& spine, const gp_Dir& normal);

// The edges of the loops' wires.
std::vector<TopoDS_Edge> loop_edges(const std::vector<NamedWire>& loops);

// A bend of the path whose center the profile reaches: its radius, how far
// the profile reaches towards its center, a point of the path in it and
// which curve of the swept path it is on (from 0).
struct BendReach {
  double radius = 0.0;
  double reach = 0.0;
  gp_Pnt at;
  int curve = 0;
};

// The worse of two bends: the one the profile reaches farthest past the
// center of for its radius.
std::optional<BendReach> worse(const std::optional<BendReach>& a, const std::optional<BendReach>& b);

// Where a sweep or a loft passes through itself (mitcad#7054). `at`: the
// path's point; `bend`: the bend whose center the profile reaches there (none
// where a profile leaning to the path folds before that, and away from bends).
struct BendFold {
  gp_Pnt at;
  std::optional<BendReach> bend;
};

// Notes `found` in `known`, which keeps the worse of the two: the bend the
// profile reaches farthest past the center of, else the first place found.
void note_fold(std::optional<BendFold>& known, const BendFold& found);

// A copy of the profile where the path bends: the path's point and the unit
// vector towards the center of the bend there, its radius, the curve of the
// path and the copy's edges.
struct SectionInBend {
  gp_Pnt at;
  gp_Vec inward;
  double radius = 0.0;
  int curve = 0;
  std::vector<TopoDS_Edge> edges;
};

// Adds the copy of the profile that lies at arc length `s` of the spine to
// `sections`, once for each curve of the spine that bends there (two where
// two curves meet).
void add_section(std::vector<SectionInBend>& sections, const Spine& spine, double s,
                 const std::vector<NamedWire>& loops);

// (mitcad#7059) The same for a copy given by its edges, no point of which is
// farther than `within` from the path's point: only where a bend is that
// tight.
void add_copy(std::vector<SectionInBend>& sections, const Spine& spine, double s,
              const std::vector<TopoDS_Edge>& edges, double within);

// The worst bend whose center one of the copies reaches (within
// kAxisTouch); none where all stay clear.
std::optional<BendReach> reached_bend(const std::vector<SectionInBend>& sections);

// The refusal of a sweep that was not built where the profile reaches the
// center of a bend: `what` ("the sweep") could not be built, `profile`
// ("the profile") reaches so far towards the center of a bend with such a
// radius, the bend its place; `why`, what failed, in the detail.
std::string bend_refusal(const std::string& what, const std::string& profile, const BendReach& bend,
                         const std::string& why);

// The refusal of a sweep that passes through itself where no bend's center
// is reached, or none is known: `what` ("the sweep"), `why`, in the detail,
// what failed, and the point of the path where it does as its place.
std::string crossing_refusal(const std::string& what, const std::string& why, const gp_Pnt& where);

// (mitcad#7065) The same of a loft along a center line, which is never built
// in pieces; `why`, why it was not given as it is (loft.cpp's along_bends).
std::string loft_crossing_refusal(const std::string& why, const gp_Pnt& where);

// The refusal of a sweep or a loft known to pass through itself at `fold`, not
// built or not sound: bend_refusal() where the profile reaches the center of a
// bend, else crossing_refusal().
std::string fold_refusal(const std::string& what, const std::string& profile, const BendFold& fold,
                         const std::string& why);

// (mitcad#7054) The finished solid `made`, checked as valid, of a sweep or a
// loft known to pass through itself at `fold`. One of positive volume is kept,
// as designs hold such bodies, whose fold can be a sliver at an end cap, but
// never without a word: a note in the refusal's words, with its place, which
// the feature shows as a warning. One turned inside out is refused
// (fold_refusal).
void keep_folded(Shape& made, const std::string& what, const std::string& profile, const BendFold& fold);

// (mitcad#7065) That note alone, for the walls of such a solid.
void note_folded(Shape& made, const std::string& what, const std::string& profile, const BendFold& fold);

} // namespace mitcad::geometry::detail
