// SPDX-License-Identifier: MIT
// Port patch 9114 (W-1114): a line of a section that goes across a seam to a crossing close
// beside it is not taken for missing where the surfaces do not part on that seam.
//
// The tubes of port test 8285, B-spline surfaces of radius 1 bent to 38 mm that touch and
// cross on top, with the seam of the first 0.0018 to 0.0038 mm beside that point. The
// surfaces part on the seam by less than the boolean's tolerance, and the lines are ended
// in the point across it. They have no vertex on the seam, which port patch 8631 asked for:
// one counted as missing and was made a second time. Common was empty and valid, at 0.0018
// and 0.0022 always with the second tube as the object, elsewhere at some places.
//
// A seam on which the surfaces part is in the test of 8285 (0.0039 mm aside), a border at
// which the vertex is asked for in that of 8631, and one behind a seam in the last test
// here. From 0.003859 to 0.003862 mm aside Common
// can be empty for another, older cause, which this patch leaves.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTolerance = 4.0e-6; // mm, of all faces, edges and vertices
constexpr double kInCommon  = 7.5354; // mm3

// A tube bent round the axis `round` through (0, 0, middle), cut out by a box of 2x by
// 2y about the origin, turned by `angle` about `axis`; its side is one B-spline.
TopoDS_Shape bent_tube(double middle, const gp_Dir& round, const gp_Dir& along, double x, double y,
                       const gp_Dir& axis, double angle) {
  const gp_Ax3                           axes(gp_Pnt(0.0, 0.0, middle), round, along);
  const occ::handle<Geom_BSplineSurface> side =
      GeomConvert::SurfaceToBSplineSurface(new Geom_ToroidalSurface(axes, std::abs(middle), 1.0));
  side->SetUNotPeriodic();
  side->SetVNotPeriodic();
  BRep_Builder builder;
  TopoDS_Shell shell;
  TopoDS_Solid whole;
  builder.MakeShell(shell);
  builder.Add(shell, BRepBuilderAPI_MakeFace(side, 1.0e-7).Face());
  shell.Closed(true);
  builder.MakeSolid(whole);
  builder.Add(whole, shell);
  if (port::volume_of(whole) < 0.0) {
    whole.Reverse();
  }
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape();
  gp_Trsf            turn;
  turn.SetRotation(gp_Ax1(gp::Origin(), axis), angle);
  const TopoDS_Shape shape =
      BRepBuilderAPI_Transform(BRepAlgoAPI_Common(whole, window).Shape(), turn, true).Shape();
  ShapeFix_ShapeTolerance().SetTolerance(shape, kTolerance);
  return shape;
}

// Along x and bent downwards, its seam `aside` radians from the point on top.
TopoDS_Shape first_of(double aside) { return bent_tube(-38.0, gp::DY(), gp::DX(), 5.0, 2.0, gp::DX(), aside); }

// Bent upwards along y, then turned by 45 degrees about z.
TopoDS_Shape second_tube() { return bent_tube(38.0, gp::DX(), gp::DZ(), 2.0, 4.0, gp::DZ(), test::kPi / 4.0); }

// How many edges do not have two faces.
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

// The volume of a result that is valid, with two faces at every edge and no wide vertex.
double held_by(const TopoDS_Shape& shape) {
  CHECK(port::valid(shape));
  if (shape.IsNull()) {
    return 0.0;
  }
  CHECK(badly_used_edges(shape) == 0);
  CHECK(port::max_tolerance(shape) <= 1.0e-4);
  return port::volume_of(shape);
}

