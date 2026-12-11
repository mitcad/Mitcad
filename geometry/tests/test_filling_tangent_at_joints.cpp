// SPDX-License-Identifier: MIT
// Patch and the corner patches keep their tangency next to a sharp turn of a
// tangent boundary (mitcad#4222, after Boundary Surface's fill in
// mitcad#4214).
//
// Two faces whose edges meet in line at a joint, tangent to each other
// there and bending opposite ways: an S of two arcs of radius 5, 75 degrees
// each, in the plane x = 0, each face the extrusion of its arc 10 along -x,
// as in the port test of patch 4214
// (port/p4214-filling-keeps-tangency-at-a-joint-in-line.cpp). A filling G1
// to both, closed by three lines 15 along +x. OCCT approximates the plate
// by 3 x 3 patches checked for distance only: within the patch next to the
// joint the face's normal turned from the arcs' faces by up to 0.023 rad.
// - Patch (patch_loop, Continuity G1) over the S wall's two arcs and three
//   sketch lines: the patch's normal within 0.005 rad of the wall's along
//   both arcs, near the joint as beyond it (the approximation keeps the
//   plate's within 0.002, as Boundary Surface's fill).
// - The corner patches' filling (corner_filling.hpp: setback and blend
//   corners, the patches over a dressup's remnants): its normal within the
//   patch's angle (kPatchAngle) of the faces along both arcs, where the same
//   filling without the kept tangency turns it by more near the joint; the
//   same face otherwise (area within 0.01 mm2).
// Every operation leaves its inputs as they are (the input check is on).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeFilling.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/corner_filling.hpp"
#include "check.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 5.0;
constexpr double kSweep = 75.0 * kPi / 180.0; // each arc's angle
constexpr double kNearJoint = 3.5;            // mm along an arc from the joint

// The point of arc A (up from the joint, bending to +y) or B (down, to -y)
// at angle t from the joint.
gp_Pnt arc_point(bool a, double t) {
  return a ? gp_Pnt(0.0, kRadius - kRadius * std::cos(t), kRadius * std::sin(t))
           : gp_Pnt(0.0, -kRadius + kRadius * std::cos(t), -kRadius * std::sin(t));
}

// The normal of the arc's face (its extrusion along -x) there.
gp_Vec face_normal(bool a, double t) {
  return a ? gp_Vec(0.0, -std::cos(t), std::sin(t)) : gp_Vec(0.0, std::cos(t), -std::sin(t));
}

// The arc as an edge, from the joint out.
TopoDS_Edge arc_edge(bool a) {
  const occ::handle<Geom_TrimmedCurve> arc =
      GC_MakeArcOfCircle(arc_point(a, 0.0), arc_point(a, kSweep / 2.0), arc_point(a, kSweep)).Value();
  return BRepBuilderAPI_MakeEdge(arc).Edge();
}

// The edge of `shape` whose middle lies in the plane x = 0 (the arc's; the
// face's other edges are at x = -10 or run along x).
TopoDS_Edge edge_at_x0(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
    if (std::abs(middle.X()) < 1e-9) {
      return edge;
    }
  }
  return {};
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

TopoDS_Face first_face(const TopoDS_Shape& shape) {
  TopExp_Explorer it(shape, TopAbs_FACE);
  return it.More() ? TopoDS::Face(it.Current()) : TopoDS_Face();
}

int count_faces(const TopoDS_Shape& shape) {
  int faces = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  return faces;
}

// The three lines that close the S's ends 15 along +x.
struct Closing {
  gp_Pnt a_end = arc_point(true, kSweep);
  gp_Pnt b_end = arc_point(false, kSweep);
  gp_Pnt a_far = a_end.Translated(gp_Vec(15.0, 0.0, 0.0));
  gp_Pnt b_far = b_end.Translated(gp_Vec(15.0, 0.0, 0.0));
};

struct Turns {
  double near_joint = 0.0;
  double elsewhere = 0.0;
};

