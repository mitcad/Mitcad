// SPDX-License-Identifier: MIT
// Port patch 3037: booleans whose tool touches a seam or a closing vertex
// (mitcad#3037), OCCT alone.
//
// The notch on a torus's seam: the upper half of a torus 1000 mm across
// with a tube 1 mm across (cut at z = 0) and a notch 0.12 mm across and
// 0.25 mm deep standing on the flat at the outer edge, its side tangent to
// the seam's half plane y = 0. The walk of the section stopped at the seam
// after one step (IntWalk_IWalking's passing test in the parameter plane),
// and the common part was empty. It holds 8.32e-4 mm3, as with the torus
// turned 1 degree.
//
// The hole tangent at the seam's vertex: the half torus 60 mm across with
// a tube 16 mm across and a hole 1.9 mm across and 4 mm deep standing on
// the flat, tangent inside its outer edge at (38, 0, 0). The boundary
// search found the touch twice (IntStart_SearchOnBoundaries) and the common
// part was empty. It holds 9.6019 mm3, as with the torus turned 10 degrees.
//
// The boss crossing a spline outline 1e-4 mm before its closing vertex: a
// plate 1 mm thick from a closed cubic outline 2100 mm around over [0, 1]
// and a boss 0.48 mm across on its top at (499.76001, 0). The edge/edge
// step put the crossing on the closing vertex (BOPAlgo_PaveFiller::
// PerformEE) and the fuse was invalid (the side face's wire open). It is
// one valid solid of the plate's and the boss's volume.

#include <cmath>
#include <initializer_list>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The volume by OCCT's plain integration (the adaptive one with 1e-9, as
// port::volume_of has it, gave 143960 of the spline plate's 161284 mm3 in
// DRAW).
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees) {
  if (degrees == 0.0) {
    return shape;
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

TopoDS_Shape half_torus(double major, double minor) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const double reach = major + minor + 1.0;
  const TopoDS_Shape below =
      BRepPrimAPI_MakeBox(gp_Pnt(-reach, -reach, -minor - 1.0), 2.0 * reach, 2.0 * reach, minor + 1.0).Shape();
  return BRepAlgoAPI_Cut(torus, below).Shape();
}

TopoDS_Shape upright_cylinder(double x, double y, double z, double radius, double height) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), gp_Dir(0.0, 0.0, 1.0)), radius, height).Shape();
}

// The volume the tool cuts out of the target (the common part), after a
// valid cut.
double cut_out(const TopoDS_Shape& target, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut cut(target, tool);
  CHECK(cut.IsDone());
  if (!cut.IsDone()) {
    return -1.0;
  }
  CHECK(port::valid(cut.Shape()));
  CHECK(port::count_of(cut.Shape(), TopAbs_SOLID) == 1);
  BRepAlgoAPI_Common common(target, tool);
  CHECK(common.IsDone());
  return common.IsDone() ? volume_of(common.Shape()) : -1.0;
}

void test_notch_on_the_torus_seam() {
  const TopoDS_Shape half = half_torus(500.0, 0.5);
  const TopoDS_Shape notch = upright_cylinder(500.4999964035964, 0.05999999985628757, 0.0, 0.06, 0.25);
  const double at_seam = cut_out(half, notch);
  const double away = cut_out(turned(half, 1.0), notch);
  std::printf("  the notch cuts out %.6e mm3, with the seam turned away %.6e\n", at_seam, away);
  CHECK(at_seam > 8.0e-4 && at_seam < 8.6e-4);
  CHECK(std::abs(at_seam - away) < 1e-5);
}

void test_hole_tangent_at_the_torus_seam_vertex() {
  const TopoDS_Shape half = half_torus(30.0, 8.0);
  const TopoDS_Shape hole = upright_cylinder(37.05, 0.0, 0.0, 0.95, 4.0);
  const double at_seam = cut_out(half, hole);
  const double away = cut_out(turned(half, 10.0), hole);
  std::printf("  the hole cuts out %.6f mm3, with the seam turned away %.6f\n", at_seam, away);
  CHECK(std::abs(at_seam - 9.6019) < 1e-3);
  CHECK(std::abs(at_seam - away) < 1e-4);
}

// The plate 1 mm thick from the closed spline outline (a cubic over [0, 1]
// clamped at both ends, its end poles at (500, 0)).
TopoDS_Shape spline_plate() {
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
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

void test_boss_crossing_the_outline_before_its_closing_vertex() {
  const TopoDS_Shape plate = spline_plate();
  for (const double x : {499.76001, 499.760001}) {
    const TopoDS_Shape boss = upright_cylinder(x, 0.0, 1.0, 0.24, 0.48);
    const double expected = volume_of(plate) + volume_of(boss);
    for (const double degrees : {0.0, 10.0}) {
      BRepAlgoAPI_Fuse fuse(turned(plate, degrees), turned(boss, degrees));
      CHECK(fuse.IsDone());
      if (!fuse.IsDone()) {
        continue;
      }
      const double volume = volume_of(fuse.Shape());
      std::printf("  the boss at x %.6f turned %g: valid %d, %.6f mm3 of %.6f\n", x, degrees,
                  port::valid(fuse.Shape()) ? 1 : 0, volume, expected);
      CHECK(port::valid(fuse.Shape()));
      CHECK(port::count_of(fuse.Shape(), TopAbs_SOLID) == 1);
      CHECK(std::abs(volume - expected) < 1e-6 * expected);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("3037", test_notch_on_the_torus_seam);
MITCAD_PORT_TEST("3037", test_hole_tangent_at_the_torus_seam_vertex);
MITCAD_PORT_TEST("3037", test_boss_crossing_the_outline_before_its_closing_vertex);
