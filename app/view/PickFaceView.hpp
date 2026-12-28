// SPDX-License-Identifier: MIT
#pragma once

// The view a component is shown in while its mount face is picked
// (mitcad#7326, app/COMMANDS.md "Mount Component: the flow of a new
// component"): from which side, and how large.
//
// From which side (pickFaceView): 45 degrees to the component's largest
// flat face. Faces are compared by their own area (their holes left out);
// those within 5 % of the largest count as equally large, and of them the
// one with the most round holes and slots is taken, then the one nearest to
// where the camera is now. Of the directions at 45 degrees round the face,
// the one from which most of it is seen past the component's other parts;
// of equal ones the one nearest to where the camera is now. A face of which
// nothing is seen from any of them (inside a housing) gives way to the next.
// Without a flat face that can be seen (a shaft with round ends) 45 degrees
// to the longest axis. The design's up (Z) stays up on the screen.
//
// How large (frameBoxIn): the component's box in the middle of the part of
// the view the panels leave free, filling a share of it in the direction
// that has the least room, in both projections.
//
// Read by the unit test pick_face_view; the view's part is
// view/PickFaceGlide.cpp.

#include <optional>

#include <QRectF>
#include <QSizeF>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

struct PickFaceView {
  gp_Dir toCamera; // from the component to the camera
  gp_Dir up;       // the camera's, square to it
  // The face's outward normal; none for a component without a flat face to
  // see.
  std::optional<gp_Dir> normal;
  // The axis it is shown at 45 degrees to instead.
  std::optional<gp_Dir> axis;
  double area = 0.0; // the face's, mm²
  int holes = 0;     // its round holes and slots
  double seen = 1.0; // the share of the face seen past the other parts
  // A point of the face that is seen, away from its edges where it can be.
  std::optional<gp_Pnt> point;
};

// The view of `component` (placed in the design) for a camera that now
// stands towards `present` from what it looks at and has `screenUp` up. None
// for a shape without faces. The shape is not changed.
std::optional<PickFaceView> pickFaceView(const TopoDS_Shape& component, const gp_Dir& present,
                                         const gp_Dir& screenUp);

// Where `camera` shows `box` in a view of `view` logical pixels: the
// rectangle round its corners. Empty for a void box.
QRectF boxInView(const Graphic3d_Camera& camera, const Bnd_Box& box, const QSizeF& view);

// The larger of the shares of `area`'s width and height that `box` fills.
double boxShare(const Graphic3d_Camera& camera, const Bnd_Box& box, const QSizeF& view, const QRectF& area);

// Moves and zooms `camera`, whose aspect is the view's, so that `box` fills
// `share` of `area` (logical pixels in the view) in the direction with the
// least room, in the middle of it; its direction, up and projection stay.
// False, the camera unchanged, for a void box or an empty area.
bool frameBoxIn(Graphic3d_Camera& camera, const Bnd_Box& box, const QSizeF& view, const QRectF& area, double share);

} // namespace mitcad
