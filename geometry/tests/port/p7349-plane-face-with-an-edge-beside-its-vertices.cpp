// SPDX-License-Identifier: MIT
// Port patch 7349 (mitcad#7349): the check of a shape intersects the edges of
// a plane face between the ends of their curves, not between their vertices.
//
// A wedge on a band 1e-4 mm thick, their end faces in one plane. The wedge's
// edge starts `depth` below the band's top edge, within its vertex's
// tolerance, and rises across it at 1 / run. Up to the crossing the two are
// one edge within their tolerance, the first argument's. With the band first
// that is a piece of the band's edge, beside its first vertex, and both its
// vertices lie on the line of the wedge's edge beyond the crossing. The check
// took the vertices for the piece's ends and so the piece and that edge for
// lines on each other: "a self-intersecting wire", where the solid is right.
//
// The same in a plate's outline made by itself, at another size. An outline
// that does cross itself is still a fault.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBand            = 1.0e-4;  // mm, the band's thickness
constexpr double kEdgeTolerance   = 1.0e-7;  // mm
constexpr double kVertexTolerance = 6.4e-6;  // mm, more than the wedge's vertex lies below the band's top

// The wedge over x from -5 to 5: from (y, z) = (0, -depth) it rises to y = 1.
TopoDS_Shape wedge(double depth, double run) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(5.0, 0.0, -depth));
  outline.Add(gp_Pnt(5.0, 1.0, 1.0 / run - depth));
  outline.Add(gp_Pnt(5.0, 1.0, 1.0));
  outline.Add(gp_Pnt(5.0, -1.0, 1.0));
  outline.Add(gp_Pnt(5.0, -1.0, 0.5));
  outline.Close();
  const TopoDS_Face  end  = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(end, gp_Vec(-10.0, 0.0, 0.0)).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(body, kEdgeTolerance, TopAbs_EDGE);
  ShapeFix_ShapeTolerance().SetTolerance(body, kVertexTolerance, TopAbs_VERTEX);
  return body;
}

void test_wedge_and_band_join_to_one_valid_solid_in_both_orders() {
  const TopoDS_Shape band = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -4.0, -kBand), 10.0, 8.0, kBand).Shape();
  struct Case {
    double depth, run;
  };
  // The reported slope at both depths and a steeper one, not valid with the
  // band first before; and 1/200, valid before.
  for (const Case& c : {Case{1.0e-6, 100.0}, Case{4.0e-6, 100.0}, Case{4.0e-6, 40.0}, Case{4.0e-6, 200.0}}) {
    const TopoDS_Shape body = wedge(c.depth, c.run);
    // What dips into the band is under 1e-7 mm3
    const double both = port::volume_of(body) + port::volume_of(band);
    for (const bool reversed : {false, true}) {
      NCollection_List<TopoDS_Shape> objects, tools;
      objects.Append(reversed ? body : band);
      tools.Append(reversed ? band : body);
      BRepAlgoAPI_Fuse fuse;
      fuse.SetArguments(objects);
      fuse.SetTools(tools);
      fuse.SetNonDestructive(true);
      fuse.Build();
      CHECK(fuse.IsDone());
      if (!fuse.IsDone()) {
        continue;
      }
      const TopoDS_Shape joined = fuse.Shape();
      const int          solids = port::count_of(joined, TopAbs_SOLID);
      const double       held   = port::volume_of(joined);
      std::printf("wedge at 1/%.0f, %.0e deep, %s first: %d solids, volume %.7f of %.7f, tolerance %.2e\n",
                  c.run, c.depth, reversed ? "wedge" : "band", solids, held, both,
                  port::max_tolerance(joined));
      CHECK(port::valid(joined));
      CHECK(solids == 1);
      CHECK(std::abs(held - both) <= 1.0e-6);
    }
  }
}

// A face in the plane z = 0 whose outline is the edges.
TopoDS_Face plate(const std::vector<TopoDS_Edge>& edges) {
  const BRep_Builder builder;
  TopoDS_Wire        outline;
  builder.MakeWire(outline);
  for (const TopoDS_Edge& edge : edges) {
    builder.Add(outline, edge);
  }
  outline.Closed(true);
  const occ::handle<Geom_Surface> plane = new Geom_Plane(gp_Pnt(0.0, 0.0, 0.0), gp::DZ());
  TopoDS_Face                     face;
  builder.MakeFace(face, plane, kEdgeTolerance);
  builder.Add(face, outline);
  return face;
}

TopoDS_Vertex vertex(double x, double y, double tolerance) {
  TopoDS_Vertex made;
  BRep_Builder().MakeVertex(made, gp_Pnt(x, y, 0.0), tolerance);
  return made;
}

TopoDS_Edge side(const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
  return BRepBuilderAPI_MakeEdge(from, to).Edge();
}

void test_plate_with_an_edge_beside_its_vertices() {
  // An edge on y = 0, measured from x = -20, from a vertex 2e-5 below it to
  // one on it at x = 4e-4; the next one goes on along the line through both.
  const TopoDS_Vertex           below = vertex(0.0, -2.0e-5, 1.0e-4);
  const TopoDS_Vertex           on    = vertex(4.0e-4, 0.0, 1.0e-4);
  const occ::handle<Geom_Curve> line  = new Geom_Line(gp_Pnt(-20.0, 0.0, 0.0), gp::DX());
  const BRep_Builder            builder;
  TopoDS_Edge                   beside;
  builder.MakeEdge(beside, line, kEdgeTolerance);
  builder.Add(beside, below.Oriented(TopAbs_FORWARD));
  builder.Add(beside, on.Oriented(TopAbs_REVERSED));
  builder.Range(beside, 20.0, 20.0004);

  const TopoDS_Vertex end = vertex(10.0, 0.05 * 10.0 - 2.0e-5, kEdgeTolerance);
  const TopoDS_Vertex a   = vertex(10.0, 10.0, kEdgeTolerance);
  const TopoDS_Vertex b   = vertex(-1.0, 10.0, kEdgeTolerance);
  const TopoDS_Vertex c   = vertex(-1.0, 5.0, kEdgeTolerance);
  // The next edge listed first, as the boolean lists the wedge's.
  CHECK(port::valid(plate({side(on, end), beside, side(end, a), side(a, b), side(b, c), side(c, below)})));

  const TopoDS_Vertex p = vertex(0.0, 0.0, kEdgeTolerance);
  const TopoDS_Vertex q = vertex(2.0, 2.0, kEdgeTolerance);
  const TopoDS_Vertex r = vertex(2.0, 0.0, kEdgeTolerance);
  const TopoDS_Vertex t = vertex(0.0, 2.0, kEdgeTolerance);
  CHECK(!port::valid(plate({side(p, q), side(q, r), side(r, t), side(t, p)})));
}

} // namespace

MITCAD_PORT_TEST("7349", test_wedge_and_band_join_to_one_valid_solid_in_both_orders);
MITCAD_PORT_TEST("7349", test_plate_with_an_edge_beside_its_vertices);
