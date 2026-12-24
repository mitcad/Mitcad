// SPDX-License-Identifier: MIT
// Port patch 6133: offsets of a round notch across a rim whose roundings
// vanish within the offset (mitcad#6133, MitCad Cloud report #2361).
//
// The report's tray (notched_tray.hpp), hollowed 2 inside with its bottom
// open, both joins. Its roundings of 1.5 vanish within the wall, and the
// faces beside them are intersected with each other instead (port patch
// 0100). Without this patch:
//   - the notch's two edges with the top rounded: the top's offset and the
//     notch's meet along two lines, at x = +-6.708, but both edges got the
//     one found first, and the thick solid came out inside out (volume
//     -153399, valid by the check);
//   - the rim's edges rounded too: the balls' patches at the notch's corners
//     stayed, the top's section with the sides was one for both sides of the
//     notch, and the notch's offset was left out: the top's inside ran
//     through the notch (76812.3 with sharp joins, not done with arcs);
//   - the tray without the notch: the floor's rounding ended in a strip 0.002
//     wide, whose offset's end edge lies within its vertex: it became a face
//     of its own, of one edge and no area, which cannot be meshed;
//   - the notch in two faces, split along its lowest line: the side walls'
//     sections with the two halves are arcs of one curve, and the far end of
//     the one, past the corner along the other, was taken for the corner (not
//     done with sharp joins).
//
// Now each is one valid solid of the exact volume, every face with a mesh,
// the wall 2 thick under the notch and beside it.
//
// The faces are counted on the body and on its wall (mitcad#6354). The wall
// has the body's faces but the bottom, the offsets of those that do not
// vanish, and the bottom's rim. Port patch 6156 took the strip out of the
// floor's rounding: the body has a face less than without it, and the wall two,
// the strip and its offset. The strip's end edge is therefore given to
// BRepAlgo_Loop by hand (test_edge_within_its_vertex_joins_the_outline);
// bodies stored with such a strip still have it.

#include <cmath>
#include <cstdio>

#include <BRepAlgo_Loop.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Circle.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax2d.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "../notched_tray.hpp"
#include "port_test.hpp"

namespace {

bool inside(const TopoDS_Shape& solid, const gp_Pnt& point) {
  return BRepClass3d_SolidClassifier(solid, point, 1e-7).State() == TopAbs_IN;
}

// How many faces of the shape get no triangles.
int without_mesh(const TopoDS_Shape& shape) {
  BRepMesh_IncrementalMesh mesh(shape, 0.1, false, 0.5, false);
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangles = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    count += triangles.IsNull() || triangles->NbTriangles() == 0 ? 1 : 0;
  }
  return count;
}

// How many faces the body and its wall have.
struct Faces {
  int body;
  int wall;
};

void check_tray(tray::Stage stage, tray::Notch split, GeomAbs_JoinType join, Faces faces, const char* what) {
  // (A fresh body each time: the offset widens the tolerances of its input.)
  const TopoDS_Shape body = tray::body(stage, split);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  const int body_faces = port::count_of(body, TopAbs_FACE);
  CHECK(body_faces == faces.body);
  NCollection_List<TopoDS_Shape> open;
  open.Append(tray::bottom(body));
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -2.0, 1e-6, BRepOffset_Skin, false, false, join, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: %s\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape wall = maker.Shape();
  const double volume = port::volume_of(wall);
  const int unmeshed = without_mesh(wall);
  std::printf("%s: volume %.3f, %d faces (the body's %d), %d without a mesh\n", what, volume,
              port::count_of(wall, TopAbs_FACE), body_faces, unmeshed);
  CHECK(port::valid(wall));
  CHECK(port::count_of(wall, TopAbs_SOLID) == 1);
  CHECK(port::count_of(wall, TopAbs_FACE) == faces.wall);
  CHECK(std::abs(volume - tray::wall_volume(stage)) < 0.05);
  CHECK(unmeshed == 0);
  if (stage == tray::Stage::Plain) {
    return;
  }
  // The rim's middle at the front: the wall round the notch from its bottom
  // (z = 45) down to z = 43, and from its side out to x = 6.7 under the top.
  const double y = -46.35;
  CHECK(!inside(wall, gp_Pnt(0, y, 45.1)));
  CHECK(inside(wall, gp_Pnt(0, y, 44.9)));
  CHECK(inside(wall, gp_Pnt(0, y, 43.1)));
  CHECK(!inside(wall, gp_Pnt(0, y, 42.9)));
  for (const double x : {-1.0, 1.0}) {
    CHECK(inside(wall, gp_Pnt(6.6 * x, y, 47.9)));
    CHECK(!inside(wall, gp_Pnt(6.9 * x, y, 47.9)));
    CHECK(inside(wall, gp_Pnt(6.9 * x, y, 48.1)));
  }
}

void test_wall_round_a_notch_in_a_rounded_rim() {
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    const bool arc = join == GeomAbs_Arc;
    check_tray(tray::Stage::Plain, tray::Notch::Whole, join, {27, 53},
               arc ? "without the notch, arcs" : "without the notch, sharp");
    check_tray(tray::Stage::Half, tray::Notch::Whole, join, {30, 57},
               arc ? "the notch's edges rounded, arcs" : "the notch's edges rounded, sharp");
    check_tray(tray::Stage::Notched, tray::Notch::Whole, join, {54, 81},
               arc ? "the rim rounded, arcs" : "the rim rounded, sharp");
  }
}

