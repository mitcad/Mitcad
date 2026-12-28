// SPDX-License-Identifier: MIT
// The view a component is shown in while its mount face is picked
// (mitcad#7326, view/PickFaceView.hpp):
// - the largest flat face, at 45 degrees to its normal, from the side the
//   camera is on; the camera looking straight at it; the shape left without
//   meshes;
// - of two faces as large the one with the holes, slots counted, a boss's
//   foot not; of two alike the one nearer to where the camera is;
// - a tower before the largest face: seen from the side where it covers the
//   least; a face shut in a housing gives way to one that is seen, and with
//   none that is seen the axis is shown;
// - a shaft: 45 degrees to its axis, with flat ends and with round ones;
// - the design's up stays up on the screen, from above and from below;
// - the size: 60 % of the free area in the direction with the least room and
//   in its middle, for a box of 5 mm and of 5 m, in both projections, with a
//   panel at the right and at the left, in a wide and a tall view.
#include "UnitTests.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <optional>

#include <QRectF>
#include <QSizeF>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "view/PickFaceView.hpp"

namespace {

int failures = 0;

void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "pick_face_view.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using mitcad::PickFaceView;
using mitcad::pickFaceView;

constexpr double kDegree = 3.14159265358979323846 / 180.0;
const gp_Dir kUp(0.0, 0.0, 1.0);
// From the front right and above, as the isometric view.
const gp_Dir kIso(1.0, -1.0, 1.0);

bool at45(const PickFaceView& view, const gp_Dir& to) {
  return std::abs(view.toCamera.Angle(to) - 45.0 * kDegree) < 1e-6;
}

// The design's Z points up on the screen and the picture is not tilted: the
// screen's horizontal is level.
bool upright(const PickFaceView& view) {
  const gp_Dir right = view.up.Crossed(view.toCamera);
  return view.up.Z() > 0.0 && std::abs(right.Z()) < 1e-9 && std::abs(view.up.Dot(view.toCamera)) < 1e-9;
}

bool facesTo(const std::optional<PickFaceView>& view, const gp_Dir& normal) {
  return view && view->normal && view->normal->IsEqual(normal, 1e-6) && at45(*view, normal);
}

TopoDS_Shape box(const gp_Pnt& corner, double x, double y, double z) {
  return BRepPrimAPI_MakeBox(corner, x, y, z).Shape();
}

TopoDS_Shape cylinder(const gp_Pnt& foot, const gp_Dir& axis, double radius, double height) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(foot, axis), radius, height).Shape();
}

TopoDS_Shape cut(const TopoDS_Shape& from, const TopoDS_Shape& tool) { return BRepAlgoAPI_Cut(from, tool).Shape(); }
TopoDS_Shape fuse(const TopoDS_Shape& a, const TopoDS_Shape& b) { return BRepAlgoAPI_Fuse(a, b).Shape(); }

