// SPDX-License-Identifier: MIT
// Port patch 4372 (mitcad#4372, follow-up of mitcad#4166): the notch of
// patch 4166's test (a notch across the rounded top edge of a body shelled
// inside with its top removed, Sharp) on bodies whose top is not a
// rectangle, and on a block forty times as large.
//
// A cylinder of radius 20, 25 tall, its top edge rounded 4 (the flat top a
// disc of radius 16), a notch 4.8 wide and 12.5 deep across the rounded
// edge at y 20 with its back wall at y = back, walls 2. With the back wall
// at 17.6 its offset (y 15.6) crosses the disc only between x -3.55 and
// 3.55, inside the offsets of the notch's sides (x +-4.4), which run outside
// the disc and do not cross the top at all; it meets the rounding's offset
// outside the top beside them. Before, the back wall's section with the top
// had no vertex made on it, the sides' sections with the top and its strip
// were left whole, and the thick solid came out done and invalid (two
// shells, 28200.4 mm3 against a body of 30878.2). With the back wall at
// 17.9 the offsets of the back wall and of the rounding meet past the top
// only along the middle of their edge, and the top was taken out of the
// caps (patch 2462's strips alone): done, invalid, -4.4e14 mm3. Expected:
// one valid solid whose wall ends on the top's plane over the notch
// (between the back wall's offset and the disc's edge) and in strips along
// the disc's edge elsewhere. Its volume is the body's less the cavity, built
// here by booleans: a cylinder of radius 18 from z 2, its top edge rounded 2
// at z 23, and the disc of radius 16 up to the top, less the notch grown by
// the wall (x -4.4 to 4.4, y over back - 2, z over 10.5).
//
// The same notch on the cylinder a fifteenth as large (radius 1.5, walls
// 0.15), and patch 4166's block (60 x 40 x 25, rounded 4, the back wall at
// 17.6) forty times as large: there the vertices made where the notch
// sides' offsets cross the strip lay at the very end of their images, where
// the 2D intersections on the rounding's offset (radius 80) did not find
// them within their tolerance in the surface's parameters, and the thick
// solid was not done. And an extrusion of a closed spline (25 tall, its top
// edge rounded 3.2, a notch 3.8 wide, walls 1.6), whose expected volume is
// taken from the thick solid of the body without the notch (patch 2462)
// less the notch grown by the wall; spline offsets make the integrated
// volumes agree only to about 1e-5 there.

#include <cmath>
#include <cstdio>
#include <vector>

#include <Bnd_Box.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The volume by Gauss-Kronrod integration (BRepGProp::VolumeProperties
// scatters by percents on offsets of B-spline faces).
double volume_gk(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumePropertiesGK(shape, props, 1e-9, true);
  return props.Mass();
}

// The first solid of a shape (the shape itself when it has none).
TopoDS_Shape first_solid(const TopoDS_Shape& shape) {
  const TopExp_Explorer solid(shape, TopAbs_SOLID);
  return solid.More() ? solid.Current() : shape;
}

// A body's planar face at z = h (null where none).
TopoDS_Shape face_at(const TopoDS_Shape& body, double h) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    Bnd_Box box;
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(it.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    const double tol = 1e-6 * (1.0 + std::abs(h));
    if (std::abs(z0 - h) < tol + 1e-7 && std::abs(z1 - h) < tol + 1e-7) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

// The body with its top edges (at z = h) rounded r.
TopoDS_Shape rounded_top(const TopoDS_Shape& body, double h, double r) {
  return port::rounded(
      body, port::edges_where(body, [h](const gp_Pnt& p) { return std::abs(p.Z() - h) < 1e-6 * (1.0 + h); }), r);
}

// The thick solid of a body d inside with its face at z = h removed, Sharp
// (null where not done).
TopoDS_Shape wall_of(const TopoDS_Shape& body, double h, double d, const char* what) {
  const TopoDS_Shape top = face_at(body, h);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -d, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.AddFace(TopoDS::Face(top));
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    CHECK(false);
    return TopoDS_Shape();
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the thick solid not done: error %d\n", what, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The notch box x0..x0+lx, y0 and beyond, z0 and beyond, grown by d.
TopoDS_Shape grown_notch(double x0, double y0, double z0, double lx, double d, double big) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0 - d, y0 - d, z0 - d), lx + 2.0 * d, big, big).Shape();
}

