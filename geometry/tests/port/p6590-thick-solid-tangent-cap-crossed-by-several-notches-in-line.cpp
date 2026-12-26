// SPDX-License-Identifier: MIT
// Port patch 6590 (mitcad#6590, follow-up of mitcad#6515 and of patches 4166
// and 4372): a removed face met only tangentially all round, crossed by the
// offsets of several notches whose walls lie in one plane.
//
// Port test 4166's block (60 x 40 x 25, its top edges rounded 4, the top
// removed, walls 2 inside) with more than one of its notches, 4.8 wide and
// 12.5 deep across a rounded edge, the back wall within the rounding's
// reach. The offsets of a notch's back wall and sides cross the top in
// sections running over the whole of it. Two notches on one side have their
// back walls in one plane, two opposite each other their sides: the sections
// lie on one line, each took the vertices of both notches and was trimmed
// from the first to the last, across the opening between them, and the thick
// solid was not done. Expected: one valid solid, the wall of the block
// without notches and what each notch alone adds to it, with sharp joins and
// with arcs.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// A notch centred at x, on the side at y 20 or on the one at y -20.
struct Notch {
  double x;
  bool far_side;
};

// What mitred roundings of radius r take along the top edges of a box whose
// top is a x b (port test 4166).
double rounded_away(double a, double b, double r) {
  const double centroid = r * (10.0 - 3.0 * kPi) / (12.0 - 3.0 * kPi);
  return r * r * (1.0 - 0.25 * kPi) * (2.0 * (a + b) - 8.0 * centroid);
}

// The integral of f from a to b, which may have the slope of a square root
// at either end: the points crowd there. Simpson's rule over the angle, whose
// sine is 0 at both ends.
template <typename F> double integral(double a, double b, const F& f) {
  constexpr int kSteps = 400;
  double sum = 0.0;
  for (int i = 1; i < kSteps; ++i) {
    const double t = kPi * i / kSteps;
    sum += (i % 2 == 0 ? 2.0 : 4.0) * f(a + 0.5 * (b - a) * (1.0 - std::cos(t))) * std::sin(t);
  }
  return sum * 0.5 * (b - a) * kPi / (3.0 * kSteps);
}

// What a notch with its back wall at y = back adds to the wall: the part of
// the cavity it takes away less its own volume.
double added_by_a_notch(double back, GeomAbs_JoinType join) {
  // The notch: its section below the rounding (axis y 16, z 21) and the part
  // of the rounding's quarter disc past the back wall.
  const double s = back - 16.0;
  const double quarter_past = 4.0 * kPi - (0.5 * s * std::sqrt(16.0 - s * s) + 8.0 * std::asin(0.25 * s));
  const double notch = 4.8 * ((20.0 - back) * 8.5 + quarter_past);
  // The cavity past the notch grown by the wall: at each y the notch's width
  // and twice the reach there, from its floor up to the top (y up to 16) or
  // to the inner rounding (radius 2), and what lies under the floor, square
  // or round.
  const auto past = [&](double y) {
    const double top = y < 16.0 ? 25.0 : 21.0 + std::sqrt(std::max(0.0, 4.0 - (y - 16.0) * (y - 16.0)));
    if (join == GeomAbs_Intersection) {
      return 8.8 * (top - 10.5);
    }
    const double before = std::max(0.0, back - y);
    const double reach = std::sqrt(std::max(0.0, 4.0 - before * before));
    return (4.8 + 2.0 * reach) * (top - 12.5) + 4.8 * reach + 0.5 * kPi * reach * reach;
  };
  return integral(back - 2.0, 16.0, past) + integral(16.0, back, past) + integral(back, 18.0, past) - notch;
}

// The block with its top edges rounded 4 and the notches; its top face (null
// where not found).
TopoDS_Shape notched_block(const std::vector<Notch>& notches, double back, TopoDS_Shape& top) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0).Shape();
  TopoDS_Shape body =
      port::rounded(box, port::edges_where(box, [](const gp_Pnt& p) { return std::abs(p.Z() - 25.0) < 1e-6; }), 4.0);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return TopoDS_Shape();
  }
  const double depth = 22.4 - back;
  for (const Notch& notch : notches) {
    const gp_Pnt corner(notch.x - 2.4, notch.far_side ? back : -back - depth, 12.5);
    BRepAlgoAPI_Cut cut(body, BRepPrimAPI_MakeBox(corner, 4.8, depth, 12.5).Shape());
    CHECK(cut.IsDone());
    const TopExp_Explorer solid(cut.Shape(), TopAbs_SOLID);
    CHECK(solid.More());
    if (!solid.More()) {
      return TopoDS_Shape();
    }
    body = solid.Current();
  }
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (std::abs(props.CentreOfMass().Z() - 25.0) < 1e-6) {
      top = it.Current();
    }
  }
  return body;
}