bool meshed(const TopoDS_Shape& shape) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    TopLoc_Location location;
    if (!BRep_Tool::Triangulation(TopoDS::Face(faces.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

void largestFaceTests() {
  // 100 x 60 x 20: the top and the bottom are the largest, the top nearer.
  const TopoDS_Shape block = box(gp_Pnt(0, 0, 0), 100, 60, 20);
  const std::optional<PickFaceView> view = pickFaceView(block, kIso, kUp);
  CHECK(facesTo(view, gp_Dir(0, 0, 1)));
  if (view) {
    CHECK(upright(*view));
    CHECK(std::abs(view->area - 6000.0) < 1e-6);
    CHECK(view->seen > 0.99);
    // The side of the camera stays: it only rises or sinks.
    CHECK(view->toCamera.X() > 0.4 && view->toCamera.Y() < -0.4);
    CHECK(view->point && std::abs(view->point->Z() - 20.0) < 1e-9 && view->point->Distance(gp_Pnt(50, 30, 20)) < 5.0);
  }
  CHECK(!meshed(block)); // the shape itself is left as it was
  // Standing on edge the largest face is its front one, seen from the right.
  CHECK(facesTo(pickFaceView(box(gp_Pnt(0, 0, 0), 100, 10, 60), kIso, kUp), gp_Dir(0, -1, 0)));
  // The camera straight in front of a standing face: from above.
  const std::optional<PickFaceView> front = pickFaceView(box(gp_Pnt(0, 0, 0), 4, 40, 40), gp_Dir(1, 0, 0), kUp);
  CHECK(facesTo(front, gp_Dir(1, 0, 0)));
  CHECK(front && upright(*front) && front->toCamera.Z() > 0.7);
  // Straight above a lying one, Y up on the screen: Y stays up.
  const std::optional<PickFaceView> above = pickFaceView(block, gp_Dir(0, 0, 1), gp_Dir(0, 1, 0));
  CHECK(facesTo(above, gp_Dir(0, 0, 1)));
  CHECK(above && upright(*above) && above->up.Y() > 0.7);
  // From below the bottom is the nearer of the two, still upright.
  const std::optional<PickFaceView> below = pickFaceView(block, gp_Dir(1, -1, -1), kUp);
  CHECK(facesTo(below, gp_Dir(0, 0, -1)));
  CHECK(below && upright(*below));
  // Nothing to show.
  CHECK(!pickFaceView(TopoDS_Shape(), kIso, kUp));
  TopoDS_Compound empty;
  BRep_Builder().MakeCompound(empty);
  CHECK(!pickFaceView(empty, kIso, kUp));
}

void equalFacesTests() {
  // Holes 2 deep into the underside alone: 0.6 % smaller than the top, so as
  // large, and taken although the camera is above.
  TopoDS_Shape plate = box(gp_Pnt(0, 0, 0), 100, 60, 10);
  for (const double x : {20.0, 80.0}) {
    plate = cut(plate, cylinder(gp_Pnt(x, 30, 0), gp_Dir(0, 0, 1), 2.5, 2.0));
  }
  const std::optional<PickFaceView> under = pickFaceView(plate, kIso, kUp);
  CHECK(facesTo(under, gp_Dir(0, 0, -1)));
  CHECK(under && under->holes == 2 && upright(*under));
  // Through holes on both sides: the two alike, the nearer one.
  TopoDS_Shape through = box(gp_Pnt(0, 0, 0), 100, 60, 10);
  for (const double x : {20.0, 80.0}) {
    through = cut(through, cylinder(gp_Pnt(x, 30, -1), gp_Dir(0, 0, 1), 2.5, 12.0));
  }
  const std::optional<PickFaceView> top = pickFaceView(through, kIso, kUp);
  CHECK(facesTo(top, gp_Dir(0, 0, 1)));
  CHECK(top && top->holes == 2);
  CHECK(facesTo(pickFaceView(through, gp_Dir(1, -1, -1), kUp), gp_Dir(0, 0, -1)));
  // A slot counts as one hole.
  const TopoDS_Shape slot = fuse(fuse(cylinder(gp_Pnt(40, 30, 0), gp_Dir(0, 0, 1), 3.0, 2.0),
                                      cylinder(gp_Pnt(60, 30, 0), gp_Dir(0, 0, 1), 3.0, 2.0)),
                                 box(gp_Pnt(40, 27, 0), 20, 6, 2));
  const std::optional<PickFaceView> slotted = pickFaceView(cut(box(gp_Pnt(0, 0, 0), 100, 60, 10), slot), kIso, kUp);
  CHECK(facesTo(slotted, gp_Dir(0, 0, -1)));
  CHECK(slotted && slotted->holes == 1);
  // A boss's foot is no hole: the underside's one blind hole wins over the
  // two bosses on the top.
  TopoDS_Shape bossed = cut(box(gp_Pnt(0, 0, 0), 100, 60, 10), cylinder(gp_Pnt(50, 30, 0), gp_Dir(0, 0, 1), 2.5, 2.0));
  for (const double x : {20.0, 80.0}) {
    bossed = fuse(bossed, cylinder(gp_Pnt(x, 30, 10), gp_Dir(0, 0, 1), 2.5, 4.0));
  }
  const std::optional<PickFaceView> hole = pickFaceView(bossed, kIso, kUp);
  CHECK(facesTo(hole, gp_Dir(0, 0, -1)));
  CHECK(hole && hole->holes == 1);
  // An angle bracket: the leg with the holes, not the other as large. Cut
  // from one block: two boxes fused would leave each leg's back in two faces,
  // no larger than its inner side.
  TopoDS_Shape bracket = cut(box(gp_Pnt(0, 0, 0), 40, 40, 40), box(gp_Pnt(4, -1, 4), 40, 42, 40));
  for (const double y : {10.0, 30.0}) {
    bracket = cut(bracket, cylinder(gp_Pnt(-1, y, 25), gp_Dir(1, 0, 0), 2.25, 6.0));
  }
  const std::optional<PickFaceView> leg = pickFaceView(bracket, kIso, kUp);
  CHECK(facesTo(leg, gp_Dir(-1, 0, 0)));
  CHECK(leg && leg->holes == 2);
}

void coveredFaceTests() {
  // The top is the largest (a pocket takes a part of the bottom); a tower
  // stands before it as the camera is now, at the front right corner.
  TopoDS_Shape part = cut(box(gp_Pnt(0, 0, 0), 100, 100, 10), box(gp_Pnt(25, 25, 0), 50, 50, 4));
  part = fuse(part, box(gp_Pnt(75, 0, 10), 25, 25, 60));
  const std::optional<PickFaceView> view = pickFaceView(part, kIso, kUp);
  CHECK(facesTo(view, gp_Dir(0, 0, 1)));
  if (view) {
    CHECK(upright(*view));
    // From the tower's own corner it would hide much; seen past it, all.
    CHECK(view->seen > 0.97);
    CHECK(!(view->toCamera.X() > 0.4 && view->toCamera.Y() < -0.4));
    CHECK(view->point && view->point->X() < 75.0);
  }
  // A wall along one side, the camera behind it: the other way round.
  TopoDS_Shape walled = cut(box(gp_Pnt(0, 0, 0), 100, 100, 10), box(gp_Pnt(25, 25, 0), 50, 50, 4));
  walled = fuse(walled, box(gp_Pnt(0, 0, 10), 100, 5, 60));
  const std::optional<PickFaceView> past = pickFaceView(walled, gp_Dir(0, -1, 1), kUp);
  CHECK(facesTo(past, gp_Dir(0, 0, 1)));
  CHECK(past && past->seen > 0.97 && past->toCamera.Y() > -0.1);
  // A plate shut in a hollow ball with a small flat on its top: the plate's
  // faces are the largest, but nothing of them can be seen, so the flat is
  // shown; in a ball without the flat there is none to show.
  const TopoDS_Shape inside = BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 0), 44).Shape();
  const TopoDS_Shape ball = cut(BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 0), 50).Shape(), inside);
  const TopoDS_Shape plate = box(gp_Pnt(-20, -30, -1), 40, 60, 2);
  const auto housed = [&plate](const TopoDS_Shape& housing) {
    TopoDS_Compound both;
    BRep_Builder builder;
    builder.MakeCompound(both);
    builder.Add(both, housing);
    builder.Add(both, plate);
    return both;
  };
  const std::optional<PickFaceView> flat =
      pickFaceView(housed(cut(ball, box(gp_Pnt(-60, -60, 45), 120, 120, 20))), kIso, kUp);
  CHECK(facesTo(flat, gp_Dir(0, 0, 1)));
  CHECK(flat && flat->seen > 0.97 && std::abs(flat->area - 475.0 * 3.14159265358979323846) < 1.0);
  const std::optional<PickFaceView> none = pickFaceView(housed(ball), kIso, kUp);
  CHECK(none && !none->normal && none->axis && upright(*none));
}

