// SPDX-License-Identifier: MIT
// Port patch 7353 (mitcad#7353): a rounding up to an earlier one of its radius
// that is at an angle to it.
//
// The body is that of port test 7273 (tube_into_a_foot.hpp), the foot leaving
// the tube at 0.005 to 0.05 rad. The ball comes to rest in the foot's rounding
// where its centre meets that one's centre line, about half the angle times r
// before its contact on the tube reaches the vertex. The walk went on there with
// a contact on the foot's rounding, the ball turning on the spot: not built or
// not valid without the patch. The tube's rounding is to run on to the vertex,
// cut by the foot's: two faces more, the walk's and the analytic one, and the
// volume that of the two outlines' offsets, which 7273's formula leaves out.

#include <BRepPrimAPI_MakeBox.hxx>

#include "tube_into_a_foot.hpp"

namespace {

using namespace port::foot;

constexpr double kRootTwo = 1.41421356237309504880;

// The outline's area at depth `in` inside both circles, up to a constant. They
// cross on the tube's side of the line between the axes, `apart`.
double inside(const Size& size, double apart, double middle, double in) {
  const double tube    = size.tube - in;
  const double foot    = size.foot + in;
  const double at_tube = std::acos((apart * apart + tube * tube - foot * foot) / (2.0 * apart * tube));
  const double at_foot = std::acos((apart * apart + foot * foot - tube * tube) / (2.0 * apart * foot));
  return 0.5 * tube * tube * (0.5 * kPi - middle - at_tube) + 0.5 * apart * tube * std::sin(at_tube)
         - 0.5 * foot * foot * (0.5 * kPi - middle + at_foot);
}

// What the two roundings take, in r^3: the area lost at each depth, by
// Simpson's rule over the ball's quarter turn. Where the foot overlaps the tube
// (moved < 0) its tool took the overlap too, down to r.
double taken_exactly(const Size& size, const Foot& at) {
  constexpr int kSteps = 200;
  const double  r      = size.radius;
  const double  apart  = std::hypot(at.x, at.y);
  const double  middle = std::atan2(at.y, at.x);
  const double  whole  = inside(size, apart, middle, 0.0);
  double        sum    = 0.0;
  for (int i = 0; i <= kSteps; ++i) {
    const double turn   = 0.5 * kPi * i / kSteps;
    const double weight = i == 0 || i == kSteps ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += weight * std::cos(turn) * (whole - inside(size, apart, middle, r * (1.0 - std::cos(turn))));
  }
  double taken = sum * r * 0.5 * kPi / kSteps / 3.0;
  if (at.angle < 0.0) {
    const double tube = size.tube, foot = size.foot;
    const double on_tube = std::acos((apart * apart + tube * tube - foot * foot) / (2.0 * apart * tube));
    const double on_foot = std::acos((apart * apart + foot * foot - tube * tube) / (2.0 * apart * foot));
    taken += r * (tube * tube * (on_tube - 0.5 * std::sin(2.0 * on_tube))
                  + foot * foot * (on_foot - 0.5 * std::sin(2.0 * on_foot)));
  }
  return taken / (r * r * r);
}

void check_cut_by_the_foot(const Size& size, Arcs arcs, Cut cut, double moved, bool pocket = false) {
  print_case(size, arcs, cut, moved);
  const Foot   foot    = foot_at(size, moved);
  TopoDS_Shape outline = plain(size, foot, arcs == Arcs::Back);
  TopoDS_Shape body    = foot_rounded(outline, size, foot, cut);
  if (pocket) {
    const double       unit = std::max(size.radius, 1.0);
    const double       wide = 2.0 * size.tube + size.foot;
    const gp_Pnt       low(-1.0, foot.y - size.foot - 6.0 * unit, -1.0);
    const TopoDS_Shape block = BRepPrimAPI_MakeBox(low, gp_Pnt(wide, wide, 20.0 * unit + 1.0)).Shape();
    outline = BRepAlgoAPI_Cut(block, outline).Shape();
    body    = BRepAlgoAPI_Cut(block, body).Shape();
  }
  int          new_faces = 0;
  double       widest    = 0.0;
  const double got       = taken_by_both(body, outline, size, new_faces, widest);
  if (got < 0.0) {
    return;
  }
  const double taken = taken_exactly(size, foot);
  std::printf("  %d faces more, off by %.2e r^3, tolerances up to %.1e\n", new_faces, got - taken, widest);
  CHECK(new_faces == 2);
  CHECK(std::abs(got - taken) < 2e-4);
  CHECK(widest < 1e-3);
}

double moved_at(const Size& size, double angle) {
  return angle * kRootTwo * size.radius;
}

// The reported bodies: the foot overlapping the tube with 0.1, one contact
// 3.8e-4 before the vertex or both on edges, and 0.0098 and 0.0102 rad.
void test_a_rounding_ends_in_an_earlier_ones_tube() {
  for (const double moved : {-1.12e-3, -1.6e-3, -2.8e-3}) {
    check_cut_by_the_foot(kTenth, Arcs::Forwards, Cut::TwoPieces, moved);
  }
  check_cut_by_the_foot(kOne, Arcs::Forwards, Cut::TwoPieces, 1.442e-2);
  check_cut_by_the_foot(kOne, Arcs::Forwards, Cut::TwoPieces, -1.386e-2);
  for (const double moved : {7.21e-3, -6.93e-3, -7.21e-3}) {
    check_cut_by_the_foot(kHalf, Arcs::Back, Cut::OneTurn, moved);
  }
}

// To both sides, up to where the walk went on: 0.0106 and 0.011 rad, about
// where the corner stops taking the end section itself for the cut (0.0108),
// and 0.05 rad.
void test_a_rounding_is_cut_by_an_earlier_one_at_an_angle() {
  for (const double angle : {0.0106, 0.011, 0.05}) {
    check_cut_by_the_foot(kTen, Arcs::Forwards, Cut::OneTurn, moved_at(kTen, angle));
    check_cut_by_the_foot(kTen, Arcs::Forwards, Cut::OneTurn, moved_at(kTen, -angle));
  }
}

// The blend and the foot's rounding are tangent to each other where the cut
// begins, so their intersection is not determined there: at these angles it
// stopped up to 0.037 mm beside its end, which a vertex as wide closed, or
// turned aside in the last millimetre into a body that is not valid.
void test_the_cut_by_an_earlier_one_comes_to_its_end() {
  check_cut_by_the_foot(kTen, Arcs::Forwards, Cut::OneTurn, moved_at(kTen, 0.01188));
  check_cut_by_the_foot(kTen, Arcs::Forwards, Cut::TwoPieces, moved_at(kTen, 0.01412));
  check_cut_by_the_foot(kOne, Arcs::Forwards, Cut::TwoPieces, moved_at(kOne, 0.01828));
}

// The same corner as a pocket in a block, every rounding concave.
void test_a_concave_rounding_ends_in_an_earlier_ones_tube() {
  for (const double angle : {0.0102, -0.0102, 0.03, -0.03}) {
    check_cut_by_the_foot(kOne, Arcs::Forwards, Cut::OneTurn, moved_at(kOne, angle), true);
  }
}

} // namespace

MITCAD_PORT_TEST("7353", test_a_rounding_ends_in_an_earlier_ones_tube);
MITCAD_PORT_TEST("7353", test_a_rounding_is_cut_by_an_earlier_one_at_an_angle);
MITCAD_PORT_TEST("7353", test_the_cut_by_an_earlier_one_comes_to_its_end);
MITCAD_PORT_TEST("7353", test_a_concave_rounding_ends_in_an_earlier_ones_tube);
