// SPDX-License-Identifier: MIT
// A rounding up to a groove's floor on a synthetic shape with a trait of the
// bodies stored in files that kept OCCT's fillet from it (a rim approximated
// inside its circle), built here with OCCT's fillet alone: the case behind
// the patch 0803 of the OCCT port (third_party/vcpkg-ports, mitcad#343).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomProjLib.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Lin2d.hxx>
#include <gp_Trsf.hxx>

#include "check.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

// The volume, integrated to a relative error of 1e-9.
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// A shaft of radius 30.2 (z 0 to 12) with a thread cut into it as a groove
// between z = 3 and 9, down to a core of radius 28.5: the thread's ridge
// (swept along a helix of pitch 4, its flanks 30 degrees off the plane
// square to the axis) is 1.16 wide on the
// shaft's cylinder, its crest. The groove ends in a floor at z = 3 and a
// ceiling at z = 9, planes square to the axis that meet the helix at about
// a degree; below and above them the shaft goes on.
TopoDS_Shape grooved_shaft() {
  const double root = 28.5, height = 2.0, crest = 0.81, pitch = 4.0, shaft = 30.2;
  const double t30   = std::tan(kPi / 6.0);
  const double foot  = 0.3; // the ridge's foot inside the core
  const double half0 = 0.5 * crest + (height + foot) * t30;
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(root - foot, 0, -half0));
  profile.Add(gp_Pnt(root + height, 0, -0.5 * crest));
  profile.Add(gp_Pnt(root + height, 0, 0.5 * crest));
  profile.Add(gp_Pnt(root - foot, 0, half0));
  profile.Close();
  const int                                  turns = 5;
  const occ::handle<Geom_CylindricalSurface> cylinder =
    new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), root - foot);
  const double length = turns * std::sqrt(4.0 * kPi * kPi + pitch * pitch);
  const occ::handle<Geom2d_TrimmedCurve> line =
    new Geom2d_TrimmedCurve(new Geom2d_Line(gp_Lin2d(gp_Pnt2d(0, 0), gp_Dir2d(2.0 * kPi, pitch))), 0, length);
  TopoDS_Edge helix = BRepBuilderAPI_MakeEdge(line, cylinder).Edge();
  BRepLib::BuildCurves3d(helix);
  BRepOffsetAPI_MakePipeShell pipe(BRepBuilderAPI_MakeWire(helix).Wire());
  pipe.SetMode(gp_Dir(0, 0, 1));
  pipe.Add(profile.Wire());
  pipe.Build();
  if (!pipe.IsDone()) {
    return TopoDS_Shape();
  }
  pipe.MakeSolid();
  gp_Trsf down;
  down.SetTranslation(gp_Vec(0, 0, -pitch));
  const TopoDS_Shape ridge = BRepBuilderAPI_Transform(pipe.Shape(), down, true).Shape();
  // The thread between z = 3 and 9 (its crest standing out of the shaft),
  // the shaft below and above it, all within the shaft's cylinder: that
  // cylinder is the thread's crest.
  const TopoDS_Shape core =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -2 * pitch), gp_Dir(0, 0, 1)), root, (turns + 4) * pitch).Shape();
  TopoDS_Shape body = BRepAlgoAPI_Fuse(core, ridge).Shape();
  body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-50, -50, 9.0), 100, 100, 100).Shape()).Shape();
  body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-50, -50, 3.0 - 100), 100, 100, 100).Shape()).Shape();
  const TopoDS_Shape below =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), shaft, 3.0).Shape();
  const TopoDS_Shape above =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 9.0), gp_Dir(0, 0, 1)), shaft, 3.0).Shape();
  body = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(body, below).Shape(), above).Shape();
  body = BRepAlgoAPI_Common(
           body, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), shaft, 12.0).Shape())
           .Shape();
  ShapeUpgrade_UnifySameDomain unify(body, true, true, true);
  unify.Build();
  const TopoDS_Shape result = unify.Shape();
  // The rims of the floor and the ceiling (their edges with the shaft's
  // cylinder) as the bodies stored in files have them: their curves (in
  // space and on the plane) a circle 2 micrometres inside the shaft's, the
  // edges' tolerances 5 micrometres.
  const double depth = 2e-6, tol = 5e-6;
  BRep_Builder builder;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(result, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(i));
    BRepAdaptor_Curve  curve(edge);
    if (curve.GetType() != GeomAbs_Circle || std::abs(curve.Circle().Radius() - shaft) > 1e-7) {
      continue;
    }
    const double z = curve.Circle().Location().Z();
    if (std::abs(z - 3.0) > 1e-7 && std::abs(z - 9.0) > 1e-7) {
      continue;
    }
    double f = 0, l = 0;
    BRep_Tool::Range(edge, f, l);
    gp_Circ inner = curve.Circle();
    inner.SetRadius(shaft - depth);
    builder.UpdateEdge(edge, new Geom_Circle(inner), TopLoc_Location(), tol);
    builder.Range(edge, f, l);
    for (TopExp_Explorer fx(result, TopAbs_FACE); fx.More(); fx.Next()) {
      const TopoDS_Face& face = TopoDS::Face(fx.Current());
      if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
        continue;
      }
      bool has = false;
      for (TopExp_Explorer ex(face, TopAbs_EDGE); ex.More() && !has; ex.Next()) {
        has = ex.Current().IsSame(edge);
      }
      if (!has) {
        continue;
      }
      // On the plane: the edge's curve projected, the same parameters.
      TopLoc_Location                 floc;
      const occ::handle<Geom_Surface> plane = BRep_Tool::Surface(face, floc);
      builder.UpdateEdge(edge, GeomProjLib::Curve2d(new Geom_Circle(inner), f, l, plane), plane, floc, tol);
    }
    for (TopExp_Explorer vx(edge, TopAbs_VERTEX); vx.More(); vx.Next()) {
      builder.UpdateVertex(TopoDS::Vertex(vx.Current()), tol);
    }
  }
  return result;
}

