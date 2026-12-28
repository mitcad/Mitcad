// SPDX-License-Identifier: MIT
// Port patch 7116 (mitcad#7116, follow-up of mitcad#6423): a section that
// covers a part of an existing edge.
//
// A block 30 x 20 x 10 in B-splines, its long top edge with parameters from
// 100 to 130, is split by two faces at once: a plane through that edge, down
// into the block at 45 degrees, and a bent sheet that meets the plane along a
// parabola beside the edge, `gap` ((x - start) / 30)^2 mm off it. Near its
// start the parabola lies within the edge's tolerance (0.002), so a part of
// the edge is the section's edge too. Its block was recorded with the
// section's parameters, 0 to 1, and the edge's 2D curve on the block's face
// was taken there: outside its range. The faces' edges stayed without a 2D
// curve, and the split failed (BOPAlgo_AlertBuilderFailed, as the split of a
// wall's material in mitcad#6423 did) or gave a body that is not valid and
// lacks 690 to 1260 mm3. With the patch it is valid and has the block's
// 6000 mm3.
//
// A second block along the same edge, its parameters 0 to 30, has the piece in
// a common block. The section's faces then took the piece for a new edge, and
// the split warned of a self-intersection or of edges left over.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// Gives the block's edge along x at y = 0, z = 10 and its vertices the
// tolerance 0.002; the edge's parameters start at `start`.
bool widen_edge(const TopoDS_Shape& block, double start) {
  const std::vector<TopoDS_Edge> edges = port::edges_where(
      block, [](const gp_Pnt& p) { return std::abs(p.Y()) < 1e-6 && std::abs(p.Z() - 10.0) < 1e-6; });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return false;
  }
  double first = 0.0, last = 0.0;
  BRep_Tool::Range(edges.front(), first, last);
  CHECK(std::abs(first - start) < 1e-6 && std::abs(last - start - 30.0) < 1e-6);
  BRep_Builder builder;
  builder.UpdateEdge(edges.front(), 0.002);
  for (TopExp_Explorer v(edges.front(), TopAbs_VERTEX); v.More(); v.Next()) {
    builder.UpdateVertex(TopoDS::Vertex(v.Current()), 0.002);
  }
  return true;
}

// The block, cut off a longer one so that its edges along x run from 100 to
// 130, its long top edge at y = 0 with the tolerance 0.002.
TopoDS_Shape spline_block() {
  const TopoDS_Shape longer = BRepPrimAPI_MakeBox(gp_Pnt(-100.0, 0.0, 0.0), gp_Pnt(30.0, 20.0, 10.0)).Shape();
  const TopoDS_Shape off = BRepPrimAPI_MakeBox(gp_Pnt(-110.0, -5.0, -5.0), gp_Pnt(0.0, 25.0, 15.0)).Shape();
  BRepAlgoAPI_Cut cut(longer, off);
  const TopExp_Explorer solid(cut.Shape(), TopAbs_SOLID);
  CHECK(solid.More());
  if (!solid.More()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape block = BRepBuilderAPI_NurbsConvert(solid.Current(), true).Shape();
  return widen_edge(block, 100.0) ? block : TopoDS_Shape();
}

// The second block: it touches the first along that edge alone, and its own
// edge there runs from 0 to 30.
TopoDS_Shape block_beside() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -20.0, 10.0), gp_Pnt(30.0, 0.0, 20.0)).Shape();
  const TopoDS_Shape block = BRepBuilderAPI_NurbsConvert(box, true).Shape();
  return widen_edge(block, 0.0) ? block : TopoDS_Shape();
}

// The bent sheet: the parabola in the 45 degree plane, swept `half` to both
// sides along `direction`.
TopoDS_Face sheet(double start, double gap, const gp_Dir& direction, double half) {
  const double k = gap / 900.0 * std::sqrt(0.5);
  const double a = -6.0 - start;
  const double z = 36.0 - start;
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles.SetValue(1, gp_Pnt(-6.0, k * a * a, 10.0 - k * a * a));
  poles.SetValue(2, gp_Pnt(15.0, k * a * z, 10.0 - k * a * z));
  poles.SetValue(3, gp_Pnt(36.0, k * z * z, 10.0 - k * z * z));
  const occ::handle<Geom_BSplineCurve> curve = GeomConvert::CurveToBSplineCurve(new Geom_BezierCurve(poles));
  BRepBuilderAPI_MakeFace maker(new Geom_SurfaceOfLinearExtrusion(curve, direction), curve->FirstParameter(),
                                curve->LastParameter(), -half, half, 1e-7);
  return maker.IsDone() ? maker.Face() : TopoDS_Face();
}

