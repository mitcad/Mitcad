// SPDX-License-Identifier: MIT
// Booleans whose tool touches a seam or a closing vertex (mitcad#3037, OCCT
// port patch 3037).
//
// The cuts: both bodies are the upper half of a torus about Z cut at
// Z = 0, its seam the half plane Y = 0, X > 0.
//
// A notch on the seam: the torus 1000 mm across with a tube 1 mm across, a
// notch 0.12 mm across and 0.25 mm deep standing on the flat at the outer
// edge, its side tangent to the seam's half plane. The section of the
// torus and the notch's side runs along the seam for a while (within 1e-7
// mm for 0.01 mm up); the walk of the section stopped after one step at the
// start point on the seam, its passing test taken in the torus's parameter
// plane, where the angle about the axis is a thousand times longer than the
// angle about the tube, and the cut kept the material ("the cylinder does
// not cut into any participant body").
//
// A hole tangent at the seam's vertex: the torus 60 mm across with a tube
// 16 mm across, a hole 1.9 mm across and 4 mm deep standing on the flat,
// its side tangent inside the outer edge where the seam starts. The
// boundary search found the touch twice, at the seam's vertex and 1.4e-6
// mm up the seam, the two halves of the section ended at different points,
// and the cut removed nothing ("the cut removes nothing though the bodies
// overlap").
//
// Each cut must remove what the same cut removes with the torus turned
// about its axis, its seam away from the tool.
//
// The join: a plate 1 mm thick extruded from a closed spline outline 2100
// mm around (a cubic over [0, 1], closing at (500, 0)) and a boss 0.48 mm
// across on its top at (499.76001, 0), overhanging the tip by 1e-5 mm. The
// boss's circle crosses the outline 1e-4 mm before the outline's closing
// vertex, at the outline's parameter 1 - 9.4e-8. The edge/edge step took
// 1e-7 of the parameter for the length 1e-7 mm, put the crossing on the
// closing vertex, and the plate's side face kept a wire open by that 1e-4
// mm ("the boolean operation produced an invalid shape"). It must give one
// valid solid of the plate's and the boss's volume, as the same join with
// both turned about Z does.

#include <cmath>
#include <cstdio>
#include <exception>
#include <initializer_list>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Vec.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <TopAbs_State.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

// The upper half of a torus about Z (major radius `major`, minor `minor`),
// turned by `degrees` about Z.
TopoDS_Shape half_torus(double major, double minor, double degrees) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const double reach = major + minor + 1.0;
  const TopoDS_Shape below =
      BRepPrimAPI_MakeBox(gp_Pnt(-reach, -reach, -minor - 1.0), 2.0 * reach, 2.0 * reach, minor + 1.0).Shape();
  const TopoDS_Shape half = BRepAlgoAPI_Cut(torus, below).Shape();
  if (degrees == 0.0) {
    return half;
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(half, turn, true).Shape();
}

TopoDS_Shape upright_cylinder(double x, double y, double radius, double height) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, 0.0), gp_Dir(0.0, 0.0, 1.0)), radius, height).Shape();
}

TopAbs_State state_of(const TopoDS_Shape& solid, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(solid, point, 1e-9);
  return classifier.State();
}

