// SPDX-License-Identifier: MIT
// Port patch 7892: a rim that is one edge, round from one side of a boss to the
// other, joined over the boss (mitcad#7892).
//
// A disc of radius 20, 12 high, about (0, -20), on a plate 3 high, and a boss of
// radius 9, 20 high, about (0, 8), which reaches 1 into the disc: the disc's rim
// is one edge that starts and ends at the boss. Rounded and chamfered by 1.5 it
// runs on past the boss. The same with the boss's cylinder cut out as a round
// notch. Without the patch the blend ended on both sides of the boss: valid, with
// a sliver of the rim left before it (0.15 mm3 rounded, 1.60 chamfered). The
// boss's seam lies on its free side, or between the rim's two ends, where the
// blend's cut crosses it (port patch 7814).
//
// The disc with a notch of three flat sides, 6 wide at its bottom, rounded by
// 1.5: three faces cut the blend over the gap. It was not valid.
//
// A cone (radii 25 and 10, 50 high) whose top rim is broken by a round notch of
// 1.2 over the cone's own seam, chamfered 2 across the top and 1 down. It was
// not valid.
//
// The disc with a groove between two of its radii, chamfered by 1.5: a side along
// a radius cuts the blend along a section, by sqrt(2) times the groove's depth from
// the rim's end. Below 0.01 that is taken for the rim's end, above it is not: 0.0068
// and 0.0075 deep. Built or not (port patch 7959 joins such sides), neither may pass
// the check with another volume.
//
// Each other result is one valid solid with the volume of the whole rim dressed first
// and the boss joined, or the notch cut, after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// `body` with `tool` joined, or cut out; its faces and edges merged unless the
// result is only measured.
TopoDS_Shape combined(const TopoDS_Shape& body, const TopoDS_Shape& tool, bool cut, bool merge) {
  BRepAlgoAPI_Fuse              fuse;
  BRepAlgoAPI_Cut               taken;
  BRepAlgoAPI_BooleanOperation& operation = cut ? static_cast<BRepAlgoAPI_BooleanOperation&>(taken) : fuse;
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(body);
  tools.Append(tool);
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.Build();
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  if (merge) {
    operation.SimplifyResult(true, true);
  }
  return operation.Shape();
}

// The edges of the circle of radius `radius` at the height z.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body, double z, double radius) {
  std::vector<TopoDS_Edge> rim;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - radius) < 1e-6) {
      rim.push_back(edge);
    }
  }
  return rim;
}

struct Blend {
  bool   chamfer = false;
  double across  = 0.0; // the radius, or the chamfer's width on the face at the rim's height
  double down    = 0.0;
};

TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rim, double z, const Blend& blend) {
  if (!blend.chamfer) {
    return port::rounded(body, rim, blend.across);
  }
  TopoDS_Face top;
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9
        && std::abs(surface.Plane().Location().Z() - z) < 1e-6) {
      top = TopoDS::Face(ex.Current());
    }
  }
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (const TopoDS_Edge& edge : rim) {
    chamfer.Add(blend.across, blend.down, edge, top);
  }
  return port::built(chamfer, "chamfer");
}

// The rim of `whole` at z, broken by `tool` (cut out, or joined), dressed.
void check_rim(const char* what, const TopoDS_Shape& whole, const TopoDS_Shape& tool, bool cut, double z,
               double radius, const Blend& blend) {
  const TopoDS_Shape body = combined(whole, tool, cut, true);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> rim    = rim_of(body, z, radius);
  CHECK(rim.size() == 1);
  const TopoDS_Shape first = dressed(whole, rim_of(whole, z, radius), z, blend);
  CHECK(port::valid(first));
  const TopoDS_Shape exact  = first.IsNull() ? first : combined(first, tool, cut, false);
  const TopoDS_Shape result = dressed(body, rim, z, blend);
  CHECK(!exact.IsNull());
  CHECK(port::valid(result));
  if (exact.IsNull() || result.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(exact);
  const double volume = port::volume_of(result);
  std::printf("%s, %s: volume %.6f of %.6f, %d faces\n", what, blend.chamfer ? "chamfer" : "fillet", volume, wanted,
              port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// The disc on its plate, its seam under the boss.
TopoDS_Shape disc_on_plate() {
  const TopoDS_Shape disc =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -20, 0), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0)), 20.0, 12.0).Shape();
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-25, -45, 0), gp_Pnt(25, 25, 3)).Shape();
  return combined(disc, plate, false, true);
}

