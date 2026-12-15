// SPDX-License-Identifier: MIT
// Port patch 4657 (mitcad#4657, follow-up of mitcad#4591 and of patches 4483
// and 4482): a removed top met only tangentially, crossed by a notch's back
// wall, shelled inside with the arc join (Rounded), where the top is a
// sphere cap or the body an extrusion of a closed spline.
//
// The sphere top: a cylinder of radius 20 whose side meets the top at z 25,
// the top a sphere cap of radius 100, its edge rounded 4, a notch 4.8 wide
// from z 12.5 across the rounded edge with its back wall at y 17.0 or 17.6,
// the top removed, walls 2 inside. The back wall's offset (a plane) meets
// the sphere in a whole circle; its section with the top was trimmed between
// its vertices as if the circle were not periodic, the long way round, and
// the top's piece over the notch came out wrong. And where the tubes along
// the notch's inner corners cross the strip along the top's edge, the strip's
// section with the rounding's offset and the tube's section start at the
// same point on the rounding's offset: the loops took the one whose start
// lay a hair (8.9e-16) nearer in the parameters, ran on between the tubes,
// and the rounding's offset got no face: the offset was not done. Expected:
// one valid solid of the body less the exact cavity (the cylinder of radius
// 18 from z 2, the rounding's offset, the line along the top's normal from
// its edge, the top; revolved) less the notch grown by 2 with round edges
// and corners: 8311.439 and 8270.302 mm3.
//
// Patch 4372's extrusions of a closed spline (normal: 25 tall, the top edge
// rounded 3.2, a notch 3.8 wide, walls 1.6; thin: 1 tall, 1000 long, rounded
// 0.4, walls 0.2; huge: 1000 tall, 2400 long, rounded 130, walls 64),
// Rounded: the same choice at the same point on the rounding's offset (its
// parameters running about a thousand units per millimetre on the thin one,
// the starts 1.6e-7 apart there), and on the huge one the strip's section
// with the rounding's offset had the point where a tube crosses it one way
// only: neither the strip nor the top's piece over the notch was done.
// Expected: one valid solid of the body less the cavity of the body without
// the notch (its own thick solid, the same join) less the notch grown by the
// wall with round edges and corners: 8990.861, 32319.90 and 576533885.6 mm3.
// The huge body's plain thick solid is not valid (a seam's curves on the
// surface lie apart by more than its tolerance) but has the cavity's volume
// with either join; only its volume is used.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut op(a, b);
  CHECK(op.IsDone());
  return op.Shape();
}

TopoDS_Shape fuse(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse op(a, b);
  CHECK(op.IsDone());
  return op.Shape();
}

// The volume by Gauss-Kronrod integration to 1e-9. The adaptive
// integration of port::volume_of is off by percents on the offsets of the
// spline extrusions' roundings (their wall 8545.37 and expected 8394.80
// instead of 8990.861 each), as patch 4372's test found.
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

// The box x0 y0 z0 lx ly lz grown by r, its edges and corners round.
TopoDS_Shape round_box(double x0, double y0, double z0, double lx, double ly, double lz, double r) {
  TopoDS_Shape shape = BRepPrimAPI_MakeBox(gp_Pnt(x0 - r, y0, z0), lx + 2 * r, ly, lz).Shape();
  shape              = fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0 - r, z0), lx, ly + 2 * r, lz).Shape());
  shape              = fuse(shape, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0 - r), lx, ly, lz + 2 * r).Shape());
  const double xs[]  = {x0, x0 + lx};
  const double ys[]  = {y0, y0 + ly};
  const double zs[]  = {z0, z0 + lz};
  for (const double x : xs) {
    for (const double y : ys) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z0), gp::DZ()), r, lz).Shape());
      for (const double z : zs) {
        shape = fuse(shape, BRepPrimAPI_MakeSphere(gp_Pnt(x, y, z), r).Shape());
      }
    }
    for (const double z : zs) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y0, z), gp::DY()), r, ly).Shape());
    }
  }
  for (const double y : ys) {
    for (const double z : zs) {
      shape = fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x0, y, z), gp::DX()), r, lx).Shape());
    }
  }
  return shape;
}

