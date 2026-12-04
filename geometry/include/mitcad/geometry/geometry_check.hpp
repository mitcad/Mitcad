// SPDX-License-Identifier: MIT
#pragma once

// Check Geometry (mitcad#3113): what is wrong with a body's B-rep before
// Stitch, Shell or a boolean meets it, each finding with the faces, edges
// and vertices it is about (indices of the body) and where it is. Read
// only: the body is not modified.
//
// What is looked for:
//   openings              loops of free edges (edges of one face, not a
//                         seam of it): a surface body's expected open
//                         boundary, an invalid hole in a solid
//   gaps                  two free edges that come within the gap limit of
//                         each other without sharing a vertex: a candidate
//                         for Stitch, measured as the smallest and the
//                         largest distance along the shorter edge
//   non-manifold edges    three or more faces at an edge
//   non-manifold vertices faces that meet at a vertex without an edge
//                         joining them there (two fans at one point)
//   collapsed edges       an edge not longer than its tolerance that is
//                         not a pole's degenerate edge
//   small edges           an edge shorter than the small geometry limit
//   collapsed faces       a face of (almost) no area
//   small faces           a face narrower than the small geometry limit (a
//                         sliver: twice its area over its perimeter)
//   self-intersecting     a face whose boundary crosses itself or whose
//   faces                 boundaries cross each other (OCCT's checker), or
//                         whose surface folds over itself inside its
//                         boundary (mitcad#3307, an own check: the
//                         surface's normal turns over between points of
//                         its parameter range, which OCCT's checker does
//                         not look at)
//   intersecting faces    faces or edges of the body that cross each other
//                         where they share no edge (OCCT's self-
//                         interference check)
//   inconsistent          two faces whose normals disagree across the edge
//   orientation           between them: the edge runs the same way in both
//   inside-out solids     a solid whose faces point into it (its volume is
//                         negative)
//   invalid geometry      what else OCCT's checker finds: curves off their
//                         faces, wrong tolerances, missing curves; the
//                         checker's status names are the finding's detail
// A finding is invalid geometry, an opening a surface body is expected to
// have, or a warning by a limit (small edges and faces, gaps). A valid
// sharp edge is no finding.

#include <array>
#include <string>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"