// The second block's part in the split.
enum class Beside { none, split_too, tool };

void check_split(const char* what, double start, double gap, const gp_Dir& direction, double half, int solids,
                 Beside beside = Beside::none) {
  const TopoDS_Shape block = spline_block();
  const gp_Ax3 along(gp_Pnt(0.0, 0.0, 10.0), gp_Dir(0.0, 1.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(along), -7.0, 37.0, -half - 1.0, half + 1.0).Face();
  const TopoDS_Face bent = sheet(start, gap, direction, half);
  CHECK(!bent.IsNull());
  if (block.IsNull() || bent.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(block);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(plane);
  tools.Append(bent);
  if (beside != Beside::none) {
    const TopoDS_Shape second = block_beside();
    if (second.IsNull()) {
      return;
    }
    (beside == Beside::tool ? tools : arguments).Append(second);
  }
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.SetNonDestructive(true);
  splitter.Build();
  const bool done = splitter.IsDone() && !splitter.HasErrors();
  if (!done) {
    std::printf("%s sheet, start %g, gap %g: not done\n", what, start, gap);
    CHECK(done);
    return;
  }
  const TopoDS_Shape result = splitter.Shape();
  const bool is_valid = port::valid(result);
  const double volume = port::volume_of(result);
  const double tolerance = port::max_tolerance(result);
  const int pieces = port::count_of(result, TopAbs_SOLID);
  std::printf("%s sheet, start %g, gap %g: valid %d, %d solid(s), %.4f mm3, tolerance %.2e\n", what, start, gap,
              is_valid ? 1 : 0, pieces, volume, tolerance);
  CHECK(is_valid);
  CHECK(pieces == solids);
  CHECK(std::abs(volume - (beside == Beside::split_too ? 12000.0 : 6000.0)) < 0.01);
  CHECK(tolerance < 0.01);
  if (beside != Beside::none) {
    CHECK(!splitter.HasWarning(STANDARD_TYPE(BOPAlgo_AlertAcquiredSelfIntersection)));
    CHECK(!splitter.HasWarning(STANDARD_TYPE(BOPAlgo_AlertFaceBuilderUnusedEdges)));
  }
}

// The sheet steep to the plane; neither goes right through the block. The
// first failed as a whole, the second lacked 725 mm3.
void test_split_with_a_steep_sheet() {
  const gp_Dir up(0.0, -0.6, 1.0);
  check_split("steep", 3.0, -0.1, up, 8.0, 1);
  check_split("steep", 6.0, -0.1, up, 8.0, 1);
}

// The sheet 3 degrees off the plane, which goes right through the block: the
// whole edge is within the tolerance of both. They lacked 690 to 1260 mm3.
void test_split_with_a_nearly_tangent_sheet() {
  for (const double degrees : {3.0, -3.0}) {
    const double angle = (45.0 + degrees) * kPi / 180.0;
    const gp_Dir flat(0.0, std::cos(angle), -std::sin(angle));
    check_split("flat", 0.0, 0.03, flat, 19.0, 3);
    check_split("flat", 0.0, -0.03, flat, 19.0, 3);
  }
}

// The second block along the edge, split with the first or a tool beside the
// two faces. Its piece of the edge and the first block's are one edge.
void test_split_beside_a_second_block() {
  const gp_Dir up(0.0, -0.6, 1.0);
  for (const double start : {3.0, 6.0}) {
    check_split("steep, two blocks:", start, -0.1, up, 8.0, 3, Beside::split_too);
    check_split("steep, a block as tool:", start, -0.1, up, 8.0, 1, Beside::tool);
  }
}

} // namespace

MITCAD_PORT_TEST("7116", test_split_with_a_steep_sheet);
MITCAD_PORT_TEST("7116", test_split_with_a_nearly_tangent_sheet);
MITCAD_PORT_TEST("7116", test_split_beside_a_second_block);