void check_wall(const char* what, const std::vector<Notch>& notches, double back, GeomAbs_JoinType join) {
  const char* corners = join == GeomAbs_Arc ? "arcs" : "sharp";
  TopoDS_Shape top;
  const TopoDS_Shape body = notched_block(notches, back, top);
  CHECK(port::valid(body));
  CHECK(!top.IsNull());
  if (body.IsNull() || top.IsNull()) {
    return;
  }
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -2.0, 1e-6, BRepOffset_Skin, false, false, join, false, false);
    maker.AddFace(TopoDS::Face(top));
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s, back walls %g, %s: the thick solid raised '%s'\n", what, back, corners, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s, back walls %g, %s: the thick solid not done: error %d\n", what, back, corners,
                 static_cast<int>(maker.Error()));
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The wall without notches: the rounded block less its cavity, the box
  // 56 x 36 x 21 with its top edges rounded 2 and the slab 52 x 32 x 2 over
  // it up to the top.
  const double plain = 60.0 * 40.0 * 25.0 - rounded_away(60.0, 40.0, 4.0) -
                       (56.0 * 36.0 * 21.0 - rounded_away(56.0, 36.0, 2.0) + 52.0 * 32.0 * 2.0);
  const double expected = plain + static_cast<double>(notches.size()) * added_by_a_notch(back, join);
  const double volume = std::abs(port::volume_of(result));
  std::printf("%s, back walls %g, %s: %.6f mm3 (expected %.6f)\n", what, back, corners, volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
  // At the top's plane: in the wall over each notch and in the cavity just
  // before it, and in the cavity beside it, where the wall ends under the
  // rounding again (between two notches too).
  const auto state = [&](double x, double y) {
    return BRepClass3d_SolidClassifier(result, gp_Pnt(x, y, 24.9), 1e-7).State();
  };
  for (const Notch& notch : notches) {
    const double side = notch.far_side ? 1.0 : -1.0;
    CHECK(state(notch.x, side * 0.5 * (back + 14.0)) == TopAbs_IN);
    CHECK(state(notch.x, side * (back - 2.2)) == TopAbs_OUT);
    CHECK(state(notch.x - 5.0, side * 0.5 * (back + 14.0)) == TopAbs_OUT);
    CHECK(state(notch.x + 5.0, side * 0.5 * (back + 14.0)) == TopAbs_OUT);
  }
}

const std::vector<Notch> kOneSide = {{-14.0, true}, {14.0, true}};
const std::vector<Notch> kOpposite = {{14.0, true}, {14.0, false}};
const std::vector<Notch> kFour = {{-14.0, true}, {14.0, true}, {-14.0, false}, {14.0, false}};

void test_one_notch_adds_what_4166_measures() {
  // (the measure of the tests below: port test 4166's wall)
  CHECK(std::abs(added_by_a_notch(17.6, GeomAbs_Intersection) - (13963.823387 - 13828.696031)) < 1e-5);
}

void test_two_notches_on_one_side() {
  check_wall("two notches on one side", kOneSide, 17.6, GeomAbs_Intersection);
  check_wall("two notches on one side", kOneSide, 17.6, GeomAbs_Arc);
}

void test_two_notches_opposite_each_other() {
  check_wall("two notches opposite each other", kOpposite, 17.6, GeomAbs_Intersection);
  check_wall("two notches opposite each other", kOpposite, 17.6, GeomAbs_Arc);
}

void test_four_notches() {
  check_wall("four notches", kFour, 17.6, GeomAbs_Intersection);
  check_wall("four notches", kFour, 17.6, GeomAbs_Arc);
}

} // namespace

MITCAD_PORT_TEST("6590", test_one_notch_adds_what_4166_measures);
MITCAD_PORT_TEST("6590", test_two_notches_on_one_side);
MITCAD_PORT_TEST("6590", test_two_notches_opposite_each_other);
MITCAD_PORT_TEST("6590", test_four_notches);
