// SPDX-License-Identifier: MIT
// A walked face taken as a sphere keeps its poles off the face
// (canonical_walked, canonical.cpp poles_off, mitcad#5099).
//
// A full round's corner over an earlier full round of the same radius is a
// quarter of a sphere (a lune between two meridians, its corners the
// points where the round touches the side faces) between a cylinder of
// each round. OCCT walks it as a B-spline whose two corners are its
// degenerated sides. The fit took the sphere about the axis of a face
// beside it (revolution_on_axis), and about either cylinder's axis a pole
// of the sphere lies in the middle of the other cylinder's edge: that
// edge had no pcurve on the sphere (its u jumps half a turn at the pole),
// and the converted body did not check valid, so the corner stayed a
// B-spline where the file stores a sphere.
//
// The case: the sphere of radius 1 about the origin, the lune where y <= 0
// and z <= 0 (its corners at x = -1 and x = 1) as a rational B-spline with
// its middle pole moved 1e-4 along the normal (so it is a sphere only
// within the walk's tolerance, as a walked face is), a half cylinder along
// +y on its edge in the plane y = 0 and one along +z on its edge in the
// plane z = 0, sewn into one shell. About the y axis the sphere's pole
// (0, -1, 0) lies on the lune's edge. canonical_walked takes the lune as
// that sphere about an axis whose poles lie off it, the corners'
// degenerated edges taken out (the sphere is regular there), and the shell
// checks valid.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Sphere.hxx>
#include <gp_Vec.hxx>

#include "../src/canonical.hpp"
#include "check.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

TopoDS_Compound empty_compound() {
  BRep_Builder builder;
  TopoDS_Compound none;
  builder.MakeCompound(none);
  return none;
}

// How far `point` lies from `face`.
double distance_to(const gp_Pnt& point, const TopoDS_Face& face) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), face);
  return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : 1e100;
}

// The lune (see the header): the sphere about the x axis, its x direction
// +y, so that (u, v) gives (sin v, cos v cos u, cos v sin u) and the lune
// is u in [pi, 3 pi / 2]; its middle pole moved `push` outward.
TopoDS_Face pushed_lune(double push) {
  const occ::handle<Geom_SphericalSurface> sphere =
      new Geom_SphericalSurface(gp_Ax3(gp::Origin(), gp::DX(), gp::DY()), 1.0);
  const occ::handle<Geom_RectangularTrimmedSurface> lune =
      new Geom_RectangularTrimmedSurface(sphere, kPi, 1.5 * kPi, -0.5 * kPi, 0.5 * kPi);
  const occ::handle<Geom_BSplineSurface> spline = GeomConvert::SurfaceToBSplineSurface(lune);
  const gp_Vec outward(0.0, -std::sqrt(0.5), -std::sqrt(0.5));
  const int i = (spline->NbUPoles() + 1) / 2;
  const int j = (spline->NbVPoles() + 1) / 2;
  spline->SetPole(i, j, spline->Pole(i, j).Translated(outward * push));
  BRepBuilderAPI_MakeFace face(spline, 1e-7);
  CHECK(face.IsDone());
  return face.Face();
}

// A half cylinder of radius 1 about the axis through the origin along
// `along` (x direction +x), `length` long, over the parameters [u0, u1].
TopoDS_Face half_cylinder(const gp_Dir& along, double u0, double u1, double length) {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp::Origin(), along, gp::DX()), 1.0);
  BRepBuilderAPI_MakeFace face(cylinder, u0, u1, 0.0, length, 1e-7);
  CHECK(face.IsDone());
  return face.Face();
}

