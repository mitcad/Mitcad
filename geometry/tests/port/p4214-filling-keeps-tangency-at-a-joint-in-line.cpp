// SPDX-License-Identifier: MIT
// Port patch 4214: the filling's approximation keeps the plate's tangency
// along its G1 boundaries (BRepOffsetAPI_MakeFilling::SetApproxG1Tolerance,
// mitcad#4214).
//
// Two faces whose edges meet in line at a joint, tangent to each other
// there and bending opposite ways: an S of two arcs of radius 5, 75 degrees
// each, in the plane x = 0, each face the extrusion of its arc 10 along -x
// (so both faces' normals agree at the joint). A filling G1 to both, closed
// by three G0 lines 15 along +x, with MitCad's boundary fill's settings
// (degree 3, 15 points on each curve, 2 iterations, tolerances 1e-5, 1e-4,
// 1e-2 and 0.1, at most 9 patches of degree 8). Its plate is tangent to both
// faces, but OCCT approximates the plate by 3 x 3 patches checked for the
// distance along the boundaries only: within the patch next to the joint
// (about 2.4 mm of it) the face's normal turns from the arcs' faces by up to
// 0.023 rad, the turn swinging from point to point; beyond, under 0.003.
// With SetApproxG1Tolerance(0.002) the approximation is made again with its
// patches cut where it turns the plate's normal by more (8 x 8 patches in the
// OCCT lab): at most 0.001 rad along both arcs, the area within 0.003 of
// before. Without the patch the test does not compile (the setter is the
// patch's).

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepOffsetAPI_MakeFilling.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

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

// The normal of the extruded face there.
gp_Vec face_normal(bool a, double t) {
  return a ? gp_Vec(0.0, -std::cos(t), std::sin(t)) : gp_Vec(0.0, std::cos(t), -std::sin(t));
}

// The arc as an edge, run from the joint out (or into it).
TopoDS_Edge arc_edge(bool a, bool out) {
  const gp_Pnt joint = arc_point(a, 0.0);
  const gp_Pnt middle = arc_point(a, kSweep / 2.0);
  const gp_Pnt end = arc_point(a, kSweep);
  const occ::handle<Geom_TrimmedCurve> arc =
      out ? GC_MakeArcOfCircle(joint, middle, end).Value() : GC_MakeArcOfCircle(end, middle, joint).Value();
  return BRepBuilderAPI_MakeEdge(arc).Edge();
}

struct Neighbour {
  TopoDS_Face face;
  TopoDS_Edge edge; // the face's edge on the arc
};

// The arc extruded 10 along -x, and its edge on the arc (at x = 0).
Neighbour neighbour(bool a, bool out) {
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(arc_edge(a, out), gp_Vec(-10.0, 0.0, 0.0)).Shape();
  Neighbour n;
  n.face = TopoDS::Face(prism);
  const std::vector<TopoDS_Edge> on_arc =
      port::edges_where(prism, [](const gp_Pnt& p) { return std::abs(p.X()) < 1e-9 && std::abs(p.Y()) > 1e-6; });
  if (on_arc.size() == 1) {
    n.edge = on_arc.front();
  }
  return n;
}

struct Turns {
  double near_joint = 0.0;
  double elsewhere = 0.0;
};

// The worst angle between the filling's normal and the face's at 47 points
// of an arc, within kNearJoint of the joint and beyond.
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

struct Filled {
  TopoDS_Face face;
  double area = 0.0;
  Turns a;
  Turns b;
};

// The filling over the S and the three lines, G1 to both faces, with the
// approximation's tangency kept within `kept` (0: as OCCT approximates).
Filled fill(bool out_b, double kept) {
  Filled result;
  const Neighbour na = neighbour(true, true);
  const Neighbour nb = neighbour(false, out_b);
  CHECK(!na.edge.IsNull() && !nb.edge.IsNull());
  if (na.edge.IsNull() || nb.edge.IsNull()) {
    return result;
  }
  const gp_Pnt a_end = arc_point(true, kSweep);
  const gp_Pnt b_end = arc_point(false, kSweep);
  const gp_Vec along(15.0, 0.0, 0.0);
  BRepOffsetAPI_MakeFilling filling(3, 15, 2, false, 1.0e-5, 1.0e-4, 1.0e-2, 0.1, 8, 9);
  filling.SetApproxG1Tolerance(kept);
  filling.Add(na.edge, na.face, GeomAbs_G1, true);
  filling.Add(BRepBuilderAPI_MakeEdge(a_end, a_end.Translated(along)).Edge(), GeomAbs_C0, true);
  filling.Add(BRepBuilderAPI_MakeEdge(a_end.Translated(along), b_end.Translated(along)).Edge(), GeomAbs_C0, true);
  filling.Add(BRepBuilderAPI_MakeEdge(b_end.Translated(along), b_end).Edge(), GeomAbs_C0, true);
  filling.Add(nb.edge, nb.face, GeomAbs_G1, true);
  const TopoDS_Shape shape = port::built(filling, "filling");
  CHECK(port::valid(shape));
  if (shape.IsNull() || shape.ShapeType() != TopAbs_FACE) {
    return result;
  }
  result.face = TopoDS::Face(shape);
  result.area = port::area_of(shape);
  result.a = turns_along(result.face, true);
  result.b = turns_along(result.face, false);
  std::printf("filling over an S joint (arc B %s, kept %.3f): area %.4f, turn along A %.4f near the joint and %.4f "
              "beyond, along B %.4f and %.4f\n",
              out_b ? "out of the joint" : "into it", kept, result.area, result.a.near_joint, result.a.elsewhere,
              result.b.near_joint, result.b.elsewhere);
  return result;
}

void check_joint(bool out_b) {
  const Filled before = fill(out_b, 0.0);
  const Filled kept = fill(out_b, 0.002);
  // OCCT's approximation turns the normal near the joint.
  CHECK(before.a.near_joint > 0.01);
  CHECK(before.b.near_joint > 0.01);
  // Kept: as close near the joint as beyond it, the same face.
  CHECK(kept.a.near_joint < 0.002);
  CHECK(kept.b.near_joint < 0.002);
  CHECK(kept.a.elsewhere < 0.002);
  CHECK(kept.b.elsewhere < 0.002);
  CHECK(std::abs(kept.area - before.area) < 0.01);
}

void test_filling_tangent_at_an_s_joint() { check_joint(true); }

void test_filling_tangent_at_an_s_joint_one_arc_reversed() { check_joint(false); }

} // namespace

MITCAD_PORT_TEST("4214", test_filling_tangent_at_an_s_joint);
MITCAD_PORT_TEST("4214", test_filling_tangent_at_an_s_joint_one_arc_reversed);
