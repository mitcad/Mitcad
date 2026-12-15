// SPDX-License-Identifier: MIT
// The view's meshes of a face whose boundary alone is over the face bound
// (mitcad#4726, GitHub mitcad/Mitcad#1629): a screw's thread flank of 150
// turns, a ruled B-spline face between two helices 750 mm long (radii 8 and
// 9.9 mm, pitch 5 mm). At the view's angle its helix edges took 60 points a
// turn, 18 000 on its boundary, near the face bound's 20 000 triangles by
// the boundary alone, and the bound's hold, which keeps the edges, could
// not bring it within. Meshed as the view's final tier meshes it (the
// options of app/view/ViewTessellation.hpp's viewMeshOptions: the geometry
// has no application headers), its helix edges are cut by their size as
// small circles are (io::MeshOptions::small_circle_segments, 12 to 14
// points a turn at the face's 0.5 mm deviation), within the deviation, and
// the face is triangulated. The same flank of 10 turns, whose boundary is
// well within the bound, keeps the view's angle on its edges (about 60
// points a turn), as every face of an ordinary body does.

#include <chrono>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomFill.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "bundled_test.hpp"
#include "mitcad/io/mesh.hpp"

namespace test {
namespace {

constexpr double kInner = 8.0;
constexpr double kOuter = 9.9;
constexpr double kPitch = 5.0;
constexpr int kSamples = 64; // the helices' points a turn

// The view's final tier (viewMeshOptions without its time for a face).
mitcad::io::MeshOptions view_options() {
  mitcad::io::MeshOptions options{0.01, 12.0 * kPi / 180.0, false, 20000, true, true};
  options.size_deviation = 1e-3;
  options.size_deviation_max = 0.5;
  options.interior_angle = 15.0 * kPi / 180.0;
  options.hold_face_triangles = true;
  options.small_circle_segments = 12;
  return options;
}

// A helix about z of `turns` turns from z = 0, interpolated at kSamples
// points a turn, its parameter the angle.
occ::handle<Geom_BSplineCurve> helix(double radius, int turns) {
  const int count = kSamples * turns + 1;
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, count);
  occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, count);
  for (int i = 0; i < count; ++i) {
    const double t = 2.0 * kPi * i / kSamples;
    params->SetValue(i + 1, t);
    points->SetValue(i + 1, gp_Pnt(radius * std::cos(t), radius * std::sin(t), kPitch * t / (2.0 * kPi)));
  }
  GeomAPI_Interpolate interpolate(points, params, false, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  return interpolate.IsDone() ? interpolate.Curve() : occ::handle<Geom_BSplineCurve>();
}

// The thread's flank: the ruled face between the inner and the outer helix.
TopoDS_Face flank(int turns) {
  const occ::handle<Geom_BSplineCurve> inner = helix(kInner, turns);
  const occ::handle<Geom_BSplineCurve> outer = helix(kOuter, turns);
  if (inner.IsNull() || outer.IsNull()) {
    return {};
  }
  const occ::handle<Geom_Surface> surface = GeomFill::Surface(inner, outer);
  BRepBuilderAPI_MakeFace make(surface, Precision::Confusion());
  CHECK(make.IsDone());
  return make.IsDone() ? make.Face() : TopoDS_Face();
}

struct HelixEdges {
  int edges = 0;         // the face's edges along its helices
  double fewest = 1e9;   // the fewest points a turn of one of them
  double most = 0.0;     // the most
  double sag = 0.0;      // the largest distance of a segment's middle from the edge
  int triangles = 0;
};

// The polygons the face's triangulation has for its helix edges (those that
// rise the face's height).
HelixEdges helix_edges(const TopoDS_Face& face, int turns) {
  HelixEdges found;
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
  CHECK(!triangulation.IsNull());
  if (triangulation.IsNull()) {
    return found;
  }
  found.triangles = triangulation->NbTriangles();
  const double height = kPitch * turns;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt first = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt last = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (std::abs(last.Z() - first.Z()) < 0.5 * height) {
      continue; // an end of the flank
    }
    const occ::handle<Poly_PolygonOnTriangulation>& polygon =
        BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
    CHECK(!polygon.IsNull());
    if (polygon.IsNull()) {
      continue;
    }
    ++found.edges;
    const double perTurn = static_cast<double>(polygon->NbNodes() - 1) / turns;
    found.fewest = std::min(found.fewest, perTurn);
    found.most = std::max(found.most, perTurn);
    CHECK(polygon->HasParameters());
    if (!polygon->HasParameters()) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int i = 1; i < polygon->NbNodes(); ++i) {
      const gp_Pnt a = triangulation->Node(polygon->Node(i));
      const gp_Pnt b = triangulation->Node(polygon->Node(i + 1));
      const gp_Pnt middle((a.XYZ() + b.XYZ()) * 0.5);
      const gp_Pnt on = curve.Value(0.5 * (polygon->Parameter(i) + polygon->Parameter(i + 1)));
      found.sag = std::max(found.sag, middle.Distance(on));
    }
  }
  return found;
}

