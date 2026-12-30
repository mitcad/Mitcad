// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <functional>
#include <memory>
#include <optional>

#include <QPoint>
#include <QToolButton>

#include <AIS_ViewCube.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_Camera.hxx>
#include <V3d_TypeOfOrientation.hxx>
#include <gp_Dir.hxx>
#include <gp_XYZ.hxx>

#include "CubeBody.hpp"
#include "ViewCubeLabel.hpp"

class QContextMenuEvent;
class QEnterEvent;
class QEvent;
class QKeyEvent;
class QMouseEvent;
class QPaintEvent;

namespace mitcad {

// The orientation cube (mitcad#430): AIS_ViewCube's picking, hover, turns
// and logs, drawn in glass of its own. Over a dark background dark smoked
// glass with light names, over a light one frosted light glass with dark
// names; the faces a little see-through (only those in front are drawn, the
// names are in their textures), the edges and corners AIS_ViewCube's flat
// bevels, a shade apart, the axes in colour (X red, Y green, Z blue), the
// hover in the accent. The Plain style (setViewCubeStyle, mitcad#4774)
// draws it in one opaque colour instead of the glass.
occ::handle<AIS_ViewCube> makeViewCube();

// The cube as large as AIS_ViewCube::SetSize(size) makes AIS_ViewCube's
// own cube, a tenth larger across, with wider bevels (mitcad#1620): its
// face 0.86 of the size and the bevels of its edges and corners 0.29 of it
// (AIS_ViewCube's 0.15), so that the edges and corners are about twice as
// easy to hit; the axes and their letters for the size (scaleViewCube).
// AIS_ViewCube::Size() is then the face's side; viewCubeSize gives `size`
// back. The caller sets the font height after it, and redisplays the cube.
void sizeViewCube(AIS_ViewCube& cube, double size);
// The size sizeViewCube gave the cube last (its Size() for another cube).
double viewCubeSize(const AIS_ViewCube& cube);
// The axes' thickness and letters for the cube's size (sizeViewCube).
void scaleViewCube(AIS_ViewCube& cube);

// Whether the view's background is dark: the cube's glass follows it. The
// caller redisplays the cube.
void setViewCubeBackdrop(AIS_ViewCube& cube, bool dark);

// The cube in a perspective of its own (mitcad#774), whatever the view's
// projection: seen from straight in front of its middle, from where a 45
// degree field of view (the view's default) shows twice its size, and as
// large as the orthographic cube where its front face is. Its faces, edges,
// corners, axes, hover and picking are made so on its geometry, for the
// direction setViewCubeEye gives; the caller draws it with an orthographic
// transform persistence and redisplays it. True when it changed: the caller
// then redisplays the cube and computes its picking again.
bool setViewCubePerspective(AIS_ViewCube& cube, bool perspective);
// The direction from the cube towards the eye (the camera's direction
// reversed). True when the cube's own perspective changed with it: the
// caller then redisplays the cube and computes its picking again.
bool setViewCubeEye(AIS_ViewCube& cube, const gp_Dir& toEye);
// Where the cube draws a point of its own coordinates: through its own
// perspective, or the point itself without one.
gp_XYZ viewCubePoint(const AIS_ViewCube& cube, const gp_XYZ& point);

// The height of the faces' names in percent (mitcad#3131, GitHub
// mitcad/Mitcad#1075): 100 (the default, as before), 110, 125 or 150
// (kCubeLabelHeights in ViewCubeLabel.hpp; any other reads as 100), the
// letters stretched vertically only, centred and within their faces
// (viewCubeLabelPath). True when it changed: the caller then redisplays
// the cube. Picking does not change with it.
bool setViewCubeLabelHeight(AIS_ViewCube& cube, int percent);

// The cube's style (mitcad#4774, GitHub mitcad/Mitcad#1638): Glass (the
// default, as described at makeViewCube) or Plain, its six faces and the
// bevels of its edges and corners in one opaque neutral colour (a light
// grey over a light background, a dark grey over a dark one, following
// setViewCubeBackdrop), without the glass's gradient, sheen or
// transparency, with thin lines in the glass's bevel colour along each
// face's edges (plainCubeFace in ViewCubeLabel.hpp). Both are lit the same
// way, so the faces still shade with the light; the names, their height,
// the hover, the axes, the size, the projection and the picking stay. True
// when it changed: the caller then redisplays the cube.
bool setViewCubeStyle(AIS_ViewCube& cube, CubeStyle style);

// The axes' letters as pictures instead of OCCT's text (mitcad#7300,
// view/AxisLetters.hpp): the same letters at the same places. True when it
// changed: the caller then redisplays the cube.
bool setViewCubeAxisPictures(AIS_ViewCube& cube, bool pictures);

// What frames the end of the turn a click on the cube starts (mitcad#2684):
// called with the turn's end camera (AIS_ViewCube's: turned to the face,
// edge or corner clicked, not fitted yet; faces, edges and corners alike
// since mitcad#3096); it fits or places the camera and returns true, or
// returns false to leave the camera to AIS_ViewCube's own fit. An empty
// function (the default) leaves every turn to AIS_ViewCube.
using ViewCubeFit = std::function<bool(const occ::handle<Graphic3d_Camera>& end)>;
void setViewCubeFit(AIS_ViewCube& cube, ViewCubeFit fit);

// The axis triad's letters (mitcad#5669): the point each of X, Y and Z is
// written at, in the cube's own coordinates as drawn (viewCubePoint), its
// letter standing above and right of it (the text's bottom left), and the
// letters' height, both in the cube's units (device pixels).
std::array<gp_XYZ, 3> viewCubeAxisLetters(const AIS_ViewCube& cube);
double viewCubeAxisLetterHeight(const AIS_ViewCube& cube);
// How far from the cube's middle the axis triad reaches in the cube's units
// whichever way the view turns, in the cube's own perspective too: its
// letters' points, the farthest, its arrowheads and the ball at its origin.
// The letters stand above their points, so no part reaches lower below the
// middle: the part of the view the cube's corner keeps clear below the
// cube (OcctViewer::cubeCornerDepth).
double viewCubeAxesReach(const AIS_ViewCube& cube);

// A body of the open design in the cube's place (mitcad#5825,
// view/CubeBody.hpp), or the cube again with null (or an empty mesh): the
// body drawn opaque in its appearances' colours (`colors`, mitcad#6379: each
// face in its own, else in the body's, else in the glass's bevel colour),
// aligned with the design's axes and turning with the camera, scaled into
// the sphere inside the cube's box (so inside the cube's place whichever
// way the view turns, at every cube size), through the cube's own
// perspective as its parts are.
// Each of its triangles picks and hovers as the cube's part it stands for
// (CubeBodyTriangle::target): the hover draws that part's triangles in the
// accent, a click turns to its direction, a drag orbits, the right button
// opens the cube's menu, as on the cube. Picked by the nearest triangle
// under the pointer, whichever way it faces, so the part picked is the one
// drawn there in either projection. The axes, the size, the place and the
// names' settings stay. True when it changed: the caller then redisplays
// the cube and computes its picking again.
// Other colours on the same mesh change it too; its picking then stays.
bool setViewCubeBody(AIS_ViewCube& cube, std::shared_ptr<const CubeBodyMesh> body,
                     const CubeBodyColors& colors = CubeBodyColors());
// How many distinct colours the body in the cube's place is drawn in; 0 for
// the cube.
int viewCubeBodyColorCount(const AIS_ViewCube& cube);
// Whether a body stands for the cube.
bool viewCubeShowsBody(const AIS_ViewCube& cube);

// The hover of the cube's part under the pointer as drawn (mitcad#6567): the
// part, its triangles in the cube's own coordinates as drawn
// (viewCubePoint), and how far (in the cube's units, device pixels) the
// farthest of their corners lies from where that part's hover belongs as the
// cube is now, 0 on the part. The cube redisplayed (after setViewCubeEye,
// setViewCubePerspective or setViewCubeBody) makes the hover in sight again
// with it, so that it stays on its part while the camera turns. For tests
// and the log.
struct ViewCubeHover {
  V3d_TypeOfOrientation part = V3d_Xpos;
  occ::handle<Graphic3d_ArrayOfTriangles> triangles;
  double gap = 0.0;
};
// None while no part of the cube is lit.
std::optional<ViewCubeHover> viewCubeHover(const AIS_ViewCube& cube);

// The Home button at the cube: a small capsule of the cube's glass, its
// house in the colour of the cube's names, the accent on hover and as the
// focus ring while it has the keyboard (the corner's handle is one too).
class ViewCubeHomeButton : public QToolButton {
public:
  explicit ViewCubeHomeButton(QWidget* parent);
  // The glass over a dark background or a light one.
  void setDark(bool dark);

  // A menu of the button's own (mitcad#4119: the Home button opens the
  // orientation cube's): a right-click on it (the right button released
  // over it; macOS gives a Ctrl+click and a two-finger click as one) calls
  // `request` with the pointer's place, the Menu key or Shift+F10 while it
  // has the keyboard with the place below it (`keyboard` true). The right
  // button's press and release are then the button's, not the view's
  // beneath. Without one (the default, the corner's handle and its Pan and
  // Zoom controls) the right button goes on to the view as before.
  using MenuRequest = std::function<void(const QPoint& global, bool keyboard)>;
  void setMenuRequest(MenuRequest request);

protected:
  void paintEvent(QPaintEvent* event) override;
  void enterEvent(QEnterEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  bool event(QEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;

private:
  static bool isMenuKey(const QKeyEvent* event);
  void requestMenu(const QPoint& global, bool keyboard);

  bool m_dark = false;
  bool m_hovered = false;
  MenuRequest m_menuRequest;
  // The right button pressed on the button, its release still to come.
  bool m_rightPressed = false;
  // A key's menu asked for in this pass of the event loop: the keyboard's
  // context menu event a platform may send after the same key opens none.
  bool m_keyMenu = false;
};

} // namespace mitcad
