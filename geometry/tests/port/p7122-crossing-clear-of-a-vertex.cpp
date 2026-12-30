// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its boolean part: an edge that leaves its
// vertex along a face, within the tolerance, and passes through the face
// clear of that vertex is split there.
//
// In the reported body a pipe grazes a band 0.0001 mm thick at its end, on
// the band's edge. A seam along the pipe starts 3e-6 mm below the band's
// top, within its vertex's tolerance, and rises through the top 0.0023 mm
// on. The edge/face step widened the vertex to reach that crossing. With
// vertices that wide the straight edge on the band's end and the curved
// section of the pipe with the top, 0.012 mm apart between the same two
// vertices, were taken for one edge: the join came out with an edge of that
// tolerance on four faces, and no later join of two such bodies held.
//
// Here a bar on a band 0.0001 mm thick. Its underside is bent to a radius
// of 39 mm along x, the lowest line 0.05 mm past the bar's end x = 5: a
// round rib of radius 1 that dips 1.5e-5 mm into the band's top at the end,
// and beside it a flat strip 0.1 mm wide, `depth` below the top there. The
// edge between them rises through the top at a slope of 1/780, 780 * depth
// from its end.
//
// Around the limit, twice the widest vertex's tolerance on either side
// (2.6e-5 mm here): at a depth of 2e-8 mm the crossing lies 1.6e-5 mm from
// the vertex, and the vertex takes it as before; at 3e-7 mm it is 2.3e-4 mm
// away and is a vertex of its own (the edge is up to 3e-7 mm off the top
// before it; within 2.5e-7 mm it would lie on it). At 1e-5 mm the vertex is
// off the band's top: an ordinary crossing, as before.
//
// Around the other limit (mitcad#8046): at 2.1e-7 mm the edge is hardly
// farther off the top than shapes are exact at all, and the vertex takes the
// crossing, 1.6e-4 mm away; at 2.6e-7 mm the edge is split. A ring's tiles on
// a block have such an edge 2.09e-7 mm off: split, it left an edge on four
// faces, and a saved design (cli.twice_wrapped_ring_reported) did not open.
//
// Beside the case: a straight tube across a bent one, 3e-7 mm above touching
// it, within the tolerances. The tubes' seams meet in a vertex in the middle
// of both, and the bent one's seam passes through the straight tube on either
// side of it. Split there too, the tubes had no common part.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBend            = 39.0;    // mm, the underside's radius along x
constexpr double kLowest          = 5.05;    // mm, x of its lowest line; the bar ends at 5
constexpr double kBand            = 1.0e-4;  // mm, the band's thickness
constexpr double kEdgeTolerance   = 2.9e-6;  // mm, the reported seam's
constexpr double kVertexTolerance = 6.4e-6;  // mm, and its vertices'

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// The bar over x from -5 to 5, its strip `depth` below z = 0 at x = 5.
TopoDS_Shape bar(double depth) {
  // How much lower the underside is at its lowest line than at x = 5
  const double ahead = kLowest - 5.0;
  const double rise  = kBend - std::sqrt(kBend * kBend - ahead * ahead);
  const double rib   = -1.5e-5 - rise;
  const double strip = -depth - rise;
  const double up    = strip - rib;
  const double seam  = std::sqrt(1.0 - (1.0 - up) * (1.0 - up)); // y where the rib is as high as the strip
  const gp_Pnt start(kLowest, -std::sin(0.5), rib + 1.0 - std::cos(0.5));
  const gp_Pnt end(kLowest, seam, strip);
  const GC_MakeArcOfCircle arc(start, gp_Pnt(kLowest, 0.0, rib), end);
  CHECK(arc.IsDone());
  if (!arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakePolygon rest;
  rest.Add(end);
  rest.Add(gp_Pnt(kLowest, seam + 0.1, strip));
  rest.Add(gp_Pnt(kLowest, 1.0, 0.9));
  rest.Add(gp_Pnt(kLowest, 1.0, 2.0));
  rest.Add(gp_Pnt(kLowest, start.Y(), 2.0));
  rest.Add(start);
  BRepBuilderAPI_MakeWire outline(BRepBuilderAPI_MakeEdge(arc.Value()).Edge());
  outline.Add(rest.Wire());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  // Bent about the axis along y above its lowest line, towards -x
  const gp_Ax1       axis(gp_Pnt(kLowest, 0.0, kBend), gp::DY());
  const TopoDS_Shape bent =
      BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), axis, 0.35).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -3.0, -1.0), 10.0, 6.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape cut = result_of(common, bent, window);
  if (cut.IsNull()) {
    return cut;
  }
  const TopExp_Explorer solid(cut, TopAbs_SOLID);
  CHECK(solid.More());
  if (!solid.More()) {
    return TopoDS_Shape();
  }
  // The edge between the rib and the strip as healing left the reported one
  const std::vector<TopoDS_Edge> seams = port::edges_where(solid.Current(), [&](const gp_Pnt& middle) {
    return std::abs(middle.Y() - seam) < 1.0e-6 && std::abs(middle.X()) < 1.0 && middle.Z() < 1.0;
  });
  CHECK(seams.size() == 1);
  for (const TopoDS_Edge& edge : seams) {
    ShapeFix_ShapeTolerance().SetTolerance(edge, kEdgeTolerance, TopAbs_EDGE);
    ShapeFix_ShapeTolerance().SetTolerance(edge, kVertexTolerance, TopAbs_VERTEX);
  }
  return solid.Current();
}

