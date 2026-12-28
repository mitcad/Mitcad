// SPDX-License-Identifier: MIT
// Port patch 6282: a contour is carried on across a notch in the rim it
// rounds (0260), not across a rib that stands out past the rim
// (BRepFilletAPI_MakeFillet::CarryChainsAcrossNotches).
//
// A plate 10 thick and 100 wide with a half disc of radius 50 on top; on its
// face x = 10 two ribs, 6 wide and 2 high, 7 above the plate's bottom, each
// flush with one of the plate's sides, so that the side's outline goes out
// round the rib's end and back onto the plate's edge. The face's outline
// from the one rib round the top to the other, two lines of 87 and the half
// circle, is one tangent chain, rounded with 5: it ends at the ribs, the 7
// of each edge below them stay sharp, and what the rounding removes is its
// section's area times the way of the section's centroid. Without the patch
// both edges below the ribs were added as contours, and the rounding removed
// 2 x 7 of it more.
//
// Beside it a notch of the ribs' width in the side of the same plate without
// ribs: the rounding is carried across it as before.
//
// The second patch of 6282 (6282-brepsweep-end-meridian-of-an-arc-that-
// starts-on-the-axis): a disc of radius 19 revolved about a line that touches
// it, its circle in two arcs from the touching point, the radius one rounding
// step below the centre's distance from the line, so that the arcs' surface
// is taken for a torus. The meridian at the revolution's end of the arc that
// starts on the line lay on the start's, and the face's outline crossed
// itself ("BRepCheck_SelfIntersectingWire"). With the patch the ring is valid
// and its volume the disc's area times its centre's way.
//
// The third patch of 6282 (6282-projlib-projection-from-where-the-surface-
// has-no-width): a wall, a spline extruded by 20 whose first two, last two or
// both pairs of poles are one, and an edge on it with the spline's own X and
// Z. The edge's curve on the wall could not be made, as the wall has no width
// where the edge starts or ends. With the patch it is u = t all along, and the
// edge parts the wall into two faces.

#include <cmath>

#include <BOPTools_AlgoTools2D.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// The body with the faces and edges on one surface or curve made one.
TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape box(const gp_Pnt& a, const gp_Pnt& b) {
  return BRepPrimAPI_MakeBox(a, b).Shape();
}

// The plate: x from 0 to 10, z from 0 to 100, y from -21.4 up to 78.6 and
// the half disc round (78.6, 50) on top.
TopoDS_Shape plate() {
  const TopoDS_Shape disc =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 78.6, 50), gp_Dir(1, 0, 0), gp_Dir(0, 1, 0)), 50, 10).Shape();
  const TopoDS_Shape half = BRepAlgoAPI_Common(disc, box(gp_Pnt(0, 78.6, 0), gp_Pnt(10, 138.6, 100))).Shape();
  return merged(BRepAlgoAPI_Fuse(box(gp_Pnt(0, -21.4, 0), gp_Pnt(10, 78.6, 100)), half).Shape());
}

// The edge of the face x = 10 along the side z = 100 whose middle lies at a
// height y from `low` to `high`.
TopoDS_Edge side_edge(const TopoDS_Shape& body, double low, double high) {
  const std::vector<TopoDS_Edge> found = port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(p.X() - 10) < 1e-6 && std::abs(p.Z() - 100) < 1e-6 && p.Y() > low && p.Y() < high;
  });
  CHECK(found.size() == 1);
  return found.empty() ? TopoDS_Edge() : found.front();
}

// What a rounding of 5 between square faces removes per length, and how far
// its centroid lies from either face.
constexpr double kRadius = 5.0;
const double     kArea   = kRadius * kRadius * (1.0 - test::kPi / 4.0);
const double     kInside =
  (kRadius * kRadius * kRadius / 2.0
   - test::kPi / 4.0 * kRadius * kRadius * (kRadius - 4.0 * kRadius / (3.0 * test::kPi)))
  / kArea;

void test_rounding_ends_at_ribs_flush_with_the_sides() {
  TopoDS_Shape body = BRepAlgoAPI_Fuse(plate(), box(gp_Pnt(10, -14.4, 80), gp_Pnt(12, -8.4, 100))).Shape();
  body              = merged(BRepAlgoAPI_Fuse(body, box(gp_Pnt(10, -14.4, 0), gp_Pnt(12, -8.4, 10))).Shape());
  CHECK(port::valid(body));
  const TopoDS_Edge given = side_edge(body, 0, 78);
  if (given.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(kRadius, given);
  CHECK(fillet.NbContours() == 1);
  CHECK(fillet.NbEdges(1) == 3);
  CHECK(fillet.CarryChainsAcrossNotches() == 0);
  CHECK(fillet.NbContours() == 1);
  const TopoDS_Shape result = port::built(fillet, "ribs");
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return;
  }
  const double removed = port::volume_of(body) - port::volume_of(result);
  CHECK_NEAR_TOL(removed, kArea * (2.0 * 87.0 + test::kPi * (50.0 - kInside)), 1e-5);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 3);
}

void test_rounding_still_carried_across_a_notch_as_wide() {
  const TopoDS_Shape body = BRepAlgoAPI_Cut(plate(), box(gp_Pnt(-1, 20, 98), gp_Pnt(11, 26, 101))).Shape();
  CHECK(port::valid(body));
  const TopoDS_Edge given = side_edge(body, -21, 20);
  if (given.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(kRadius, given);
  CHECK(fillet.NbContours() == 1);
  CHECK(fillet.CarryChainsAcrossNotches() == 1);
  CHECK(fillet.NbContours() == 2);
}

// The disc below the X axis, touching it at the origin; its circle runs from
// there round to the right side, and from there back.
TopoDS_Shape disc_touching_the_axis(double distance, double radius) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(0.0, -distance, 0.0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), radius);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.5 * test::kPi, 2.0 * test::kPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.0, 0.5 * test::kPi).Edge());
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeFace face(wire.Wire());
  return face.IsDone() ? TopoDS_Shape(face.Face()) : TopoDS_Shape();
}

