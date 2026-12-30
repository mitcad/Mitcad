// SPDX-License-Identifier: MIT
// Port patch 7799 (mitcad#7799, follow-up of mitcad#7734): sharp offsets of a
// box with a round boss or pocket that a flat cuts, and of a step with a boss that
// runs into its wall, the body turned so that the round's axis is off Z.
//
// Without the patch the turned bodies are not done, while the same bodies
// unturned are: of the two parallel lines in which the flat's offset cuts the
// round's, neither had an end where the flat's enlarged offset ends, 1e7 away. The
// line there and the cylinder met 0.002 beside the cylinder, for rounding: that
// intersection (IntAna_IntConicQuad) is checked by itself too.
//
// Expected: one valid closed shell with the faces and the volume of the unturned
// body's offset, which are the calculation's. All with sharp joins
// (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as MitCad's Shell builds its
// cavity; the hollowed body is the other caller (MakeThickSolid).
//
// Every offset has a body of its own: the offset writes into its input.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_JoinType.hxx>
#include <IntAna_IntConicQuad.hxx>
#include <IntAna_Quadric.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);
const double kDeep = 2.5;

TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  const TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// 40 x 40 x 20, its bottom at Z = 0.
TopoDS_Shape box() { return BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 0), gp_Pnt(20, 20, 20)).Shape(); }

// Half a cylinder about Z, the half before the flat at Y = 0, from Z = 10 up.
TopoDS_Shape half_round(double radius) {
  const TopoDS_Shape round =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1)), radius, 30.0).Shape();
  BRepAlgoAPI_Common half(round, BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, 5), gp_Pnt(20, 0, 55)).Shape());
  return half.IsDone() ? solid_of(half.Shape()) : TopoDS_Shape();
}

TopoDS_Shape with_half_a_boss(double radius) {
  BRepAlgoAPI_Fuse fuse(box(), half_round(radius));
  return fuse.IsDone() ? solid_of(fuse.Shape()) : TopoDS_Shape();
}

TopoDS_Shape with_half_a_pocket(double radius) {
  BRepAlgoAPI_Cut cut(box(), half_round(radius));
  return cut.IsDone() ? solid_of(cut.Shape()) : TopoDS_Shape();
}

// The box with a second one on it behind Y = 5, up to Z = 40, and a boss of radius
// 6.1 from its floor to Z = 30, the axis 1 before the wall at Y = 5.
TopoDS_Shape step_with_a_boss_in_its_wall() {
  BRepAlgoAPI_Fuse raised(box(), BRepPrimAPI_MakeBox(gp_Pnt(-20, 5, 20), gp_Pnt(20, 20, 40)).Shape());
  if (!raised.IsDone()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(solid_of(raised.Shape()));
  unify.Build();
  BRepAlgoAPI_Fuse fuse(solid_of(unify.Shape()),
                        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 4, 10), gp_Dir(0, 0, 1)), 6.1, 20.0).Shape());
  return fuse.IsDone() ? solid_of(fuse.Shape()) : TopoDS_Shape();
}

// Turned about the axis (1, 1, 0) through the origin.
TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees) {
  if (shape.IsNull()) {
    return shape;
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 1, 0)), degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// What is left of the half round when its curved wall and its flat both come
// nearer by the offset: the part of a disc past a chord.
double segment_left(double radius) {
  const double left = radius - kDeep;
  return left * left * std::acos(kDeep / left) - kDeep * std::sqrt(left * left - kDeep * kDeep);
}

// The body's offset, or with `open_at` the body hollowed from its face with this
// outward normal at the origin; null where it is not done.
TopoDS_Shape offset_by(double distance, const TopoDS_Shape& body, const gp_Dir* open_at = nullptr) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    int opened = 0;
    for (TopExp_Explorer faces(body, TopAbs_FACE); open_at != nullptr && faces.More(); faces.Next()) {
      const BRepGProp_Face face(TopoDS::Face(faces.Current()));
      double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
      face.Bounds(u1, u2, v1, v2);
      gp_Pnt at;
      gp_Vec outward;
      face.Normal(0.5 * (u1 + u2), 0.5 * (v1 + v2), at, outward);
      if (outward.Magnitude() > 0.0 && gp_Dir(outward).IsEqual(*open_at, 1.0e-6) &&
          std::abs(gp_Vec(gp_Pnt(0, 0, 0), at).Dot(gp_Vec(*open_at))) < 1.0e-6) {
        maker.AddFace(TopoDS::Face(faces.Current()));
        ++opened;
      }
    }
    if (open_at != nullptr) {
      CHECK(opened == 1);
      maker.MakeThickSolid();
    } else {
      maker.MakeOffsetShape();
    }
    if (maker.IsDone()) {
      return maker.Shape();
    }
    std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  return TopoDS_Shape();
}

void check_offset(const char* what, double distance, const TopoDS_Shape& body, int faces, double expected) {
  std::printf("%s\n", what);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const TopoDS_Shape result = offset_by(distance, body);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  for (TopExp_Explorer shells(result, TopAbs_SHELL); shells.More(); shells.Next()) {
    CHECK(shells.Current().Closed());
  }
  const double volume = std::abs(port::volume_of(result));
  std::printf("  %d faces, expected %d; the volume %.4f, expected %.4f\n", port::count_of(result, TopAbs_FACE), faces,
              volume, expected);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(std::abs(volume - expected) < 1.0e-3);
}

