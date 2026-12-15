// SPDX-License-Identifier: MIT
// Halves of a face on one spindle torus joined (mitcad#4392). A hook
// design's sweep runs along an arc tighter than its profile is deep: the
// sides its profile's arcs sweep there are spindle tori, which the kernel
// builds as surfaces of revolution. Its mirror image joined to it meets
// each such side along the mirror plane on the same torus, and the file
// has one face there; the face merges after the boolean (the kernel's, and
// the joining of faces on one plane, cylinder, cone, sphere or torus) knew
// no surface of revolution and kept both halves. They are now put on their
// torus, joined there, and put back on a surface of revolution of the same
// parameters (the kernel's projection onto a spindle torus misses the
// nearest point of its outer part).
//
// Here: a region in the plane y = 0 between z = 2 and an arc of radius 11
// about (0, 0, -5), from x = -5 to 0, turned 90 degrees about the x axis
// (its top a spindle torus: the circle's centre 5 from the axis), and its
// mirror image through x = 0, joined.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepTools.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

using namespace mitcad::geometry;
using test::kPi;

namespace {

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// `shape` with each face named `prefix`:f<k>.
ShapePtr named(const TopoDS_Shape& shape, const char* prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {std::string(prefix) + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The faces of `shape` on surfaces of revolution.
std::vector<TopoDS_Face> revolutions(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> found;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_SurfaceOfRevolution) {
      found.push_back(face);
    }
  }
  return found;
}

// The region turned 90 degrees about the x axis.
TopoDS_Shape half() {
  const double low = -5.0 + std::sqrt(96.0); // the arc's height at x = -5
  const gp_Pnt a(-5.0, 0.0, 2.0);
  const gp_Pnt b(0.0, 0.0, 2.0);
  const gp_Pnt c(0.0, 0.0, 6.0);
  const gp_Pnt d(-5.0, 0.0, low);
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, 0.0, -5.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 11.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a, b).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle, d, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Face region = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revol(region, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), kPi / 2.0);
  CHECK(revol.IsDone());
  return revol.Shape();
}

void test_halves_of_a_spindle_torus_are_one_face() {
  const TopoDS_Shape one = half();
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)));
  const TopoDS_Shape other = BRepBuilderAPI_Transform(one, mirror, true).Shape();
  const std::vector<TopoDS_Face> sides = revolutions(one);
  // The top is a surface of revolution (the kernel's spindle torus).
  CHECK(sides.size() == 1);
  if (sides.size() != 1) {
    return;
  }
  const ShapePtr body = named(one, "A");
  const ShapePtr tool = named(other, "B");
  const BooleanResult result = boolean(BooleanOp::Join, {body.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  if (result.pieces.size() != 1) {
    return;
  }
  const Shape& joined = *result.pieces.front().shape;
  const std::vector<TopoDS_Face> tops = revolutions(joined.occt());
  std::printf("spindle halves join: %d faces, %zu on surfaces of revolution\n", joined.face_count(), tops.size());
  // The top one face on a surface of revolution, the cylinder below and
  // the planes at the turn's ends one face each, the two ends at x = -5
  // and 5: 6 faces.
  CHECK(joined.face_count() == 6);
  CHECK(tops.size() == 1);
  CHECK_NEAR_TOL(volume(joined.occt()), 2.0 * volume(one), 1.0e-7);
  if (tops.size() != 1) {
    return;
  }
  CHECK_NEAR_TOL(area(tops.front()), 2.0 * area(sides.front()), 1.0e-7);
  // A point of the top on either side of the mirror plane lies on it: the
  // kernel's projection finds it there (it missed points of a spindle
  // torus' outer part by a millimetre).
  for (const double x : {-2.5, 2.5}) {
    const double z = -5.0 + std::sqrt(121.0 - x * x);
    const gp_Pnt point(x, -z * std::sin(kPi / 8.0), z * std::cos(kPi / 8.0));
    BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(point).Vertex(), tops.front());
    CHECK(measure.IsDone() && measure.Value() < 1.0e-6);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(spindle_halves_join) {
  test::guarded("test_halves_of_a_spindle_torus_are_one_face", test_halves_of_a_spindle_torus_are_one_face);
  return test::failures == 0 ? 0 : 1;
}