// The faces of a body lying wholly at or above z = h (its top).
std::vector<TopoDS_Shape> faces_from(const TopoDS_Shape& body, double h) {
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    double  x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    BRepBndLib::Add(it.Current(), box);
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > h - 1e-5 * (1.0 + std::abs(h))) {
      faces.push_back(it.Current());
    }
  }
  return faces;
}

// The body shelled d inside, its faces from z h up removed, with the join
// (on a copy: an offset may change its input's tolerances); a null shape
// when not done.
TopoDS_Shape thick_solid(const TopoDS_Shape& body, double h, double d, GeomAbs_JoinType join, const char* what) {
  const TopoDS_Shape    input = BRepBuilderAPI_Copy(body).Shape();
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(input, -d, 1e-6, BRepOffset_Skin, false, false, join, false, false);
    const std::vector<TopoDS_Shape> top = faces_from(input, h);
    CHECK(!top.empty());
    for (const TopoDS_Shape& face : top) {
      maker.AddFace(TopoDS::Face(face));
    }
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", what, failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: not done, error %d\n", what, static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// One valid solid of the expected volume within 1e-6 relative.
void check_wall(const char* what, const TopoDS_Shape& made, double expected) {
  CHECK(!made.IsNull());
  if (made.IsNull()) {
    return;
  }
  CHECK(port::valid(made));
  CHECK(port::count_of(made, TopAbs_SOLID) == 1);
  const double volume = std::abs(volume_gk(made));
  std::printf("%s: the wall %.6f mm3 (expected %.6f)\n", what, volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

// The arc of the circle about (x, 0, z) of radius r in the plane y = 0,
// from the angle a1 to a2 (from the x axis toward z).
TopoDS_Edge arc_xz(double x, double z, double r, double a1, double a2) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(x, 0.0, z), -gp::DY(), gp::DX()), r);
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(circle, a1, a2, true).Value()).Edge();
}

void test_sphere_top_notch_arc_join() {
  // the body: the cylinder of radius 20 cut by the sphere of radius 100
  // through its side at z 25, the top's edge rounded 4
  const double     zs = 25.0 - std::sqrt(9600.0); // the sphere's centre
  BRepAlgoAPI_Common common(BRepPrimAPI_MakeCylinder(20.0, 125.0).Shape(),
                            BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, zs), 100.0).Shape());
  CHECK(common.IsDone());
  const TopoDS_Shape plain =
    port::rounded(common.Shape(),
                  port::edges_where(common.Shape(), [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }), 4.0);
  CHECK(!plain.IsNull() && port::valid(plain));
  if (plain.IsNull()) {
    return;
  }
  // the plain body's exact cavity: the rounding's centre (16, zc), the top's
  // unit normal (nx, nz) at its edge
  const double zc = zs + std::sqrt(96.0 * 96.0 - 256.0);
  const double nx = 16.0 / 96.0, nz = (zc - zs) / 96.0;
  const gp_Pnt q1(0.0, 0.0, 2.0), q2(18.0, 0.0, 2.0), q3(18.0, 0.0, zc);
  const gp_Pnt q4(16.0 + 2.0 * nx, 0.0, zc + 2.0 * nz), q5(16.0 + 4.0 * nx, 0.0, zc + 4.0 * nz);
  const gp_Pnt q6(0.0, 0.0, zs + 100.0);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(q1, q2).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(q2, q3).Edge());
  profile.Add(arc_xz(16.0, zc, 2.0, 0.0, std::atan2(nz, nx)));
  profile.Add(BRepBuilderAPI_MakeEdge(q4, q5).Edge());
  profile.Add(arc_xz(0.0, zs, 100.0, std::atan2(q5.Z() - zs, q5.X()), 0.5 * std::acos(-1.0)));
  profile.Add(BRepBuilderAPI_MakeEdge(q6, q1).Edge());
  CHECK(profile.IsDone());
  const TopoDS_Shape cavity =
    BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(), gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()))
      .Shape();
  for (const double back : {17.0, 17.6}) {
    const TopoDS_Shape body = cut(plain, BRepPrimAPI_MakeBox(gp_Pnt(-2.4, back, 12.5), 4.8, 22.4 - back, 20.0).Shape());
    CHECK(port::valid(body));
    const TopoDS_Shape cavity_less = cut(cavity, round_box(-2.4, back, 12.5, 4.8, 122.4 - back, 120.0, 2.0));
    const double       expected    = volume_gk(body) - volume_gk(first_solid(cavity_less));
    const char*        what = back < 17.3 ? "the sphere top, the notch at 17.0" : "the sphere top, the notch at 17.6";
    check_wall(what, thick_solid(body, 25.3, 2.0, GeomAbs_Arc, what), expected);
  }
}