// The worst angle between the filled face's normal and the arc's face's at
// 47 points of an arc, within kNearJoint of the joint and beyond.
Turns turns_along(const TopoDS_Face& filled, bool a) {
  Turns worst;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(filled);
  for (int k = 1; k < 48; ++k) {
    const double t = kSweep * k / 48.0;
    GeomAPI_ProjectPointOnSurf projection(arc_point(a, t), surface);
    if (!projection.IsDone() || projection.NbPoints() == 0) {
      return {kPi, kPi};
    }
    double u = 0.0;
    double v = 0.0;
    projection.LowerDistanceParameters(u, v);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface->D1(u, v, p, du, dv);
    const gp_Vec n = du.Crossed(dv);
    if (n.Magnitude() < 1e-12) {
      return {kPi, kPi};
    }
    const double angle = n.Angle(face_normal(a, t));
    const double turn = std::min(angle, kPi - angle);
    double& kept = kRadius * t < kNearJoint ? worst.near_joint : worst.elsewhere;
    kept = std::max(kept, turn);
  }
  return worst;
}

// Patch: the S wall (both arcs extruded together, one surface body of two
// faces tangent along the joint's line) patched over its two arcs at G1,
// closed by three sketch lines.
void test_patch_keeps_its_tangency_at_a_joint_in_line() {
  BRepBuilderAPI_MakeWire s(arc_edge(true));
  s.Add(arc_edge(false));
  CHECK(s.IsDone());
  if (!s.IsDone()) {
    return;
  }
  const TopoDS_Shape wall_shape = BRepPrimAPI_MakePrism(s.Wire(), gp_Vec(-10.0, 0.0, 0.0)).Shape();
  CHECK(count_faces(wall_shape) == 2);
  std::vector<g::Shape::NamedFace> names;
  for (TopExp_Explorer it(wall_shape, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    names.push_back({it.Current(), {props.CentreOfMass().Y() > 0.0 ? "F2:wall(a)" : "F2:wall(b)"}});
  }
  const auto wall = std::make_shared<g::Shape>(wall_shape, names);
  const Closing closing;
  g::PatchLoop loop;
  // The opening's free edges nearest the arcs' middles: the arcs at x = 0.
  g::OpeningEdges arcs;
  arcs.index = 0;
  arcs.at = {arc_point(true, kSweep / 2.0), arc_point(false, kSweep / 2.0)};
  loop.openings.push_back(arcs);
  const auto line = [](const char* name, const gp_Pnt& from, const gp_Pnt& to) {
    g::PathCurve curve;
    curve.name = name;
    curve.curve.kind = g::ModelCurveKind::Line;
    curve.curve.start = from;
    curve.curve.end = to;
    return curve;
  };
  loop.curves = {line("a", closing.a_end, closing.a_far), line("c", closing.a_far, closing.b_far),
                 line("b", closing.b_far, closing.b_end)};
  loop.continuity = g::Continuity::G1;
  const g::ShapePtr lid = g::patch_loop("F7", *wall, loop);
  CHECK(count_faces(lid->occt()) == 1);
  CHECK(BRepCheck_Analyzer(lid->occt()).IsValid());
  const TopoDS_Face face = first_face(lid->occt());
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  const Turns a = turns_along(face, true);
  const Turns b = turns_along(face, false);
  std::printf("patch over an S joint: area %.4f, turn along A %.4f near the joint and %.4f beyond, along B %.4f "
              "and %.4f\n",
              area_of(face), a.near_joint, a.elsewhere, b.near_joint, b.elsewhere);
  CHECK(a.near_joint < 0.005);
  CHECK(b.near_joint < 0.005);
  CHECK(a.elsewhere < 0.005);
  CHECK(b.elsewhere < 0.005);
}

struct Filled {
  double area = 0.0;
  double g1_error = 0.0;
  Turns a;
  Turns b;
  bool done = false;
};

// The filling over the S (each arc's own face) and the three lines, G1 to
// both faces, as the corner patches add their bounds.
Filled fill(BRepOffsetAPI_MakeFilling& filling, const char* what) {
  Filled result;
  const TopoDS_Shape prism_a = BRepPrimAPI_MakePrism(arc_edge(true), gp_Vec(-10.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape prism_b = BRepPrimAPI_MakePrism(arc_edge(false), gp_Vec(-10.0, 0.0, 0.0)).Shape();
  const TopoDS_Edge on_a = edge_at_x0(prism_a);
  const TopoDS_Edge on_b = edge_at_x0(prism_b);
  CHECK(!on_a.IsNull() && !on_b.IsNull());
  if (on_a.IsNull() || on_b.IsNull()) {
    return result;
  }
  const Closing closing;
  filling.Add(on_a, first_face(prism_a), GeomAbs_G1, true);
  filling.Add(BRepBuilderAPI_MakeEdge(closing.a_end, closing.a_far).Edge(), GeomAbs_C0, true);
  filling.Add(BRepBuilderAPI_MakeEdge(closing.a_far, closing.b_far).Edge(), GeomAbs_C0, true);
  filling.Add(BRepBuilderAPI_MakeEdge(closing.b_far, closing.b_end).Edge(), GeomAbs_C0, true);
  filling.Add(on_b, first_face(prism_b), GeomAbs_G1, true);
  filling.Build();
  CHECK(filling.IsDone());
  if (!filling.IsDone()) {
    return result;
  }
  const TopoDS_Shape shape = filling.Shape();
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  const TopoDS_Face face = first_face(shape);
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return result;
  }
  result.done = true;
  result.area = area_of(face);
  result.g1_error = filling.G1Error();
  result.a = turns_along(face, true);
  result.b = turns_along(face, false);
  std::printf("%s over an S joint: area %.4f, turn along A %.4f near the joint and %.4f beyond, along B %.4f and "
              "%.4f\n",
              what, result.area, result.a.near_joint, result.a.elsewhere, result.b.near_joint, result.b.elsewhere);
  return result;
}

// The corner patches' filling (corner.cpp, remnant_patch.cpp) against the
// same filling without the kept tangency.
void test_corner_patch_keeps_its_tangency_at_a_joint_in_line() {
  using g::detail::kPatchAngle;
  using g::detail::kPatchGap;
  BRepOffsetAPI_MakeFilling plain(3, 15, 2, false, 1.0e-5, kPatchGap, kPatchAngle, 0.1, 8, 9);
  const Filled before = fill(plain, "the plain filling");
  g::detail::CornerFilling corner;
  const Filled kept = fill(corner, "the corner patch's filling");
  CHECK(before.done && kept.done);
  if (!before.done || !kept.done) {
    return;
  }
  // The approximation alone turns the normal near the joint past the
  // patch's angle.
  CHECK(before.a.near_joint > kPatchAngle || before.b.near_joint > kPatchAngle);
  // Kept: within the patch's angle along both arcs, the same face.
  CHECK(kept.a.near_joint < kPatchAngle);
  CHECK(kept.b.near_joint < kPatchAngle);
  CHECK(kept.a.elsewhere < kPatchAngle);
  CHECK(kept.b.elsewhere < kPatchAngle);
  CHECK(kept.g1_error <= 10 * kPatchAngle);
  CHECK(std::abs(kept.area - before.area) < 0.01);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(filling_tangent_at_joints) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("test_patch_keeps_its_tangency_at_a_joint_in_line",
                test::test_patch_keeps_its_tangency_at_a_joint_in_line);
  test::guarded("test_corner_patch_keeps_its_tangency_at_a_joint_in_line",
                test::test_corner_patch_keeps_its_tangency_at_a_joint_in_line);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures == 0) {
    std::puts("test_filling_tangent_at_joints: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
