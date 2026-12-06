// SPDX-License-Identifier: MIT
// Port patch 3442: the offset of a plate's top with a hole beside the seam of
// the plate's closed side (mitcad#3442).
//
// The plate of port patch 3171's test: 1 mm thick, its outline the clamped
// cubic B-spline MitCad's sketch solver makes of a closed fitted spline
// through (500, 0), (379, 75.7), (0, 90), (-379, 75.7), (-500, 0),
// (-329, -65.7), (0, -110), (329, -65.7) (chord length parameters over
// [0, 1], closing at (500, 0)), extruded along +Z, so its side is one face
// whose seam is the line through (500, 0). A hole 0.48 across and 0.5 deep
// from the top is centred at (499.75999, 0) or (499.7599, 0): its wall
// crosses the outline 0.0001 mm (0.001 mm) beside the seam, so the top keeps
// an edge that long from the seam's vertex to the hole. The top is then
// offset 0.4 as MitCad's Offset Face does (BRepOffset_MakeOffset, Skin,
// sharp joins, the other faces kept on their surfaces).
//
// Before the patch (and before port patch 3443) neither gave a body
// (0.001 mm) or gave a wrong one of two faces (0.0001 mm; with 3443 and
// without this patch, still that wrong one):
// - BRepOffset_Inter2d's EdgeInter crossed the edges on the side's enlarged
//   face within 1e-7 of its parameters, which along the outline (about
//   2100 mm per unit) is 0.0002 mm: the hole's wall line beside the seam was
//   taken to cross the floor's new section at the section's end too, and
//   that vertex was fused with the true crossing;
// - BRepLib::BuildCurves3d gave the enlarged faces' edges a flat 1e-5, and
//   the floor's crossing beside the seam got no vertex on its new section;
// - TrimEdge trimmed the image of the top's short edge (from the hole round
//   across the section's origin to the seam) as the rest of the outline:
//   the section is closed but not periodic, and only periodic curves were
//   trimmed across their origin (port patch 2050); port patch 3443, before
//   3442 in the chain, does that now.
// With the patch each offset is one valid solid of five faces, the hole
// kept: its wall, its floor and the top at 1.4.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate's outline at height z (the poles and knots of p2979's test).
occ::handle<Geom_BSplineCurve> outline_at(double z) {
  const double knots[9] = {0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
                           0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1};
  const double xy[11][2] = {{500, 2.6175130485686526e-17},
                            {497.57717286550189, 24.408742026855318},
                            {271.28641300038203, 141.15679919328019},
                            {-2.0187205634984714e-14, 52.830877387892812},
                            {-271.28641300038191, 141.15679919328022},
                            {-576.99031436478583, -16.562130973217403},
                            {-236.44921176585279, -84.621695498091256},
                            {-1.7661388911768267e-13, -126.35390207682782},
                            {236.44921176585305, -84.621695498091242},
                            {503.1096088675597, -31.327716109804115},
                            {500, 2.6175130485686526e-17}};
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int>    m(1, 9);
  for (int i = 1; i <= 9; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == 9) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 1; i <= 11; ++i) {
    poles(i) = gp_Pnt(xy[i - 1][0], xy[i - 1][1], z);
  }
  return new Geom_BSplineCurve(poles, k, m, 3);
}

TopoDS_Shape plate() {
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(outline_at(0.0)).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

constexpr double kRadius = 0.24;

// The boolean as MitCad runs it (geometry/src/boolean.cpp).
TopoDS_Shape cut(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut                op;
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  op.SetArguments(objects);
  op.SetTools(tools);
  op.SetNonDestructive(true);
  op.SetRunParallel(true);
  op.SetCheckInverted(false);
  op.Build();
  if (!op.IsDone() || op.HasErrors()) {
    return TopoDS_Shape();
  }
  op.SimplifyResult();
  return op.Shape();
}

// The planar face whose middle lies at height z.
TopoDS_Face planar_face_at(const TopoDS_Shape& shape, double z) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
      continue;
    }
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const gp_Pnt middle = BRep_Tool::Surface(face)->Value(0.5 * (u1 + u2), 0.5 * (v1 + v2));
    if (std::abs(middle.Z() - z) < 1e-9) {
      return face;
    }
  }
  return TopoDS_Face();
}

int faces_of_type(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    n += BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == type ? 1 : 0;
  }
  return n;
}

// The plate with the hole centred at (cx, 0), its top offset by 0.4.
void check_offset_top(const char* what, double cx) {
  const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(cx, 0.0, 0.5), gp::DZ()), kRadius, 0.5).Shape();
  const TopoDS_Shape body = cut(plate(), hole);
  CHECK(port::valid(body));
  const TopoDS_Face top = planar_face_at(body, 1.0);
  CHECK(!top.IsNull());
  if (!port::valid(body) || top.IsNull()) {
    return;
  }
  CHECK(port::count_of(body, TopAbs_FACE) == 5);
  BRepOffset_MakeOffset maker;
  // The cut's one solid, not the compound holding it: OCCT's offset makes a
  // solid of its closed shell only for a solid (MitCad's offset_input in
  // geometry/src/faceops.cpp).
  TopExp_Explorer solids(body, TopAbs_SOLID);
  CHECK(solids.More());
  if (!solids.More()) {
    return;
  }
  maker.Initialize(solids.Current(), 0.0, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false,
                   false);
  maker.SetOffsetOnFace(top, 0.4);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  const bool done = maker.IsDone() && !maker.Shape().IsNull();
  std::printf("%s: done %d, error %d\n", what, done ? 1 : 0, static_cast<int>(maker.Error()));
  CHECK(done);
  if (!done) {
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 5);
  // The hole kept: its wall and its floor.
  CHECK(faces_of_type(result, GeomAbs_Cylinder) == 1);
  CHECK(!planar_face_at(result, 0.5).IsNull());
  CHECK(!planar_face_at(result, 1.4).IsNull());
  // (The volumes: cli.closing_point_offset_top_hole, measured as MitCad
  // measures them. OCCT's own integration over this plate's 2100 mm spline
  // side gave the plate 161284 mm3 by default and 143960 adaptively in the
  // OCCT lab: too unsteady for a hole of 0.16 mm3.)
}

void test_offset_top_hole_0_0001_beside_the_seam() {
  check_offset_top("hole 0.0001 beside the seam", 499.75999);
}

void test_offset_top_hole_0_001_beside_the_seam() {
  check_offset_top("hole 0.001 beside the seam", 499.7599);
}

} // namespace

MITCAD_PORT_TEST("3442", test_offset_top_hole_0_0001_beside_the_seam);
MITCAD_PORT_TEST("3442", test_offset_top_hole_0_001_beside_the_seam);