void test_corner_sphere_poles_off_the_face() {
  const TopoDS_Face lune = pushed_lune(1e-4);
  // How far the moved surface lies off the sphere at its middle.
  {
    const BRepAdaptor_Surface surface(lune);
    const gp_Pnt middle = surface.Value(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
                                        0.5 * (surface.FirstVParameter() + surface.LastVParameter()));
    const double off = std::abs(middle.Distance(gp::Origin()) - 1.0);
    std::printf("  lune: %.3g off the sphere at its middle\n", off);
    CHECK(off > 1e-6);
    CHECK(off < 1e-4);
  }
  // The cause: the fit about the y axis (a cylinder's beside it) is the
  // sphere with a pole on the lune's edge in the plane z = 0.
  {
    double deviation = -1.0;
    const occ::handle<Geom_Surface> fitted =
        detail::revolution_on_axis(lune, gp_Ax1(gp::Origin(), gp::DY()), 1e-4, &deviation);
    const occ::handle<Geom_SphericalSurface> sphere = occ::down_cast<Geom_SphericalSurface>(fitted);
    CHECK(!sphere.IsNull());
    if (!sphere.IsNull()) {
      const gp_Vec axis = gp_Vec(sphere->Axis().Direction()) * sphere->Radius();
      const double pole = std::min(distance_to(sphere->Location().Translated(axis), lune),
                                   distance_to(sphere->Location().Translated(-axis), lune));
      std::printf("  fit about the y axis: deviation %.3g, a pole %.3g from the lune\n", deviation, pole);
      CHECK(pole < 1e-3);
    }
  }
  // The shell: the lune between a half cylinder along +y (on its edge in
  // the plane y = 0, where z <= 0) and one along +z (on its edge in the
  // plane z = 0, where y <= 0).
  BRepBuilderAPI_Sewing sewing(1e-6);
  sewing.Add(lune);
  sewing.Add(half_cylinder(gp::DY(), 0.0, kPi, 0.4));
  sewing.Add(half_cylinder(gp::DZ(), kPi, 2.0 * kPi, 0.4));
  sewing.Perform();
  const TopoDS_Shape shell = sewing.SewedShape();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shell, TopAbs_EDGE, TopAbs_FACE, faces_of);
  int shared = 0;
  for (int e = 1; e <= faces_of.Extent(); ++e) {
    shared += faces_of(e).Extent() == 2 ? 1 : 0;
  }
  std::printf("  sewn: %d edges between two faces\n", shared);
  CHECK(shared == 2);
  CHECK(BRepCheck_Analyzer(shell).IsValid());
  const Shape none(empty_compound());
  const Shape given(shell);
  CHECK(given.face_count() == 3);
  const ShapePtr converted = detail::canonical_walked(none, given);
  CHECK(converted != nullptr);
  if (!converted) {
    return;
  }
  CHECK(converted->face_count() == 3);
  CHECK(BRepCheck_Analyzer(converted->occt()).IsValid());
  int spheres = 0;
  int splines = 0;
  for (int f = 0; f < converted->face_count(); ++f) {
    const TopoDS_Face& face = converted->face(f);
    const BRepAdaptor_Surface surface(face);
    splines += surface.GetType() == GeomAbs_BSplineSurface ? 1 : 0;
    if (surface.GetType() != GeomAbs_Sphere) {
      continue;
    }
    ++spheres;
    const gp_Sphere sphere = surface.Sphere();
    const gp_Vec axis(sphere.Position().Direction());
    const double pole = std::min(distance_to(sphere.Location().Translated(axis * sphere.Radius()), face),
                                 distance_to(sphere.Location().Translated(axis * -sphere.Radius()), face));
    int degenerated = 0;
    for (TopExp_Explorer edges(face, TopAbs_EDGE); edges.More(); edges.Next()) {
      degenerated += BRep_Tool::Degenerated(TopoDS::Edge(edges.Current())) ? 1 : 0;
    }
    std::printf("  sphere: radius %.7f, centre %.3g %.3g %.3g, axis %.3f %.3f %.3f, the poles %.3g from the face, "
                "%d degenerated edges\n",
                sphere.Radius(), sphere.Location().X(), sphere.Location().Y(), sphere.Location().Z(),
                axis.X(), axis.Y(), axis.Z(), pole, degenerated);
    CHECK(std::abs(sphere.Radius() - 1.0) < 1e-4);
    CHECK(sphere.Location().Distance(gp::Origin()) < 1e-4);
    CHECK(pole > 0.05);
    CHECK(degenerated == 0);
    CHECK(BRepCheck_Analyzer(face).IsValid());
  }
  CHECK(spheres == 1);
  CHECK(splines == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_walked_sphere_poles) {
  test::guarded("test_corner_sphere_poles_off_the_face", [] { test::test_corner_sphere_poles_off_the_face(); });
  if (test::failures == 0) {
    std::puts("test_fillet_walked_sphere_poles: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
