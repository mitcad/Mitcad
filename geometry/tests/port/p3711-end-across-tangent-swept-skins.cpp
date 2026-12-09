// SPDX-License-Identifier: MIT
// Port patch 3711: a rounding whose end lies past two faces that meet
// tangentially at its vertex, one of them a B-spline (or an offset of one),
// grows them past their bounds continuous in curvature, so that the edge
// they take from each other stays on both (mitcad#3711, GitHub #1283).
//
// The reported chain with OCCT alone: an arc of radius 25 sqrt(2) about
// (25, 25) in the xy plane, below its chord from (0, 0) to (50, 0),
// extruded 11 down; the piece of the same circle between the angles of
// (11.80, -7.80) and (40.06, -6.99) swept (binormal x) along the cubic from
// the arc's middle (25, -10.36, 0), tangent to +z there and natural at its
// end (25, -23.07, 20.96); the two sewn at 0.01; thickened 4 to either side
// (the skin offset with the intersection join, thickening). Each edge where
// the wall on the arc's free edge meets the wall on the sweep's side (4 long
// from an end of the swept piece) is rounded with 6. The rounding's end at
// each vertex of the edge lies past both skins there, the cylinder and the
// sweep (or their offsets), which meet tangentially along the sewn seam;
// the intersection at the end grows them up to it. Before the patch it grew
// the sweep's B-spline tangentially only (C1): the cylinder's arc the corner
// takes as their common edge lay up to 0.46 mm off it; and it did not grow
// the far side's offset of the B-spline at all, the corner closed by a
// plate up to 2.6 mm off its edges. Checked: every edge's 3D curve within
// 0.01 mm of its curves on its faces (exactly, BRepLib_ValidateEdge), one
// solid.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <Adaptor3d_CurveOnSurface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepLib_ValidateEdge.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
const gp_Pnt     kCenter(25.0, 25.0, 0.0);
const double     kRadius = 25.0 * std::sqrt(2.0);
const gp_Pnt     kProfileStart(11.803660104740432, -7.800253251595194, 0.0);
const gp_Pnt     kProfileEnd(40.05754912620731, -6.988595066239686, 0.0);

double angle_of(const gp_Pnt& p) {
  const double a = std::atan2(p.Y() - kCenter.Y(), p.X() - kCenter.X());
  return a < 0.0 ? a + 2.0 * kPi : a;
}

TopoDS_Edge arc_edge(double first, double last) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(kCenter, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), kRadius);
  return BRepBuilderAPI_MakeEdge(new Geom_TrimmedCurve(circle, first, last));
}

// The two skins sewn at 0.01: the extruded arc and the swept piece.
TopoDS_Shape sewn_skins() {
  const TopoDS_Shape extruded =
      BRepPrimAPI_MakePrism(arc_edge(1.25 * kPi, 1.75 * kPi), gp_Vec(0, 0, -11)).Shape();
  const gp_Pnt   p0(25.0, 25.0 - kRadius, 0.0);
  const gp_Vec   run(0.0, -12.718316120491821, 20.955520829618386);
  const gp_Pnt   p3 = p0.Translated(run);
  const gp_Pnt   p1 = p0.Translated(gp_Vec(0.0, 0.0, run.Magnitude() / 3.0));
  const gp_Pnt   p2((p1.XYZ() + p3.XYZ()) / 2.0);
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = p0;
  poles(2) = p1;
  poles(3) = p2;
  poles(4) = p3;
  const TopoDS_Wire path = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)));
  const TopoDS_Wire profile =
      BRepBuilderAPI_MakeWire(arc_edge(angle_of(kProfileStart), angle_of(kProfileEnd)));
  BRepOffsetAPI_MakePipeShell pipe(path);
  pipe.SetMode(gp_Dir(1, 0, 0));
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner);
  pipe.Add(profile, false, false);
  pipe.Build();
  if (!pipe.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_Sewing sewing(0.01);
  sewing.Add(pipe.Shape());
  sewing.Add(extruded);
  sewing.Perform();
  return sewing.SewedShape();
}

TopoDS_Shape thickened(const TopoDS_Shape& sheet, double wall) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(sheet, wall, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, true);
    maker.MakeOffsetShape();
    return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "thicken: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

// The edges where the two walls meet: as long as the wall is thick, from an
// end of the swept piece.
std::vector<TopoDS_Edge> wall_corners(const TopoDS_Shape& thick, double wall) {
  std::vector<TopoDS_Edge> corners;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(thick, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    const auto at_end = [](const gp_Pnt& p) {
      return p.Distance(kProfileStart) < 1.0e-4 || p.Distance(kProfileEnd) < 1.0e-4;
    };
    if ((at_end(a) || at_end(b)) &&
        std::abs(GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)) - std::abs(wall)) < 1.0e-3) {
      corners.push_back(edge);
    }
  }
  return corners;
}

// The largest distance between an edge's 3D curve and its curves on its
// faces, exactly.
double largest_gap(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  double largest = 0.0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const occ::handle<Adaptor3d_Curve> curve = new BRepAdaptor_Curve(edge);
    for (const TopoDS_Shape& face : faces_of(i)) {
      const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
      for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
        if (!e.Current().IsSame(edge)) {
          continue;
        }
        double first = 0.0, last = 0.0;
        const occ::handle<Geom2d_Curve> pcurve =
            BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), forward, first, last);
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward);
        if (pcurve.IsNull() || surface.IsNull()) {
          continue;
        }
        const occ::handle<Adaptor3d_CurveOnSurface> on_surface = new Adaptor3d_CurveOnSurface(
            new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface));
        BRepLib_ValidateEdge validate(curve, on_surface, BRep_Tool::SameParameter(edge));
        validate.SetExactMethod(true);
        validate.Process();
        if (validate.IsDone()) {
          largest = std::max(largest, validate.GetMaxDistance());
        }
      }
    }
  }
  return largest;
}

void test_end_across_tangent_swept_skins() {
  const TopoDS_Shape sheet = sewn_skins();
  CHECK(!sheet.IsNull());
  if (sheet.IsNull()) {
    return;
  }
  for (const double wall : {4.0, -4.0}) {
    const TopoDS_Shape thick = thickened(sheet, wall);
    CHECK(!thick.IsNull());
    if (thick.IsNull()) {
      continue;
    }
    const std::vector<TopoDS_Edge> corners = wall_corners(thick, wall);
    CHECK(corners.size() == 2);
    for (const TopoDS_Edge& corner : corners) {
      const TopoDS_Shape result = port::rounded(thick, {corner}, 6.0);
      CHECK(!result.IsNull());
      if (result.IsNull()) {
        continue;
      }
      const double gap = largest_gap(result);
      std::printf("thickened %g, a wall corner rounded with 6: the largest curve gap %.6f, %d solid(s)\n", wall,
                  gap, port::count_of(result, TopAbs_SOLID));
      CHECK(gap <= 0.01);
      CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    }
  }
}

MITCAD_PORT_TEST("3711", test_end_across_tangent_swept_skins);

} // namespace
