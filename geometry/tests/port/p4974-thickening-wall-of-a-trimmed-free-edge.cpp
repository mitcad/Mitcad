// SPDX-License-Identifier: MIT
// Port patch 4974 (mitcad#4974, follow-up of mitcad#4913): the walls the
// thickening makes by thrusections along the free edges of the faces it
// thickens take each edge's curve on them in the range the thrusection gave
// it; and where two such free edges meet a crease at a few degrees and their
// offsets end apart on the crease's offset, the two ends stay apart and a
// face closes the gap between the walls (the second test, below); and
// BRepLib::ExtendFace extends a face on a spline periodic in a direction
// round its whole period there (the third test, below).
//
// An L of a floor 10 x 20 x 1 and a wall 1 x 20 x 10 (the concave edge at
// x = 1, z = 1), its end at y = 0 cut by a cylinder of 25 whose axis is
// tilted 75 degrees from Z towards X: the floor's top and the wall's inner
// face end there in arcs of ellipses. Those two faces as one shell,
// thickened by -0.1 (BRepOffset_MakeOffset, skin, intersection join,
// thickening, tolerance 1e-6), as Offset Face across seams makes its cells
// (geometry/src/faceops.cpp, cell_of). The new crease meets the arcs'
// offsets elsewhere than the old one meets the arcs, so the offsets'
// ranges differ from the arcs'. The walls along the arcs are thrusections,
// whose U range GeomFill_Profiler takes from the curve with the larger
// range and maps both curves onto; MakeMissingWalls put the curves on them
// as the lines U = t of the curves' own parameters, and the sides from
// their ends off the surface. Expected: one valid solid of about 0.1 times
// the faces' area (the crease's strip adds a little), its tolerances below
// a tenth of the distance.

#include <cmath>
#include <cstdio>
#include <utility>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The L with its end cut by the tilted cylinder.
TopoDS_Shape cut_l() {
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 10.0, 20.0, 1.0).Shape();
  const TopoDS_Shape wall = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 1.0, 20.0, 10.0).Shape();
  BRepAlgoAPI_Fuse fuse(floor, wall);
  CHECK(fuse.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  const double tilt = 75.0 * kPi / 180.0;
  const gp_Ax2 axis(gp_Pnt(-20.0, -22.0, -5.0), gp_Dir(std::sin(tilt), 0.0, std::cos(tilt)),
                    gp_Dir(std::cos(tilt), 0.0, -std::sin(tilt)));
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(axis, 25.0, 100.0).Shape();
  BRepAlgoAPI_Cut cut(unify.Shape(), cylinder);
  CHECK(cut.IsDone());
  return cut.Shape();
}

void test_thickened_faces_ending_in_ellipses() {
  const TopoDS_Shape body = cut_l();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  int faces = 0;
  double area = 0.0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    const gp_Pnt centre = props.CentreOfMass();
    const bool floor_top = std::abs(centre.Z() - 1.0) < 1e-6 && centre.X() > 1.0;
    const bool wall_inside = std::abs(centre.X() - 1.0) < 1e-6 && centre.Z() > 1.0;
    if (floor_top || wall_inside) {
      builder.Add(shell, it.Current());
      ++faces;
      area += props.Mass();
    }
  }
  CHECK(faces == 2);
  BRepOffset_MakeOffset maker;
  maker.Initialize(shell, -0.1, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, true, false);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "thickening: %s\n", failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape cell = maker.Shape();
  const double volume = std::abs(port::volume_of(cell));
  const double tolerance = port::max_tolerance(cell);
  std::printf("the faces' area %.4f, the cell: %d solids, valid %s, volume %.4f (0.1 times the area %.4f), "
              "largest tolerance %.6f\n",
              area, port::count_of(cell, TopAbs_SOLID), port::valid(cell) ? "yes" : "no", volume, 0.1 * area,
              tolerance);
  CHECK(port::count_of(cell, TopAbs_SOLID) == 1);
  CHECK(port::valid(cell));
  CHECK_NEAR_TOL(volume, 0.1 * area, 0.02);
  CHECK(tolerance < 0.01);
}

