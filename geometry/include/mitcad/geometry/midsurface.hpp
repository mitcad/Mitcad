// SPDX-License-Identifier: MIT
#pragma once

// Midsurface (mitcad#2643): the mid-surface of a thin-walled solid as a
// surface body. Lengths are millimetres. The body is left as it is.

#include <string>
#include <utility>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// One patch of the mid-surface: the surface halfway between one wall's
// opposite faces (one or more pairs on the same mid-surface: a plate whose
// top a rib splits in two), its pieces named `face` (`<feature>:mid(<a
// face of the first side>)`, "#k" on each where there are several).
// `first` are the wall's faces on the side the patch's normal points to,
// `second` those on the other. The wall's thickness is measured along the
// patch's normal between its two sides over the region where they face
// each other: `thickness` its mean over that region (the constant
// thickness of offset faces), `min_thickness` and `max_thickness` its
// least and greatest (different only for planar faces at an angle, a
// tapered wall). `area` is the patch's own (mm²), its extensions to the
// other patches included.
struct MidsurfacePatch {
  std::string face;
  std::vector<std::string> first;
  std::vector<std::string> second;
  double thickness = 0.0;
  double min_thickness = 0.0;
  double max_thickness = 0.0;
  double area = 0.0;
};

// What midsurface() made: the surface body, its patches in a geometric
// order, and the faces of the solid left out (named on the input body).
// `unmatched` are faces the search found no opposite face for (not the
// narrow faces along a wall's edges or where walls meet), or the faces of
// asked-for pairs that are no opposite walls; `unmatched_pairs` counts
// those pairs.
struct MidsurfaceResult {
  ShapePtr shape;
  std::vector<MidsurfacePatch> patches;
  std::vector<std::string> unmatched;
  int unmatched_pairs = 0;
};

// The mid-surface of the solid `body`. Without `pairs` the opposite faces
// of its walls are searched for: a face and the face a line from it into
// the material along its normal first meets, when they are offsets of each
// other at a constant distance (parallel planes, coaxial cylinders and
// cones, concentric spheres, any surface and its offset), or planes at an
// angle of up to 20 degrees (a tapered wall), and the wall they bound is
// thinner than the region where they face each other is wide. With
// `pairs` (each a face of the body and its opposite face, by name) only
// those are used. Each wall gives the surface halfway between its faces
// (planes at an angle: the plane bisecting them) over the region where
// they face each other, extended through the material where walls meet
// up to where it meets the other walls' surfaces and trimmed there; the
// patches share their edges where they meet. One shell when no edge has
// more than two faces, else one compound of the faces (a rib standing on
// a plate). Throws for a body without a solid, a pair name that finds no
// face, and when no wall is found.
MidsurfaceResult midsurface(const std::string& feature, const Shape& body,
                            const std::vector<std::pair<std::string, std::string>>& pairs);

} // namespace mitcad::geometry
