// SPDX-License-Identifier: MIT
#pragma once

#include "framework/Selection.hpp"

namespace mitcad {

// Whether a highlight of an item of this kind fills faces of the bodies
// themselves, from the triangles the view draws those with: a face, a
// feature's faces, a whole body, a component's bodies. Such a fill lies
// exactly on faces the view draws, so it is drawn only where those are in
// sight by their own depth (mitcad#7104, view/BodyStencil.hpp), whether they
// are on one body or on several. A sketch region and a plane are filled with
// faces of their own; the other kinds are lines, points and marks. Every kind
// is named, so that a new one is decided here.
constexpr bool fillsBodyFaces(SelectKind kind) {
  switch (kind) {
  case SelectKind::Face:
  case SelectKind::Feature:
  case SelectKind::Body:
  case SelectKind::Component:
    return true;
  case SelectKind::None:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::Profile:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::Plane:
  case SelectKind::Axis:
  case SelectKind::Point:
  case SelectKind::SketchConstraint:
  case SelectKind::SketchDimension:
  case SelectKind::Sketch:
    return false;
  }
  return false;
}

} // namespace mitcad
