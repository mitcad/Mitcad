// SPDX-License-Identifier: MIT
// Port patch 4194 (mitcad#2968, mitcad#4194): the thick solid of a body
// whose removed face has a step, a concave edge toward a kept face in the
// removed face's outline. The offset of the face standing on the step meets
// the removed face's surface past the step, outside the removed face, and
// the wall's end lies there, facing the other way; the walls of the removed
// face's other edges cross the step. Before the patch their sections
// stopped at the step, those offset faces got no loop and the thick solid
// was not done.
//
// Thick solids with walls 2 inside, sharp joins (BRepOffsetAPI_MakeThickSolid,
// Skin, tolerance 1e-6), each body built afresh:
// - a block 60 x 40 x 15 whose left half (x 0..30) is raised to 25, the
//   lower top removed (the riser kept): done, valid, one solid of
//   48000 - 36 (56 13 + 26 8) = 14304 mm3, and the riser, whose edge on the
//   removed top is split where the side walls cross it, reported as
//   Modified by a face of the result;
// - the same block with the upper top removed (the riser's edge convex
//   there, no step): 48000 - 36 (56 11 + 26 10 + 26 2) = 14592, as before;
// - a pad 20 x 10 x 5 in a corner of the removed top of a block
//   60 x 40 x 15: 37000 - (56 36 13 + 16 6 3) = 10504;
// - the same pad flush with the block's side in the middle of it (the side
//   meets the top along two edges, mitcad#4194): the exact 10504 too, the
//   side's section with the removed face one for each of its edges, each
//   trimmed where the pad's walls end on it;
// - a disc 60 across and 15 tall, its half y > 0 raised to 25, the lower
//   half's top removed (a curved wall meeting the step, mitcad#4194): one
//   solid of 18000 pi - (784 pi 13 + 8 A) mm3, A the area of a disc of
//   radius 28 beyond a chord 2 from its centre, 784 acos(1/14) -
//   2 sqrt(780); the side's circle on the removed face runs on past the
//   step, across its origin, to the riser's wall, and the riser, its edge on
//   the removed face split in three, is reported as Modified by a face of
//   the result with six edges.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kWall = 2.0;

// A block (0, 0, 0)-(60, 40, 15) and a box on its top from (x, y, 15),
// fused, faces on one surface merged.
TopoDS_Shape block_with(double x, double y, double dx, double dy, double dz) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 60, 40, 15).Shape();
  const TopoDS_Shape top = BRepPrimAPI_MakeBox(gp_Pnt(x, y, 15), dx, dy, dz).Shape();
  BRepAlgoAPI_Fuse fuse(block, top);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

gp_Pnt centre_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The body's faces whose centre lies at height z.
NCollection_List<TopoDS_Shape> faces_at_z(const TopoDS_Shape& body, double z) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (std::abs(centre_of(it.Current()).Z() - z) < 1e-6) {
      faces.Append(it.Current());
    }
  }
  return faces;
}

// The thick solid of `body` with the faces at height `z` removed; null
// where not done.
TopoDS_Shape thick(BRepOffsetAPI_MakeThickSolid& maker, const TopoDS_Shape& body, double z, const char* what) {
  const NCollection_List<TopoDS_Shape> removed = faces_at_z(body, z);
  CHECK(removed.Extent() == 1);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// Done, valid, one solid of the volume `expected` (within 1e-6 of it).
void check_wall(const TopoDS_Shape& result, double expected, const char* what) {
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double v = std::abs(port::volume_of(result));
  std::printf("%s: %.6f mm3 (exact %.0f)\n", what, v, expected);
  CHECK(std::abs(v - expected) <= 1e-6 * expected);
}

void test_lower_top_of_a_step() {
  const TopoDS_Shape body = block_with(0, 0, 30, 40, 10);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  BRepOffsetAPI_MakeThickSolid maker;
  const TopoDS_Shape result = thick(maker, body, 15.0, "the lower top removed");
  check_wall(result, 48000.0 - 36.0 * (56.0 * 13.0 + 26.0 * 8.0), "the lower top removed");
  if (result.IsNull()) {
    return;
  }
  // The riser (x = 30, z 15..25, centre (30, 20, 20); the bottom's centre
  // also lies at x = 30) takes the pieces of its edge on the removed top:
  // the result holds its image, reported as Modified.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(result, TopAbs_FACE, faces);
  int risers = 0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (centre_of(it.Current()).Distance(gp_Pnt(30.0, 20.0, 20.0)) > 1e-6) {
      continue;
    }
    ++risers;
    const NCollection_List<TopoDS_Shape>& images = maker.Modified(it.Current());
    CHECK(images.Extent() == 1);
    if (!images.IsEmpty()) {
      CHECK(faces.Contains(images.First()));
      CHECK(port::count_of(images.First(), TopAbs_EDGE) == 6);
    }
    CHECK(!maker.IsDeleted(it.Current()));
  }
  CHECK(risers == 1);
}