// A round bar along X from -5 to 85, 10 across, with ball ends: no flat face.
TopoDS_Shape roundBar() {
  const gp_Pnt start(-5, 0, 0);
  const gp_Pnt end(85, 0, 0);
  const double slant = 5.0 * std::sqrt(0.5);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(start, gp_Pnt(-slant, slant, 0), gp_Pnt(0, 5, 0)).Value()).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 5, 0), gp_Pnt(80, 5, 0)).Edge());
  profile.Add(
      BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(gp_Pnt(80, 5, 0), gp_Pnt(80 + slant, slant, 0), end).Value()).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(end, start).Edge());
  const TopoDS_Shape half = BRepBuilderAPI_MakeFace(profile.Wire()).Face();
  return BRepPrimAPI_MakeRevol(half, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0))).Shape();
}

void shaftTests() {
  // Flat ends: the end nearer to the camera, so 45 degrees to the axis.
  const TopoDS_Shape shaft = cylinder(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0), 5, 80);
  const std::optional<PickFaceView> flat = pickFaceView(shaft, kIso, kUp);
  CHECK(facesTo(flat, gp_Dir(1, 0, 0)));
  CHECK(flat && upright(*flat));
  // Round ends: no flat face at all.
  const TopoDS_Shape bar = roundBar();
  const std::optional<PickFaceView> view = pickFaceView(bar, kIso, kUp);
  CHECK(view && !view->normal && view->axis && view->axis->IsParallel(gp_Dir(1, 0, 0), 1e-6));
  CHECK(view && at45(*view, gp_Dir(1, 0, 0)) && upright(*view));
  // Standing, from the front: seen from above, not tilted.
  gp_Trsf upright90;
  upright90.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), -90.0 * kDegree);
  const std::optional<PickFaceView> up = pickFaceView(bar.Moved(TopLoc_Location(upright90)), gp_Dir(0, -1, 0.2), kUp);
  CHECK(up && up->axis && at45(*up, gp_Dir(0, 0, 1)) && upright(*up) && up->toCamera.Y() < -0.7);
}

