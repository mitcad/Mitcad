// SPDX-License-Identifier: MIT
// Port patch 7800 (mitcad#7800, follow-up of mitcad#7734): a body revolved from a
// section with a round side, one flat end of it moved outwards with sharp joins, so
// that the round face runs on past the start of its turn (u = 0).
//
// The round face lies on a surface of revolution (a torus that meets itself, a
// spindle torus, is one after a revolve; so is an arc of an ellipse, a spline).
// Without the patch its enlarged surface is a B-spline from u = 0 to 2 pi, which has
// no place for a face that goes past 0: the offset is done and not valid, the face
// running round the other way. On half a turn moved out by 0.2 the face is enlarged by
// less than its section with the moved plane needs.
//
// Expected: one valid closed shell of five faces with the volume of the
// calculation. On a spindle torus (0.6 / 1.4, the reported one), on an ellipse and on
// a parabola (a Bezier curve) revolved, with every face offset, the other caller, and
// on a torus that does not meet itself (2 / 1.4), which is right without the patch too.
//
// Port patch 7883 (mitcad#7883): every face out until the inner cylinder is nearly as
// small as the offset (0.6 - 0.28 = 0.32, 0.6 - 0.29 = 0.31), on a quarter and half a
// turn. The round face's offset meets the moved end on that cylinder, 61 and 69 degrees
// past the face's end; without the patch it is enlarged by 59 and the offset is not
// done. The same on a small ring (0.6 / 0.5), and beside a flat wall that does not turn
// with the round face, where the crease of the two runs nearer to the axis on its way.
//
// How near to its axis the surface under an offset is used (mitcad#7966): a body whose
// offset needs it on either side of the former limit, a hundredth of the face's least
// radius, and of the limit of 0.00001.
//
// Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

enum class Side { circle, ellipse, parabola };

// The section: its round side runs from (axis_distance, 0, -depth) to
// (axis_distance + width, 0, 0), as a quarter of a circle or an ellipse or as a
// parabola, both with their lowest point at the start.
struct Section {
  Side side;
  double axis_distance;
  double width;
  double depth;
};

const Section kSpindle{Side::circle, 0.6, 1.4, 1.4};
const Section kRing{Side::circle, 2.0, 1.4, 1.4};
const Section kSmallRing{Side::circle, 0.6, 0.5, 0.5};
const Section kEllipse{Side::ellipse, 0.6, 2.1, 1.4};
const Section kParabola{Side::parabola, 0.6, 1.4, 1.4};

TopoDS_Edge round_side(const Section& section) {
  const gp_Ax2 axes(gp_Pnt(section.axis_distance, 0, 0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0));
  switch (section.side) {
  case Side::circle:
    return BRepBuilderAPI_MakeEdge(gp_Circ(axes, section.depth), 1.5 * kPi, 2.0 * kPi).Edge();
  case Side::ellipse:
    return BRepBuilderAPI_MakeEdge(gp_Elips(axes, section.width, section.depth), 1.5 * kPi, 2.0 * kPi).Edge();
  case Side::parabola:
    break;
  }
  NCollection_Array1<gp_Pnt> poles(1, 3);
  poles.SetValue(1, gp_Pnt(section.axis_distance, 0, -section.depth));
  poles.SetValue(2, gp_Pnt(section.axis_distance + 0.5 * section.width, 0, -section.depth));
  poles.SetValue(3, gp_Pnt(section.axis_distance + section.width, 0, 0));
  return BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge();
}

// The section revolved by `span` about Z; `start` is its flat end at u = 0.
struct Body {
  TopoDS_Shape shape;
  TopoDS_Face start;
};

Body revolved(const Section& section, double span) {
  const gp_Pnt bottom(section.axis_distance, 0, -section.depth);
  const gp_Pnt outermost(section.axis_distance + section.width, 0, 0);
  const gp_Pnt corner(section.axis_distance, 0, 0);
  BRepBuilderAPI_MakeWire outline(round_side(section), BRepBuilderAPI_MakeEdge(outermost, corner).Edge(),
                                  BRepBuilderAPI_MakeEdge(corner, bottom).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revolution(face, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), span);
  return {revolution.Shape(), TopoDS::Face(revolution.FirstShape())};
}

// The volume with the end at u = 0 moved out by `moved`, or with every face (a
// circle's section only), over the section's width: at each radius the body's height
// times its angle, which the planes parallel to its ends open by asin(moved / radius)
// each.
double expected_volume(const Section& section, double span, double moved, bool every) {
  const double width = every ? section.width + moved : section.width;
  const double depth = every ? section.depth + moved : section.depth;
  const double from = every ? std::asin(-moved / width) : 0.0;
  const int steps = 200000;
  const double step = (0.5 * kPi - from) / steps;
  double sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double t = from + (i + 0.5) * step;
    const double radius = section.axis_distance + width * std::sin(t);
    const double below = depth * std::cos(t) * (section.side == Side::parabola ? std::cos(t) : 1.0);
    const double above = every ? std::min(moved, below) : 0.0;
    const double angle = span + (every ? 2.0 : 1.0) * std::asin(moved / radius);
    sum += radius * std::max(0.0, below + above) * angle * width * std::cos(t);
  }
  return sum * step;
}