void test_disc_rim_past_a_boss_and_over_a_notch() {
  const TopoDS_Shape whole = disc_on_plate();
  CHECK(port::valid(whole));
  if (whole.IsNull()) {
    return;
  }
  for (const double seam : {90.0, -80.0}) {
    const double       a = seam * std::acos(-1.0) / 180.0;
    const gp_Ax2       axes(gp_Pnt(0, 8, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
    const TopoDS_Shape boss = BRepPrimAPI_MakeCylinder(axes, 9.0, 20.0).Shape();
    std::printf("the boss's seam at %.0f degrees\n", seam);
    for (const bool chamfer : {false, true}) {
      check_rim("disc beside a boss", whole, boss, false, 12.0, 20.0, {chamfer, 1.5, 1.5});
      check_rim("disc with a notch", whole, boss, true, 12.0, 20.0, {chamfer, 1.5, 1.5});
    }
  }
}

void test_disc_rim_over_a_notch_of_three_sides() {
  const TopoDS_Shape whole = disc_on_plate();
  CHECK(port::valid(whole));
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-3, -1, 0), gp_Pnt(3, -1, 0), gp_Pnt(5, 5, 0), gp_Pnt(-5, 5, 0), true);
  BRepBuilderAPI_MakeFace    bottom(outline.Wire(), true);
  CHECK(bottom.IsDone());
  if (whole.IsNull() || !bottom.IsDone()) {
    return;
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakePrism(bottom.Face(), gp_Vec(0, 0, 20)).Shape();
  check_rim("disc with a notch of three sides", whole, notch, true, 12.0, 20.0, {false, 1.5, 1.5});
}

void test_groove_hardly_deeper_than_the_limit() {
  constexpr double   radius = 20.0, half = 0.15; // of the disc, and of the groove's angle
  constexpr double   size = 1.5;
  const TopoDS_Shape whole = disc_on_plate();
  CHECK(port::valid(whole));
  if (whole.IsNull()) {
    return;
  }
  const TopoDS_Shape first = dressed(whole, rim_of(whole, 12.0, radius), 12.0, {true, size, size});
  CHECK(port::valid(first));
  for (const double depth : {0.0068, 0.0075}) {
    // (About the disc's axis at (0, -20), from the bottom of the groove to past the rim.)
    const auto at = [](double r, double angle) { return gp_Pnt(r * std::sin(angle), -20.0 + r * std::cos(angle), 5.0); };
    BRepBuilderAPI_MakePolygon outline(at(22.0, -half), at(radius - depth, -half), at(radius - depth, half),
                                       at(22.0, half), true);
    const TopoDS_Shape groove =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 0, 10)).Shape();
    const TopoDS_Shape body = combined(whole, groove, true, true);
    CHECK(port::valid(body));
    if (body.IsNull() || first.IsNull()) {
      continue;
    }
    const TopoDS_Shape exact  = combined(first, groove, true, false);
    const TopoDS_Shape result = dressed(body, rim_of(body, 12.0, radius), 12.0, {true, size, size});
    const bool         valid  = port::valid(result);
    std::printf("a groove %.4f deep: %s\n", depth, valid ? "valid" : "refused or not valid");
    CHECK(!exact.IsNull());
    if (valid && !exact.IsNull()) {
      CHECK(std::abs(port::volume_of(result) - port::volume_of(exact)) <= 1e-3);
    }
  }
}

void test_cone_rim_over_a_notch_at_the_seam() {
  const TopoDS_Shape cone  = BRepPrimAPI_MakeCone(25.0, 10.0, 50.0).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10, 0, 40), gp_Dir(0, 0, 1)), 1.2, 10.0).Shape();
  check_rim("cone notched at its seam", cone, notch, true, 50.0, 10.0, {true, 2.0, 1.0});
}

} // namespace

MITCAD_PORT_TEST("7892", test_disc_rim_past_a_boss_and_over_a_notch);
MITCAD_PORT_TEST("7892", test_disc_rim_over_a_notch_of_three_sides);
MITCAD_PORT_TEST("7892", test_cone_rim_over_a_notch_at_the_seam);
MITCAD_PORT_TEST("7892", test_groove_hardly_deeper_than_the_limit);
