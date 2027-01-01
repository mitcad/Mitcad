// SPDX-License-Identifier: MIT
// Port patch 7212 (mitcad#7212), its boolean part: an edge that leaves its
// vertex along another edge, within the tolerance, and crosses that edge
// clear of the vertex is split there, and so is the other one.
//
// Port patch 7122 mended the like of an edge and a face. Where the end of a
// body lies in the end plane of the band it is joined to, the edges of the
// two ends cross instead. As far as they lie within their tolerances the
// crossing belongs to the vertex: it was left out, or the vertex widened to
// reach it.
//
// A pipe whose lowest line lies 1.5e-5 mm below the band's top is in two
// faces, with the seam between them `depth` below the top: the end arc beyond
// the seam rises through the band's edge. With the seam 4e-6 mm deep, a
// little more than its edges' tolerance, the straight pipe and the band were
// two solids with three edges on more than two faces.
//
// Beside the case, one solid without the patch too: the seam 1e-6 mm deep,
// within the edges' tolerance, where the two edges are one up to the crossing;
// 1e-5 mm deep, where its vertex is off the band's top; and a wedge that rises
// from 4e-6 mm below the top at a slope of 1 / run, whose vertex does not
// reach to the crossing.

#include <algorithm>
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
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBand            = 1.0e-4;  // mm, the band's thickness
constexpr double kDip             = 1.5e-5;  // mm, how deep the pipe's lowest line lies in it
constexpr double kBend            = 39.0;    // mm, the bent pipe's radius along x
constexpr double kLowest          = 5.05;    // mm, x of its lowest point; the pipe ends at 5
constexpr double kEdgeTolerance   = 2.9e-6;  // mm, as the reported body's
constexpr double kVertexTolerance = 6.4e-6;  // mm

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

int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

void widen(const TopoDS_Shape& shape) {
  ShapeFix_ShapeTolerance().SetTolerance(shape, kEdgeTolerance, TopAbs_EDGE);
  ShapeFix_ShapeTolerance().SetTolerance(shape, kVertexTolerance, TopAbs_VERTEX);
}

// The pipe over x from -5 to 5, the seam of its two faces `depth` below z = 0
// at x = 5.
TopoDS_Shape pipe(bool bent, double depth) {
  // How much lower the bent pipe is at its lowest point than at x = 5
  const double ahead  = kLowest - 5.0;
  const double rise   = bent ? kBend - std::sqrt(kBend * kBend - ahead * ahead) : 0.0;
  const double centre = 1.0 - kDip - rise;
  const auto   at     = [&](double angle) {
    return gp_Pnt(kLowest, std::sin(angle), centre - std::cos(angle));
  };
  const double             seam = std::acos(1.0 - (kDip - depth));
  const GC_MakeArcOfCircle below(at(-1.2), at(0.5 * (seam - 1.2)), at(seam));
  const GC_MakeArcOfCircle above(at(seam), at(0.5 * (seam + 1.2)), at(1.2));
  CHECK(below.IsDone() && above.IsDone());
  if (!below.IsDone() || !above.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakePolygon rest;
  rest.Add(at(1.2));
  rest.Add(gp_Pnt(kLowest, at(1.2).Y(), 2.0));
  rest.Add(gp_Pnt(kLowest, at(-1.2).Y(), 2.0));
  rest.Add(at(-1.2));
  BRepBuilderAPI_MakeWire outline(BRepBuilderAPI_MakeEdge(below.Value()).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(above.Value()).Edge());
  outline.Add(rest.Wire());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  TopoDS_Shape       swept;
  if (bent) {
    const gp_Ax1 axis(gp_Pnt(kLowest, 0.0, kBend), gp::DY());
    swept = BRepPrimAPI_MakeRevol(profile, axis, 0.35).Shape();
  } else {
    swept = BRepPrimAPI_MakePrism(profile, gp_Vec(-11.0, 0.0, 0.0)).Shape();
  }
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -3.0, -1.0), 10.0, 6.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape cut = result_of(common, swept, window);
  if (cut.IsNull()) {
    return cut;
  }
  const TopExp_Explorer solid(cut, TopAbs_SOLID);
  CHECK(solid.More());
  if (!solid.More()) {
    return TopoDS_Shape();
  }
  widen(solid.Current());
  return solid.Current();
}

// The wedge over x from -5 to 5: from (y, z) = (0, -4e-6) it rises to y = 1.
TopoDS_Shape wedge(double run) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(5.0, 0.0, -4.0e-6));
  outline.Add(gp_Pnt(5.0, 1.0, 1.0 / run - 4.0e-6));
  outline.Add(gp_Pnt(5.0, 1.0, 1.0));
  outline.Add(gp_Pnt(5.0, -1.0, 1.0));
  outline.Add(gp_Pnt(5.0, -1.0, 0.5));
  outline.Close();
  const TopoDS_Shape body =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(-10.0, 0.0, 0.0))
          .Shape();
  widen(body);
  return body;
}

// The body joined to the band, in both orders.
void check_on_the_band(const char* what, const TopoDS_Shape& body, double widest) {
  if (body.IsNull()) {
    return;
  }
  const TopoDS_Shape band = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -4.0, -kBand), 10.0, 8.0, kBand).Shape();
  // What dips into the band, under 1e-5 mm3, does not count
  const double both = port::volume_of(body) + port::volume_of(band);
  for (const bool reversed : {false, true}) {
    BRepAlgoAPI_Fuse   fuse;
    const TopoDS_Shape joined = result_of(fuse, reversed ? body : band, reversed ? band : body);
    if (joined.IsNull()) {
      continue;
    }
    const int    solids    = port::count_of(joined, TopAbs_SOLID);
    const int    bad       = badly_used_edges(joined);
    const double held      = port::volume_of(joined);
    const double tolerance = port::max_tolerance(joined);
    std::printf("%s%s: %d solids, %d faces, %d edges not used twice, volume %.5f of %.5f, tolerance %.2e\n",
                what, reversed ? ", reversed" : "", solids, port::count_of(joined, TopAbs_FACE), bad, held,
                both, tolerance);
    CHECK(port::valid(joined));
    CHECK(solids == 1);
    CHECK(bad == 0);
    CHECK(std::abs(held - both) <= 5.0e-4);
    CHECK(tolerance <= widest);
  }
}

void test_end_arc_beyond_a_seam_is_split_where_it_crosses_the_band() {
  for (const bool bent : {false, true}) {
    for (const double depth : {4.0e-6, 5.0e-6, 1.0e-6, 1.0e-5}) {
      char what[80];
      std::snprintf(what, sizeof what, "%s pipe, its seam %.0e mm deep", bent ? "bent" : "straight", depth);
      // The band's edge and the arc below it, 1.5e-5 mm apart, are one.
      check_on_the_band(what, pipe(bent, depth), 2.0e-5);
    }
  }
}

void test_wedge_is_one_solid_with_the_band() {
  for (const double run : {780.0, 3000.0}) {
    char what[60];
    std::snprintf(what, sizeof what, "wedge rising at 1/%.0f", run);
    // The section of two planes at so flat an angle has a tolerance of 3e-7
    // mm times the run: along it they lie on each other within their own.
    // The crossing is 4e-6 * run from the vertex.
    check_on_the_band(what, wedge(run), 3.5e-7 * run);
  }
}

} // namespace

MITCAD_PORT_TEST("7212", test_end_arc_beyond_a_seam_is_split_where_it_crosses_the_band);
MITCAD_PORT_TEST("7212", test_wedge_is_one_solid_with_the_band);
