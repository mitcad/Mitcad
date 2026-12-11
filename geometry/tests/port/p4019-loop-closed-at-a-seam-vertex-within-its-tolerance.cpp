// SPDX-License-Identifier: MIT
// Port patch 4019: the boolean's wire splitter (BOPAlgo_WireSplitter, Path)
// closes a loop at a vertex on a face's seam where the loop's two points
// of the vertex lie within the vertex's tolerance on the face at that
// point, not within the surface's resolution taken for the whole surface.
// The face, built from scratch on a surface of revolution of a Bezier
// profile (from radius 17.5 at the bottom to 2.4 at the top): its outer
// wire runs along the bottom, up the seam, back along the top in two
// edges, and down the seam. The top edges meet each other at the seam's
// top vertex 2e-5 of the angle past the seam (5e-5 mm at radius 2.4,
// within the vertex's tolerance of 1e-4 mm), as a fillet round a hole's
// rim at a turned part's tip leaves its contact on the revolved face in a
// reported design. The boolean's face builder, given the face's edges
// alone or with a closed section loop inside the face (a radial hole
// cutting it), in every order, builds faces closed in the face's
// parameters and valid, holding the face's area. Before, a surface of
// revolution's resolution took every point as 100 of the tolerance's units
// from the axis (Precision::Parametric): the loop's two points at the
// vertex counted as different visits, the loop did not close, and the
// face builder left the face's edges unused (a cut of a radial hole into
// the filleted part gave nothing).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BOPAlgo_BuilderFace.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepLib_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Circle.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax22d.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTwoPi = 2.0 * test::kPi;
// How far past the seam the top edges meet (in the angle u).
constexpr double kPast = 2.0e-5;
// The seam's top vertex's tolerance.
constexpr double kVertexTolerance = 1.0e-4;

struct Edges {
  occ::handle<Geom_Surface> surface;
  TopoDS_Face face;
  std::vector<TopoDS_Shape> edges;
  double area = 0.0;
};

// An edge on the surface from a (at `from`) to b (at `to`), straight in the
// face's parameters.
TopoDS_Edge edge_on(const occ::handle<Geom_Surface>& surface, const TopoDS_Vertex& a, const gp_Pnt2d& from,
                    const TopoDS_Vertex& b, const gp_Pnt2d& to) {
  const gp_Vec2d along(from, to);
  const occ::handle<Geom2d_Curve> line(new Geom2d_Line(from, gp_Dir2d(along)));
  BRepLib_MakeEdge maker(line, surface, a, b, 0.0, along.Magnitude());
  CHECK(maker.IsDone());
  return maker.IsDone() ? maker.Edge() : TopoDS_Edge();
}

double face_area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props, 1e-9);
  return props.Mass();
}

