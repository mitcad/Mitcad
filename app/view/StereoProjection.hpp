// SPDX-License-Identifier: MIT
#pragma once

// Anaglyph 3D's switch with the height kept (mitcad#4773). OCCT's stereo
// camera is a perspective one: the height it shows at the target follows
// its eye's distance. An orthographic camera's height is its scale, which
// OCCT keeps apart from the eye (an orthographic zoom changes the scale
// only), and the switch was a bare SetProjectionType: from an orthographic
// view zoomed in or out the stereo camera showed the height its old eye
// distance gave, as if the view had been fitted, and off again the
// orthographic camera showed the scale it had before, whatever the stereo
// view had been zoomed to. Here a switch goes through the perspective
// projection with the height kept (view/FaceProjection.hpp), as View ›
// Camera's switch does. OcctViewer::keepProjection calls them; the unit
// tests (tests/stereo_projection.cpp) check them on OCCT's cameras.

#include <Graphic3d_Camera.hxx>

#include "CameraHeight.hpp"
#include "FaceProjection.hpp"

namespace mitcad {

// Makes `camera` a stereo one showing the height it shows at the target:
// an orthographic camera becomes a perspective one with its eye where it
// shows that height first. The field of view stays as it is (the caller
// sets Anaglyph 3D's with setFieldOfViewKeepingHeight).
inline void setStereoKeepingHeight(Graphic3d_Camera& camera) {
  if (camera.IsStereo()) {
    return;
  }
  if (camera.IsOrthographic()) {
    setProjectionKeepingHeight(camera, false);
  }
  camera.SetProjectionType(Graphic3d_Camera::Projection_Stereo);
}

// Makes a stereo `camera` a mono one, orthographic or perspective, with
// the field of view `degrees`, showing the height the stereo camera shows
// at the target. A camera that is not a stereo one is left as it is.
inline void setMonoKeepingHeight(Graphic3d_Camera& camera, bool orthographic, double degrees) {
  if (!camera.IsStereo()) {
    return;
  }
  // The perspective shows what the stereo camera shows (both from the eye's
  // distance and the field of view).
  camera.SetProjectionType(Graphic3d_Camera::Projection_Perspective);
  setFieldOfViewKeepingHeight(camera, degrees);
  if (orthographic) {
    setProjectionKeepingHeight(camera, true);
  }
}

} // namespace mitcad
