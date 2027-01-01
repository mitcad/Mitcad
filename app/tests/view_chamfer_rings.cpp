// SPDX-License-Identifier: MIT
// The chamfers of two rings on a housing, meshed as the 3D view meshes them (W-724, cloud report #2791:
// a ring's 45 degree chamfer was a hole in the view).
//
// The housing has the report's measures: 195 x 195 x 54 mm, and twice a ring on it, a bore of radius 8.25,
// a flat ring to 9.5 and a cone to 11.5, the cone's outer circle in two arcs, one of their ends the
// seam's. The report's file is not used. A housing made here, also one written to STEP and read again, has
// always been meshed whole, so each cone gets the seam that OCCT failed on: its two parameter lines lean
// by a rounding error, one ring's to either side, and its wire begins at each of its edges in turn. OCCT
// gave each side of such a seam the other's points (port patch 8122), and neither the other base algorithm
// nor a coarser mesh (mitcad#8122) can mend a boundary that crosses itself.
//
// Checked for each beginning: no face failed, both cones covered by their triangles within 1 %, and
// meshed as asked, not by those second attempts; and the seam has points between its ends, without which
// OCCT does not come to the faulty step.

#include "view/ViewTessellation.hpp"
#include "mitcad/io/mesh.hpp"

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_ProgressRange.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"

namespace {

int failures = 0;
void check(bool condition, const char* expression, int line, int start) {
  if (!condition) {
    std::fprintf(stderr, "view_chamfer_rings.cpp:%d: %s (wires from edge %d)\n", line, expression, start);
    ++failures;
  }
}
#define CHECK(expr, start) check((expr), #expr, __LINE__, (start))

constexpr double kPi = 3.14159265358979323846;
constexpr int kConeEdges = 5; // the seam twice, the inner circle, the outer one's two arcs

// The top is two faces that meet across the rings, which cuts each ring's outer circle opposite its seam.
TopoDS_Shape housing() {
  TopoDS_Shape body = BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(-97.5, -97.5, 0.0), gp_Pnt(0.0, 97.5, 54.0)).Shape(),
                                       BRepPrimAPI_MakeBox(gp_Pnt(0.0, -97.5, 0.0), gp_Pnt(97.5, 97.5, 54.0)).Shape())
                          .Shape();
  for (const double y : {-50.0, 50.0}) {
    const gp_Ax2 foot(gp_Pnt(0.0, y, 54.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0));
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeCone(foot, 11.5, 9.5, 2.0).Shape()).Shape();
    const gp_Ax2 under(gp_Pnt(0.0, y, -1.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0));
    body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(under, 8.25, 60.0).Shape()).Shape();
  }
  return body;
}

// The line without ends that a side of the seam runs on, leaning by `lean`; null where it is no line.
occ::handle<Geom2d_Line> leaning(occ::handle<Geom2d_Curve> side, double lean) {
  const auto trimmed = occ::down_cast<Geom2d_TrimmedCurve>(side);
  if (!trimmed.IsNull()) {
    side = trimmed->BasisCurve();
  }
  const auto line = occ::down_cast<Geom2d_Line>(side);
  if (line.IsNull()) {
    return {};
  }
  const gp_Dir2d along = line->Direction();
  return new Geom2d_Line(line->Location(), gp_Dir2d(along.X() + lean, along.Y()));
}

// The cone with its seam leaning by `lean` and its wire begun at edge `start`; null where that failed.
TopoDS_Face leaning_cone(const TopoDS_Face& cone, double lean, int start) {
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer it(cone, TopAbs_EDGE); it.More(); it.Next()) {
    edges.push_back(TopoDS::Edge(it.Current()));
  }
  CHECK(edges.size() == static_cast<std::size_t>(kConeEdges), start);
  const BRep_Builder builder;
  int seams = 0;
  for (const TopoDS_Edge& edge : edges) {
    if (edge.Orientation() != TopAbs_FORWARD || !BRep_Tool::IsClosed(edge, cone)) {
      continue;
    }
    std::array<occ::handle<Geom2d_Line>, 2> sides;
    for (std::size_t i = 0; i < sides.size(); ++i) {
      double first = 0.0;
      double last = 0.0;
      const TopoDS_Edge side = TopoDS::Edge(edge.Oriented(i == 0 ? TopAbs_FORWARD : TopAbs_REVERSED));
      sides[i] = leaning(BRep_Tool::CurveOnSurface(side, cone, first, last), lean);
      if (sides[i].IsNull()) {
        return TopoDS_Face();
      }
    }
    builder.UpdateEdge(edge, sides[0], sides[1], cone, BRep_Tool::Tolerance(edge));
    ++seams;
  }
  CHECK(seams == 1, start);
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (std::size_t i = 0; i < edges.size(); ++i) {
    builder.Add(wire, edges[(i + static_cast<std::size_t>(start)) % edges.size()]);
  }
  wire.Closed(true);
  TopoDS_Face made = TopoDS::Face(cone.EmptyCopied());
  builder.Add(made, wire);
  return made;
}

