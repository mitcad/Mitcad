// SPDX-License-Identifier: MIT
// Port patch 6514 (mitcad#6514, follow-up of mitcad#6437): an offset with
// sharp joins does not come back as done with faces as large as they were
// enlarged to.
//
// The sharp join enlarges each face's offset (a plane to 2e7 across) and
// cuts it back by its loops. A face that gets no loop goes on as enlarged,
// and the unwinding drops the shell it ends up in, as that does not close.
// A shape with free borders and without removed faces is not unwound, and an
// apex or a pole, a degenerated edge with its one face, counts as a free
// border: the offset of an open shell, and of a closed body with a face
// ending in a point, came back as done with those faces in it. The reported
// body has a loft ending in a point, and eight of its fourteen faces got no
// loop. The offset is now not done where such a face is left.
//
// The offsets (BRepOffset_MakeOffset, Skin, tolerance 1e-6, sharp joins, no
// complete intersection, as MitCad's Shell builds its cavity):
// - a cone of radius 10 at its foot and 20 tall on a disc of radius 15 and
//   0.5 thick, 1 inside: the disc vanishes;
// - the cone with a rib 1.5 wide on its side, 1 inside: the rib vanishes;
// - the cone with a slot 1.5 wide in its side, 1 outside: the slot closes;
// - an open sheet with a tooth 1 wide and 5 tall, 2 to either side: on one of
//   them the tooth's sides pass each other.
// Each: not done, or bounded, valid and of the exact volume (faces that
// vanish are the kernel's limit today, not what this test asks for). Before
// the patch each came back as done with planes up to 2e7 across.
// And guards, built before the patch too: the cone on a disc 5 thick, a
// frustum on it, the cone alone (an apex, every face with its loop), a ball
// (two poles, no loop needed) and the sheet with a tooth 6 wide.
//
// An offset refused so says it (IsLeftUntrimmed), and its shape and history
// can still be read, for the face the distance closes: a U sheet with a
// bottom 2 wide, 1.1 and 3 inside, has an image of each side and none of the
// bottom. MitCad's Offset Surface and Thicken name that face to the user.
//
// Every offset has a body of its own: the offset writes into its input.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

// The cone or frustum about Z, 20 tall, its foot of radius 10 at Z = 0.
TopoDS_Shape cone(double top) {
  return BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0, top, 20.0).Shape();
}

