// SPDX-License-Identifier: MIT
// Port patch 4764 (mitcad#4764, follow-up of mitcad#4657): the seam of a
// wall the thick solid makes by thrusections from a closed edge gets its
// real tolerance.
//
// Patch 4372's extrusions of a closed spline through eight points, their
// top edge rounded, shelled inside with the top removed (Skin, tolerance
// 1e-6), no notch, with the intersection join and the arc join. Patch
// 2462's strip under the top (the wall from the rounding's top edge down
// to its offset) is made by thrusections from that edge's curve, closed
// only within its tolerance: on the huge body (1000 tall, about 2400 long,
// rounded 130, walls 64) the surface's isos at both ends of its range lay
// 1.015e-6 apart and the seam on them kept 1e-7. The thick solid came out
// of the right volume and invalid (BRepCheck_InvalidCurveOnClosedSurface
// on the seam, BRepCheck_UnorientableShape on the solid). Expected: one
// valid solid of the body's seven faces and the wall's volume: the body's
// less its cavity, whose section at each height is the outline offset
// inside by s, of area A0 - L s + pi s^2 (the outline convex, its
// curvature radius above s everywhere): s the wall up to the rounding's
// start, along the rounding's offset above it, the rounding's radius in
// the strip. The bodies 25 tall (rounded 3.2, walls 1.6) and 1 tall
// (rounded 0.4, walls 0.2) were valid before and stay so.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The volume by Gauss-Kronrod integration (BRepGProp::VolumeProperties
// scatters by percents on offsets of B-spline faces).
double volume_gk(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumePropertiesGK(shape, props, 1e-9, true);
  return props.Mass();
}

// A body's planar face at z = h (null where none).
TopoDS_Shape face_at(const TopoDS_Shape& body, double h) {
  const double tol = 1e-6 * (1.0 + std::abs(h));
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const std::vector<TopoDS_Edge> off =
        port::edges_where(it.Current(), [h, tol](const gp_Pnt& p) { return std::abs(p.Z() - h) > tol; });
    if (off.empty()) {
      return it.Current();
    }
  }
  return TopoDS_Shape();
}

// The thick solid of a body d inside with its face at z = h removed, the
// join given (null where not done).
TopoDS_Shape wall_of(const TopoDS_Shape& body, double h, double d, GeomAbs_JoinType join, const char* what) {
  const TopoDS_Shape top = face_at(body, h);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -d, 1e-6, BRepOffset_Skin, false, false, join, false, false);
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

// The closed spline through the eight points (x y pairs) extruded h, its
// top edge rounded rr, shelled d inside with the top removed, both joins:
// each one valid solid of seven faces and the expected volume within rel.
void check_plain_wall(const char* what, const double (&pts)[8][2], double h, double rr, double d, double rel) {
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
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(floor, gp_Vec(0.0, 0.0, h)).Shape();
  const TopoDS_Shape body = port::rounded(
      prism, port::edges_where(prism, [h](const gp_Pnt& p) { return std::abs(p.Z() - h) < 1e-6 * (1.0 + h); }),
      rr);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // the expected wall: the body less its cavity in closed form; the
  // outline's area by adaptive integration (the fixed Gauss rule missed it
  // by up to 1e-4 relative on these spline outlines)
  GProp_GProps floor_props;
  BRepGProp::SurfaceProperties(floor, floor_props, 1e-9);
  GProp_GProps outline_props;
  BRepGProp::LinearProperties(outline, outline_props);
  const double a0 = floor_props.Mass();
  const double len = outline_props.Mass();
  const auto area = [a0, len](double s) { return a0 - len * s + kPi * s * s; };
  const double r = rr - d;
  const double cavity = (h - rr - d) * area(d) + a0 * r - len * (rr * r - kPi * r * r / 4.0) +
                        kPi * (rr * rr * r - rr * kPi * r * r / 2.0 + 2.0 * r * r * r / 3.0) + d * area(rr);
  const double expected = volume_gk(body) - cavity;
  const struct {
    GeomAbs_JoinType join;
    const char* name;
  } joins[] = {{GeomAbs_Intersection, "Sharp"}, {GeomAbs_Arc, "Rounded"}};
  for (const auto& join : joins) {
    const TopoDS_Shape result = wall_of(body, h, d, join.join, what);
    if (result.IsNull()) {
      continue;
    }
    const bool ok = port::valid(result);
    const int solids = port::count_of(result, TopAbs_SOLID);
    const int faces = port::count_of(result, TopAbs_FACE);
    const double volume = volume_gk(result);
    std::printf("%s, %s: valid %d, %d solids, %d faces, volume %.10g, expected %.10g (A0 %.12g, L %.12g)\n",
                what, join.name, ok ? 1 : 0, solids, faces, volume, expected, a0, len);
    CHECK(ok);
    CHECK(solids == 1);
    CHECK(faces == 7);
    CHECK(std::abs(volume - expected) <= rel * expected);
  }
}

// The huge extrusion: 1000 tall, rounded 130, walls 64 (invalid before).
void test_huge_spline_plain_wall() {
  const double pts[8][2] = {{1200.0, 0.0},  {909.0, 606.0},   {0.0, 720.0},  {-909.0, 606.0},
                            {-1200.0, 0.0}, {-789.0, -526.0}, {0.0, -880.0}, {789.0, -526.0}};
  check_plain_wall("the huge spline extrusion", pts, 1000.0, 130.0, 64.0, 1e-7);
}

// The extrusion 25 tall, rounded 3.2, walls 1.6, and the thin one, 1 tall,
// rounded 0.4, walls 0.2 (valid before too).
void test_smaller_spline_plain_walls() {
  const double normal[8][2] = {{30.0, 0.0},  {22.7, 15.1},   {0.0, 18.0},  {-22.7, 15.1},
                               {-30.0, 0.0}, {-19.7, -13.1}, {0.0, -22.0}, {19.7, -13.1}};
  check_plain_wall("the spline extrusion", normal, 25.0, 3.2, 1.6, 1e-7);
  const double thin[8][2] = {{500.0, 0.0},  {379.0, 75.7},   {0.0, 90.0},   {-379.0, 75.7},
                             {-500.0, 0.0}, {-329.0, -65.7}, {0.0, -110.0}, {329.0, -65.7}};
  check_plain_wall("the thin spline extrusion", thin, 1.0, 0.4, 0.2, 1e-7);
}

} // namespace

MITCAD_PORT_TEST("4764", test_huge_spline_plain_wall);
MITCAD_PORT_TEST("4764", test_smaller_spline_plain_walls);