// Common in both orders with the seam at each place, with `is_all` Fuse and Cut too.
void check_places(const std::vector<double>& places, bool is_all) {
  const TopoDS_Shape second = second_tube();
  for (const double aside : places) {
    const TopoDS_Shape tubes[2] = {first_of(aside), second};
    for (const int i : {0, 1}) {
      const TopoDS_Shape&            object = tubes[i];
      const TopoDS_Shape&            tool   = tubes[1 - i];
      NCollection_List<TopoDS_Shape> both;
      both.Append(object);
      both.Append(tool);
      BOPAlgo_PaveFiller filler;
      filler.SetArguments(both);
      filler.Perform();
      CHECK(!filler.HasErrors());
      const double common = held_by(BRepAlgoAPI_Common(object, tool, filler).Shape());
      if (std::abs(common - kInCommon) > 1.0e-3) {
        std::printf("seam %.9g aside%s: common %.4f of %.4f\n", aside, i == 1 ? ", reversed" : "", common, kInCommon);
      }
      CHECK(std::abs(common - kInCommon) <= 1.0e-3);
      if (is_all) {
        const double alone = port::volume_of(object);
        const double fuse  = held_by(BRepAlgoAPI_Fuse(object, tool, filler).Shape());
        const double cut   = held_by(BRepAlgoAPI_Cut(object, tool, filler).Shape());
        CHECK(std::abs(fuse + common - alone - port::volume_of(tool)) <= 2.0e-3);
        CHECK(std::abs(cut + common - alone) <= 2.0e-3);
      }
    }
  }
}

// Places at which Common was empty, in one order or in both.
void test_places_where_common_was_empty() {
  check_places({0.0018, 0.0022, 0.0026, 0.0034974, 0.00354723939, 0.00368829156, 0.0037703219, 0.00382434188}, true);
}

// The rounding of another system or compiler makes other places fail, so the seam goes
// through the range.
void test_seam_from_place_to_place() {
  std::vector<double> places;
  for (int i = 0; i <= 15; ++i) {
    places.push_back(0.0017 + 0.00014 * i);
  }
  check_places(places, false);
}

// What a box of x by y from (x0, y0) keeps of a tube.
TopoDS_Shape kept_in(const TopoDS_Shape& whole, double x0, double y0, double x, double y) {
  return BRepAlgoAPI_Common(whole, BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, -3.0), x, y, 6.0).Shape()).Shape();
}

// A border between two faces beside the same place and behind the seam: the line has its
// vertex on that border. The tubes of port test 8631, tori that touch and do not cross,
// the seam of the closed one 0.0005 mm aside, the border of the one in halves 0.0013 mm.
// Common is 0.0000 when the vertex is not asked for because of the seam.
void test_border_behind_the_seam() {
  const TopoDS_Shape over   = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX()), 38.0, 1.0).Shape();
  const TopoDS_Shape under  = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 38.0), gp::DX(), gp::DZ()), 38.0, 1.0).Shape();
  const TopoDS_Shape closed = kept_in(over, -5.0, -2.0, 10.0, 4.0);
  const TopoDS_Shape halves =
      BRepAlgoAPI_Fuse(kept_in(under, -2.0, -4.0, 2.0, 8.0), kept_in(under, 0.0, -4.0, 2.0, 8.0)).Shape();
  gp_Trsf seam, border;
  seam.SetRotation(gp_Ax1(gp::Origin(), gp::DX()), 0.0005);
  border.SetRotation(gp_Ax1(gp::Origin(), gp::DY()), 0.0013);
  const TopoDS_Shape object = BRepBuilderAPI_Transform(closed, seam, true).Shape();
  const TopoDS_Shape tool   = BRepBuilderAPI_Transform(halves, border, true).Shape();
  const double       common = held_by(BRepAlgoAPI_Common(object, tool).Shape());
  if (std::abs(common - 5.3332) > 1.0e-3) {
    std::printf("border behind the seam: common %.4f of 5.3332\n", common);
  }
  CHECK(std::abs(common - 5.3332) <= 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("9114", test_places_where_common_was_empty);
MITCAD_PORT_TEST("9114", test_seam_from_place_to_place);
MITCAD_PORT_TEST("9114", test_border_behind_the_seam);