// The second part of the patch: a crease whose faces' free edges meet it at
// a few degrees at its end. An L of a floor (z from -1 to 0, x from -1 to 1)
// and a wall (x from -1 to 0, z from -1 to 1), 25 long along Y, the concave
// edge at x = 0, z = 0, cut at its end by the plane x + 0.15 y + 2 z = 0
// through the edge's end at the origin: the floor's top ends there in a line
// 8.5 degrees from the edge, the wall's inner face in one 4.3 degrees from
// it. Thickened by -0.1, the offsets of those two lines meet the new crease
// at y = 0.67 and y = 1.33: the floor's offset face ends at the first, the
// wall's runs on to the second. The thickening made one vertex of the two,
// of a tolerance of a third of that distance (the loops joined the floor's
// two ends), and the cell cut from the body took nothing. Now the crease's
// offset is cut at the floor's end, the wall's face keeps the piece past it,
// and a face from the edge's end across the gap closes the walls along the
// two lines. Expected: one valid solid of the two slabs and the corner strip
// along the crease (0.1 times the area plus 0.01 times the 20 long crease),
// its tolerances below a tenth of the distance, which the cut takes from the
// body whole.
TopoDS_Shape oblique_l() {
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -20.0, -1.0), 2.0, 25.0, 1.0).Shape();
  const TopoDS_Shape wall = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -20.0, -1.0), 1.0, 25.0, 2.0).Shape();
  BRepAlgoAPI_Fuse fuse(floor, wall);
  CHECK(fuse.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  const gp_Dir normal(1.0, 0.15, 2.0);
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), normal), -50.0, 50.0, -50.0, 50.0);
  const TopoDS_Shape half = BRepPrimAPI_MakePrism(plane, gp_Vec(normal) * 100.0).Shape();
  BRepAlgoAPI_Cut cut(unify.Shape(), half);
  CHECK(cut.IsDone());
  return cut.Shape();
}

void test_thickened_faces_ending_at_a_few_degrees_to_their_crease() {
  const TopoDS_Shape body = oblique_l();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  int faces = 0;
  double area = 0.0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    const gp_Pnt centre = props.CentreOfMass();
    const bool floor_top = std::abs(centre.Z()) < 1e-6 && centre.X() > 0.1;
    const bool wall_inside = std::abs(centre.X()) < 1e-6 && centre.Z() > 0.1;
    if (floor_top || wall_inside) {
      builder.Add(shell, it.Current());
      ++faces;
      area += props.Mass();
    }
  }
  CHECK(faces == 2);
  // The faces with edges and vertices of their own, as Offset Face across
  // seams gives them (cell_of): the body keeps its tolerances.
  BRepBuilderAPI_Copy apart(shell, false);
  BRepOffset_MakeOffset maker;
  maker.Initialize(apart.Shape(), -0.1, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, true, false);
  try {
    OCC_CATCH_SIGNALS
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "thickening: %s\n", failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const TopoDS_Shape cell = maker.Shape();
  const double volume = std::abs(port::volume_of(cell));
  const double expected = 0.1 * area + 0.01 * 20.0;
  const double tolerance = port::max_tolerance(cell);
  BRepAlgoAPI_Cut cut(body, cell);
  CHECK(cut.IsDone());
  const double taken =
      cut.IsDone() ? std::abs(port::volume_of(body)) - std::abs(port::volume_of(cut.Shape())) : 0.0;
  std::printf("the faces' area %.4f, the cell: %d solids, valid %s, volume %.4f (expected %.4f), largest "
              "tolerance %.6f; the cut takes %.4f\n",
              area, port::count_of(cell, TopAbs_SOLID), port::valid(cell) ? "yes" : "no", volume, expected,
              tolerance, taken);
  CHECK(port::count_of(cell, TopAbs_SOLID) == 1);
  CHECK(port::valid(cell));
  CHECK_NEAR_TOL(volume, expected, 0.01);
  CHECK(tolerance < 0.01);
  CHECK_NEAR_TOL(taken, volume, 0.001);
}