void test_wall_round_a_notch_split_along_its_lowest_line() {
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    const bool arc = join == GeomAbs_Arc;
    check_tray(tray::Stage::Half, tray::Notch::Split, join, {31, 59},
               arc ? "split, the notch's edges rounded, arcs" : "split, the notch's edges rounded, sharp");
    check_tray(tray::Stage::Notched, tray::Notch::Split, join, {57, 85},
               arc ? "split, the rim rounded, arcs" : "split, the rim rounded, sharp");
  }
}

// A vertex of the plane z = 0.
TopoDS_Vertex vertex_at(const gp_Pnt2d& at, double tolerance = 1e-7) {
  TopoDS_Vertex vertex;
  BRep_Builder().MakeVertex(vertex, gp_Pnt(at.X(), at.Y(), 0), tolerance);
  return vertex;
}

// An edge of the plane from one vertex to the other, the same one too.
TopoDS_Edge edge_on(const occ::handle<Geom_Surface>& plane, const occ::handle<Geom_Curve>& curve,
                    const occ::handle<Geom2d_Curve>& on_plane, double last, const TopoDS_Vertex& from,
                    const TopoDS_Vertex& to) {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge, curve, 1e-7);
  builder.UpdateEdge(edge, on_plane, plane, TopLoc_Location(), 1e-7);
  builder.Add(edge, from.Oriented(TopAbs_FORWARD));
  builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  builder.Range(edge, 0.0, last);
  return edge;
}

TopoDS_Edge line_on(const occ::handle<Geom_Surface>& plane, const gp_Pnt2d& a, const gp_Pnt2d& b,
                    const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
  const gp_Vec2d along(a, b);
  const occ::handle<Geom_Curve> line = new Geom_Line(gp_Pnt(a.X(), a.Y(), 0), gp_Dir(along.X(), along.Y(), 0));
  const occ::handle<Geom2d_Curve> on_plane = new Geom2d_Line(a, gp_Dir2d(along));
  return edge_on(plane, line, on_plane, along.Magnitude(), from, to);
}

// The outline of a rectangle 60 x 30 whose corner's vertex (tolerance 0.003)
// covers an edge 0.002 long between the left edge and the bottom one, as the
// offset of the strip's end has it. At the corner the bottom edge and the
// short one start within the vertex and run the same way, and the loop takes
// the one given first, the bottom edge: the short one was left as a wire of
// its own. It belongs to the outline. A round window's one edge, closed too,
// stays a wire of its own.
void test_edge_within_its_vertex_joins_the_outline() {
  const occ::handle<Geom_Surface> plane = new Geom_Plane(gp_Ax3());
  const gp_Pnt2d a(0, 0);
  const gp_Pnt2d a_end(0.002, 0);
  const gp_Pnt2d b(60, 0);
  const gp_Pnt2d c(60, 30);
  const gp_Pnt2d d(0, 30);
  for (const bool window : {false, true}) {
    const TopoDS_Vertex corner = vertex_at(a, 0.003);
    const TopoDS_Vertex vb = vertex_at(b);
    const TopoDS_Vertex vc = vertex_at(c);
    const TopoDS_Vertex vd = vertex_at(d);
    const TopoDS_Edge within = line_on(plane, a, a_end, corner, corner);
    TopoDS_Face face;
    BRep_Builder().MakeFace(face, plane, 1e-7);
    BRepAlgo_Loop loop;
    loop.Init(face);
    loop.AddConstEdge(line_on(plane, b, c, vb, vc));
    loop.AddConstEdge(line_on(plane, c, d, vc, vd));
    loop.AddConstEdge(line_on(plane, d, a, vd, corner));
    loop.AddConstEdge(line_on(plane, a_end, b, corner, vb));
    loop.AddConstEdge(within);
    if (window) {
      const TopoDS_Vertex start = vertex_at(gp_Pnt2d(35, 15));
      const occ::handle<Geom_Curve> circle = new Geom_Circle(gp_Ax2(gp_Pnt(30, 15, 0), gp::DZ(), gp::DX()), 5.0);
      const occ::handle<Geom2d_Curve> on_plane =
          new Geom2d_Circle(gp_Ax2d(gp_Pnt2d(30, 15), gp_Dir2d(1, 0)), 5.0);
      loop.AddConstEdge(edge_on(plane, circle, on_plane, 2.0 * std::acos(-1.0), start, start));
    }
    loop.Perform();
    int outlines = 0;
    for (NCollection_List<TopoDS_Shape>::Iterator it(loop.NewWires()); it.More(); it.Next()) {
      const int edges = port::count_of(it.Value(), TopAbs_EDGE);
      std::printf("an edge within its vertex%s: a wire of %d edges\n", window ? ", with a window" : "", edges);
      bool has_it = false;
      for (TopExp_Explorer e(it.Value(), TopAbs_EDGE); e.More(); e.Next()) {
        has_it = has_it || e.Current().IsSame(within);
      }
      CHECK(edges == (has_it ? 5 : 1));
      outlines += has_it ? 1 : 0;
    }
    CHECK(outlines == 1);
    CHECK(loop.NewWires().Extent() == (window ? 2 : 1));
  }
}

} // namespace

MITCAD_PORT_TEST("6133", test_edge_within_its_vertex_joins_the_outline);
MITCAD_PORT_TEST("6133", test_wall_round_a_notch_in_a_rounded_rim);
MITCAD_PORT_TEST("6133", test_wall_round_a_notch_split_along_its_lowest_line);