void test_ring_whose_disc_touches_the_axis() {
  const double distance = 19.0;
  // The circle as wide as its distance (a surface of revolution), and one
  // rounding step narrower (a torus).
  for (const double radius : {distance, std::nextafter(distance, 0.0)}) {
    const TopoDS_Shape disc = disc_touching_the_axis(distance, radius);
    CHECK(!disc.IsNull());
    if (disc.IsNull()) {
      continue;
    }
    for (const double way : {1.0, -1.0}) {
      for (const double degrees : {90.0, 200.0}) {
        const double angle = degrees * test::kPi / 180.0;
        const gp_Ax1 axis(gp_Pnt(0, 0, 0), gp_Dir(way, 0, 0));
        BRepPrimAPI_MakeRevol revol(disc, axis, angle);
        const TopoDS_Shape ring = port::built(revol, "ring");
        const bool valid = port::valid(ring);
        std::printf("ring %.17g, axis %+.0f, %.0f degrees: %s\n", radius, way, degrees, valid ? "valid" : "invalid");
        CHECK(valid);
        if (valid) {
          CHECK_NEAR_TOL(std::abs(port::volume_of(ring)), test::kPi * radius * radius * distance * angle, 1e-6);
        }
      }
    }
  }
}

// The point of a face's surface at a point of its parameters.
gp_Pnt face_point(const TopoDS_Face& face, const gp_Pnt2d& at) {
  return BRep_Tool::Surface(face)->Value(at.X(), at.Y());
}

// A cubic spline over 0 to 1 with four poles.
occ::handle<Geom_BSplineCurve> cubic(const gp_Pnt (&points)[4]) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  for (int i = 0; i < 4; ++i) {
    poles.SetValue(i + 1, points[i]);
  }
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.Init(4);
  return new Geom_BSplineCurve(poles, knots, multiplicities, 3);
}

void test_edge_on_a_wall_with_no_width_at_its_end() {
  struct Wall {
    const char* name;
    double x[4];
    double z[4];
  };
  const Wall walls[] = {{"plain", {0, 1, 4, 8}, {0, 1, 2, 2}},
                        {"first two poles one", {0, 0, 4, 8}, {0, 0, 2, 2}},
                        {"last two poles one", {0, 1, 8, 8}, {0, 1, 2, 2}},
                        {"both", {0, 0, 8, 8}, {0, 0, 2, 2}}};
  const double heights[4] = {5.0, 5.5, 8.0, 9.0};
  for (const Wall& wall : walls) {
    gp_Pnt flat[4];
    gp_Pnt risen[4];
    for (int i = 0; i < 4; ++i) {
      flat[i] = gp_Pnt(wall.x[i], 0.0, wall.z[i]);
      risen[i] = gp_Pnt(wall.x[i], heights[i], wall.z[i]);
    }
    const occ::handle<Geom_BSplineCurve> rim = cubic(risen);
    const occ::handle<Geom_Surface> extruded = new Geom_SurfaceOfLinearExtrusion(cubic(flat), gp_Dir(0, 1, 0));
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(extruded, 0.0, 1.0, 0.0, 20.0, 1e-7).Face();
    occ::handle<Geom2d_Curve> on_wall;
    double reached = 0.0;
    try {
      BOPTools_AlgoTools2D::MakePCurveOnFace(face, rim, 0.0, 1.0, on_wall, reached, new IntTools_Context);
    } catch (const Standard_Failure&) {
      on_wall.Nullify();
    }
    std::printf("wall, %s: curve on it %s, tolerance %g\n", wall.name, on_wall.IsNull() ? "none" : "made", reached);
    CHECK(!on_wall.IsNull());
    if (on_wall.IsNull()) {
      continue;
    }
    // (Where the curve is farthest from the edge, for a failure's cause. One
    // wrong point of the walk, at its first step of 0.01, shows only close by.)
    double farthest = 0.0;
    double at = 0.0;
    for (int k = 0; k <= 200; ++k) {
      const double t = 0.005 * k;
      const double off = face_point(face, on_wall->Value(t)).Distance(rim->Value(t));
      if (off > farthest) {
        farthest = off;
        at = t;
      }
    }
    std::printf("wall, %s: the curve lies up to %g off the edge, at %g: u = %g\n", wall.name, farthest, at,
                on_wall->Value(at).X());
    CHECK(farthest < 1e-5);
    CHECK(reached < 1e-5);
    NCollection_List<TopoDS_Shape> shapes;
    shapes.Append(face);
    shapes.Append(BRepBuilderAPI_MakeEdge(rim).Edge());
    BRepAlgoAPI_BuilderAlgo parts;
    parts.SetArguments(shapes);
    parts.Build();
    CHECK(parts.IsDone());
    if (parts.IsDone()) {
      CHECK(port::count_of(parts.Shape(), TopAbs_FACE) == 2);
      CHECK(port::valid(parts.Shape()));
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6282", test_rounding_ends_at_ribs_flush_with_the_sides);
MITCAD_PORT_TEST("6282", test_rounding_still_carried_across_a_notch_as_wide);
MITCAD_PORT_TEST("6282", test_ring_whose_disc_touches_the_axis);
MITCAD_PORT_TEST("6282", test_edge_on_a_wall_with_no_width_at_its_end);