struct SplineBody {
  const char*         what;
  double              height;   // the extrusion's height, the top's z
  std::vector<double> points;   // x y pairs the closed spline runs through
  double              radius;   // the top edge's rounding
  double              notch[6]; // the notch box: x0 y0 z0 lx ly lz
  double              wall;
};

// The extrusion of the closed spline through the points, its top edge
// rounded; a null shape when the spline or the rounding fails.
TopoDS_Shape spline_extrusion(const SplineBody& spec) {
  const int                                n      = static_cast<int>(spec.points.size() / 2);
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, n);
  for (int i = 0; i < n; ++i) {
    points->SetValue(i + 1, gp_Pnt(spec.points[2 * i], spec.points[2 * i + 1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1e-5);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  if (!interpolate.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Edge  outline = BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge();
  const TopoDS_Face  floor   = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire()).Face();
  const TopoDS_Shape prism   = BRepPrimAPI_MakePrism(floor, gp_Vec(0.0, 0.0, spec.height)).Shape();
  const double       h       = spec.height;
  return port::rounded(
    prism, port::edges_where(prism, [h](const gp_Pnt& p) { return std::abs(p.Z() - h) < 1e-6 * (1.0 + h); }),
    spec.radius);
}

void test_spline_extrusions_notch_arc_join() {
  const std::vector<SplineBody> bodies = {
    {"the spline extrusion",
     25.0,
     {30.0, 0.0, 22.7, 15.1, 0.0, 18.0, -22.7, 15.1, -30.0, 0.0, -19.7, -13.1, 0.0, -22.0, 19.7, -13.1},
     3.2,
     {-1.9, 16.1, 12.5, 3.8, 3.8, 12.5},
     1.6},
    {"the thin spline extrusion",
     1.0,
     {500.0, 0.0, 379.0, 75.7, 0.0, 90.0, -379.0, 75.7, -500.0, 0.0, -329.0, -65.7, 0.0, -110.0, 329.0, -65.7},
     0.4,
     {-0.24, 89.76, 0.5, 0.48, 0.48, 0.5},
     0.2},
    {"the huge spline extrusion",
     1000.0,
     {1200.0, 0.0, 909.0, 606.0, 0.0, 720.0, -909.0, 606.0, -1200.0, 0.0, -789.0, -526.0, 0.0, -880.0, 789.0, -526.0},
     130.0,
     {-75.0, 645.0, 500.0, 150.0, 150.0, 500.0},
     64.0},
  };
  for (const SplineBody& spec : bodies) {
    const TopoDS_Shape plain = spline_extrusion(spec);
    CHECK(!plain.IsNull());
    if (plain.IsNull()) {
      continue;
    }
    const double* nb   = spec.notch;
    const TopoDS_Shape body = cut(plain, BRepPrimAPI_MakeBox(gp_Pnt(nb[0], nb[1], nb[2]), nb[3], nb[4], nb[5]).Shape());
    CHECK(port::valid(body));
    // the cavity of the body without the notch (its own thick solid), less
    // the notch grown by the wall with round edges and corners
    const TopoDS_Shape plain_wall = thick_solid(plain, spec.height, spec.wall, GeomAbs_Arc, spec.what);
    CHECK(!plain_wall.IsNull());
    if (plain_wall.IsNull()) {
      continue;
    }
    const double       big         = 10.0 * (nb[3] + nb[4] + nb[5]);
    const TopoDS_Shape cavity      = cut(plain, plain_wall);
    const TopoDS_Shape cavity_less = cut(cavity, round_box(nb[0], nb[1], nb[2], nb[3], nb[4] + big, nb[5] + big, spec.wall));
    const double       expected    = volume_gk(body) - volume_gk(cavity_less);
    check_wall(spec.what, thick_solid(body, spec.height, spec.wall, GeomAbs_Arc, spec.what), expected);
  }
}

} // namespace

MITCAD_PORT_TEST("4657", test_sphere_top_notch_arc_join);
MITCAD_PORT_TEST("4657", test_spline_extrusions_notch_arc_join);