// The cone or frustum on a disc of radius 15 below Z = 0; null where the
// fuse fails.
TopoDS_Shape cone_on_disc(double top, double thick) {
  const gp_Ax2 bottom(gp_Pnt(0, 0, -thick), gp_Dir(0, 0, 1));
  const TopoDS_Shape disc = BRepPrimAPI_MakeCylinder(bottom, 15.0, thick).Shape();
  BRepAlgoAPI_Fuse fuse(cone(top), disc);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

// The cone with a rib 1.5 wide out to X = 16 and 6 tall on its side; null
// where the fuse fails.
TopoDS_Shape cone_with_rib() {
  BRepAlgoAPI_Fuse fuse(cone(0.0), BRepPrimAPI_MakeBox(gp_Pnt(0, -0.75, 0), gp_Pnt(16, 0.75, 6)).Shape());
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

// The cone with a slot 1.5 wide from its axis outwards, 6 tall from its
// foot; null where the cut fails.
TopoDS_Shape cone_with_slot() {
  BRepAlgoAPI_Cut cut(cone(0.0), BRepPrimAPI_MakeBox(gp_Pnt(0, -0.75, -1), gp_Pnt(16, 0.75, 6)).Shape());
  CHECK(cut.IsDone() && !cut.HasErrors());
  return cut.IsDone() && !cut.HasErrors() ? cut.Shape() : TopoDS_Shape();
}

// A sheet 30 deep along Y, flat but for a tooth `wide` and 5 tall.
TopoDS_Shape toothed_sheet(double wide) {
  BRepBuilderAPI_MakePolygon line;
  line.Add(gp_Pnt(0, 0, 0));
  line.Add(gp_Pnt(20, 0, 0));
  line.Add(gp_Pnt(20, 0, 5));
  line.Add(gp_Pnt(20 + wide, 0, 5));
  line.Add(gp_Pnt(20 + wide, 0, 0));
  line.Add(gp_Pnt(40, 0, 0));
  return BRepPrimAPI_MakePrism(line.Wire(), gp_Vec(0, 30, 0)).Shape();
}

// The offset by `distance`; null where it is not done, which has to be said
// as an error.
TopoDS_Shape offset(const TopoDS_Shape& body, double distance) {
  if (body.IsNull()) {
    return TopoDS_Shape();
  }
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (maker.IsDone()) {
      CHECK(!maker.Shape().IsNull());
      return maker.Shape();
    }
    std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
    CHECK(maker.Error() != BRepOffset_NoError);
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
    CHECK(false);
  }
  return TopoDS_Shape();
}

// Whether the offset lies within the body's box grown by three times the
// distance (a sharp corner reaches farther out than the distance).
bool bounded(const TopoDS_Shape& result, const TopoDS_Shape& body, double distance) {
  Bnd_Box room;
  BRepBndLib::Add(body, room);
  room.Enlarge(3.0 * std::abs(distance));
  Bnd_Box box;
  BRepBndLib::Add(result, box);
  if (room.IsVoid() || box.IsVoid()) {
    return false;
  }
  const gp_Pnt low = box.CornerMin();
  const gp_Pnt high = box.CornerMax();
  std::printf("  from (%g, %g, %g) to (%g, %g, %g)\n", low.X(), low.Y(), low.Z(), high.X(), high.Y(), high.Z());
  return !room.IsOut(low) && !room.IsOut(high);
}

// The offset of a closed body is one valid closed shell of this volume.
void check_solid(const TopoDS_Shape& result, const TopoDS_Shape& body, double distance, double expected) {
  CHECK(bounded(result, body, distance));
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  CHECK(port::valid(solid));
  const double volume = port::volume_of(solid);
  std::printf("  the volume %.4f, expected %.4f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-5 * expected);
}

// The volume of the offset of the cone or frustum above the height `from`.
double cone_volume(double top, double distance, double from) {
  const double slope = (10.0 - top) / 20.0;
  const double foot = 10.0 - slope * from + distance * std::sqrt(1.0 + slope * slope);
  const double to = top > 0.0 ? 20.0 + distance : from + foot / slope;
  const double end = foot - slope * (to - from);
  return kPi / 3.0 * (to - from) * (foot * foot + foot * end + end * end);
}

double disc_volume(double thick, double distance) {
  const double radius = 15.0 + distance;
  return kPi * radius * radius * (thick + 2.0 * distance);
}

// Not done, or the whole offset.
void check_whole_or_not_done(const char* what, const TopoDS_Shape& body, double distance, double expected) {
  std::printf("%s, offset %g\n", what, distance);
  const TopoDS_Shape result = offset(body, distance);
  if (!result.IsNull()) {
    check_solid(result, body, distance, expected);
  }
}

void test_cone_on_a_disc_that_vanishes() {
  // Only the cone's inside is left, from 1 above the disc's bottom.
  check_whole_or_not_done("the cone on a thin disc", cone_on_disc(0.0, 0.5), -1.0, cone_volume(0.0, -1.0, 0.5));
}

void test_cone_with_a_rib_that_vanishes() {
  check_whole_or_not_done("the cone with a rib", cone_with_rib(), -1.0, cone_volume(0.0, -1.0, 1.0));
}

void test_cone_with_a_slot_that_closes() {
  check_whole_or_not_done("the cone with a slot", cone_with_slot(), 1.0, cone_volume(0.0, 1.0, -1.0));
}

void test_open_sheet_with_a_narrow_tooth() {
  for (const double distance : {-2.0, 2.0}) {
    const TopoDS_Shape sheet = toothed_sheet(1.0);
    std::printf("the sheet with a tooth 1 wide, offset %g\n", distance);
    const TopoDS_Shape result = offset(sheet, distance);
    if (!result.IsNull()) {
      CHECK(bounded(result, sheet, distance));
      CHECK(port::valid(result));
    }
  }
}

void test_open_sheet_with_a_wide_tooth_built() {
  for (const double distance : {-2.0, 2.0}) {
    const TopoDS_Shape sheet = toothed_sheet(6.0);
    std::printf("the sheet with a tooth 6 wide, offset %g\n", distance);
    const TopoDS_Shape result = offset(sheet, distance);
    CHECK(!result.IsNull());
    if (!result.IsNull()) {
      CHECK(bounded(result, sheet, distance));
      CHECK(port::valid(result));
      CHECK(port::count_of(result, TopAbs_FACE) == 5);
      // Each of the tooth's sides stays 5 tall, and what its top gains in
      // width the flats beside it lose.
      CHECK(std::abs(port::area_of(result) - 1500.0) < 1.0e-3);
    }
  }
}

// The U sheet: two sides 10 wide and a bottom 2 wide between them, 10 tall.
TopoDS_Shape u_sheet() {
  BRepBuilderAPI_MakePolygon line;
  line.Add(gp_Pnt(0, 10, 0));
  line.Add(gp_Pnt(0, 0, 0));
  line.Add(gp_Pnt(2, 0, 0));
  line.Add(gp_Pnt(2, 10, 0));
  return BRepPrimAPI_MakePrism(line.Wire(), gp_Vec(0, 0, 10)).Shape();
}

void test_refused_offset_tells_the_closed_face() {
  for (const double distance : {0.5, 1.1, 3.0}) {
    int refused = 0;
    for (const double d : {distance, -distance}) {
      std::printf("the U sheet, offset %g\n", d);
      const TopoDS_Shape sheet = u_sheet();
      BRepOffset_MakeOffset maker;
      maker.Initialize(sheet, d, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
      maker.MakeOffsetShape();
      CHECK(maker.IsLeftUntrimmed() == !maker.IsDone());
      CHECK(!maker.Shape().IsNull());
      if (maker.IsDone()) {
        CHECK(bounded(maker.Shape(), sheet, d));
        CHECK(port::count_of(maker.Shape(), TopAbs_FACE) == 3);
      } else {
        ++refused;
        CHECK(maker.Error() == BRepOffset_UnknownError);
      }
      // Each side has its image, the bottom only where it is not closed.
      for (TopExp_Explorer it(sheet, TopAbs_FACE); it.More(); it.Next()) {
        const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
        const bool bottom = std::abs(surface.Plane().Axis().Direction().Y()) > 0.5;
        const bool imaged = !maker.Generated(it.Current()).IsEmpty();
        CHECK(imaged == (maker.IsDone() || !bottom));
      }
    }
    // Inside the bottom is closed from 1 on; outside it widens.
    CHECK(refused == (distance > 1.0 ? 1 : 0));
  }
}

void check_built(const char* what, const TopoDS_Shape& body, double distance, double expected) {
  std::printf("%s, offset %g\n", what, distance);
  const TopoDS_Shape result = offset(body, distance);
  CHECK(!result.IsNull());
  if (!result.IsNull()) {
    check_solid(result, body, distance, expected);
  }
}

void test_cone_and_frustum_on_a_thick_disc_built() {
  for (const double distance : {-1.0, 1.0}) {
    check_built("the cone on the disc", cone_on_disc(0.0, 5.0), distance,
                disc_volume(5.0, distance) + cone_volume(0.0, distance, distance));
  }
  check_built("the frustum on the disc", cone_on_disc(5.0, 5.0), 1.0,
              disc_volume(5.0, 1.0) + cone_volume(5.0, 1.0, 1.0));
}

void test_closed_bodies_with_an_apex_or_poles_built() {
  for (const double distance : {-1.0, 1.0}) {
    check_built("the cone", cone(0.0), distance, cone_volume(0.0, distance, -distance));
  }
  check_built("the ball", BRepPrimAPI_MakeSphere(10.0).Shape(), -1.0, 4.0 / 3.0 * kPi * 729.0);
}

} // namespace

MITCAD_PORT_TEST("6514", test_cone_on_a_disc_that_vanishes);
MITCAD_PORT_TEST("6514", test_cone_with_a_rib_that_vanishes);
MITCAD_PORT_TEST("6514", test_cone_with_a_slot_that_closes);
MITCAD_PORT_TEST("6514", test_open_sheet_with_a_narrow_tooth);
MITCAD_PORT_TEST("6514", test_refused_offset_tells_the_closed_face);
MITCAD_PORT_TEST("6514", test_open_sheet_with_a_wide_tooth_built);
MITCAD_PORT_TEST("6514", test_cone_and_frustum_on_a_thick_disc_built);
MITCAD_PORT_TEST("6514", test_closed_bodies_with_an_apex_or_poles_built);
