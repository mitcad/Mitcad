// SPDX-License-Identifier: MIT
#pragma once

#include <Graphic3d_Camera.hxx>

namespace mitcad {

// The camera of one pane of Multiple Viewports while the 3D view is not over
// it (mitcad#7663, view/ViewPanes.hpp), or the view's before they opened:
// with what the view keeps beside the camera of its projection.
struct PaneCamera {
  occ::handle<Graphic3d_Camera> camera;
  bool orthographicFaces = false; // Perspective with Orthographic Faces (mitcad#2473)
  bool monoPerspective = false;   // what Anaglyph 3D goes back to (mitcad#1449)
};

} // namespace mitcad