// The part of `body` on the side of `wall` that the axis' origin is not on.
Body cut_by(const Body& body, const gp_Pln& wall) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wall).Face();
  BRepAlgoAPI_Cut cut(body.shape, BRepPrimAPI_MakeHalfSpace(face, gp_Pnt(0, 0, 0)).Solid());
  TopExp_Explorer solids(cut.Shape(), TopAbs_SOLID);
  CHECK(solids.More());
  return {solids.More() ? solids.Current() : TopoDS_Shape(), TopoDS_Face()};
}

// The spindle torus' quarter turn cut by the wall x - 0.6 y = 0.6, which takes the inner
// cylinder and the other end away.
Body cut_by_a_wall() {
  return cut_by(revolved(kSpindle, 0.5 * kPi), gp_Pln(gp_Pnt(0.6, 0, 0), gp_Dir(1, -0.6, 0)));
}

// The volume of that body with every face moved out: at each radius the height times the
// angle from the moved end, or the wall where it is met first, to the wall.
double expected_volume_at_the_wall(double moved) {
  const double depth = kSpindle.depth + moved;
  const double turned = std::atan(0.6);
  const double nearest = 0.6 * std::cos(turned) - moved;
  const int steps = 200000;
  const double step = (0.6 + depth - nearest) / steps;
  double sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double radius = nearest + (i + 0.5) * step;
    const double below = std::sqrt(std::max(0.0, depth * depth - (radius - 0.6) * (radius - 0.6)));
    const double half = std::acos(nearest / radius);
    const double low = radius > moved ? std::max(-std::asin(moved / radius), -half - turned) : -half - turned;
    sum += radius * (below + std::min(moved, below)) * std::max(0.0, half - turned - low);
  }
  return sum * step;
}

// A quarter of an ellipse of 20 x 2, its lowest point on the axis, turned round and cut by
// the wall x = -1: the part beyond the wall, with a flat top and a round underside. Its
// wall moves towards the axis, and no flat end through the axis is in the way: with every
// face m out the underside is needed to a radius of a little less than 1 - m.
const Section kDish{Side::ellipse, 0.0, 20.0, 2.0};
const double kDishWall = 1.0;

Body dish_beyond_a_wall() {
  const gp_Pln wall(gp_Pnt(-kDishWall, 0, 0), gp_Dir(1, 0, 0));
  return cut_by(revolved(kDish, 2.0 * kPi), wall);
}

// The volume of that body with every face moved out: along the offset of the ellipse, from
// the wall to the top, the height up to the top times the angle beyond the wall.
double expected_volume_of_the_dish(double moved) {
  const double nearest = kDishWall - moved;
  const auto place = [&](double t) {
    const double normal = std::hypot(kDish.depth * std::sin(t), kDish.width * std::cos(t));
    return gp_Pnt(std::sin(t) * (kDish.width + moved * kDish.depth / normal), 0,
                  -std::cos(t) * (kDish.depth + moved * kDish.width / normal));
  };
  const auto first = [](double low, double high, const auto& is_past) {
    for (int i = 0; i < 100; ++i) {
      const double middle = 0.5 * (low + high);
      (is_past(middle) ? high : low) = middle;
    }
    return high;
  };
  const double from = first(0.0, 0.5 * kPi, [&](double t) { return place(t).X() >= nearest; });
  const double to = first(0.5 * kPi, 0.99 * kPi, [&](double t) { return place(t).Z() >= moved; });
  const int steps = 200000;
  double sum = 0.0;
  gp_Pnt before = place(from);
  for (int i = 1; i <= steps; ++i) {
    // (the angle opens as a root at the wall: short steps there)
    const double part = static_cast<double>(i) / steps;
    const gp_Pnt here = place(from + (to - from) * part * part);
    const double radius = 0.5 * (before.X() + here.X());
    const double height = moved - 0.5 * (before.Z() + here.Z());
    sum += radius * height * 2.0 * std::acos(std::min(1.0, nearest / radius)) * (here.X() - before.X());
    before = here;
  }
  return sum;
}

// False where the offset is not done.
bool check_offset_of(const char* what, const Body& body, double moved, bool every, double expected, int faces) {
  std::printf("%s\n", what);
  CHECK(!body.shape.IsNull() && port::valid(body.shape));
  TopoDS_Shape result;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body.shape, every ? moved : 0.0, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection,
                     false, false);
    if (!every) {
      maker.SetOffsetOnFace(body.start, moved);
    }
    maker.MakeOffsetShape();
    if (!maker.IsDone()) {
      std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
      return false;
    }
    result = maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
    CHECK(false);
    return false;
  }
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return true;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  for (TopExp_Explorer shells(result, TopAbs_SHELL); shells.More(); shells.Next()) {
    CHECK(shells.Current().Closed());
  }
  const double volume = port::volume_of(result);
  std::printf("  %d faces; the volume %.5f, expected %.5f\n", port::count_of(result, TopAbs_FACE), volume, expected);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(std::abs(volume - expected) < 1.0e-3);
  CHECK(port::valid(body.shape));
  return true;
}