// The wall of a body against its expected volume (relative tolerance tol),
// a single valid solid; the points in and out of it.
void check_result(const char* what, const TopoDS_Shape& result, double expected, double tol,
                  const std::vector<gp_Pnt>& in, const std::vector<gp_Pnt>& out) {
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double volume = std::abs(volume_gk(result));
  std::printf("%s: the wall %.4f mm3 (expected %.4f)\n", what, volume, expected);
  CHECK(std::abs(volume - expected) <= tol * expected);
  for (const gp_Pnt& p : in) {
    CHECK(BRepClass3d_SolidClassifier(result, p, 1e-7).State() == TopAbs_IN);
  }
  for (const gp_Pnt& p : out) {
    CHECK(BRepClass3d_SolidClassifier(result, p, 1e-7).State() == TopAbs_OUT);
  }
}

// The rounded cylinder (radius rc, height h, its top edge rounded r) with
// a notch lx wide from z h / 2 across the rounded edge, its back wall at y
// = back, shelled d inside with the top removed. The cavity: a cylinder of
// radius rc - d from z d, its top edge rounded r - d at z h - d, the disc of
// radius rc - r up to the top, less the notch grown by d.
void check_cylinder(double scale, double back) {
  const double rc = 20.0 * scale, h = 25.0 * scale, r = 4.0 * scale, d = 2.0 * scale, lx = 4.8 * scale;
  char what[64];
  std::snprintf(what, sizeof what, "cylinder x%g, back wall %g", scale, back);
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(rc, h).Shape();
  const TopoDS_Shape rounded = rounded_top(cylinder, h, r);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  BRepAlgoAPI_Cut cut(rounded,
                      BRepPrimAPI_MakeBox(gp_Pnt(-0.5 * lx, back, 0.5 * h), lx, rc + 2.4 * scale - back, 0.5 * h).Shape());
  CHECK(cut.IsDone());
  const TopoDS_Shape body = first_solid(cut.Shape());
  CHECK(port::valid(body));
  // the cavity
  const TopoDS_Shape inner =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, d), gp::DZ()), rc - d, h - 2.0 * d).Shape();
  const TopoDS_Shape inner_rounded = rounded_top(inner, h - d, r - d);
  const TopoDS_Shape disc =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, h - d), gp::DZ()), rc - r, d).Shape();
  BRepAlgoAPI_Fuse fuse(inner_rounded, disc);
  CHECK(fuse.IsDone());
  BRepAlgoAPI_Cut cavity(fuse.Shape(), grown_notch(-0.5 * lx, back, 0.5 * h, lx, d, 2.0 * rc));
  CHECK(cavity.IsDone());
  const double expected = volume_gk(body) - volume_gk(cavity.Shape());
  // In the wall at the top's plane over the notch and under the rounding
  // beside it; in the cavity just before the back wall's offset and under
  // the open top beside the notch.
  const double front = back - d;
  const std::vector<gp_Pnt> in = {gp_Pnt(0.0, 0.5 * (front + (rc - r)), h - 0.004 * h),
                                  gp_Pnt(0.5 * rc, 0.675 * rc, 0.96 * h)};
  const std::vector<gp_Pnt> out = {gp_Pnt(0.0, front - 0.01 * rc, h - 0.004 * h),
                                   gp_Pnt(0.5 * rc, 0.575 * rc, 0.98 * h)};
  check_result(what, wall_of(body, h, d, what), expected, 1e-6, in, out);
}

void test_round_top_notch() {
  check_cylinder(1.0, 17.6);
  check_cylinder(1.0, 17.9);
  check_cylinder(0.075, 1.32);
}