// The target cut by the tool: one valid piece, or nothing when the cut
// failed or left the target alone.
g::ShapePtr cut_once(const TopoDS_Shape& target, const TopoDS_Shape& tool) {
  const g::Shape body(target);
  const g::Shape cutter(tool);
  g::BooleanResult cut;
  try {
    cut = g::boolean(g::BooleanOp::Cut, {&body}, cutter);
  } catch (const std::exception& error) {
    std::printf("  the cut failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(cut.touched == std::vector<bool>{true});
  CHECK(cut.pieces.size() == 1);
  if (cut.touched != std::vector<bool>{true} || cut.pieces.size() != 1) {
    return nullptr;
  }
  CHECK(BRepCheck_Analyzer(cut.pieces.front().shape->occt()).IsValid());
  return cut.pieces.front().shape;
}

double volume_of(const TopoDS_Shape& shape) {
  return g::mass_properties(g::Shape(shape)).volume;
}

// The notch on the torus's seam: the material inside the notch goes, the
// material beside it stays, and the cut removes what it removes with the
// seam turned 1 degree away.
void test_notch_on_the_seam() {
  const double x = 500.4999964035964;
  const double y = 0.05999999985628757;
  const TopoDS_Shape notch = upright_cylinder(x, y, 0.06, 0.25);
  const TopoDS_Shape target = half_torus(500.0, 0.5, 0.0);
  const g::ShapePtr cut = cut_once(target, notch);
  if (!cut) {
    return;
  }
  const gp_Pnt in_notch(500.49, 0.06, 0.05);
  const gp_Pnt beside(500.40, 0.06, 0.05);
  CHECK(state_of(target, in_notch) == TopAbs_IN);
  CHECK(state_of(cut->occt(), in_notch) == TopAbs_OUT);
  CHECK(state_of(cut->occt(), beside) == TopAbs_IN);

  const TopoDS_Shape turned_target = half_torus(500.0, 0.5, 1.0);
  const g::ShapePtr turned = cut_once(turned_target, notch);
  if (!turned) {
    return;
  }
  const double removed = volume_of(target) - volume_of(cut->occt());
  const double turned_removed = volume_of(turned_target) - volume_of(turned->occt());
  std::printf("  the notch removes %.6e mm3, with the seam turned away %.6e\n", removed, turned_removed);
  CHECK(removed > 7e-4 && removed < 9e-4);
  CHECK(std::abs(removed - turned_removed) < 1e-5);
}

// The hole tangent inside the outer edge at the seam's vertex: the hole's
// material goes, and the cut removes what it removes with the seam turned
// 10 degrees away (9.6019 mm3).
void test_hole_tangent_at_the_seam_vertex() {
  const TopoDS_Shape hole = upright_cylinder(37.05, 0.0, 0.95, 4.0);
  const TopoDS_Shape target = half_torus(30.0, 8.0, 0.0);
  const g::ShapePtr cut = cut_once(target, hole);
  if (!cut) {
    return;
  }
  const gp_Pnt in_hole(37.05, 0.0, 1.0);
  CHECK(state_of(target, in_hole) == TopAbs_IN);
  CHECK(state_of(cut->occt(), in_hole) == TopAbs_OUT);
  CHECK(state_of(cut->occt(), gp_Pnt(35.0, 0.0, 1.0)) == TopAbs_IN);

  const TopoDS_Shape turned_target = half_torus(30.0, 8.0, 10.0);
  const g::ShapePtr turned = cut_once(turned_target, hole);
  if (!turned) {
    return;
  }
  const double removed = volume_of(target) - volume_of(cut->occt());
  const double turned_removed = volume_of(turned_target) - volume_of(turned->occt());
  std::printf("  the hole removes %.6f mm3, with the seam turned away %.6f\n", removed, turned_removed);
  CHECK(std::abs(removed - 9.6019) < 1e-3);
  CHECK(std::abs(removed - turned_removed) < 1e-4);
}

// The plate 1 mm thick from the closed spline outline (a cubic over [0, 1]
// clamped at both ends, its end poles at (500, 0)), turned by `degrees`
// about Z.
TopoDS_Shape spline_plate(double degrees) {
  const double xy[11][2] = {{500.0, 0.0},
                            {497.577172865502, 24.4087420268553},
                            {271.286413000382, 141.15679919328},
                            {0.0, 52.8308773878928},
                            {-271.286413000382, 141.15679919328},
                            {-576.990314364786, -16.5621309732174},
                            {-236.449211765853, -84.6216954980913},
                            {0.0, -126.353902076828},
                            {236.449211765853, -84.6216954980912},
                            {503.10960886756, -31.3277161098041},
                            {500.0, 0.0}};
  const double knot_values[9] = {0.0,
                                 0.068807839753969,
                                 0.251649287198632,
                                 0.434490734643296,
                                 0.503298574397265,
                                 0.591610887566439,
                                 0.751649287198633,
                                 0.911687686830826,
                                 1.0};
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 0; i < 11; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int> mults(1, 9);
  for (int i = 0; i < 9; ++i) {
    knots.SetValue(i + 1, knot_values[i]);
    mults.SetValue(i + 1, i == 0 || i == 8 ? 4 : 1);
  }
  const Handle(Geom_BSplineCurve) outline = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(outline).Edge()).Wire();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true).Face();
  const TopoDS_Shape plate = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
  if (degrees == 0.0) {
    return plate;
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(plate, turn, true).Shape();
}

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The plate and the boss joined (both turned by `degrees`): one valid
// solid, or nothing.
g::ShapePtr join_boss(double x, double degrees) {
  const TopoDS_Shape plate = spline_plate(degrees);
  TopoDS_Shape boss = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0.0, 1.0), gp_Dir(0.0, 0.0, 1.0)), 0.24, 0.48).Shape();
  if (degrees != 0.0) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
    boss = BRepBuilderAPI_Transform(boss, turn, true).Shape();
  }
  const g::Shape body(plate);
  const g::Shape tool(boss);
  g::BooleanResult joined;
  try {
    joined = g::boolean(g::BooleanOp::Join, {&body}, tool);
  } catch (const std::exception& error) {
    std::printf("  the join failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return nullptr;
  }
  const TopoDS_Shape& result = joined.pieces.front().shape->occt();
  CHECK(BRepCheck_Analyzer(result).IsValid());
  CHECK(solid_count(result) == 1);
  const double expected = volume_of(plate) + volume_of(boss);
  const double volume = volume_of(result);
  std::printf("  the boss at x %.6f turned %g: %.6f mm3, the plate and the boss %.6f\n", x, degrees, volume, expected);
  CHECK(std::abs(volume - expected) < 1e-6 * expected);
  return joined.pieces.front().shape;
}

// The boss overhanging the spline's tip by 1e-5 mm, and by 1e-6 mm.
void test_boss_crossing_near_the_closing_vertex() {
  for (const double x : {499.76001, 499.760001}) {
    const g::ShapePtr at_tip = join_boss(x, 0.0);
    const g::ShapePtr turned = join_boss(x, 10.0);
    if (at_tip && turned) {
      CHECK(std::abs(volume_of(at_tip->occt()) - volume_of(turned->occt())) < 1e-4);
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(seam_booleans) {
  test::guarded("test_notch_on_the_seam", test_notch_on_the_seam);
  test::guarded("test_hole_tangent_at_the_seam_vertex", test_hole_tangent_at_the_seam_vertex);
  test::guarded("test_boss_crossing_near_the_closing_vertex", test_boss_crossing_near_the_closing_vertex);
  if (test::failures == 0) {
    std::puts("test_seam_booleans: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