void test_upper_top_of_a_step() {
  const TopoDS_Shape body = block_with(0, 0, 30, 40, 10);
  BRepOffsetAPI_MakeThickSolid maker;
  check_wall(thick(maker, body, 25.0, "the upper top removed"), 48000.0 - 36.0 * (56.0 * 11.0 + 26.0 * 10.0 + 26.0 * 2.0),
             "the upper top removed");
}

void test_pad_in_a_corner() {
  const TopoDS_Shape body = block_with(0, 0, 20, 10, 5);
  BRepOffsetAPI_MakeThickSolid maker;
  check_wall(thick(maker, body, 15.0, "a pad in a corner"), 37000.0 - (56.0 * 36.0 * 13.0 + 16.0 * 6.0 * 3.0),
             "a pad in a corner");
}

void test_pad_flush_with_a_side() {
  const TopoDS_Shape body = block_with(20, 0, 20, 10, 5);
  BRepOffsetAPI_MakeThickSolid maker;
  check_wall(thick(maker, body, 15.0, "a pad flush with a side"), 37000.0 - (56.0 * 36.0 * 13.0 + 16.0 * 6.0 * 3.0),
             "a pad flush with a side");
}

// A disc 60 across, 15 tall, its half y > 0 raised to 25, faces on one
// surface merged.
TopoDS_Shape half_raised_disc() {
  const TopoDS_Shape low = BRepPrimAPI_MakeCylinder(30.0, 15.0).Shape();
  const TopoDS_Shape tall = BRepPrimAPI_MakeCylinder(30.0, 25.0).Shape();
  const TopoDS_Shape half = BRepPrimAPI_MakeBox(gp_Pnt(-40, 0, 15), 80, 40, 10).Shape();
  BRepAlgoAPI_Common common(tall, half);
  if (!common.IsDone() || common.HasErrors()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse fuse(low, common.Shape());
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

void test_half_raised_disc() {
  const TopoDS_Shape body = half_raised_disc();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  BRepOffsetAPI_MakeThickSolid maker;
  const TopoDS_Shape result = thick(maker, body, 15.0, "the lower half's top removed");
  const double pi = std::acos(-1.0);
  const double beyond_chord = 784.0 * std::acos(1.0 / 14.0) - 2.0 * std::sqrt(780.0);
  check_wall(result, 18000.0 * pi - (784.0 * pi * 13.0 + 8.0 * beyond_chord), "the lower half's top removed");
  if (result.IsNull()) {
    return;
  }
  // The riser (y = 0) takes the pieces of its edge on the removed face,
  // split where the side's wall and its end past the step meet it.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(result, TopAbs_FACE, faces);
  int risers = 0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const gp_Pnt c = centre_of(it.Current());
    if (std::abs(c.Y()) > 1e-6 || std::abs(c.Z() - 20.0) > 1e-6) {
      continue;
    }
    ++risers;
    const NCollection_List<TopoDS_Shape>& images = maker.Modified(it.Current());
    CHECK(images.Extent() == 1);
    if (!images.IsEmpty()) {
      CHECK(faces.Contains(images.First()));
      CHECK(port::count_of(images.First(), TopAbs_EDGE) == 6);
    }
    CHECK(!maker.IsDeleted(it.Current()));
  }
  CHECK(risers == 1);
}

} // namespace

MITCAD_PORT_TEST("4194", test_lower_top_of_a_step);
MITCAD_PORT_TEST("4194", test_upper_top_of_a_step);
MITCAD_PORT_TEST("4194", test_pad_in_a_corner);
MITCAD_PORT_TEST("4194", test_pad_flush_with_a_side);
MITCAD_PORT_TEST("4194", test_half_raised_disc);
