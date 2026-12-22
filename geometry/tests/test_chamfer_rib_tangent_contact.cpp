// SPDX-License-Identifier: MIT
// A chamfer whose contact touches an arc of its face at one point
// (mitcad#5839): ribs stand 1 mm out of a half cylinder of radius 61.75
// (their outer faces 62.75 from the axis, 1 mm wide, from z 2 to z 107), and
// the outer edge of each rib's bottom is chamfered 1 mm. The bevel's contact
// on the rib's bottom then lies 61.75 from the axis: it touches the
// cylinder's arc at the middle of the rib, and the bottom is left as two
// slivers that meet at that point. A half rib on the body's cut plane is
// left as one sliver ending in a point at the corner.
//
// The geometry kernel leaves each such bottom one face whose outline touches
// itself, and at the half rib it joins the contact's end to a vertex 0.002
// mm away; the chamfer's healing of its result splits the face at the point
// and puts the vertex right (geometry/src/dressup.cpp, healed()). The
// chamfer builds, valid and closed, with the volume of the bevels taken away
// and each full rib's bottom in two faces, as a reported design's file has
// them. (In that design, healing the whole result also reversed the outer
// wire of a face far from the chamfer, which the healing of only the faces
// the chamfer changed leaves alone; its design row, `b8695c61` in
// tools/cli/f3d-designs/, holds that case.)

#include <cmath>
#include <cstdio>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 61.75; // the cylinder
constexpr double kOuter = 62.75;  // the ribs' outer faces from the axis
constexpr double kBottom = 2.0;   // the ribs' bottoms
constexpr double kTop = 107.0;    // the ribs' tops
constexpr double kChamfer = 1.0;  // as far as the ribs stand out
// The full ribs, by the angle of their middles (degrees).
constexpr double kRibAngles[] = {-97.5, 187.5, -7.5};

double radians(double degrees) { return degrees * kPi / 180.0; }

// The half cylinder (y <= 0, z 0 to 110) with the ribs joined on: the full
// ribs at kRibAngles and a half rib at 180 degrees cut by the plane y = 0.
TopoDS_Shape ribbed_body() {
  // (From the -x direction a half turn: the half where y <= 0.)
  TopoDS_Shape body =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp::DZ(), gp_Dir(-1, 0, 0)), kRadius, 110.0, kPi).Shape();
  const auto join = [&](const TopoDS_Shape& rib) {
    BRepAlgoAPI_Fuse fuse(body, rib);
    CHECK(fuse.IsDone());
    body = fuse.Shape();
  };
  for (const double angle : kRibAngles) {
    const TopoDS_Shape rib =
        BRepPrimAPI_MakeBox(gp_Pnt(kOuter - 2.0, -0.5, kBottom), gp_Pnt(kOuter, 0.5, kTop)).Shape();
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp::DZ()), radians(angle));
    join(BRepBuilderAPI_Transform(rib, turn, true).Shape());
  }
  join(BRepPrimAPI_MakeBox(gp_Pnt(-kOuter, -0.5, kBottom), gp_Pnt(-kOuter + 2.0, 0.0, kTop)).Shape());
  ShapeUpgrade_UnifySameDomain unify(body, true, true, false);
  unify.Build();
  return unify.Shape();
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The planar faces of a shape on the plane z = kBottom within `reach` of
// the point at `angle` (degrees) and kRadius from the axis, and their area.
int bottom_faces_at(const TopoDS_Shape& shape, double angle, double reach, double& area) {
  const gp_Pnt at(kRadius * std::cos(radians(angle)), kRadius * std::sin(radians(angle)), kBottom);
  int count = 0;
  area = 0.0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face& face = TopoDS::Face(faces(i));
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (!plane.Axis().Direction().IsParallel(gp::DZ(), 1e-9) || plane.Distance(gp_Pnt(0, 0, kBottom)) > 1e-9) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    if (props.CentreOfMass().Distance(at) > reach) {
      continue;
    }
    ++count;
    area += props.Mass();
  }
  return count;
}