// One edge of the thread's crest rounded with 0.3 (port patch 0803): at
// the groove's floor and ceiling the rounding ends where its contact on the
// crest meets the plane, the plane's rim prolonged up to there, and the
// plane cuts the rounding along a cap 12 long that leaves the rim
// tangentially and runs on inside it, a few micrometres from it for a
// while. With the rim's curve 2 micrometres inside, the two crossed 0.052
// from the point they start from, beyond its tolerance, and the ceiling's
// wire was invalid. The planes' faces are valid now, and the rounding takes
// away the volume of its section swept along the edge (the section's area
// times the edge's length, within what its ends leave).
void test_groove_crest_rounded_up_to_its_floors() {
  const TopoDS_Shape body = grooved_shaft();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body).IsValid());
  // An edge of the crest (on the shaft's radius, neither a circle nor a
  // line): its tangent chain is one of the crest's two edges.
  std::vector<TopoDS_Edge>                                      crest;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(body, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(all(i));
    BRepAdaptor_Curve  curve(edge);
    bool               on = curve.GetType() != GeomAbs_Line && curve.GetType() != GeomAbs_Circle;
    for (int k = 0; k <= 8 && on; ++k) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
      on             = std::abs(std::hypot(p.X(), p.Y()) - 30.2) < 1e-3;
    }
    if (on) {
      crest.push_back(edge);
    }
  }
  CHECK(!crest.empty());
  if (crest.empty()) {
    return;
  }
  const double             r = 0.3;
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(r, crest.front());
  double length = 0.0;
  for (int i = 1; i <= fillet.NbEdges(1); ++i) {
    GProp_GProps edge_props;
    BRepGProp::LinearProperties(fillet.Edge(1, i), edge_props);
    length += edge_props.Mass();
  }
  try {
    OCC_CATCH_SIGNALS
    fillet.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "fillet crest corner test: %s\n", failure.what());
  }
  CHECK(fillet.IsDone());
  if (!fillet.IsDone()) {
    return;
  }
  CHECK(BRepCheck_Analyzer(fillet.Shape()).IsValid());
  // The section: the crest and the flank meet at 120 degrees inside.
  const double area = r * r * (std::tan(kPi / 6.0) - kPi / 6.0);
  CHECK_NEAR_TOL(volume_of(body) - volume_of(fillet.Shape()), area * length, 2e-2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_crest_corners) {
  test::guarded("test_groove_crest_rounded_up_to_its_floors",
                test::test_groove_crest_rounded_up_to_its_floors);
  if (test::failures == 0) {
    std::puts("test_fillet_crest_corners: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