double triangles_area(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face, location);
  double area = 0.0;
  for (int t = 1; !made.IsNull() && t <= made->NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    made->Triangle(t).Get(a, b, c);
    const gp_Pnt p = made->Node(a);
    area += 0.5 * gp_Vec(p, made->Node(b)).Crossed(gp_Vec(p, made->Node(c))).Magnitude();
  }
  return area;
}

bool is_cone(const TopoDS_Face& face) { return BRepAdaptor_Surface(face, false).GetType() == GeomAbs_Cone; }

// The points of the mesh on the cone's seam, its ends included.
int seam_points(const TopoDS_Face& cone) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(cone, location);
  for (TopExp_Explorer it(cone, TopAbs_EDGE); it.More() && !made.IsNull(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::IsClosed(edge, cone)) {
      const occ::handle<Poly_PolygonOnTriangulation> side = BRep_Tool::PolygonOnTriangulation(edge, made, location);
      return side.IsNull() ? 0 : side->NbNodes();
    }
  }
  return 0;
}

void check_start(const TopoDS_Shape& plain, int start) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(plain).Shape();
  const occ::handle<BRepTools_ReShape> changed = new BRepTools_ReShape();
  double lean = 1e-16;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current().Oriented(TopAbs_FORWARD));
    if (is_cone(face)) {
      const TopoDS_Face made = leaning_cone(face, lean, start);
      CHECK(!made.IsNull(), start);
      if (made.IsNull()) {
        return;
      }
      changed->Replace(face, made);
      lean = -lean;
    }
  }
  const std::vector<TopoDS_Shape> shapes{changed->Apply(copy)};
  CHECK(BRepCheck_Analyzer(shapes.front()).IsValid(), start);

  mitcad::io::MeshReport report;
  const std::size_t meshed =
      mitcad::io::mesh_all_in_place(shapes, mitcad::viewMeshOptions(), Message_ProgressRange(), &report);
  std::printf("view_chamfer_rings: from edge %d: %s\n", start, report.line().c_str());
  CHECK(meshed == shapes.size(), start);
  CHECK(report.failed == 0, start);
  CHECK(report.faces_redone == 0 && report.faces_coarser == 0, start);

  const double exact = kPi * (9.5 + 11.5) * 2.0 * std::sqrt(2.0);
  int cones = 0;
  for (TopExp_Explorer it(shapes.front(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (is_cone(face)) {
      ++cones;
      const double area = triangles_area(face);
      std::printf("view_chamfer_rings: from edge %d, ring %d: %.2f of %.2f mm2\n", start, cones, area, exact);
      CHECK(std::abs(area - exact) <= 0.01 * exact, start);
      const int on_seam = seam_points(face);
      std::printf("view_chamfer_rings: from edge %d, ring %d: %d points on the seam\n", start, cones, on_seam);
      CHECK(on_seam > 2, start); // the sides are told apart only where the seam is cut
    }
  }
  CHECK(cones == 2, start);
}

} // namespace

MITCAD_BUNDLED_TEST(view_chamfer_rings) {
  try {
    const TopoDS_Shape plain = housing();
    for (int start = 0; start < kConeEdges; ++start) {
      check_start(plain, start);
    }
  } catch (const Standard_Failure& error) {
    std::fprintf(stderr, "OCCT: %s\n", error.what());
    return 1;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s\n", error.what());
    return 1;
  }
  return failures == 0 ? 0 : 1;
}