using Clock = std::chrono::steady_clock;

void test_a_thread_flank_of_150_turns_is_meshed_with_its_edges_cut_by_their_size() {
  const int turns = 150;
  const TopoDS_Face face = flank(turns);
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  const mitcad::io::MeshOptions options = view_options();
  const double deviation = mitcad::io::shape_deviation(face, options);
  CHECK_NEAR_TOL(deviation, 0.5, 1e-9); // the most the view's size gives
  mitcad::io::MeshReport report;
  const Clock::time_point start = Clock::now();
  CHECK(mitcad::io::mesh_in_place(face, options, Message_ProgressRange(), &report));
  const double seconds = std::chrono::duration<double>(Clock::now() - start).count();
  CHECK(report.failed == 0);
  CHECK(mitcad::io::has_triangulation(face));
  const HelixEdges edges = helix_edges(face, turns);
  std::printf("  150 turns: %.1f s, %d triangles, helix edges %d, %.1f to %.1f points a turn, sag %.3f mm\n",
              seconds, edges.triangles, edges.edges, edges.fewest, edges.most, edges.sag);
  CHECK(edges.edges == 2);
  CHECK(edges.triangles > 0);
  // Cut by their size: 12 to 14 points a turn, not the angle's 60.
  CHECK(edges.fewest >= 11.0);
  CHECK(edges.most <= 20.0);
  // Within the deviation all the same.
  CHECK(edges.sag <= deviation);
}

void test_a_thread_flank_of_10_turns_keeps_the_views_angle_on_its_edges() {
  const int turns = 10;
  const TopoDS_Face face = flank(turns);
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  const mitcad::io::MeshOptions options = view_options();
  mitcad::io::MeshReport report;
  CHECK(mitcad::io::mesh_in_place(face, options, Message_ProgressRange(), &report));
  CHECK(report.failed == 0);
  CHECK(mitcad::io::has_triangulation(face));
  const HelixEdges edges = helix_edges(face, turns);
  std::printf("  10 turns: %d triangles, helix edges %d, %.1f to %.1f points a turn, sag %.4f mm\n",
              edges.triangles, edges.edges, edges.fewest, edges.most, edges.sag);
  CHECK(edges.edges == 2);
  // The view's 12 degrees, cut at half of it: about 60 points a turn.
  CHECK(edges.fewest >= 50.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(mesh_long_boundaries) {
  test::guarded("a thread flank of 150 turns is meshed with its edges cut by their size",
                test::test_a_thread_flank_of_150_turns_is_meshed_with_its_edges_cut_by_their_size);
  test::guarded("a thread flank of 10 turns keeps the view's angle on its edges",
                test::test_a_thread_flank_of_10_turns_keeps_the_views_angle_on_its_edges);
  if (test::failures == 0) {
    std::puts("test_mesh_long_boundaries: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
