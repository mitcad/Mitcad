// SPDX-License-Identifier: MIT
#pragma once

// Flat layers united in their plane (mitcad#5994): the union of solids that
// are each a straight prism between the same two planes z = z0 and z = z1,
// as a circuit board's copper and silkscreen layers are (the outlines of
// tracks, pads and zones swept through the layer's thickness).

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The union of the shapes, each of whose solids is a straight prism
// between the planes z = z0 and z = z1 (every face a cap on one of those
// planes or a side wall parallel to the z axis: a plane, a cylinder or a
// linear extrusion along it). Their faces on z = z0 are united in that
// plane (OCCT's general fuse splits their edges; the edges with material on
// one side only, by its records and by a look into the caps themselves,
// bound the islands, one face each, a cut of no width from an island's
// outline to a hole gone) and each united face is swept to z1
// once: the same material as the union of the solids (unite, pattern.hpp),
// one solid per connected island, without OCCT's union of hundreds of
// solids' side walls and coplanar caps (a board's copper: 110 to 160 s a
// layer). The result's faces have no names. Throws std::invalid_argument
// when a shape is not such a prism, and std::runtime_error when the union in
// the plane fails, its outline does not close, or it does not give a valid
// result of the volume a union must have (at least the largest shape's, at
// most all of theirs): the caller then unites the solids themselves. The
// shapes are not changed.
ShapePtr unite_flat_layer(const std::vector<const Shape*>& shapes, double z0, double z1);

} // namespace mitcad::geometry
