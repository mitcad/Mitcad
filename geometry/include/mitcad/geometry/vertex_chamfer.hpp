// SPDX-License-Identifier: MIT
#pragma once

// Vertex chamfers (mitcad#3943): corners of a solid cut off, each by the
// triangle through points on its three edges, the rest of those edges left
// sharp. Lengths are millimetres.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// One of a corner's edges with its distance from the vertex.
struct VertexChamferEdge {
  std::string edge;
  double distance = 0.0;
};

// A corner: the vertex by its name in the body, and either one `distance`
// along each of its three edges (`edges` empty) or each of its three edges
// with its own distance (`edges` names each of them once; `distance`
// unused).
struct VertexChamferCorner {
  std::string vertex;
  double distance = 0.0;
  std::vector<VertexChamferEdge> edges;
};

// Cuts each corner off the body. The body is one valid closed solid whose
// every edge lies between two faces. At each vertex exactly three distinct
// straight edges of nonzero length and three distinct planar faces meet,
// every edge between two of the faces and convex (an outside corner).
// P1, P2 and P3 lie on the vertex's edges at their distances from the
// vertex V, measured on the body as given; each distance is a finite
// length greater than zero that leaves its point inside its edge, clear of
// the edge's other end. The tetrahedron V P1 P2 P3 is removed (a bounded
// cut, never a plane through the body): it may reach no face or edge of
// the body but V's three faces and edges, no other corner's tetrahedron,
// and two corners at the ends of one edge may not take up its length
// between them. Every corner is checked on the same body before any is
// cut; one that fails fails the whole operation, with an error that names
// the vertex and the edge, face or second vertex it is about (places;
// user_error.hpp). The result must be one valid closed solid with each
// corner's whole triangle as one face and the volume of the body less the
// tetrahedra.
//
// Faces: <feature>:vertex(<vertex>) for each corner's triangle, <vertex>
// the vertex's name in the body (whatever the corners' order); the body's
// faces keep their names, the three faces at each corner trimmed, so the
// three shortened edges keep theirs. The body is not modified.
ShapePtr vertex_chamfer(const std::string& feature, const Shape& body,
                        const std::vector<VertexChamferCorner>& corners);

} // namespace mitcad::geometry
