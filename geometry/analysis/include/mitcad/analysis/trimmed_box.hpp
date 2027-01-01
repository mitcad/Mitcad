// SPDX-License-Identifier: MIT
#pragma once

// Boxes of shapes over their trimmed faces (mitcad#2020).
//
// OCCT's optimal box of a face (BRepBndLib::AddOptimal) is the box of its
// surface over the rectangle of parameters its boundary spans, shrunk to
// the boundary's box only where OCCT's check finds that the surface's
// extreme lies outside the face; on a face flagged as its surface's natural
// restriction the rectangle is the surface's whole range. A face that fills
// part of its rectangle (a fillet's corner plate, trimmed from a larger
// approximating surface) then reads larger than it is: millimetres on the
// corners of a rounded bend.
//
// The boxes here are the faces' own: on each side, the farthest point of
// the face's boundary, or of its interior where the surface turns back
// inside the face (a point where the surface's normal is along the axis).
//
// In the analysis library (mitcad#2668), below the geometry library, so that
// analysis' own boxes (bounds(): Physical Properties, Section Analysis'
// measure) box a face OCCT's optimal box fails on the same way; the
// geometry library's `mitcad/geometry/trimmed_box.hpp` names these.

#include <cstddef>
#include <functional>

#include <Bnd_Box.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

namespace mitcad::analysis {

// The box of the face's points: its boundary edges' optimal box, widened
// on each side to the farthest interior point of the face where its surface
// has an extreme along that axis. Not enlarged by tolerances. A face
// without a surface (a mesh face) or without boundary edges gets OCCT's
// optimal box.
//
// A face whose surface OCCT cannot evaluate at some points of that
// rectangle outside the face (mitcad#2633: OCCT's optimal box then throws)
// is boxed the same way, from its boundary and its interior, OCCT's box
// from the surface's own bounds standing in for the optimal one, or none:
// then every side is searched. Where the search cannot be trusted (cut
// short, or the surface has no value at a point inside the face) a side
// keeps OCCT's box, which holds the face; without one, OCCT's failure is
// thrown as before.
Bnd_Box trimmed_face_box(const TopoDS_Face& face);

// The box of the shape: its faces' trimmed boxes (on all cores), then the
// optimal boxes of the edges not in faces and the vertices not in edges,
// as BRepBndLib::AddOptimal(shape, box, false, false) adds them. Void for a
// shape whose faces have no surfaces (a mesh body: its triangulation's box
// is the caller's). A face whose quick box (of its edges' and its surface's
// poles, or measured at once where they are analytic) lies inside the box of
// the faces measured before it cannot widen that box and is not measured
// (mitcad#6594; a tie within 1e-8 counts as inside); `measured`, when given, is set to the number of
// faces that were. `stop`, when given, is asked before each face, from the
// worker threads too: once it says yes no more faces are measured and the
// box is not the shape's (mitcad#7744); the caller throws it away.
Bnd_Box trimmed_box(const TopoDS_Shape& shape, int* measured = nullptr, const std::function<bool()>& stop = {});

// Whether OCCT's quick box of the face (BRepBndLib::Add from its geometry,
// without triangulations) holds all of it: the boxes of analytic and
// polynomial surfaces over the face's parameters, and a plane's from its
// edges' curves, are the curves' or surfaces' own or those of their poles;
// others are sampled. False for a face without a surface.
bool box_holds_face(const TopoDS_Face& face);

// How many faces trimmed_face_box has boxed since the program started: for
// tests that a placed body is boxed once (mitcad#8051).
std::size_t faces_boxed();

} // namespace mitcad::analysis