bool check_offset(const char* what, const Section& section, double span, double moved, bool every) {
  return check_offset_of(what, revolved(section, span), moved, every, expected_volume(section, span, moved, every), 5);
}

void test_end_moved_on_a_spindle_torus() {
  CHECK(check_offset("a quarter turn, its end 0.2 out", kSpindle, 0.5 * kPi, 0.2, false));
  CHECK(check_offset("half a turn, its end 0.1 out", kSpindle, kPi, 0.1, false));
  CHECK(check_offset("half a turn, its end 0.2 out", kSpindle, kPi, 0.2, false));
}

void test_end_moved_on_other_sections() {
  CHECK(check_offset("a quarter turn of an ellipse, its end 0.2 out", kEllipse, 0.5 * kPi, 0.2, false));
  CHECK(check_offset("a quarter turn of a parabola, its end 0.2 out", kParabola, 0.5 * kPi, 0.2, false));
}

void test_every_face_offset() {
  CHECK(check_offset("a quarter turn, all of it 0.1 out", kSpindle, 0.5 * kPi, 0.1, true));
  CHECK(check_offset("a quarter turn, all of it 0.2 out", kSpindle, 0.5 * kPi, 0.2, true));
  // (the arc run on crosses the axis within the enlarged face)
  CHECK(check_offset("a quarter turn, all of it 0.1 in", kSpindle, 0.5 * kPi, -0.1, true));
}

void test_torus_that_does_not_meet_itself() {
  CHECK(check_offset("a quarter turn of a ring, its end 0.2 out", kRing, 0.5 * kPi, 0.2, false));
  CHECK(check_offset("a quarter turn of a ring, all of it 0.1 out", kRing, 0.5 * kPi, 0.1, true));
}

void test_every_face_offset_beside_a_narrow_cylinder() {
  CHECK(check_offset("a quarter turn, all of it 0.28 out", kSpindle, 0.5 * kPi, 0.28, true));
  CHECK(check_offset("a quarter turn, all of it 0.29 out", kSpindle, 0.5 * kPi, 0.29, true));
  // (the round face is enlarged by 60 degrees, and its line round the inner cylinder has a
  // point on the seam: p7883)
  CHECK(check_offset("half a turn, all of it 0.2 out", kSpindle, kPi, 0.2, true));
  CHECK(check_offset("half a turn, all of it 0.28 out", kSpindle, kPi, 0.28, true));
  CHECK(check_offset("half a turn, all of it 0.29 out", kSpindle, kPi, 0.29, true));
  CHECK(check_offset("a quarter turn of a small ring, all of it 0.28 out", kSmallRing, 0.5 * kPi, 0.28, true));
}

void test_every_face_offset_beside_a_wall() {
  CHECK(check_offset_of("cut by a wall, all of it 0.28 out", cut_by_a_wall(), 0.28, true,
                        expected_volume_at_the_wall(0.28), 4));
}

// How near to its axis the surface under an offset is used: to a radius of 0.00001 (the
// patch's header derives it), where it was a hundredth of the face's least radius, here 1.
void test_every_face_offset_nearly_to_the_axis() {
  const auto check_dish = [](const char* what, double moved) {
    return check_offset_of(what, dish_beyond_a_wall(), moved, true, expected_volume_of_the_dish(moved), 3);
  };
  CHECK(check_dish("a dish beyond a wall, all of it 0.989 out: needed to 0.0109", 0.989));
  CHECK(check_dish("all of it 0.991 out: needed to 0.0090", 0.991));
  CHECK(check_dish("all of it 0.99998 out: needed to 0.0000199, just inside the limit", 0.99998));
  // Just outside it: not done, or done and right (the gap is 0.000005), but no wrong body.
  check_dish("all of it 0.999995 out: needed to 0.0000050, just outside the limit", 0.999995);
}

} // namespace

MITCAD_PORT_TEST("7800", test_end_moved_on_a_spindle_torus);
MITCAD_PORT_TEST("7800", test_end_moved_on_other_sections);
MITCAD_PORT_TEST("7800", test_every_face_offset);
MITCAD_PORT_TEST("7800", test_torus_that_does_not_meet_itself);
MITCAD_PORT_TEST("7800", test_every_face_offset_beside_a_narrow_cylinder);
MITCAD_PORT_TEST("7800", test_every_face_offset_beside_a_wall);
MITCAD_PORT_TEST("7800", test_every_face_offset_nearly_to_the_axis);