void slopeTests() {
  // A face that leans 45 degrees: one of the directions round it is straight
  // down, which has no upright view; it is not taken.
  gp_Ax2 leaning(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 1), gp_Dir(0, 1, 0));
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(leaning, 60.0, 60.0, 4.0).Shape();
  const std::optional<PickFaceView> view = pickFaceView(plate, gp_Dir(0, 0, 1), gp_Dir(0, 1, 0));
  CHECK(facesTo(view, gp_Dir(1, 0, 1)));
  CHECK(view && upright(*view) && view->toCamera.Z() < 0.997);
}

void sizeTests() {
  struct Free {
    QSizeF view;
    QRectF area;
  };
  // A panel at the right, one at the left with the timeline below, a tall
  // view, and a view without panels.
  const std::initializer_list<Free> layouts = {{QSizeF(1400, 900), QRectF(0, 60, 1050, 780)},
                                               {QSizeF(1400, 900), QRectF(380, 0, 1020, 840)},
                                               {QSizeF(700, 1200), QRectF(0, 100, 700, 900)},
                                               {QSizeF(1400, 900), QRectF(0, 0, 1400, 900)}};
  for (const double size : {5.0, 5000.0}) {
    const TopoDS_Shape part = box(gp_Pnt(300, -200, 40), size, 0.6 * size, 0.1 * size);
    Bnd_Box bounds;
    BRepBndLib::Add(part, bounds);
    const std::optional<PickFaceView> pick = pickFaceView(part, kIso, kUp);
    CHECK(pick.has_value());
    if (!pick) {
      continue;
    }
    for (const bool perspective : {false, true}) {
      for (const Free& layout : layouts) {
        // A camera of the design as a whole, far off.
        const occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
        camera->SetProjectionType(perspective ? Graphic3d_Camera::Projection_Perspective
                                              : Graphic3d_Camera::Projection_Orthographic);
        camera->SetAspect(layout.view.width() / layout.view.height());
        camera->SetEyeAndCenter(gp_Pnt(0, -3000, 2000), gp_Pnt(0, 0, 0));
        camera->SetScale(2500.0);
        camera->SetDirectionFromEye(pick->toCamera.Reversed());
        camera->SetUp(pick->up);
        camera->OrthogonalizeUp();
        CHECK(mitcad::frameBoxIn(*camera, bounds, layout.view, layout.area, 0.6));
        CHECK(std::abs(mitcad::boxShare(*camera, bounds, layout.view, layout.area) - 0.6) < 1e-3);
        const QRectF shown = mitcad::boxInView(*camera, bounds, layout.view);
        CHECK(std::abs(shown.center().x() - layout.area.center().x()) < 0.5);
        CHECK(std::abs(shown.center().y() - layout.area.center().y()) < 0.5);
        CHECK(layout.area.contains(shown));
        // Only moved and zoomed.
        CHECK(camera->Direction().IsEqual(pick->toCamera.Reversed(), 1e-6));
        CHECK(camera->IsOrthographic() == !perspective);
      }
    }
  }
  // Nothing to frame: the camera stays.
  const occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
  const gp_Pnt eye = camera->Eye();
  CHECK(!mitcad::frameBoxIn(*camera, Bnd_Box(), QSizeF(800, 600), QRectF(0, 0, 800, 600), 0.6));
  CHECK(camera->Eye().Distance(eye) < 1e-12);
}

} // namespace

int pickFaceViewTests() {
  largestFaceTests();
  equalFacesTests();
  coveredFaceTests();
  shaftTests();
  slopeTests();
  sizeTests();
  return failures;
}
MITCAD_UNIT_TEST(pickFaceViewTests);
