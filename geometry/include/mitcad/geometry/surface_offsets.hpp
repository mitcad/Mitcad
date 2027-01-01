// SPDX-License-Identifier: MIT
#pragma once

// Surface modelling (mitcad#455): Offset Surface, Ruled Surface and
// Extend. None changes its inputs. Lengths are millimetres, angles
// radians.

#include <optional>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
// Extend up to a plane (mitcad#3666).
#include <gp_Pln.hxx>

#include "mitcad/geometry/shape.hpp"
// Curves of free edges (mitcad#2395).
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// A new surface body of the faces (references; every face when empty;
// with `chain` also the faces joined to them through smooth edges) offset
// `distance` along their normals, the faces' orientations applied
// (against them when negative; 0 copies them). Faces
// "<feature>:offset(<face>)" after the face each comes from. Refused in
// words (placed_error, the face painted; mitcad#5408): a distance that
// closes a face (nothing of it is left, its width said where it is
// planar), an offset face reaching far past the faces' box (left
// untrimmed), a result that is not a valid shape, a distance past a face's
// center of curvature on that side (mitcad#8090).
ShapePtr offset_surface(const std::string& feature, const Shape& body, const std::vector<std::string>& faces,
                        double distance, bool chain);

// Free edges of a body (they have no names): those of its open boundary
// at `index` (open_boundaries, surfaces.hpp), only those of the faces
// named in `faces` when any are.
struct OpeningEdges {
  int index = 0;
  std::vector<std::string> faces;
  std::vector<gp_Pnt> at; // of those, the edge nearest each point (none: all)
};

// Which way a ruled strip leaves its edge: along the normal of the face
// beside it, continuing the face (square to the edge, away from the face),
// at `angle` from the normal (or from `direction`) turned towards the
// face's continuation, or along `direction`.
enum class RuledMode { Normal, Tangent, Angle, Direction };
// Neighbouring strips at a sharp corner: leaning to meet along the
// corner's bisector, or a sector turned about the corner between them.
enum class RuledCorners { Mitre, Round };

struct RuledSpec {
  std::string feature;
  std::vector<std::string> edges; // references that join into chains (a strip each)
  std::vector<OpeningEdges> openings; // and free edges
  std::string face;               // the face beside the chain; empty: each edge's one face
  double distance = 0.0;          // > 0
  RuledMode mode = RuledMode::Normal;
  double angle = 0.0;
  std::optional<gp_Dir> direction;
  bool flip = false;
  RuledCorners corners = RuledCorners::Mitre;
};

// A new surface body: a strip `distance` wide off the chain of the body's
// edges, a face "<feature>:ruled(<edge>)" per named edge ("ruled(<face>)"
// for a free edge, after the face it leaves) and
// "<feature>:corner(<vertex>)" per round corner, sewn into one body.
ShapePtr ruled_surface(const Shape& body, const RuledSpec& spec);

// How Extend continues a surface: the surface itself, or leaving the edge
// tangent to it (G1) or also with its curvature (G2).
enum class ExtendMode { Natural, Tangent, Curvature };

// The surface body with the faces along the edges (references to free
// edges, and free edges of openings, each running along a side of its
// face's parameter range; a face bounded by that range alone) extended
// `distance` past them along the surface. A planar face trimmed inside its
// plane (mitcad#1955) is extended past straight edges of any direction:
// the plane continued square to each edge, joined to the face as one face.
// Natural also extends a face trimmed inside its surface's range, or past
// an edge that runs across that range (mitcad#2525: the rounded corners of
// an offset shell), and a plane past a curved edge (in every mode): the
// surface continued as it runs (a B-spline's end polynomials carried on),
// geodesics square to the edge `distance` long, the face's other edges
// kept and the extension's sides continuing its neighbouring edges. The
// faces keep their names; the body's faces are sewn again, far corners of
// neighbouring faces' extensions within 0.01 mm of each other together.
//
// A negative `distance` sets the boundary back instead (mitcad#3666): a
// strip as wide is taken off each face along its picked edges, measured
// along its own surface (the mode does not matter); see setback_face in
// the source for how the strip ends. Throws, in words, when nothing of a
// face would be left, when the strip would cut a face into separate
// pieces or leave it an invalid boundary (an inner boundary that folds
// over itself), and for a sharp corner between picked edges.
ShapePtr extend_surface(const Shape& body, const std::vector<std::string>& edges,
                        const std::vector<OpeningEdges>& openings, double distance, ExtendMode mode);

// Extend up to an object (mitcad#3666): what the continuation of the
// surface stops at. Curves in model space (sketch curves, edges of a
// body; one off the surface bounds it where it falls onto it along the
// surface's normals), the faces of `body` named in `faces` (every face
// when none), or an unbounded plane. One of the three; `body` is only
// read and must outlive the call.
struct ExtendTarget {
  std::vector<ModelCurve> curves;
  const Shape* body = nullptr;
  std::vector<std::string> faces;
  std::optional<gp_Pln> plane;
};

// The surface body with the faces along the edges (as extend_surface
// picks them) continued, in `mode`, up to the target: each face extended
// far enough to pass it (as extend_surface extends it), then cut where the
// target meets the continuation and the side holding the face kept. The
// faces keep their names. Throws, in words, when the target does not meet
// a face's continuation, meets only part of it (the continuation would run
// past it beside the target), or crosses the face itself.
ShapePtr extend_surface_to(const Shape& body, const std::vector<std::string>& edges,
                           const std::vector<OpeningEdges>& openings, const ExtendTarget& target,
                           ExtendMode mode);

// Curves of free edges (mitcad#2395: a loft's section of a surface body's
// free edges): the free edges `opening` picks, as the features above pick
// an opening's edges, in the opening's order, each with its curve as
// curves_of gives an edge's (sketch_ref.hpp) and the name of the face it
// bounds (empty when that face has none). Throws for an opening the body
// does not have.
struct FreeEdgeCurve {
  ModelCurve curve;
  std::string face;
};
std::vector<FreeEdgeCurve> opening_curves(const Shape& body, const OpeningEdges& opening);

} // namespace mitcad::geometry
