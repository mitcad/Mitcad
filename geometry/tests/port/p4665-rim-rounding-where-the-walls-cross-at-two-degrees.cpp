// SPDX-License-Identifier: MIT
// Port patch 4665: the analytic roundings of consecutive edges whose walls
// cross at a small angle at their vertex meet on the curve where their
// surfaces cross (ChFi3d_KPartJointOfCrossingRoundings). The faces within
// 0.1 rad are taken for tangent, so such edges are one chain, and each
// rounding ended at its own section through the vertex: their contacts on
// the walls met there, but their contacts on the plane crossed a little
// before, and the neighbouring pieces overlapped by a wedge, joined by an
// edge as loose as the wedge was wide, whose 3D curve lay off one face's
// boundary (mitcad#4607, mitcad#4665: a lid whose rim, rounded twice, came
// out 1.5e-5 larger in volume than the one stored in its file).
//
// A plate 7.3 thick whose outline is four slightly bulging sides (arcs of
// radius 524.064) and four corner arcs of radius 8 that cross the sides at
// 2.1 degrees instead of touching them (each corner circle pokes 5.4
// micrometres out of its side's circle; the outline of the occt-lab case
// 4607-rim-rounding-seams-crossing-at-two-degrees). Its top rim and its
// bottom rim, eight edges each, rounded with 0.5: one valid solid, and on
// every face the 3D curve of each edge within 1e-6 of its boundary curve,
// every edge and vertex within 1e-6 (before: 0.019 and 18 micrometres at
// the eight vertices).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSide = 524.064285714304;   // the sides' radius
constexpr double kSideAt = 496.564285714304; // their centres' distance from the middle
constexpr double kCorner = 8.0;              // the corners' radius
constexpr double kCornerAt = 19.15;          // their centres' x and y
constexpr double kHeight = 7.3;
constexpr double kRadius = 0.5;

// The crossing of the corner circle (centre c, radius r) with the side
// circle (centre s, radius R) nearer to the point n.
gp_XY crossing(const gp_XY& c, double r, const gp_XY& s, double R, const gp_XY& n) {
  const gp_XY dv = c - s;
  const double d = dv.Modulus();
  const double a = (R * R - r * r + d * d) / (2.0 * d);
  const double h = std::sqrt(R * R - a * a);
  const gp_XY m = s + dv * (a / d);
  const gp_XY p1(m.X() + h * dv.Y() / d, m.Y() - h * dv.X() / d);
  const gp_XY p2(m.X() - h * dv.Y() / d, m.Y() + h * dv.X() / d);
  return (p1 - n).Modulus() < (p2 - n).Modulus() ? p1 : p2;
}

gp_Pnt at(const gp_XY& p) { return gp_Pnt(p.X(), p.Y(), 0.0); }

TopoDS_Shape plate() {
  const gp_XY sides[4] = {gp_XY(-kSideAt, 0.0), gp_XY(0.0, -kSideAt), gp_XY(kSideAt, 0.0), gp_XY(0.0, kSideAt)};
  const gp_XY corners[4] = {gp_XY(kCornerAt, kCornerAt), gp_XY(-kCornerAt, kCornerAt), gp_XY(-kCornerAt, -kCornerAt),
                            gp_XY(kCornerAt, -kCornerAt)};
  // Side k runs from the corner before it to the corner after it, between
  // the crossings nearer the corners' diagonals.
  gp_XY from[4], to[4];
  for (int k = 0; k < 4; ++k) {
    const gp_XY& before = corners[(k + 3) % 4];
    const gp_XY& after = corners[k];
    from[k] = crossing(before, kCorner, sides[k], kSide, before * 1.3);
    to[k] = crossing(after, kCorner, sides[k], kSide, after * 1.3);
  }
  BRepBuilderAPI_MakeWire wire;
  for (int k = 0; k < 4; ++k) {
    // The side's arc through its middle, the point of its circle on the axis.
    const gp_XY dir = gp_XY(0.0, 0.0) - sides[k];
    const gp_XY middle = sides[k] + dir * (kSide / dir.Modulus());
    wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(at(from[k]), at(middle), at(to[k])).Value()).Edge());
    // The corner's arc on to the next side's start.
    const gp_XY& next = from[(k + 1) % 4];
    const gp_XY half = (to[k] + next) * 0.5 - corners[k];
    const gp_XY q = corners[k] + half * (kCorner / half.Modulus());
    wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(at(to[k]), at(q), at(next)).Value()).Edge());
  }
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, kHeight)).Shape();
}

// The largest distance of an edge's 3D curve from its curve on a face
// (sampled at 41 points), over every face and edge of the shape.
double worst_curve_off_face(const TopoDS_Shape& shape) {
  double worst = 0.0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve c3d(edge);
      const BRepAdaptor_Curve on(edge, face);
      const double first = c3d.FirstParameter();
      const double last = c3d.LastParameter();
      for (int i = 0; i <= 40; ++i) {
        const double t = first + (last - first) * i / 40.0;
        worst = std::max(worst, c3d.Value(t).Distance(on.Value(t)));
      }
    }
  }
  return worst;
}

void round_rim(const TopoDS_Shape& body, double z, const char* what) {
  const std::vector<TopoDS_Edge> rim =
      port::edges_where(body, [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1e-9; });
  CHECK(rim.size() == 8);
  const TopoDS_Shape made = port::rounded(body, rim, kRadius);
  const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  const double off = ok ? worst_curve_off_face(made) : -1.0;
  const double tol = ok ? port::max_tolerance(made) : -1.0;
  std::printf("%s rim, %zu edges: %s, %d faces, curve off its face %.3g, tolerance %.3g\n", what, rim.size(),
              made.IsNull() ? "not built" : ok ? "valid" : "not valid", ok ? port::count_of(made, TopAbs_FACE) : 0,
              off, tol);
  CHECK(ok);
  CHECK(ok && port::count_of(made, TopAbs_FACE) == 18);
  CHECK(off >= 0.0 && off < 1e-6);
  CHECK(tol >= 0.0 && tol < 1e-6);
}

void test_rim_rounding_where_the_walls_cross_at_two_degrees() {
  const TopoDS_Shape body = plate();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 10);
  round_rim(body, kHeight, "top");
  round_rim(body, 0.0, "bottom");
}

} // namespace

MITCAD_PORT_TEST("4665", test_rim_rounding_where_the_walls_cross_at_two_degrees);
