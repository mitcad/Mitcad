// SPDX-License-Identifier: MIT
// Port patch 4164 (mitcad#2968, mitcad#4164; the acid tests' acid-9 stage
// 5 with the ball's seam turned): where the section of two offset faces
// comes in pieces split at the seam of one face's periodic surface and the
// edge between the faces does not cross the seam, the run of pieces is kept,
// not only the piece along the edge up to the seam. And where the seam
// splits the edge into a long and a short edge near a corner, the short
// edge's image is sorted out: the run past the seam where the corner moves
// there, the long edge's piece shared where the short edge's offset
// vanishes.
//
// A ruled loft from a 40 x 40 square at z 0 to the same square turned 45
// degrees about z at z 100 (four twisted faces), cut by a ball of radius 55
// centred at (0, 0, 50), which trims its eight corners; the faces on the
// same surface merged (14 faces). Offset 1 inside with sharp joins
// (BRepOffset_MakeOffset, Skin, tolerance 1e-6), the top face as the others
// and moved out 0.25 instead, as the cavity of MitCad's Shell moves a
// removed face. With the top moved out the ball's seam is turned about z by 25
// degrees (with the top as the others 20 is in port patch 2968's test). At 20
// and 25 the seam is clear of every edge, but the corner of the moved top face
// with a twisted face and the ball's patch beside them moves along those two
// faces' section past the seam, and the section was cut there: their offsets
// got no loop and the offset was not done. The turns 15, 30 and 60
// (mitcad#4164): the seam passes near a corner of a patch (15: the top patch's
// corner with a twisted face and the top; 30 and 60: a bottom patch's corner
// with a twisted face and the bottom) and splits the patch's edge with the
// twisted face there into a long edge and one under 0.4 mm. The short edge's
// offset vanishes (the corner of the offsets lies behind the seam vertex's
// foot on the section), or, at 15 with the top moved out, its corner moves
// along the section past the seam. Before, the short edge got a copy of the
// long edge's piece, the two met at the seam vertex's foot past the corner and
// overlapped (30 not done, 60 invalid, 15 closed invalid), and at 15 with the
// top moved out the piece past the seam was missing (not done). Tested: 15
// both ways, 30 with the top as the others. (-30 is the same body as 60, a
// quarter turn on: not repeated.) Expected for each: done, one valid closed
// shell of 14 faces, and the volume of the same offset at turn 0 (the same
// body).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 1.0;
constexpr double kPush = 0.25;

// The ruled loft between the squares.
TopoDS_Shape tower() {
  const double h = 20.0 * std::sqrt(2.0);
  BRepBuilderAPI_MakePolygon bottom(gp_Pnt(20, 20, 0), gp_Pnt(-20, 20, 0), gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 0),
                                    true);
  BRepBuilderAPI_MakePolygon top(gp_Pnt(0, h, 100), gp_Pnt(-h, 0, 100), gp_Pnt(0, -h, 100), gp_Pnt(h, 0, 100), true);
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(bottom.Wire());
  loft.AddWire(top.Wire());
  loft.Build();
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

// The loft cut by the ball, its seam turned `degrees` about z, faces on
// the same surface merged; null where the boolean fails.
TopoDS_Shape body(double degrees) {
  const TopoDS_Shape loft = tower();
  if (loft.IsNull()) {
    return TopoDS_Shape();
  }
  const double a = degrees * kPi / 180.0;
  const gp_Ax2 frame(gp_Pnt(0, 0, 50), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  BRepAlgoAPI_Common common(loft, BRepPrimAPI_MakeSphere(frame, 55.0).Shape());
  if (!common.IsDone() || common.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(common.Shape());
  unify.Build();
  return unify.Shape();
}

// Whether the face lies in the plane z = 100 (the top).
bool is_top(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return std::abs(z0 - 100.0) < 1e-3 && std::abs(z1 - 100.0) < 1e-3;
}

// The body with the ball's seam turned `degrees`, checked; null where it
// failed.
TopoDS_Shape checked_body(double degrees) {
  const TopoDS_Shape shape = body(degrees);
  CHECK(!shape.IsNull());
  if (!shape.IsNull()) {
    CHECK(port::valid(shape));
    CHECK(port::count_of(shape, TopAbs_FACE) == 14);
  }
  return shape;
}

// The body `turned` offset 1 inside with sharp joins, its top face moved out
// by `push` instead where `push` is not 0; its volume, checked (0 where it
// failed). Of a copy: the offset may widen its input's tolerances.
double offset_volume(const TopoDS_Shape& turned, double degrees, double push) {
  if (turned.IsNull()) {
    return 0.0;
  }
  char label[80];
  std::snprintf(label, sizeof label, "seam at %g degrees, top out %g", degrees, push);
  const TopoDS_Shape shape = BRepBuilderAPI_Copy(turned).Shape();
  BRepOffset_MakeOffset maker;
  int tops = 0;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(shape, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    if (push != 0.0) {
      for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
        if (is_top(faces.Current())) {
          maker.SetOffsetOnFace(TopoDS::Face(faces.Current()), push);
          ++tops;
        }
      }
      CHECK(tops == 1);
    }
    maker.MakeOffsetShape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the offset raised '%s'\n", label, failure.what());
    CHECK(false);
    return 0.0;
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s: the offset not done: error %d\n", label, static_cast<int>(maker.Error()));
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return 0.0;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 14);
  const double v = std::abs(port::volume_of(result));
  std::printf("%s: %.4f mm3\n", label, v);
  return v;
}

// The same body every time: the same volume as at turn 0 (within 1e-5 of it).
void check_volume(double volume, double at_zero) { CHECK(std::abs(volume - at_zero) <= 1e-5 * at_zero); }

void test_section_run_past_a_ball_seam() {
  const TopoDS_Shape unturned = checked_body(0.0);
  const double closed = offset_volume(unturned, 0.0, 0.0);
  const double pushed = offset_volume(unturned, 0.0, kPush);
  CHECK(closed > 1.0e5);
  CHECK(pushed > 1.0e5);
  const TopoDS_Shape turned = checked_body(15.0);
  check_volume(offset_volume(turned, 15.0, 0.0), closed);
  check_volume(offset_volume(turned, 15.0, kPush), pushed);
  check_volume(offset_volume(checked_body(30.0), 30.0, 0.0), closed);
  check_volume(offset_volume(checked_body(25.0), 25.0, kPush), pushed);
}

} // namespace

MITCAD_PORT_TEST("4164", test_section_run_past_a_ball_seam);
