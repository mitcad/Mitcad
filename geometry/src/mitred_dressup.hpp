// SPDX-License-Identifier: MIT
#pragma once

// Roundings that take a face away, round a loop of edges, mitred where
// they meet (mitcad#1118).
//
// Along a straight edge between two planes, a rounding wider than one of
// the faces (a wall's top bevelled all across, then its outer edge rounded)
// takes that face away: its ball rolls on the face's far edge, and the
// rounding is a cylinder from its contact on the other face to that edge,
// where it meets the face beyond. Where such roundings run round a loop of
// edges (the outer top edges of a tray whose walls are bevelled all across),
// OCCT's corner, two roundings meeting where two more sharp edges meet,
// fails. Built here instead: each rounding's section (the material between
// the ball and the two faces, the face it takes away whole), swept along its
// edge and cut at each end by the plane halfway between it and the rounding
// it meets there, is cut from the body. The two roundings at a corner are
// mirror images of each other in that plane, so their cylinders meet on it:
// a mitre, as two equal roundings meet where the corner between them is
// sharp.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// One edge's rounding: the body's edge and its radius.
struct MitredEdge {
  int edge = -1;
  double radius = 0.0;
};

// The body with the roundings of the edges cut away, each named
// <feature>:fillet(<edge>), the body's faces keeping their names. Null
// unless every edge is a straight convex edge between two planes whose
// rounding takes one of them away, its ball rolling on that face's far
// edge (a line along the edge, between it and a plane), every end of every
// edge is the end of exactly one other edge whose rounding is its mirror
// image in the plane halfway between them, and the result is one valid
// solid.
ShapePtr mitred_fillet(const std::string& feature, const Shape& body, const std::vector<MitredEdge>& edges);

// Roundings that take narrow strips away whole, each ball rolling on its
// strip's far edge where the face beyond rises from that edge (mitcad#4196:
// a 0.2 wide ledge along a plate's top edge, a hinge's knuckle rising from
// its far edge, rounded with 26.5). Each strip is a plane bounded by its far
// edge (a line) and selected edges only: one straight edge between the
// strip and a plane, along the far edge, and the edges at its ends that
// curve from it to the far edge's ends (a tangent chain round earlier
// roundings of the plate's corners). The rounding of the straight edge is a
// cylinder from its contact on the plane to the far edge, as in a mitred
// rounding; its section is swept along the whole far edge, so that it runs
// on past the straight edge's ends over the end edges' faces as far as the
// strip reaches, and is cut from the body. The face beyond must rise from
// the far edge back over the strip (a concave edge), its plane there not
// closing in on the plane the ball rolls along below (where it does, the
// ball rests on it, mitcad#2352), and the ball stay behind it. The
// rounding's face is named <feature>:fillet(<straight edge>), the body's
// faces keep their names. Null unless every selected edge belongs to one
// such strip, all of a strip's edges with one radius, nothing but the
// strips is taken away and the result is one valid solid.
ShapePtr rolled_on_far_edges(const std::string& feature, const Shape& body, const std::vector<MitredEdge>& edges);

} // namespace mitcad::geometry::detail
