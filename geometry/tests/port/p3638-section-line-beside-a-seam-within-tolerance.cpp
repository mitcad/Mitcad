// SPDX-License-Identifier: MIT
// Port patch 3638: a cut whose section with a face runs 1e-6 mm beside the
// face's seam (mitcad#3638, follow-up of mitcad#3382 and mitcad#3620), OCCT
// alone.
//
// A plate 1 mm thick from a closed cubic outline 2100 mm around over
// [0, 1], closing at (500, 0) (the seam of its side face), and a notch
// 0.48 mm across and 0.5 deep centred on the outline 0.24 mm from the
// closing point, moved off it so that the closing point lies 1e-6 mm
// outside the notch. The notch's side meets the plate's side along two
// vertical lines; the one beside the seam lies 9.35e-10 of the outline's
// parameter from it. The face/face step's walk took every point within
// 1e-9 of a parameter bound for one on the border and locked it onto the
// seam, where no solution lies, and dropped the line: the cut was invalid
// (before port patch 3382, valid with the whole notch taken out). Found,
// the section (its tolerance 5e-6) lies within its tolerance of the seam's
// upper part and must become that part: the edge/face step kept no
// distance between the seam and the notch's side (a line parallel to a
// cylinder's axis), so the seam was not handed to the post treatment that
// splits it where the section ends, and the section stayed a second edge
// crossing the seam in the side face's wire; 2e-6 mm beside the seam the
// shared part got no second pcurve a period away and the cut came out
// empty; 5e-7 mm beside it the whole seam was taken for the section and the
// whole notch cut away. With the patch, cut non-destructively as MitCad
// cuts, the cut is valid and removes what the notch 1e-5 mm off the closing
// point removes, 0.0450919 mm3, the notch's common part with the plate the
// same; so do the notch's other places from 1e-5 mm outside to 1e-5 mm
// inside the closing point.

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The plate 1 mm thick from the closed spline outline (a cubic over [0, 1]
// clamped at both ends, its end poles at (500, 0)), as port patch 3382's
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
  const occ::handle<Geom_BSplineCurve> outline = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(outline).Edge()).Wire();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// The notch 0.48 mm across and 0.5 deep from the plate's top, its centre on
// the outline 0.24 mm from the closing point and moved off it so that the
// closing point lies `outside` mm outside the notch (inside when negative).
TopoDS_Shape notch(double outside) {
  // The centre that leaves the closing point 1.4e-6 mm inside the notch
  // (the stress corpus's placement, port patch 3382's test).
  const double cx = 499.97444847966585;
  const double cy = 0.23863456950699194;
  const double reach = std::hypot(cx - 500.0, cy);
  const double off = (0.24 + outside) / reach;
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(500.0 + (cx - 500.0) * off, cy * off, 0.5), gp_Dir(0.0, 0.0, 1.0)),
                                  0.24, 0.5)
      .Shape();
}

// The boolean as MitCad runs it (geometry/src/boolean.cpp): non-destructive,
// so that no run widens the plate's tolerances for the next one.
TopoDS_Shape operation(BRepAlgoAPI_BooleanOperation& op, const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  op.SetArguments(objects);
  op.SetTools(tools);
  op.SetNonDestructive(true);
  op.SetRunParallel(true);
  op.Build();
  CHECK(op.IsDone());
  return op.IsDone() ? op.Shape() : TopoDS_Shape();
}

// The volume of a shape within a box 2 mm across about the closing point,
// from below the plate to above it (the whole plate's 1.6e5 mm3 are
// integrated less exactly than the notch's 0.045 mm3).
double about_the_closing_point(const TopoDS_Shape& shape) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(499.0, -1.0, -1.0), gp_Pnt(501.0, 1.0, 2.0)).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape inside = operation(common, shape, box);
  return inside.IsNull() ? -1.0 : port::volume_of(inside);
}

// What a valid cut of the notch takes out of the plate near the closing
// point (-1 when the cut is not done); the notch's common part with the
// plate must be the same.
double removed_by(const TopoDS_Shape& plate, double plate_there, double outside) {
  BRepAlgoAPI_Cut cut;
  const TopoDS_Shape left = operation(cut, plate, notch(outside));
  if (left.IsNull()) {
    return -1.0;
  }
  const bool is_valid = port::valid(left);
  const int solids = port::count_of(left, TopAbs_SOLID);
  const double removed = plate_there - about_the_closing_point(left);
  BRepAlgoAPI_Common common;
  const TopoDS_Shape shared = operation(common, plate, notch(outside));
  const double common_volume = shared.IsNull() ? -1.0 : port::volume_of(shared);
  std::printf("  the closing point %g mm outside the notch: valid %d, %d solid(s), removes %.7f mm3, "
              "the common part %.7f mm3\n",
              outside, is_valid ? 1 : 0, solids, removed, common_volume);
  CHECK(is_valid);
  CHECK(solids == 1);
  CHECK(std::abs(common_volume - removed) < 1e-6);
  return removed;
}

void test_notch_with_the_closing_point_just_outside() {
  const TopoDS_Shape plate = spline_plate();
  const double plate_there = about_the_closing_point(plate);
  const double clear = removed_by(plate, plate_there, 1e-5);
  CHECK(std::abs(clear - 0.0450919) < 1e-6);
  const double just_outside = removed_by(plate, plate_there, 1e-6);
  CHECK(std::abs(just_outside - clear) < 1e-6);
}

// The places the OCCT lab's case 3638-notch-places-cut-non-destructively
// runs: before the patch 7e-7 to 4e-6 mm outside were invalid, 5e-7 mm
// outside took out the whole notch (0.0904779 mm3) and 1e-6 mm inside left
// no solid.
void test_notch_places_about_the_closing_point() {
  const TopoDS_Shape plate = spline_plate();
  const double plate_there = about_the_closing_point(plate);
  const double clear = removed_by(plate, plate_there, 1e-5);
  for (const double outside : {4e-6, 3e-6, 2e-6, 1.5e-6, 7e-7, 5e-7, 2e-7, 0.0, -1e-6, -3e-6, -1e-5}) {
    const double removed = removed_by(plate, plate_there, outside);
    CHECK(std::abs(removed - clear) < 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("3638", test_notch_with_the_closing_point_just_outside);
MITCAD_PORT_TEST("3638", test_notch_places_about_the_closing_point);
