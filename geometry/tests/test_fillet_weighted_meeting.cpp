// SPDX-License-Identifier: MIT
// Weighted tangent roundings that meet one another past a consumed tip
// (mitcad#4894). A frame's corner of three tubes (radius 19.5, bores of
// 17.5) on axes at 60 degrees to each other, a rod along the axes' axis of
// symmetry whose tip pokes past the tubes (port patch 4821's corner): the
// three edges between two tubes rounded 2 together at tangency weight 2.
// The chamfer at the contact distance cannot take the three bevels meeting
// past the tip, so the rolling ball fillet of the same edges (port patch
// 4821: the three blends cut by one another to the point where they meet)
// is re-cut with the conics: each blend's surface through conics across
// its walk, the edges between them the new surfaces' intersections. The
// rolling ball adds 170.8 mm3 here; the conic of weight 2 keeps closer to
// the edges (its middle weight twice the arc's), and adds about 104.6, as
// the design this corner comes from stores.

#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kTube = 19.5;
constexpr double kBore = 17.5;
constexpr double kRod = 2.5;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The angle from x (towards axis ^ x) of the line of a cylinder about axis
// whose direction away from the axis is that of `towards`.
double facing(const gp_Dir& axis, const gp_Dir& x, const gp_Dir& towards) {
  const gp_Vec a(axis);
  const gp_Vec t(towards);
  const gp_Vec across = t - a * t.Dot(a);
  const gp_Vec y = a.Crossed(gp_Vec(x));
  return std::atan2(across.Dot(y), across.Dot(gp_Vec(x)));
}

// A cylinder from `origin` along `axis`, its seam at angle `seam` from x.
TopoDS_Shape cylinder(const gp_Pnt& origin, const gp_Dir& axis, const gp_Dir& x, double seam, double radius,
                      double length) {
  const gp_Vec y = gp_Vec(axis).Crossed(gp_Vec(x));
  const gp_Vec s = gp_Vec(x) * std::cos(seam) + y * std::sin(seam);
  return BRepPrimAPI_MakeCylinder(gp_Ax2(origin, axis, gp_Dir(s)), radius, length).Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) { return BRepAlgoAPI_Fuse(a, b).Shape(); }

// The part of `shape` on the side of the plane through `point` that holds
// `inside`.
TopoDS_Shape kept(const TopoDS_Shape& shape, const gp_Pnt& point, const gp_Dir& normal, const gp_Pnt& inside) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(point, normal), -200, 200, -200, 200).Face();
  return BRepAlgoAPI_Common(shape, BRepPrimAPI_MakeHalfSpace(face, inside).Solid()).Shape();
}

// Port patch 4821's corner (its test p4821): the tubes' seams opposite the
// line of each tube that faces the axis of symmetry.
TopoDS_Shape frame_corner() {
  const gp_Dir axes[3] = {gp_Dir(-0.5, 0.866025403784439, 0), gp_Dir(-1, 0, 0),
                          gp_Dir(-0.5, 0.288675134594813, 0.816496580927726)};
  const gp_Dir frames[3] = {gp_Dir(-0.866025403784438, -0.5, 0), gp_Dir(0, 1, 0),
                            gp_Dir(-0.5, -0.866025403784439, 0)};
  const gp_Vec sum = gp_Vec(axes[0]) + gp_Vec(axes[1]) + gp_Vec(axes[2]);
  const gp_Dir symmetry{sum};
  const gp_Pnt corner(0, 0, 0);
  TopoDS_Shape outer;
  TopoDS_Shape bores;
  for (int i = 0; i < 3; ++i) {
    const double toward = facing(axes[i], frames[i], symmetry);
    const TopoDS_Shape o = cylinder(corner, axes[i], frames[i], toward + kPi, kTube, 50);
    const TopoDS_Shape b = cylinder(corner, axes[i], frames[i], toward - 0.124, kBore, 60);
    outer = i == 0 ? o : fused(outer, o);
    bores = i == 0 ? b : fused(bores, b);
  }
  outer = fused(outer, BRepPrimAPI_MakeSphere(kTube).Shape());
  bores = fused(bores, BRepPrimAPI_MakeSphere(kBore).Shape());
  const gp_Vec s(symmetry);
  const gp_Pnt back = corner.Translated(s * -5.83);
  const gp_Pnt wall = corner.Translated(s * -3.83);
  const TopoDS_Shape hollow =
      BRepAlgoAPI_Cut(kept(outer, back, symmetry, corner), kept(bores, wall, symmetry, corner)).Shape();
  const TopoDS_Shape rod = cylinder(wall, symmetry, gp_Dir(-0.5, -0.866025403784439, 0), 0.5233, kRod, 38.0);
  ShapeUpgrade_UnifySameDomain unify(fused(hollow, rod), true, true, false);
  unify.Build();
  return unify.Shape();
}

bool is_tube(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face);
  return surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kTube) < 1e-6;
}

// The names of the edges between two of the tubes' outer faces.
std::vector<std::string> tube_edges(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] >= 0 && faces[1] >= 0 && faces[0] != faces[1] && is_tube(body.face(faces[0])) &&
        is_tube(body.face(faces[1]))) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

void test_weighted_roundings_meeting_past_the_tip() {
  const ShapePtr body = import_body(frame_corner(), "F1", 0);
  CHECK(mitcad::geometry::detail::is_valid(body->occt()));
  const std::vector<std::string> edges = tube_edges(*body);
  CHECK(edges.size() >= 6 && edges.size() <= 9);
  FilletSet set;
  set.edges = edges;
  set.size = FilletSize::Constant;
  set.radius = 2;
  set.weight = 2;
  set.tangent_chain = true;
  ShapePtr rounded;
  try {
    rounded = mitcad::geometry::fillet("F2", *body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the weighted roundings meeting past the tip failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  CHECK(count_of(rounded->occt(), TopAbs_SOLID) == 1);
  const double added = volume_of(rounded->occt()) - volume_of(body->occt());
  std::printf("weighted roundings meeting past the tip: %d faces (the body %d), %.3f mm3 added\n",
              count_of(rounded->occt(), TopAbs_FACE), count_of(body->occt(), TopAbs_FACE), added);
  // Three blend faces more, the tip's face gone (as the rolling ball's).
  CHECK(count_of(rounded->occt(), TopAbs_FACE) == count_of(body->occt(), TopAbs_FACE) + 2);
  // Less than the rolling ball's 170.8, about the design's 104.6.
  CHECK(added > 102.0 && added < 107.0);
  // (mitcad#5042) Each blend's surface goes through its conics as they are
  // (degree 2, so 6 and 7 poles across in the surface through them), the
  // kernel's walked rails of degree 12 given at a lower degree: no surface
  // of degree 15 x 15 with hundreds of poles each way (237 x 800 before),
  // across which every later boolean takes seconds.
  for (TopExp_Explorer it(rounded->occt(), TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    const occ::handle<Geom_BSplineSurface> spline = surface.BSpline();
    std::printf("a blend surface of %d x %d poles of degree %d x %d\n", spline->NbUPoles(), spline->NbVPoles(),
                spline->UDegree(), spline->VDegree());
    CHECK(spline->UDegree() <= 6 && spline->NbUPoles() <= 7);
    CHECK(spline->VDegree() <= 24);
    CHECK(spline->NbUPoles() * spline->NbVPoles() <= 20000);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_weighted_meeting) {
  test::guarded("test_weighted_roundings_meeting_past_the_tip", test::test_weighted_roundings_meeting_past_the_tip);
  if (test::failures == 0) {
    std::puts("test_fillet_weighted_meeting: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
