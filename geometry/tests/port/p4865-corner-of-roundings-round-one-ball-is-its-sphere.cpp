// SPDX-License-Identifier: MIT
// Port patch 4865: the corner of roundings at a vertex of more than three
// edges whose sections there all lie on one ball is that ball's sphere
// (mitcad#4865). A vertex of more than three edges was closed by a plate
// held G1 to the roundings' sections and approximated as a B-spline, where
// the exact corner (and the one the `.f3d` designs store) is the sphere of
// the ball that touches every face round the vertex.
//
// A box (30 x 40 x 10) whose two bottom edges at the corner x = 30, y = 0
// are chamfered alike (1 x 1, the chamfers meeting in a mitre): the vertex
// (30, 0, 1) has four edges, the sides' edge, each side's edge with its
// chamfer and the mitre. All four rounded with 0.5: one ball touches both
// sides and both chamfers, its centre at (29.5, 0.5, 1 + 0.5 (sqrt 2 - 1)),
// and each rounding ends at its section through that centre. The corner is
// one face on the sphere of 0.5 about that centre, and no face of the
// result is a B-spline. With the mitre left sharp no ball touches the
// faces' every border there, and the corner stays a plate, built as before.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kR = 0.5; // the roundings' radius

// The box with its bottom edges along y = 0 and x = 30 chamfered 1 x 1.
TopoDS_Shape chamfered_corner() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 30.0, 40.0, 10.0).Shape();
  // (Triangles in the planes x = -1 and y = -1, pushed through the box.)
  BRepBuilderAPI_MakePolygon along_x(gp_Pnt(-1.0, 0.0, 0.0), gp_Pnt(-1.0, 1.0, 0.0), gp_Pnt(-1.0, 0.0, 1.0), true);
  BRepBuilderAPI_MakePolygon along_y(gp_Pnt(30.0, -1.0, 0.0), gp_Pnt(29.0, -1.0, 0.0), gp_Pnt(30.0, -1.0, 1.0), true);
  const TopoDS_Shape cut_x =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(along_x.Wire()).Face(), gp_Vec(32.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape cut_y =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(along_y.Wire()).Face(), gp_Vec(0.0, 42.0, 0.0)).Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(box, cut_x).Shape(), cut_y).Shape();
}

// The edge whose middle point lies within 1e-6 of p.
TopoDS_Edge edge_at(const TopoDS_Shape& body, const gp_Pnt& p) {
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [&p](const gp_Pnt& q) { return q.Distance(p) < 1e-6; });
  CHECK(edges.size() == 1);
  return edges.empty() ? TopoDS_Edge() : edges.front();
}

occ::handle<Geom_Surface> basis_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return surface;
}

// The result's spheres of radius kR about the ball's centre (their area in
// `area`) and its B-spline faces.
void corner_faces(const TopoDS_Shape& shape, int& spheres, int& bsplines, double& area) {
  const gp_Pnt centre(29.5, 0.5, 1.0 + kR * (std::sqrt(2.0) - 1.0));
  spheres  = 0;
  bsplines = 0;
  area     = 0.0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face               face    = TopoDS::Face(f.Current());
    const occ::handle<Geom_Surface> surface = basis_of(face);
    if (surface->DynamicType() == STANDARD_TYPE(Geom_BSplineSurface)) {
      ++bsplines;
    }
    const occ::handle<Geom_SphericalSurface> sphere = occ::down_cast<Geom_SphericalSurface>(surface);
    if (!sphere.IsNull() && std::abs(sphere->Radius() - kR) < 1e-9 &&
        sphere->Location().Distance(centre) < 1e-7) {
      ++spheres;
      area += port::area_of(face);
    }
  }
}

void test_four_roundings_round_one_ball() {
  const TopoDS_Shape body = chamfered_corner();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 8);
  const TopoDS_Edge sides   = edge_at(body, gp_Pnt(30.0, 0.0, 5.5));
  const TopoDS_Edge front   = edge_at(body, gp_Pnt(15.0, 0.0, 1.0));
  const TopoDS_Edge flank   = edge_at(body, gp_Pnt(30.0, 20.0, 1.0));
  const TopoDS_Edge mitre   = edge_at(body, gp_Pnt(29.5, 0.5, 0.5));
  const TopoDS_Shape all4 = port::rounded(body, {sides, front, flank, mitre}, kR);
  CHECK(!all4.IsNull());
  if (all4.IsNull()) {
    return;
  }
  int    spheres = 0, bsplines = 0;
  double area = 0.0;
  corner_faces(all4, spheres, bsplines, area);
  std::printf("four edges rounded 0.5: valid %d, %d faces, %d spheres (%.4f mm2), %d B-splines, volume %.4f\n",
              port::valid(all4) ? 1 : 0, port::count_of(all4, TopAbs_FACE), spheres, area, bsplines,
              port::volume_of(all4));
  CHECK(port::valid(all4));
  CHECK(port::count_of(all4, TopAbs_FACE) == 13);
  CHECK(spheres == 1);
  CHECK(bsplines == 0);
  // (The plate came out 0.3089 mm2, the sphere's piece 0.3077.)
  CHECK(std::abs(area - 0.3077) < 1e-3);
  CHECK(port::max_tolerance(all4) < 1e-4);

  // The mitre left sharp: no ball's corner, the plate as before.
  const TopoDS_Shape three = port::rounded(body, {sides, front, flank}, kR);
  CHECK(!three.IsNull());
  if (three.IsNull()) {
    return;
  }
  corner_faces(three, spheres, bsplines, area);
  std::printf("mitre left sharp: valid %d, %d faces, %d spheres, %d B-splines\n", port::valid(three) ? 1 : 0,
              port::count_of(three, TopAbs_FACE), spheres, bsplines);
  CHECK(port::valid(three));
  CHECK(spheres == 0);
  CHECK(bsplines == 1);
}

} // namespace

MITCAD_PORT_TEST("4865", test_four_roundings_round_one_ball);