// The face (counterclockwise in (u, v): the bottom from u = 0 to 2 pi, the
// seam up at u = 2 pi, the top from u = 2 pi - kPast to 3 pi / 2 and on to
// -kPast, the seam down at u = 0) and its edges; with a closed section
// loop round (4, 0.4) when `cut`, in both orientations.
Edges seam_face(bool cut) {
  Edges out;
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(17.5, 0.0, 0.0);
  poles(2) = gp_Pnt(16.0, 0.0, 30.0);
  poles(3) = gp_Pnt(8.0, 0.0, 55.0);
  poles(4) = gp_Pnt(2.4, 0.0, 60.0);
  const occ::handle<Geom_BezierCurve> profile = new Geom_BezierCurve(poles);
  out.surface = new Geom_SurfaceOfRevolution(profile, gp_Ax1(gp::Origin(), gp::DZ()));

  BRep_Builder builder;
  TopoDS_Vertex bottom;
  builder.MakeVertex(bottom, out.surface->Value(0.0, 0.0), 1e-7);
  TopoDS_Vertex top;
  builder.MakeVertex(top, out.surface->Value(0.0, 1.0), kVertexTolerance);
  TopoDS_Vertex side;
  builder.MakeVertex(side, out.surface->Value(1.5 * test::kPi, 1.0), 1e-7);

  // The bottom: one closed edge.
  const TopoDS_Edge base = edge_on(out.surface, bottom, gp_Pnt2d(0.0, 0.0), bottom, gp_Pnt2d(kTwoPi, 0.0));
  // The seam: its curve at u = 2 pi for the edge going up, at u = 0 for it
  // going down. The pair of curves takes its range from the edge's 3D curve,
  // which the edge does not have yet: without the range set again the
  // curves keep the unbounded lines' range, and building the seam's 3D curve
  // over it crashes.
  TopoDS_Edge seam = edge_on(out.surface, bottom, gp_Pnt2d(kTwoPi, 0.0), top, gp_Pnt2d(kTwoPi, 1.0));
  builder.UpdateEdge(seam, new Geom2d_Line(gp_Pnt2d(kTwoPi, 0.0), gp_Dir2d(0.0, 1.0)),
                     new Geom2d_Line(gp_Pnt2d(0.0, 0.0), gp_Dir2d(0.0, 1.0)), out.surface, TopLoc_Location(),
                     1e-7);
  builder.Range(seam, 0.0, 1.0);
  const TopoDS_Edge top_right =
      edge_on(out.surface, top, gp_Pnt2d(kTwoPi - kPast, 1.0), side, gp_Pnt2d(1.5 * test::kPi, 1.0));
  const TopoDS_Edge top_left = edge_on(out.surface, side, gp_Pnt2d(1.5 * test::kPi, 1.0), top, gp_Pnt2d(-kPast, 1.0));

  TopoDS_Wire wire;
  builder.MakeWire(wire);
  builder.Add(wire, base);
  builder.Add(wire, seam.Oriented(TopAbs_FORWARD));
  builder.Add(wire, top_right);
  builder.Add(wire, top_left);
  builder.Add(wire, seam.Oriented(TopAbs_REVERSED));
  wire.Closed(true);
  builder.MakeFace(out.face, out.surface, 1e-7);
  builder.Add(out.face, wire);
  BRepLib::BuildCurves3d(out.face);
  BRepLib::UpdateTolerances(out.face);
  builder.UpdateVertex(top, kVertexTolerance);

  out.edges.push_back(base);
  out.edges.push_back(seam.Oriented(TopAbs_FORWARD));
  out.edges.push_back(top_right);
  out.edges.push_back(top_left);
  out.edges.push_back(seam.Oriented(TopAbs_REVERSED));
  if (cut) {
    TopoDS_Vertex start;
    builder.MakeVertex(start, out.surface->Value(4.1, 0.4), 1e-7);
    const occ::handle<Geom2d_Curve> circle = new Geom2d_Circle(gp_Ax22d(gp_Pnt2d(4.0, 0.4), gp_Dir2d(1.0, 0.0)), 0.1);
    BRepLib_MakeEdge maker(circle, out.surface, start, start, 0.0, kTwoPi);
    CHECK(maker.IsDone());
    if (maker.IsDone()) {
      const TopoDS_Edge loop = maker.Edge();
      BRepLib::BuildCurves3d(loop);
      out.edges.push_back(loop.Oriented(TopAbs_FORWARD));
      out.edges.push_back(loop.Oriented(TopAbs_REVERSED));
    }
  }
  out.area = face_area(out.face);
  return out;
}

// The face builder on the edges in every order (each edge first once):
// `faces` faces, each valid, holding the face's area, nothing left over.
void check_every_order(const Edges& given, int faces) {
  const std::size_t n = given.edges.size();
  int wrong = 0;
  for (std::size_t first = 0; first < n; ++first) {
    NCollection_List<TopoDS_Shape> edges;
    for (std::size_t k = 0; k < n; ++k) {
      edges.Append(given.edges[(first + k) % n]);
    }
    BOPAlgo_BuilderFace builder;
    builder.SetFace(given.face);
    builder.SetShapes(edges);
    const occ::handle<IntTools_Context> context = new IntTools_Context;
    builder.SetContext(context);
    builder.Perform();
    double area = 0.0;
    int invalid = 0;
    for (NCollection_List<TopoDS_Shape>::Iterator it(builder.Areas()); it.More(); it.Next()) {
      area += face_area(it.Value());
      invalid += port::valid(it.Value()) ? 0 : 1;
    }
    const bool right = !builder.HasErrors() && !builder.HasWarnings() && builder.Areas().Extent() == faces &&
                       invalid == 0 && std::abs(area - given.area) <= 1e-6 * given.area;
    if (!right) {
      std::fprintf(stderr, "  order from edge %zu: %d faces (%d invalid), area %.9f of %.9f%s%s\n", first,
                   builder.Areas().Extent(), invalid, area, given.area, builder.HasErrors() ? ", errors" : "",
                   builder.HasWarnings() ? ", warnings" : "");
      ++wrong;
    }
  }
  CHECK(wrong == 0);
}

// The face's own edges (a boolean that rebuilds the face): one face.
void test_face_whose_top_meets_the_seam_within_tolerance_rebuilt() {
  const Edges given = seam_face(false);
  CHECK(port::valid(given.face));
  CHECK(given.area > 0.0);
  check_every_order(given, 1);
}

// A closed section loop inside the face (a radial hole cutting it): the face
// with the hole and the piece inside the loop.
void test_face_whose_top_meets_the_seam_within_tolerance_cut() {
  const Edges given = seam_face(true);
  check_every_order(given, 2);
}

} // namespace

MITCAD_PORT_TEST("4019", test_face_whose_top_meets_the_seam_within_tolerance_rebuilt);
MITCAD_PORT_TEST("4019", test_face_whose_top_meets_the_seam_within_tolerance_cut);