const double kBoxInside = 35.0 * 35.0 * 15.0;
const double kBoxOutside = 45.0 * 45.0 * 25.0;

// A cylinder of radius 3.5, its axis turned 33 degrees off Z, and a line square to
// that axis, `far` along it, `beside` from it and starting `before` its nearest point.
void check_line(double far, double beside, double before, int points) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 1, 0)), 33.0 * kPi / 180.0);
  const gp_Cylinder round = gp_Cylinder(gp_Ax3(gp_Pnt(0, 0, 10), gp_Dir(0, 0, 1)), 3.5).Transformed(turn);
  const gp_Lin line = gp_Lin(gp_Pnt(-before, -beside, far), gp_Dir(1, 0, 0)).Transformed(turn);
  const IntAna_IntConicQuad met(line, round);
  std::printf("a line %.0f along the axis, %.1f beside it, from %.0f before it\n", far, beside, before);
  CHECK(met.IsDone());
  if (!met.IsDone()) {
    return;
  }
  CHECK(met.NbPoints() == points);
  for (int i = 1; i <= met.NbPoints(); ++i) {
    const double off = std::abs(gp_Lin(round.Axis()).Distance(met.Point(i)) - 3.5);
    const double half = std::sqrt(3.5 * 3.5 - beside * beside);
    std::printf("  a point at %.9f, %.3g off the cylinder\n", met.ParamOnConic(i) - before, off);
    CHECK(off < 1.0e-7);
    CHECK(std::abs(std::abs(met.ParamOnConic(i) - before) - half) < 1.0e-7);
  }
}

// The cylinder's own frame is taken from 4.4 m from the origin on: a line on either
// side of that, at the enlarged offsets' end, and one that starts far from the axis.
void test_line_and_cylinder_far_from_the_origin() {
  check_line(4000.0, 2.5, 0.0, 2);
  check_line(5000.0, 2.5, 0.0, 2);
  check_line(1.0e7, 2.5, 0.0, 2);
  check_line(-1.0e7, 2.5, 0.0, 2);
  check_line(1000.0, 2.5, 1.0e7, 2);
  check_line(1.0e7, 3.6, 0.0, 0);
}

// The boss's offset stands 20 high on the box's.
void test_half_a_boss_turned() {
  const double expected = kBoxInside + 20.0 * segment_left(6.0);
  check_offset("half a boss of radius 6, 2.5 inside, unturned", -kDeep, with_half_a_boss(6.0), 9, expected);
  for (const double degrees : {5.0, 33.0, 90.0}) {
    std::printf("turned %.0f degrees: ", degrees);
    check_offset("the same", -kDeep, turned(with_half_a_boss(6.0), degrees), 9, expected);
  }
}

// The flat's offset only just reaches the boss's: the two lines 1.4 apart.
void test_half_a_boss_whose_offsets_just_meet() {
  check_offset("half a boss of radius 5.1, 2.5 inside, turned", -kDeep, turned(with_half_a_boss(5.1), 33.0), 9,
               kBoxInside + 20.0 * segment_left(5.1));
}

// The boss's offset, of radius 3.6, stands 10 high on the floor's and runs into the
// wall's at Y = 7.5.
void test_boss_in_a_wall_turned() {
  const double past = 3.6 * 3.6 * std::acos(3.5 / 3.6) - 3.5 * std::sqrt(3.6 * 3.6 - 3.5 * 3.5);
  check_offset("a boss of radius 6.1 in a wall, 2.5 inside, turned", -kDeep, turned(step_with_a_boss_in_its_wall(), 33.0),
               11, kBoxInside + 35.0 * 10.0 * 20.0 + 10.0 * (kPi * 3.6 * 3.6 - past));
}

// The pocket's offset is 10 deep, from Z = 12.5 to 22.5.
void test_half_a_pocket_turned() {
  check_offset("half a pocket of radius 6, 2.5 outside, turned", kDeep, turned(with_half_a_pocket(6.0), 33.0), 9,
               kBoxOutside - 10.0 * segment_left(6.0));
}

// The turned body hollowed from its bottom, 2.5 thick.
void test_hollow_under_half_a_boss_turned() {
  std::printf("the turned body with half a boss of radius 6 hollowed from below\n");
  const TopoDS_Shape body = turned(with_half_a_boss(6.0), 33.0);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const double whole = port::volume_of(body);
  const gp_Dir down = gp_Dir(0, 0, -1).Rotated(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 1, 0)), 33.0 * kPi / 180.0);
  const TopoDS_Shape result = offset_by(-kDeep, body, &down);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  const double cavity = whole - std::abs(port::volume_of(result));
  const double expected = 35.0 * 35.0 * 17.5 + 20.0 * segment_left(6.0);
  std::printf("  the cavity %.4f, expected %.4f\n", cavity, expected);
  CHECK(std::abs(cavity - expected) < 1.0e-3);
}

} // namespace

MITCAD_PORT_TEST("7799", test_line_and_cylinder_far_from_the_origin);
MITCAD_PORT_TEST("7799", test_half_a_boss_turned);
MITCAD_PORT_TEST("7799", test_half_a_boss_whose_offsets_just_meet);
MITCAD_PORT_TEST("7799", test_boss_in_a_wall_turned);
MITCAD_PORT_TEST("7799", test_half_a_pocket_turned);
MITCAD_PORT_TEST("7799", test_hollow_under_half_a_boss_turned);
