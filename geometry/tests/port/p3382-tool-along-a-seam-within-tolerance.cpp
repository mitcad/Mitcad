// SPDX-License-Identifier: MIT
// Port patch 3382: a tool running along a face's seam within tolerance
// (mitcad#3382, follow-up of mitcad#3157), OCCT alone.
//
// The hole along a rounded cylinder's seam: a cylinder 1200 mm across and
// 2400 tall about Z, its top edge rounded with 60 mm, and a hole 140 mm
// across and 600 deep from z = 1800 at x = 529.9999999, leaving a wall of
// 1e-7 mm to the side on its seam (the half plane y = 0, x > 0). The face/
// face step ends the two halves of the hole's section with the rounding
// 0.0035 mm up the rounding's seam, where both the hole's seam and the
// rounding's seam lie within 1e-7 of each other; both seams were split
// there and stayed two edges, the hole's face and the rounding's face each
// took the other's piece as its seam on one side, and the cut came out
// invalid (a shell turned the wrong way, 4589017 mm3 larger than the body).
// The pave blocks bounded by a vertex of the face/face step are now checked
// for coincidence as the earlier ones are: the cut is valid and removes
// 9177423.81 mm3, as with the hole turned 10 degrees about the axis.
//
// The notch across a spline plate's closing point: a plate 1 mm thick from
// a closed cubic outline 2100 mm around over [0, 1], closing at (500, 0),
// and a notch 0.48 mm across and 0.5 deep centred on the outline beside the
// closing point so that the closing point lies 1.4e-6 mm inside it (as the
// stress corpus placed it). The notch's lower circle crosses the plate's
// side face 1.4e-6 mm from its seam; the edge/face step took the crossing
// for one on the face's boundary (the face's classifier, working in the
// outline's parameter, puts it ON), the circle was not split there and the
// notch's face could not be built (an invalid cut, its wires crossing). A
// crossing farther than tolerance from every edge of the face in 3D is now
// inside: the cut is valid and removes 0.0450919 mm3, as the notch moved
// 1e-5 mm off the closing point does.

#include <cmath>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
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

TopoDS_Shape upright_cylinder(double x, double y, double z, double radius, double height) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), gp_Dir(0.0, 0.0, 1.0)), radius, height).Shape();
}

TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// The volume the tool cuts out of the target (the common part), after a
// valid cut of one solid; -1 when the cut is not done.
double cut_out(const TopoDS_Shape& target, const TopoDS_Shape& tool, const char* what) {
  BRepAlgoAPI_Cut cut(target, tool);
  CHECK(cut.IsDone());
  if (!cut.IsDone()) {
    return -1.0;
  }
  const bool is_valid = port::valid(cut.Shape());
  const int solids = port::count_of(cut.Shape(), TopAbs_SOLID);
  BRepAlgoAPI_Common common(target, tool);
  CHECK(common.IsDone());
  const double removed = common.IsDone() ? port::volume_of(common.Shape()) : -1.0;
  std::printf("  %s: valid %d, %d solid(s), cuts out %.7f mm3\n", what, is_valid ? 1 : 0, solids, removed);
  CHECK(is_valid);
  CHECK(solids == 1);
  return removed;
}

// The cylinder 1200 mm across and 2400 tall, its top edge rounded with 60.
TopoDS_Shape rounded_cylinder() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(600.0, 2400.0).Shape();
  return port::rounded(cylinder,
                       port::edges_where(cylinder, [](const gp_Pnt& p) { return std::abs(p.Z() - 2400.0) < 1e-6; }),
                       60.0);
}

void test_hole_along_the_seam_of_a_rounded_cylinder() {
  const TopoDS_Shape body = rounded_cylinder();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const TopoDS_Shape hole = upright_cylinder(529.9999999, 0.0, 1800.0, 70.0, 600.0);
  const double on_seam = cut_out(body, hole, "the hole on the seam");
  const double away = cut_out(body, turned(hole, 10.0), "the hole turned 10 degrees");
  CHECK(std::abs(away - 9177423.81) < 0.1);
  CHECK(std::abs(on_seam - away) < 0.01);
}

// The plate 1 mm thick from the closed spline outline (a cubic over [0, 1]
// clamped at both ends, its end poles at (500, 0)), as port patch 3037's
// test builds it.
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

void test_notch_across_the_closing_point_of_a_spline_plate() {
  const TopoDS_Shape plate = spline_plate();
  // The notch's centre on the outline 0.24 mm from the closing point, the
  // closing point 1.4e-6 mm inside it; and moved 1e-5 mm farther off.
  const double cx = 499.97444847966585;
  const double cy = 0.23863456950699194;
  const double reach = std::hypot(cx - 500.0, cy);
  const double off = (0.24 + 1e-5) / reach;
  const double across =
      cut_out(plate, upright_cylinder(cx, cy, 0.5, 0.24, 0.5), "the notch across the closing point");
  const double clear = cut_out(plate, upright_cylinder(500.0 + (cx - 500.0) * off, cy * off, 0.5, 0.24, 0.5),
                               "the notch 1e-5 mm off it");
  CHECK(std::abs(clear - 0.0450919) < 1e-6);
  CHECK(std::abs(across - clear) < 1e-6);
}

} // namespace

MITCAD_PORT_TEST("3382", test_hole_along_the_seam_of_a_rounded_cylinder);
MITCAD_PORT_TEST("3382", test_notch_across_the_closing_point_of_a_spline_plate);