void test_edge_along_a_band_is_split_where_it_leaves_it() {
  const TopoDS_Shape band = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -4.0, -kBand), 10.0, 8.0, kBand).Shape();
  for (const double depth : {2.5e-6, 3.0e-7, 2.0e-8, 1.0e-5}) {
    const TopoDS_Shape body = bar(depth);
    if (body.IsNull()) {
      continue;
    }
    // The dip into the band, under 1e-5 mm3, does not count
    const double both = port::volume_of(body) + port::volume_of(band);
    for (const bool reversed : {false, true}) {
      BRepAlgoAPI_Fuse   fuse;
      const TopoDS_Shape joined = result_of(fuse, reversed ? body : band, reversed ? band : body);
      if (joined.IsNull()) {
        continue;
      }
      const double held      = port::volume_of(joined);
      const double tolerance = port::max_tolerance(joined);
      std::printf("strip %.1e mm below the band's top%s: %d solids, %d faces, volume %.5f of %.5f, "
                  "tolerance %.2e\n",
                  depth, reversed ? ", reversed" : "", port::count_of(joined, TopAbs_SOLID),
                  port::count_of(joined, TopAbs_FACE), held, both, tolerance);
      CHECK(port::valid(joined));
      CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
      CHECK(std::abs(held - both) <= 5.0e-4);
      // The band's edge and the rib's on the end, 1.5e-5 mm apart, are one.
      // Without the patch the vertex reached to 780 * depth: 1.9e-3 mm.
      CHECK(tolerance <= 2.0e-5);
    }
  }
}

void test_edge_hardly_off_the_band_is_left_to_its_vertex() {
  const TopoDS_Shape band = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -4.0, -kBand), 10.0, 8.0, kBand).Shape();
  for (const double depth : {2.1e-7, 2.6e-7}) {
    const TopoDS_Shape body = bar(depth);
    if (body.IsNull()) {
      continue;
    }
    const bool   split = depth > 2.5e-7;
    const double both  = port::volume_of(body) + port::volume_of(band);
    for (const bool reversed : {false, true}) {
      BRepAlgoAPI_Fuse   fuse;
      const TopoDS_Shape joined = result_of(fuse, reversed ? body : band, reversed ? band : body);
      if (joined.IsNull()) {
        continue;
      }
      const double held      = port::volume_of(joined);
      const double tolerance = port::max_tolerance(joined);
      std::printf("strip %.1e mm below the band's top%s: volume %.5f of %.5f, tolerance %.2e\n", depth,
                  reversed ? ", reversed" : "", held, both, tolerance);
      CHECK(port::valid(joined));
      CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
      CHECK(std::abs(held - both) <= 5.0e-4);
      // The crossing is about 780 * depth from the vertex, which is widened
      // to it or not
      CHECK(split ? tolerance <= 2.0e-5 : (tolerance >= 1.0e-4 && tolerance <= 2.0e-4));
    }
  }
}

void test_seams_meeting_where_tubes_almost_touch_keep_one_vertex() {
  constexpr double kCommon = 7.5411; // mm3
  constexpr double kLength = 8.4853; // mm
  BRepAlgoAPI_Common cut_out;
  const TopoDS_Shape bent = result_of(
      cut_out, BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX()), 38.0, 1.0).Shape(),
      BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -3.0), 10.0, 4.0, 6.0).Shape());
  if (bent.IsNull()) {
    return;
  }
  gp_Trsf lift;
  lift.SetTranslation(gp_Vec(0.0, 0.0, 3.0e-7));
  const gp_Ax2       axis(gp_Pnt(-3.0, -3.0, 0.0), gp_Dir(1.0, 1.0, 0.0), gp::DZ());
  const TopoDS_Shape straight =
      BRepBuilderAPI_Transform(BRepPrimAPI_MakeCylinder(axis, 1.0, kLength).Shape(), lift, true).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(bent, 4.0e-6);
  ShapeFix_ShapeTolerance().SetTolerance(straight, 4.0e-6);
  const double both = port::volume_of(bent) + port::volume_of(straight);
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape& first  = reversed ? bent : straight;
    const TopoDS_Shape& second = reversed ? straight : bent;
    BRepAlgoAPI_Common  common;
    BRepAlgoAPI_Fuse    fuse;
    const TopoDS_Shape  shared = result_of(common, first, second);
    const TopoDS_Shape  joined = result_of(fuse, first, second);
    if (shared.IsNull() || joined.IsNull()) {
      continue;
    }
    std::printf("tubes 3e-7 mm apart%s: common %.4f of %.4f, fuse %.4f of %.4f\n", reversed ? ", reversed" : "",
                port::volume_of(shared), kCommon, port::volume_of(joined), both - kCommon);
    CHECK(port::valid(shared));
    CHECK(port::count_of(shared, TopAbs_SOLID) == 1);
    CHECK(std::abs(port::volume_of(shared) - kCommon) <= 1.0e-3);
    CHECK(port::valid(joined));
    CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
    CHECK(std::abs(port::volume_of(joined) - (both - kCommon)) <= 1.0e-3);
  }
}

} // namespace

MITCAD_PORT_TEST("7122", test_edge_along_a_band_is_split_where_it_leaves_it);
MITCAD_PORT_TEST("7122", test_edge_hardly_off_the_band_is_left_to_its_vertex);
MITCAD_PORT_TEST("7122", test_seams_meeting_where_tubes_almost_touch_keep_one_vertex);