// A face on a spline periodic in U (a cylinder of 2 round Z, 10 high, as a
// spline closed round its axis and made periodic), the part of it between
// `u_first` and `u_last` and between 2 and 8 high, extended by 1 at every
// boundary (BRepLib::ExtendFace, as BOPAlgo_RemoveFeatures extends the
// faces around a gap). Returns the extended face's U and V ranges.
struct Ranges {
  double u_min = 0.0, u_max = 0.0, v_min = 0.0, v_max = 0.0, period = 0.0;
  bool valid = false;
};

Ranges extended_on_periodic_spline(double u_first_of_period, double u_last_of_period) {
  Ranges out;
  const occ::handle<Geom_CylindricalSurface> cylinder = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 2.0);
  const occ::handle<Geom_RectangularTrimmedSurface> round =
      new Geom_RectangularTrimmedSurface(cylinder, 0.0, 2.0 * kPi, 0.0, 10.0);
  const occ::handle<Geom_BSplineSurface> spline = GeomConvert::SurfaceToBSplineSurface(round);
  CHECK(spline->IsUClosed());
  if (!spline->IsUClosed()) {
    return out;
  }
  spline->SetUPeriodic();
  CHECK(spline->IsUPeriodic());
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  spline->Bounds(u0, u1, v0, v1);
  out.period = spline->UPeriod();
  const double u_first = u0 + u_first_of_period * out.period;
  const double u_last = u0 + u_last_of_period * out.period;
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(spline, u_first, u_last, 2.0, 8.0, 1e-7).Face();
  TopoDS_Face extended;
  BRepLib::ExtendFace(face, 1.0, true, true, true, true, extended);
  BRepTools::UVBounds(extended, out.u_min, out.u_max, out.v_min, out.v_max);
  out.valid = port::valid(extended);
  std::printf("a face on the periodic spline from %.4f to %.4f of its period %.4f, extended: U %.4f to %.4f, "
              "V %.4f to %.4f, valid %s\n",
              u_first, u_last, out.period, out.u_min, out.u_max, out.v_min, out.v_max, out.valid ? "yes" : "no");
  // The face's own middle stays inside the extended face, off its seam.
  const double middle = 0.5 * (u_first + u_last);
  const double into = std::fmod(middle - out.u_min + 4.0 * out.period, out.period);
  CHECK(into > 0.25 * (u_last - u_first) && into < out.period - 0.25 * (u_last - u_first));
  return out;
}

// The third part (BRepLib::ExtendFace): a face on a spline periodic in a
// direction is extended round the whole period there, as a spline is to its
// own bounds and beyond in a direction where it is not periodic; it was left
// as the face had it, and a gap beside such a face (a wall at a rolling
// ball's blend made as such a spline) could not be filled.
void test_face_on_periodic_spline_extended_round_its_period() {
  for (const std::pair<double, double>& part : {std::pair<double, double>(0.1, 0.3),  // inside the period
                                                std::pair<double, double>(0.9, 1.1)}) { // across the seam
    const Ranges ranges = extended_on_periodic_spline(part.first, part.second);
    CHECK(ranges.valid);
    CHECK_NEAR_TOL(ranges.u_max - ranges.u_min, ranges.period, 1e-6);
    CHECK(ranges.v_min < 2.0 - 0.5 && ranges.v_max > 8.0 + 0.5);
  }
}

} // namespace

MITCAD_PORT_TEST("4974", test_face_on_periodic_spline_extended_round_its_period);
MITCAD_PORT_TEST("4974", test_thickened_faces_ending_in_ellipses);
MITCAD_PORT_TEST("4974", test_thickened_faces_ending_at_a_few_degrees_to_their_crease);