// Patch 4166's block forty times as large: 2400 x 1600 x 1000, its top
// edges rounded 160, the notch 192 wide from z 500 with its back wall at
// 704, walls 80. The cavity: the box 2240 x 1440 x 840 from z 80, its top
// edges rounded 80, the slab 2080 x 1280 x 80 over it up to the top, less
// the notch grown by 80.
void test_large_block() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-1200.0, -800.0, 0.0), 2400.0, 1600.0, 1000.0).Shape();
  const TopoDS_Shape rounded = rounded_top(box, 1000.0, 160.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  BRepAlgoAPI_Cut cut(rounded, BRepPrimAPI_MakeBox(gp_Pnt(-96.0, 704.0, 500.0), 192.0, 192.0, 500.0).Shape());
  CHECK(cut.IsDone());
  const TopoDS_Shape body = first_solid(cut.Shape());
  CHECK(port::valid(body));
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(-1120.0, -720.0, 80.0), 2240.0, 1440.0, 840.0).Shape();
  const TopoDS_Shape inner_rounded = rounded_top(inner, 920.0, 80.0);
  const TopoDS_Shape slab = BRepPrimAPI_MakeBox(gp_Pnt(-1040.0, -640.0, 920.0), 2080.0, 1280.0, 80.0).Shape();
  BRepAlgoAPI_Fuse fuse(inner_rounded, slab);
  CHECK(fuse.IsDone());
  BRepAlgoAPI_Cut cavity(fuse.Shape(), grown_notch(-96.0, 704.0, 500.0, 192.0, 80.0, 4000.0));
  CHECK(cavity.IsDone());
  const double expected = volume_gk(body) - volume_gk(cavity.Shape());
  check_result("the block x40", wall_of(body, 1000.0, 80.0, "the block x40"), expected, 1e-6,
               {gp_Pnt(0.0, 632.0, 996.0), gp_Pnt(400.0, 660.0, 960.0)},
               {gp_Pnt(0.0, 616.0, 996.0), gp_Pnt(400.0, 620.0, 980.0)});
}

// A closed spline through eight points extruded 25, its top edge rounded
// 3.2, a notch 3.8 wide from z 12.5 across it at y 16.1, walls 1.6.
void test_spline_extrusion() {
  const double pts[8][2] = {{30.0, 0.0},   {22.7, 15.1},   {0.0, 18.0},   {-22.7, 15.1},
                            {-30.0, 0.0},  {-19.7, -13.1}, {0.0, -22.0},  {19.7, -13.1}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(pts[i][0], pts[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1e-5);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  if (!interpolate.IsDone()) {
    return;
  }
  const TopoDS_Edge outline = BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge();
  const TopoDS_Face floor = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire()).Face();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(floor, gp_Vec(0.0, 0.0, 25.0)).Shape();
  const TopoDS_Shape rounded = rounded_top(prism, 25.0, 3.2);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  const TopoDS_Shape plain = BRepBuilderAPI_Copy(rounded).Shape();
  BRepAlgoAPI_Cut cut(rounded, BRepPrimAPI_MakeBox(gp_Pnt(-1.9, 16.1, 12.5), 3.8, 3.8, 12.5).Shape());
  CHECK(cut.IsDone());
  const TopoDS_Shape body = first_solid(cut.Shape());
  CHECK(port::valid(body));
  const TopoDS_Shape result = wall_of(body, 25.0, 1.6, "the spline extrusion");
  // the cavity of the body without the notch (its own thick solid), less
  // the notch grown by the wall
  const TopoDS_Shape plain_wall = wall_of(plain, 25.0, 1.6, "the spline extrusion without the notch");
  if (plain_wall.IsNull()) {
    return;
  }
  CHECK(port::valid(plain_wall));
  BRepAlgoAPI_Cut cavity(rounded, plain_wall);
  CHECK(cavity.IsDone());
  BRepAlgoAPI_Cut cavity_less(cavity.Shape(), grown_notch(-1.9, 16.1, 12.5, 3.8, 1.6, 100.0));
  CHECK(cavity_less.IsDone());
  const double expected = volume_gk(body) - volume_gk(cavity_less.Shape());
  check_result("the spline extrusion", result, expected, 1e-4,
               {gp_Pnt(0.0, 14.6, 24.9)}, {gp_Pnt(0.0, 14.3, 24.9), gp_Pnt(0.0, 0.0, 24.9)});
}

} // namespace

MITCAD_PORT_TEST("4372", test_round_top_notch);
MITCAD_PORT_TEST("4372", test_large_block);
MITCAD_PORT_TEST("4372", test_spline_extrusion);
