// SPDX-License-Identifier: MIT
// The orientation cube's hover while the camera turns (mitcad#6567, GitHub
// mitcad/Mitcad#1909; view/ViewCube.hpp): in the cube's own perspective the
// lit part's triangles depend on the camera's direction, and the context
// lights a part only when it picks, which it does not while the camera is
// navigated. The cube as OcctViewer::updateCubeEye turns it (the eye set,
// the cube redisplayed), nothing picked in between:
// - each of the 26 parts, lit from the front and then seen from an
//   isometric direction: every corner of the hover where the cube draws
//   that corner of the part now (viewCubePoint of the orthographic cube's
//   hover, so the lift above a face included), not where it was;
// - the same for the regions of a body in the cube's place;
// - the presentation shown holds those triangles and nothing else;
// - the perspective switched off and on with a part lit: the orthographic
//   hover, then the perspective one;
// - the orthographic cube: its hover stays as it is while the camera turns;
// - a hover put out stays out when the cube is drawn anew.
// OCCT's context without a window, a view or an OpenGL context.
#include "UnitTests.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <optional>
#include <vector>

#include <OpenGl_GraphicDriver.hxx>

#include <AIS_InteractiveContext.hxx>
#include <AIS_ViewCube.hxx>
#include <Aspect_DisplayConnection.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_Structure.hxx>
#include <Prs3d_Drawer.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <V3d_TypeOfOrientation.hxx>
#include <V3d_Viewer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "view/CubeBody.hpp"
#include "view/ViewCube.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_cube_hover.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

using namespace mitcad;

// The arrays hold single precision coordinates of up to about 100.
constexpr double kTolerance = 1e-3;

// The context as the 3D view has it, without a view to draw in.
struct Scene {
  occ::handle<V3d_Viewer> viewer;
  occ::handle<AIS_InteractiveContext> context;

  Scene() {
    const occ::handle<OpenGl_GraphicDriver> driver =
        new OpenGl_GraphicDriver(occ::handle<Aspect_DisplayConnection>(), false);
    viewer = new V3d_Viewer(driver);
    context = new AIS_InteractiveContext(viewer);
  }

  occ::handle<AIS_ViewCube> newCube() const {
    const occ::handle<AIS_ViewCube> out = makeViewCube();
    context->Display(out, 0, 0, false);
    return out;
  }

  // The part lit as the context lights the one it detects; its last step
  // (PrsMgr_PresentationManager::EndImmediateDraw) shows the presentation
  // in each view, of which there is none here.
  void light(const occ::handle<AIS_ViewCube>& cube, V3d_TypeOfOrientation part) const {
    const occ::handle<PrsMgr_PresentationManager>& manager = context->MainPrsMgr();
    const occ::handle<AIS_ViewCubeOwner> owner = new AIS_ViewCubeOwner(cube, part);
    manager->BeginImmediateDraw();
    cube->HilightOwnerWithColor(manager, cube->DynamicHilightAttributes(), owner);
    manager->EndImmediateDraw(viewer);
    cube->GetHilightPresentation(manager)->Display();
  }

  // As OcctViewer::updateCubeEye.
  void turn(const occ::handle<AIS_ViewCube>& cube, const gp_Dir& toEye) const {
    if (setViewCubeEye(*cube, toEye)) {
      redraw(cube);
    }
  }

  void redraw(const occ::handle<AIS_ViewCube>& cube) const {
    context->Redisplay(cube, false);
    context->RecomputeSelectionOnly(cube);
  }
};

// The corners of the lit part's triangles; none while no part is lit.
std::vector<gp_XYZ> corners(const occ::handle<AIS_ViewCube>& cube) {
  std::vector<gp_XYZ> out;
  const std::optional<ViewCubeHover> hover = viewCubeHover(*cube);
  if (hover && !hover->triangles.IsNull()) {
    for (int i = 1; i <= hover->triangles->VertexNumber(); ++i) {
      out.push_back(hover->triangles->Vertice(i).XYZ());
    }
  }
  return out;
}

// The points as the cube draws them now.
std::vector<gp_XYZ> drawn(const occ::handle<AIS_ViewCube>& cube, std::vector<gp_XYZ> points) {
  for (gp_XYZ& point : points) {
    point = viewCubePoint(*cube, point);
  }
  return points;
}

// The farthest a point lies from its counterpart; -1 when they do not pair.
double farthest(const std::vector<gp_XYZ>& a, const std::vector<gp_XYZ>& b) {
  if (a.empty() || a.size() != b.size()) {
    return -1.0;
  }
  double out = 0.0;
  for (std::size_t i = 0; i < a.size(); ++i) {
    out = std::max(out, (a[i] - b[i]).Modulus());
  }
  return out;
}

bool same(const std::vector<gp_XYZ>& a, const std::vector<gp_XYZ>& b) {
  const double distance = farthest(a, b);
  return distance >= 0.0 && distance <= kTolerance;
}

