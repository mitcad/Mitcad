// SPDX-License-Identifier: MIT
// Port patch 7446 (mitcad#7446): the two sections a face makes with the faces
// on the two sides of an edge stay two edges where the edge passes by the
// face within its vertices' reach.
//
// A wedge on a band 1e-4 mm thick, their end faces in one plane. The wedge's
// edge starts `depth` below the band's top, within its vertex's tolerance, and
// its side rises at 1 / run, so it crosses the band's edge depth * run on. For
// 1/5 to 1/20 that is too near the vertex to be a vertex of its own, and the
// vertex is widened to it. Both sections of the band's top then run between
// the same two vertices, as does the wedge's edge just below them, and they
// were taken for one edge: the wedge with the band cut from it was an open
// solid, and the two joined were two solids sharing that edge.
//
// The same turned round an axis: a ring whose sharp rim dips into a plate.
// The three edges are circles there, each closed on one vertex.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBand            = 1.0e-4; // mm, the band's thickness
constexpr double kVertexTolerance = 6.4e-6; // mm, more than the edge lies below the face

// The body whose edge starts at (y, z) = (0, -depth), its side rising at
// 1 / run to y = 1: over x from -5 to 5, or turned round the axis y = -3.
TopoDS_Shape wedge(double depth, double run, double edge_tolerance, bool turned) {
  const double               x = turned ? 0.0 : 5.0;
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(x, 0.0, -depth));
  outline.Add(gp_Pnt(x, 1.0, 1.0 / run - depth));
  outline.Add(gp_Pnt(x, 1.0, 1.0));
  outline.Add(gp_Pnt(x, -1.0, 1.0));
  outline.Add(gp_Pnt(x, -1.0, 0.5));
  outline.Close();
  const TopoDS_Face  face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape body =
      turned ? BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0.0, -3.0, 0.0), gp::DZ())).Shape()
             : BRepPrimAPI_MakePrism(face, gp_Vec(-10.0, 0.0, 0.0)).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(body, edge_tolerance, TopAbs_EDGE);
  ShapeFix_ShapeTolerance().SetTolerance(body, kVertexTolerance, TopAbs_VERTEX);
  return body;
}

// `off`: how far the volume may be from the two bodies'. What dips into the
// other body is under 1e-8 mm3; the rest is how finely the faces integrate.
void check_solids(const char* what, BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                  const TopoDS_Shape& tool, int expected, double volume, double off) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone());
  if (!operation.IsDone()) {
    return;
  }
  const TopoDS_Shape result = operation.Shape();
  const int          solids = port::count_of(result, TopAbs_SOLID);
  const double       held   = port::volume_of(result);
  std::printf("  %s: %d solids, volume %.7f of %.7f, tolerance %.2e\n", what, solids, held, volume,
              port::max_tolerance(result));
  CHECK(port::valid(result));
  CHECK(solids == expected);
  CHECK(std::abs(held - volume) <= off);
}

void check_joined_and_cut(const TopoDS_Shape& body, const TopoDS_Shape& base, int joined, double off) {
  const double    both = port::volume_of(body) + port::volume_of(base);
  BRepAlgoAPI_Cut cut;
  check_solids("cut", cut, body, base, 1, port::volume_of(body), off);
  BRepAlgoAPI_Fuse onto_base, onto_body;
  check_solids("base first", onto_base, base, body, joined, both, off);
  check_solids("body first", onto_body, body, base, joined, both, off);
}

void test_wedge_and_band_make_one_solid() {
  const TopoDS_Shape band = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -4.0, -kBand), 10.0, 8.0, kBand).Shape();
  struct Case {
    double depth, run, edge_tolerance;
  };
  // The reported slopes, and the deeper wedge with wider edges
  for (const Case& c : {Case{1.0e-6, 5.0, 1.0e-7}, Case{1.0e-6, 8.0, 1.0e-7}, Case{1.0e-6, 12.0, 1.0e-7},
                        Case{1.0e-6, 20.0, 1.0e-7}, Case{4.0e-6, 5.0, 2.9e-6}}) {
    std::printf("wedge at 1/%.0f, %.0e deep\n", c.run, c.depth);
    check_joined_and_cut(wedge(c.depth, c.run, c.edge_tolerance, false), band, 1, 1.0e-6);
  }
  // The edge on the band's top itself has no section beside it: the two touch
  // along it and stay two solids.
  std::printf("wedge at 1/12, on the band\n");
  check_joined_and_cut(wedge(0.0, 12.0, 1.0e-7, false), band, 2, 1.0e-6);
}

void test_ring_and_plate_make_one_solid() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-6.0, -9.0, -1.0), 12.0, 12.0, 1.0).Shape();
  std::printf("ring at 1/5, 4e-06 deep\n");
  check_joined_and_cut(wedge(4.0e-6, 5.0, 2.9e-6, true), plate, 1, 1.0e-2);
}

} // namespace

MITCAD_PORT_TEST("7446", test_wedge_and_band_make_one_solid);
MITCAD_PORT_TEST("7446", test_ring_and_plate_make_one_solid);
