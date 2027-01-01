// SPDX-License-Identifier: MIT
// Port patch 8122: BRepMesh_ModelPreProcessor's SeamEdgeAmplifier tells the two sides of a cone's seam
// apart at the edge's own start, not at the start of the parameter curve (W-724, cloud report #2791).
//
// The reported face: the 45 degree cone of a ring, radius 9.5 to 11.5, read from a STEP file. Where the
// cone is longer than its facets are wide, points are put on the seam. Its two parameter curves are lines
// without ends, and OCCT asked for the point at the start of one to see which side it is: at -2e100. A
// file's lines lean by the last digit of a number (1e-16), so that point was 2e84 away, the sides were
// taken for each other, each got the other's points, the boundary crossed itself and the face had no
// triangles. Without the patch: every leaning seam that the wire comes to in the edge's own direction
// first.
//
// Cases: the reported cone, and a longer one with several points on its seam; the seam's curves straight
// and leaning to either side; the wire begun at each of its four edges, so that either side comes first;
// facets for which the seam is cut, and one for which it is not.

#include <array>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Line.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

struct Cone {
  double low;    // the radii
  double high;
  double height;
};

// A cone's face alone, its seam's parameter curves leaning by `lean`, its wire begun at edge `first`.
TopoDS_Face cone_face(const Cone& cone, double lean, int first) {
  const TopoDS_Shape solid =
      BRepBuilderAPI_Copy(BRepPrimAPI_MakeCone(cone.low, cone.high, cone.height).Shape()).Shape();
  TopoDS_Face face;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current()), false).GetType() == GeomAbs_Cone) {
      face = TopoDS::Face(it.Current().Oriented(TopAbs_FORWARD));
    }
  }
  CHECK(!face.IsNull());
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    edges.push_back(TopoDS::Edge(it.Current()));
  }
  CHECK(edges.size() == 4);
  const BRep_Builder builder;
  for (const TopoDS_Edge& edge : edges) {
    if (edge.Orientation() != TopAbs_FORWARD || !BRep_Tool::IsClosed(edge, face)) {
      continue;
    }
    std::array<occ::handle<Geom2d_Line>, 2> sides;
    for (int i = 0; i < 2; ++i) {
      double start = 0.0, end = 0.0;
      const TopoDS_Edge side = TopoDS::Edge(edge.Oriented(i == 0 ? TopAbs_FORWARD : TopAbs_REVERSED));
      const auto line = occ::down_cast<Geom2d_Line>(BRep_Tool::CurveOnSurface(side, face, start, end));
      CHECK(!line.IsNull());
      if (line.IsNull()) {
        return TopoDS_Face();
      }
      const gp_Dir2d along = line->Direction();
      sides[i] = new Geom2d_Line(line->Location(), gp_Dir2d(along.X() + lean, along.Y()));
    }
    builder.UpdateEdge(edge, sides[0], sides[1], face, BRep_Tool::Tolerance(edge));
  }
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (std::size_t i = 0; i < edges.size(); ++i) {
    builder.Add(wire, edges[(i + static_cast<std::size_t>(first)) % edges.size()]);
  }
  wire.Closed(true);
  TopoDS_Face made = TopoDS::Face(face.EmptyCopied());
  builder.Add(made, wire);
  return made;
}

double triangles_area(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face, location);
  double area = 0.0;
  for (int t = 1; !made.IsNull() && t <= made->NbTriangles(); ++t) {
    int a = 0, b = 0, c = 0;
    made->Triangle(t).Get(a, b, c);
    const gp_Pnt p = made->Node(a);
    area += 0.5 * gp_Vec(p, made->Node(b)).Crossed(gp_Vec(p, made->Node(c))).Magnitude();
  }
  return area;
}

void test_cone_with_a_leaning_seam_gets_its_triangles() {
  int failed = 0;
  for (const Cone& cone : {Cone{11.5, 9.5, 2.0}, Cone{60.0, 5.0, 80.0}}) {
    const double exact = test::kPi * (cone.low + cone.high) * std::hypot(cone.low - cone.high, cone.height);
    for (const double lean : {0.0, 1e-16, -1e-16}) {
      for (int first = 0; first < 4; ++first) {
        for (const auto& [deviation, angle] : {std::pair{0.1, 0.349}, std::pair{0.05, 0.349}, std::pair{0.1, 0.2}}) {
          const TopoDS_Face face = cone_face(cone, lean, first);
          if (face.IsNull()) {
            return;
          }
          CHECK(port::valid(face));
          const BRepMesh_IncrementalMesh mesh(face, deviation, false, angle, false);
          const double area = triangles_area(face);
          if (mesh.GetStatusFlags() != 0 || std::abs(area - exact) > 0.02 * exact) {
            ++failed;
            std::printf("cone %g to %g, seam leaning %g, from edge %d, %g at %g: status %d, area %.2f of %.2f\n",
                        cone.low, cone.high, lean, first, deviation, angle, mesh.GetStatusFlags(), area, exact);
          }
        }
      }
    }
  }
  CHECK(failed == 0);
}

} // namespace

MITCAD_PORT_TEST("8122", test_cone_with_a_leaning_seam_gets_its_triangles);