namespace mitcad::geometry {

// The limits of the check (mm).
struct GeometryCheckLimits {
  // Free edges at most this far apart are a candidate gap.
  double gap = 1.0;
  // Edges shorter and faces narrower than this are small.
  double small = 0.01;
  // Whether faces are checked for crossing each other (the slowest part).
  bool intersections = true;
};

enum class CheckSeverity {
  Invalid, // the geometry is wrong
  Opening, // an open boundary a surface body is expected to have
  Warning, // under or within a limit
};

enum class CheckKind {
  Opening,
  Gap,
  NonManifoldEdge,
  NonManifoldVertex,
  CollapsedEdge,
  SmallEdge,
  CollapsedFace,
  SmallFace,
  SelfIntersectingFace,
  IntersectingFaces,
  Orientation,
  InsideOut,
  InvalidGeometry,
};

// The kinds, in the order the check reports them.
constexpr int kCheckKinds = 13;

// A kind's word in the model's answer: "opening", "gap",
// "non_manifold_edge", "non_manifold_vertex", "collapsed_edge",
// "small_edge", "collapsed_face", "small_face", "self_intersecting_face",
// "intersecting_faces", "orientation", "inside_out", "invalid".
const char* check_kind_word(CheckKind kind);

// The most findings of one kind listed; the others are counted only.
constexpr int kMostFindingsPerKind = 200;

// Where invalid geometry is (CheckKind::InvalidGeometry): at a vertex, an
// edge, a face (or its boundary) or the faces of a shell or solid.
enum class CheckPart { None, Vertex, Edge, Face, Shell };

// An opening as a definition names it (Patch's `opening`, mitcad#1927, and
// the view's picks of free edges, app/framework/OpeningEdges.hpp): the
// primary names of the faces its edges bound, sorted, each once (unnamed
// faces left out; none: it cannot be named), and its place among the
// openings along the same faces, in the order of open_boundaries.
struct OpeningName {
  NameList faces;
  int index = 0;
};

// A free edge a finding is about, which has no name of its own: the
// opening it lies on (an index of GeometryCheck::openings) and the middle
// of the edge, as the view names a single free edge (mitcad#1955).
struct FreeEdgeName {
  int edge = -1;
  int opening = -1;
  gp_Pnt middle;
};

struct CheckFinding {
  CheckKind kind = CheckKind::InvalidGeometry;
  CheckSeverity severity = CheckSeverity::Invalid;
  CheckPart part = CheckPart::None;
  // What it is about, what is shown and framed: indices in the body, each
  // once, in index order. An opening's, a gap's and an edge's findings
  // list edges, a non-manifold vertex's its vertex, a face's and an
  // orientation's faces, intersecting faces the faces, edges and vertices
  // that cross, invalid geometry the vertex, edge or faces of its part.
  std::vector<int> faces;
  std::vector<int> edges;
  std::vector<int> vertices;
  // Its measure (mm): an opening's length, a gap's smallest distance, an
  // edge's length, a face's width (twice its area over its perimeter); 0
  // where it has none.
  double value = 0.0;
  // A gap's largest distance along the shorter of its two edges.
  double largest = 0.0;
  // An opening whose edges close up.
  bool closed = false;
  // A point of it: the middle of its first edge, its first vertex, the
  // middle of a gap's closest points, else the middle of its box.
  gp_Pnt at;
  // A gap's closest points: `from` on its first edge, `to` on the other.
  gp_Pnt from;
  gp_Pnt to;
  // The bounds of what it is about: x, y, z low, then x, y, z high.
  std::array<double, 6> box{};
  // The checker's status names for invalid geometry
  // ("BRepCheck_InvalidCurveOnSurface"; several joined by ", "), the
  // self-interference check's for intersecting faces, kFoldDetail for a
  // face whose surface folds over itself; empty otherwise.
  std::string detail;
  // An opening's loop: an index of GeometryCheck::openings; -1 for the
  // other kinds.
  int opening = -1;
  // The free edges without a name among `edges` (not of an opening's
  // finding, which names its whole loop), in the order of `edges`.
  std::vector<FreeEdgeName> free_edges;
};

// The words of a severity ("invalid", "opening", "warning") and of a part
// ("vertex", "edge", "face", "shell"; "" for none) in the model's answer.
const char* check_severity_word(CheckSeverity severity);
const char* check_part_word(CheckPart part);

struct GeometryCheck {
  // The body has a solid; else it is a surface body.
  bool solid = false;
  // OCCT's checker finds the body valid.
  bool valid = true;
  // The check for intersecting faces ran (GeometryCheckLimits::
  // intersections) but could not finish: what it found so far is listed.
  bool intersections_failed = false;
  int faces = 0;
  int edges = 0;
  int vertices = 0;
  // Every finding of each kind found, in CheckKind's order, also those
  // beyond kMostFindingsPerKind.
  std::array<int, kCheckKinds> counts{};
  // The findings listed: by kind in CheckKind's order; the openings in the
  // order of open_boundaries (surfaces.hpp), those of the other kinds by
  // their edges, then faces, then vertices.
  std::vector<CheckFinding> findings;
  // The body's openings as they are named, in the order of open_boundaries.
  std::vector<OpeningName> openings;
};

// Checks the body within the limits (a gap limit of 0 looks for free edges
// that touch; a small limit of 0 looks for no small edges and faces). The
// self-interference check stops on a cancel request (cancel.hpp); between
// its steps the check does too. Throws for limits that are negative or not
// finite.
GeometryCheck check_geometry(const Shape& body, const GeometryCheckLimits& limits = GeometryCheckLimits());

// The detail of a self-intersecting face whose surface folds over itself
// inside its boundary (mitcad#3307), in words: the application shows it.
constexpr const char* kFoldDetail = "the surface folds over itself";

// Gaps between bodies (mitcad#3307): the gaps before a Stitch of several
// surface bodies, which check_geometry of each body alone does not see.

// One edge of a gap between bodies: its body (an index of the bodies
// checked together), its free edge (an index in that body) and, for an
// edge without a name, that edge by the opening it lies on in its body
// (`free_edge.opening` an index of BodyGaps::openings of the body, -1 for
// an edge with a name of its own).
struct GapSide {
  int body = -1;
  int edge = -1;
  FreeEdgeName free_edge;
};

// A gap between free edges of two bodies, measured where the bodies are
// placed.
struct BodyGap {
  // The lower body index first.
  std::array<GapSide, 2> sides;
  // The smallest distance and the largest along the shorter edge (mm).
  double value = 0.0;
  double largest = 0.0;
  // The closest points, `from` on the first side's edge, where the bodies
  // are placed; the same points in the first side's body's own
  // coordinates.
  gp_Pnt from;
  gp_Pnt to;
  gp_Pnt from_in_first;
  gp_Pnt to_in_first;
  // The bounds of the two edges where the bodies are placed: x, y, z low,
  // then x, y, z high.
  std::array<double, 6> box{};
};

struct BodyGaps {
  // Every gap found, also those beyond kMostFindingsPerKind.
  int found = 0;
  // The gaps listed, at most kMostFindingsPerKind: by their bodies, then
  // by their edges.
  std::vector<BodyGap> gaps;
  // Each body's openings as they are named (as GeometryCheck::openings
  // names them), in the order of the bodies.
  std::vector<std::vector<OpeningName>> openings;
};

// Pairs of free edges of different bodies, each body placed by its map
// (`places` as many as `bodies`; the identity leaves a body where it is),
// that come within `limits.gap` of each other and run alongside each
// other (as check_geometry's gaps within a body). The other limits are not
// used. Read only: free edges are placed as copies or by location. Stops
// on a cancel request; throws for a gap limit that is negative or not
// finite, for maps that do not match the bodies and for a mesh body.
BodyGaps check_gaps_between(const std::vector<ShapePtr>& bodies, const std::vector<Affine>& places,
                            const GeometryCheckLimits& limits = GeometryCheckLimits());

} // namespace mitcad::geometry
