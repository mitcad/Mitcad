// SPDX-License-Identifier: MIT
#pragma once

// Faces on a sphere that hold one of its poles or a piece of its seam,
// rebuilt on the same sphere parameterized about another axis (mitcad#4498).
//
// A sphere made by revolving an arc that ends on the axis has its pole in
// the face and its seam running down from the pole. Cut by planes beside
// the axis (a revolved dome cut to a slab and split), the face keeps the
// pole and the piece of the seam between the pole and a cut edge: the cut
// edge is split where the seam ends on it, and the seam is an edge inside
// the face. The geometry kernel's offset of the body has to move that
// piece of the seam and the pole with the face and trim them where the
// offset neighbours cut the offset sphere. The same face on the sphere
// with its axis turned has neither: its pole and seam lie off the face,
// and its boundary is its cut edges only.

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A copy of `body` whose faces on a sphere that hold a pole or a seam edge
// and lie within less than half of the sphere are rebuilt on the same
// sphere with its axis turned so that its poles and seam lie off the face
// by at least a twentieth of the radius: the same faces, exactly, without
// the seam and pole edges, with the cut edge the seam ended on joined
// again where it was split there; the faces in the same order with their
// names, the shape's notes kept. Null where no face is such, or a face or
// the body does not rebuild valid with the same area.
ShapePtr spheres_turned_off_poles(const Shape& body);

// (mitcad#7156) The shapes of one boolean with the faces that lie on one
// sphere, coincident but closed along different lines, put on one
// parametrization of it. A ball a circular pattern turns about an axis
// through its centre, together with the rods on it, lands on itself: the
// copies' ball faces are one sphere, each with its poles and its seam round
// its own rod. The kernel's boolean of them cuts each face along the seams
// of all, and where such a seam runs through another copy's rod the joined
// sphere kept pieces of them: a joint of the rod and the ball in two edges,
// and a fillet round a joint that did not close.
//
// Where the seam of a face runs inside such a face of another shape, every
// face on that sphere that holds a pole or a piece of a seam is rebuilt on
// the same sphere about one common axis, its two poles and its whole seam
// inside each of those faces and at least three degrees off every edge on
// the sphere: one of the faces' own axes where that is at least half as far
// off as the best one, so that a shape already right stays as it is. The
// kernel then finds one seam and one sphere, trimmed by the rods alone. The
// faces are the same sets of points, their other edges and the names kept.
//
// The result has a place for each shape, null for one that stays as it is;
// it is empty where nothing is to be done, or where no common axis suits
// every such face (a half ball holds no whole seam), one of them does not
// rebuild valid with the same area or belongs to a surface body whose open
// edges have names.
std::vector<ShapePtr> coincident_spheres_on_one_axis(const std::vector<const Shape*>& shapes);

// (mitcad#8039) The shapes of one boolean with the balls whose poles another
// shape's surface passes beside, but not through, put on another axis. A
// cylinder of half a ball's radius that nearly touches the ball from inside
// has the ball's own axis almost on its side: the section curve passes both
// poles by a hair (1e-6 to 1e-3 of the radius), where the longitude turns by
// half a turn at once. The kernel's curve on the sphere cannot follow it: the
// section came out up to 0.07 mm off the two surfaces of a ball of radius 10,
// its edges up to 0.64 mm wide, and the boolean was refused or a little
// wrong. The same ball about an axis whose poles lie off the other body gives
// the exact section.
//
// A face on a sphere that holds a pole is turned where a face of another
// shape comes within a hundredth of the radius of the pole and does not go
// through it, unless their section is a circle (planes, spheres, surfaces
// round an axis through the centre). The new axis and seam are those of a
// fixed set, given by the sphere's own frame, that lie farthest off the other
// shapes, the poles by at least a twentieth of the radius. A whole ball is
// made anew; another face is rebuilt as coincident_spheres_on_one_axis
// rebuilds it, its other edges and the names kept.
//
// The result has a place for each shape, null for one that stays as it is
// (also where no axis suits it, such as a half ball, which holds no whole
// seam, or where it does not rebuild valid); it is empty where none is turned.
std::vector<ShapePtr> spheres_turned_off_passing_faces(const std::vector<const Shape*>& shapes);

} // namespace mitcad::geometry::detail