// Whether the presentation shown holds these triangles and nothing else.
bool holds(const Scene& scene, const occ::handle<AIS_ViewCube>& cube, const std::vector<gp_XYZ>& points) {
  const occ::handle<Graphic3d_Structure> shown = cube->GetHilightPresentation(scene.context->MainPrsMgr());
  if (points.empty() || !shown->IsDisplayed() || shown->NumberOfGroups() != 1) {
    return false;
  }
  gp_XYZ low = points.front();
  gp_XYZ high = points.front();
  for (const gp_XYZ& point : points) {
    for (int axis = 1; axis <= 3; ++axis) {
      low.SetCoord(axis, std::min(low.Coord(axis), point.Coord(axis)));
      high.SetCoord(axis, std::max(high.Coord(axis), point.Coord(axis)));
    }
  }
  gp_XYZ from;
  gp_XYZ to;
  shown->Groups().First()->MinMaxValues(from.ChangeCoord(1), from.ChangeCoord(2), from.ChangeCoord(3),
                                        to.ChangeCoord(1), to.ChangeCoord(2), to.ChangeCoord(3));
  return (from - low).Modulus() <= kTolerance && (to - high).Modulus() <= kTolerance;
}

// Every part of the cube, or of the body in its place, lit from the front
// and turned to an isometric direction. `flat` is the same cube without a
// perspective. Returns how many parts it has.
int turnEachPart(const Scene& scene, const occ::handle<AIS_ViewCube>& cube, const occ::handle<AIS_ViewCube>& flat) {
  const gp_Dir front(0.0, -1.0, 0.0);
  const gp_Dir iso(1.0, -1.0, 1.0);
  int parts = 0;
  for (int i = V3d_Xpos; i <= static_cast<int>(V3d_XnegYnegZneg); ++i) {
    const auto part = static_cast<V3d_TypeOfOrientation>(i);
    scene.light(flat, part);
    const std::vector<gp_XYZ> plain = corners(flat);
    if (plain.empty()) {
      continue; // a body without a region there
    }
    ++parts;
    scene.turn(cube, front);
    scene.light(cube, part);
    const std::vector<gp_XYZ> before = corners(cube);
    CHECK(same(before, drawn(cube, plain)), "lit: the hover on its part");
    // The direction alone, the cube not drawn anew yet: the hover is where
    // it was, and the gap the log gives says how far off.
    CHECK(setViewCubeEye(*cube, iso), "another direction changes the perspective cube");
    const std::vector<gp_XYZ> wanted = drawn(cube, plain);
    const double moved = farthest(before, wanted);
    CHECK(moved > 0.1, "the part is drawn elsewhere from there");
    const std::optional<ViewCubeHover> stale = viewCubeHover(*cube);
    CHECK(stale && std::abs(stale->gap - moved) <= kTolerance, "the gap is the hover's distance");
    scene.redraw(cube);
    const std::vector<gp_XYZ> after = corners(cube);
    CHECK(same(after, wanted), "turned: the hover on its part, not where it was");
    CHECK(holds(scene, cube, after), "turned: the presentation shown is the new hover alone");
    const std::optional<ViewCubeHover> hover = viewCubeHover(*cube);
    CHECK(hover && hover->part == part && hover->gap <= kTolerance, "turned: the same part lit, no gap");
  }
  return parts;
}

} // namespace

int viewCubeHoverTests() {
  failures = 0;
  const Scene scene;
  const occ::handle<AIS_ViewCube> cube = scene.newCube();
  const occ::handle<AIS_ViewCube> flat = scene.newCube();
  CHECK(!viewCubeHover(*cube), "nothing lit at first");
  CHECK(setViewCubePerspective(*cube, true), "the cube in its own perspective");
  scene.redraw(cube);
  CHECK(!viewCubeHover(*cube), "drawn anew with nothing lit: still nothing");

  CHECK(turnEachPart(scene, cube, flat) == 26, "the 6 faces, 12 edges and 8 corners");

  // The perspective off and on with a face and an edge lit.
  for (const V3d_TypeOfOrientation part : {V3d_Yneg, V3d_YnegZpos}) {
    scene.light(flat, part);
    const std::vector<gp_XYZ> plain = corners(flat);
    scene.light(cube, part);
    CHECK(same(corners(cube), drawn(cube, plain)) && !same(corners(cube), plain), "lit in perspective");
    CHECK(setViewCubePerspective(*cube, false), "the perspective off");
    scene.redraw(cube);
    CHECK(same(corners(cube), plain), "the hover orthographic with the cube");
    scene.turn(cube, gp_Dir(-1.0, -2.0, 0.5));
    CHECK(same(corners(cube), plain), "the orthographic hover stays as the camera turns");
    CHECK(setViewCubePerspective(*cube, true), "the perspective on");
    scene.redraw(cube);
    CHECK(same(corners(cube), drawn(cube, plain)) && !same(corners(cube), plain), "the hover in perspective again");
  }

  // Put out, as the context does when the pointer leaves the cube.
  scene.context->MainPrsMgr()->ClearImmediateDraw();
  CHECK(!viewCubeHover(*cube), "put out");
  scene.turn(cube, gp_Dir(1.0, 1.0, 1.0));
  CHECK(!viewCubeHover(*cube), "a turn does not light it again");

  // A body in the cube's place (mitcad#5825).
  const auto body = std::make_shared<const CubeBodyMesh>(
      cubeBodyMesh(BRepPrimAPI_MakeBox(gp_Pnt(5.0, 5.0, 5.0), 40.0, 30.0, 20.0).Shape()));
  CHECK(setViewCubeBody(*cube, body) && setViewCubeBody(*flat, body), "the body stands for the cube");
  scene.redraw(cube);
  scene.redraw(flat);
  CHECK(turnEachPart(scene, cube, flat) == body->targetCount(), "each region of the body");
  return failures;
}
MITCAD_UNIT_TEST(viewCubeHoverTests);
