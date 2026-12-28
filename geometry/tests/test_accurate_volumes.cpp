// SPDX-License-Identifier: MIT
// Volumes and areas as MitCad reports them (geometry::mass_properties and
// geometry::faces_area, the analysis library's integrals of mitcad#140),
// mitcad#1200: common bodies against their exact values, each within 1e-6
// (relative). OCCT's default rule (BRepGProp's VolumeProperties without an
// accuracy) was found up to 0.3 % off on the lean-in shells of a
// polygon-to-circle loft (mitcad#1193); its values are printed beside, not
// checked.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepGProp_Domain.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepGProp_VinertGK.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

// The measures MitCad reports for a body.
mitcad::geometry::MassProperties reported(const TopoDS_Shape& occt) {
  const mitcad::geometry::Shape shape(occt);
  return mitcad::geometry::mass_properties(shape);
}

double relative(double value, double reference) {
  return std::abs(value - reference) / std::max(std::abs(reference), 1e-300);
}

// The body's reported volume and area against exact values.
void check_exact(const char* name, const TopoDS_Shape& body, double volume, double area) {
  const mitcad::geometry::MassProperties measured = reported(body);
  GProp_GProps fixed;
  BRepGProp::VolumeProperties(body, fixed);
  std::printf("%s: volume %.9f (exact %.9f, %.2e off; OCCT's default rule %.2e off), area %.9f (exact %.9f)\n", name,
              measured.volume, volume, relative(measured.volume, volume), relative(fixed.Mass(), volume),
              measured.area, area);
  CHECK_NEAR_TOL(measured.volume, volume, 1e-6);
  CHECK_NEAR_TOL(measured.area, area, 1e-6);
}

// The vertical edge of a box at (x, y).
TopoDS_Edge vertical_edge(const TopoDS_Shape& box, double x, double y) {
  for (TopExp_Explorer it(box, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (std::abs(a.X() - x) < 1e-9 && std::abs(a.Y() - y) < 1e-9 && std::abs(b.X() - x) < 1e-9 &&
        std::abs(b.Y() - y) < 1e-9) {
      return edge;
    }
  }
  return TopoDS_Edge();
}

void test_common_bodies() {
  // A box.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(30, 20, 10)).Shape();
  check_exact("box 30 x 20 x 10", box, 6000.0, 2.0 * (600.0 + 300.0 + 200.0));

  // A cylinder.
  const double r = 7.0;
  const double h = 25.0;
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(3, -2, 1), gp_Dir(0, 0, 1)), r, h).Shape();
  check_exact("cylinder r 7, h 25", cylinder, kPi * r * r * h, 2.0 * kPi * r * r + 2.0 * kPi * r * h);

  // A sphere.
  const double s = 6.0;
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(gp_Pnt(1, 2, 3), s).Shape();
  check_exact("sphere r 6", sphere, 4.0 / 3.0 * kPi * s * s * s, 4.0 * kPi * s * s);

  // A box 40 x 30 x 20 with its vertical edge at (40, 30) rounded, radius 4:
  // the corner's square of r x r becomes a quarter disc along the edge's 20
  // mm, the two side faces each lose a strip r wide, the top and bottom
  // the square less the quarter disc, and the rounding is a quarter of a
  // cylinder.
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(40, 30, 20)).Shape();
  const TopoDS_Edge edge = vertical_edge(block, 40.0, 30.0);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeFillet rounding(block);
  const double f = 4.0;
  const double length = 20.0;
  rounding.Add(f, edge);
  rounding.Build();
  CHECK(rounding.IsDone());
  if (!rounding.IsDone()) {
    return;
  }
  const double corner = (1.0 - kPi / 4.0) * f * f;
  check_exact("box 40 x 30 x 20 rounded along an edge, r 4", rounding.Shape(), 24000.0 - corner * length,
              2.0 * (1200.0 + 800.0 + 600.0) - 2.0 * f * length - 2.0 * corner + 0.5 * kPi * f * length);
}

// The area of faces that are no body (geometry::faces_area, a section's
// caps): the box's six faces, and each face once.
void test_faces_area() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(30, 20, 10)).Shape();
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back(TopoDS::Face(it.Current()));
  }
  CHECK(faces.size() == 6);
  CHECK_NEAR_TOL(mitcad::geometry::faces_area(faces), 2200.0, 1e-9);
  faces.push_back(faces.front());
  CHECK_NEAR_TOL(mitcad::geometry::faces_area(faces), 2200.0, 1e-9);
  // A cylinder's side, curved.
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 5.0, 12.0).Shape();
  std::vector<TopoDS_Face> side;
  for (TopExp_Explorer it(cylinder, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder) {
      side.push_back(TopoDS::Face(it.Current()));
    }
  }
  CHECK(side.size() == 1);
  CHECK_NEAR_TOL(mitcad::geometry::faces_area(side), 2.0 * kPi * 5.0 * 12.0, 1e-9);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(accurate_volumes) {
  test::guarded("test_common_bodies", test::test_common_bodies);
  test::guarded("test_faces_area", test::test_faces_area);
  if (test::failures == 0) {
    std::puts("test_accurate_volumes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