// Whether the shape has a vertex within `tolerance` of the point at `angle`
// (degrees) and kRadius from the axis, at z = kBottom.
bool vertex_at(const TopoDS_Shape& shape, double angle, double tolerance) {
  const gp_Pnt at(kRadius * std::cos(radians(angle)), kRadius * std::sin(radians(angle)), kBottom);
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(at) <= tolerance) {
      return true;
    }
  }
  return false;
}

void test_rib_bottoms_chamfered_to_the_cylinder() {
  const TopoDS_Shape body = ribbed_body();
  CHECK(BRepCheck_Analyzer(body).IsValid());
  std::vector<Shape::NamedFace> faces;
  int index = 0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> unique;
  TopExp::MapShapes(body, TopAbs_FACE, unique);
  for (int i = 1; i <= unique.Extent(); ++i) {
    faces.push_back({unique(i), {"F1:f" + std::to_string(index++)}});
  }
  const Shape shape(body, faces);
  // The ribs' outer bottom edges: lines at z = kBottom whose middles lie
  // kOuter from the axis (the full ribs'), or whose ends both lie on the
  // plane x = -kOuter (the half rib's).
  ChamferSet set;
  set.spec.distance = kChamfer;
  int full = 0;
  int half = 0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges(i)));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(a.Z() - kBottom) > 1e-9 || std::abs(b.Z() - kBottom) > 1e-9) {
      continue;
    }
    const bool full_rib = std::abs(std::hypot(middle.X(), middle.Y()) - kOuter) < 1e-6;
    const bool half_rib = std::abs(a.X() + kOuter) < 1e-9 && std::abs(b.X() + kOuter) < 1e-9;
    if (!full_rib && !half_rib) {
      continue;
    }
    const std::optional<std::string> name = shape.name_of_edge(edges(i));
    CHECK(name.has_value());
    if (name) {
      set.edges.push_back(*name);
      ++(full_rib ? full : half);
    }
  }
  CHECK(full == 3);
  CHECK(half == 1);
  if (full != 3 || half != 1) {
    return;
  }
  const double before = volume_of(body);
  const ShapePtr chamfered = chamfer("F2", shape, {set});
  CHECK(BRepCheck_Analyzer(chamfered->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer s(chamfered->occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  // Each bevel takes away a prism of half a square millimetre across, as
  // long as its rib is wide: 1 mm, the half rib's 0.5 mm.
  const double taken = 3 * 0.5 * kChamfer * kChamfer * 1.0 + 0.5 * kChamfer * kChamfer * 0.5;
  CHECK_NEAR_TOL(volume_of(chamfered->occt()), before - taken, 1e-9);
  // What is left of a full rib's bottom: the part between the contact (a
  // line kRadius from the axis) and the arc, over the rib's width.
  const double sliver = kRadius - (0.5 * std::sqrt(kRadius * kRadius - 0.25) + kRadius * kRadius * std::asin(0.5 / kRadius));
  for (const double angle : kRibAngles) {
    double area = 0.0;
    const int count = bottom_faces_at(chamfered->occt(), angle, 1.0, area);
    std::printf("rib at %.1f degrees: its bottom in %d faces, %.9f mm2 (%.9f)\n", angle, count, area, sliver);
    // Two faces, meeting at the point where the contact touches the arc.
    CHECK(count == 2);
    CHECK_NEAR_TOL(area, sliver, 1e-6);
    CHECK(vertex_at(chamfered->occt(), angle, 1e-5));
  }
  double area = 0.0;
  CHECK(bottom_faces_at(chamfered->occt(), 180.0, 1.0, area) == 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_rib_tangent_contact) {
  test::guarded("rib bottoms chamfered to the cylinder", test::test_rib_bottoms_chamfered_to_the_cylinder);
  if (test::failures == 0) {
    std::puts("test_chamfer_rib_tangent_contact: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
