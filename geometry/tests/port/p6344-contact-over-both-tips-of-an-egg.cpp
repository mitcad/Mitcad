// SPDX-License-Identifier: MIT
// Port patch 6344 (mitcad#6344): a rounding whose contact line runs over both
// tips of a closed surface of revolution that is no ball.
//
// Half an ellipse, 3 across and 2 high to either side, is turned round its
// axis to an egg-shaped body, which is cut by a plane along the axis 0.3 from
// it; the round edge between the two is rounded. With 0.3 the rolling ball
// touches the body on a line through both its tips, with 0.29 and 0.31 on one
// close beside them. With 0.3 there was no rounding.
//
// The volume a rounding leaves is a smooth function of its radius, and does not
// depend on where the seam lies.
//
// A body taller than it is wide, 2 across and 3 high to either side, is rounded
// so too. (Cut by a plane that leans, the first body has its contact over the
// one tip only: port test 6497.)
//
// The walk tells a point by the ratio of its distances from the two tips, which has
// to grow from the one to the other. A body with a brim half way between them is one
// on either side of that limit (mitcad#7428): where the brim lies a little too flat,
// the ratio stands still on it.
//
// With the seam on the side cut away the round edge is two halves, and the walk round
// it starts and ends a little past a tip (mitcad#7502). Such a tip was missed, or one
// half left unrounded: bodies of half the volume, which passed as valid.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 0.3;
// The walk's approximation: the volumes lie within 1e-6 of the curve; one
// radius from the next moves them by 2e-2.
constexpr double kNear = 5e-6;

// Half an ellipse turned round its axis: `across` wide and `high` high to either
// side.
struct Form {
  double across;
  double high;
};
constexpr Form kEgg = {3.0, 2.0};
constexpr Form kTall = {2.0, 3.0};

// A spline's profile (x and z of its poles, from the lower tip to the upper one, 4 high
// to either side) turned round the axis, its seam turned by `degrees`, and cut by the
// plane x = -wall.
TopoDS_Shape cut_spline(const std::vector<gp_Pnt2d>& profile, double degrees, double wall) {
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(profile.size()));
  for (std::size_t i = 0; i < profile.size(); ++i) {
    poles(static_cast<int>(i) + 1) = gp_Pnt(profile[i].X(), 0.0, profile[i].Y());
  }
  const occ::handle<Geom_BezierCurve> curve = new Geom_BezierCurve(poles);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(curve).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 4.0), gp_Pnt(0.0, 0.0, -4.0)).Edge());
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape whole = BRepPrimAPI_MakeRevol(half, axis).Shape();
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole, turn, true).Shape();
  const gp_Pnt corner(-wall, -20.0, -20.0);
  return BRepAlgoAPI_Common(turned, BRepPrimAPI_MakeBox(corner, 40.0, 40.0, 40.0).Shape()).Shape();
}

// A body with a brim half way up; the greater `level`, the flatter it lies, and from
// 15.1087 on it hangs down.
constexpr double kBrimWall = 0.15;
TopoDS_Shape brimmed(double level, double degrees) {
  // (The two poles next to each end give it no term of the third order at its tip.)
  return cut_spline({{0.0, -4.0}, {1.7, -4.0}, {3.4, -3.88}, {2.6, -3.64}, {2.6, level},
                     {5.2, -level}, {7.2, 3.64}, {4.42, 3.88}, {2.21, 4.0}, {0.0, 4.0}},
                    degrees, kBrimWall);
}

// Another one, with a term of the third order at its tips.
TopoDS_Shape hat(double degrees) {
  return cut_spline({{0.0, -4.0}, {3.6, -4.0}, {3.6, 8.0}, {6.4, -8.0}, {7.8, 4.0}, {4.8, 4.0}, {0.0, 4.0}}, degrees,
                    kWall);
}

// The body with its seam turned by `degrees` (at 0 it lies at x > 0, on the
// side kept), from the plane x = -0.3 on, which leans by `lean` degrees round
// its line at the upper tip's height.
TopoDS_Shape cut_egg(const Form& form, double degrees, double lean) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Dir square(0.0, -1.0, 0.0);
  const bool is_flat = form.across > form.high;
  const gp_Elips ellipse(gp_Ax2(centre, square, is_flat ? gp_Dir(1.0, 0.0, 0.0) : gp_Dir(0.0, 0.0, 1.0)),
                         std::max(form.across, form.high), std::min(form.across, form.high));
  // (From the lower tip to the upper one, at x > 0.)
  const double from = is_flat ? -kPi / 2.0 : -kPi;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, from, from + kPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, form.high), gp_Pnt(0.0, 0.0, -form.high)).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape whole = BRepPrimAPI_MakeRevol(half, axis).Shape();
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole, turn, true).Shape();
  const gp_Pnt corner(-kWall, -5.0, -5.0);
  gp_Trsf leaning;
  leaning.SetRotation(gp_Ax1(gp_Pnt(-kWall, 0.0, form.high), gp_Dir(0.0, 1.0, 0.0)), lean * kPi / 180.0);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape();
  return BRepAlgoAPI_Common(turned, BRepBuilderAPI_Transform(box, leaning, true).Shape()).Shape();
}

// The volume, integrated to 1e-10. The integration bounds the error of each
// span of the faces' outlines, not their sum: with port::volume_of's 1e-9 the
// volumes came out up to 1.4e-5 from the curve, by where the seam lies, and
// within 1e-6 of it with 1e-10.
double close_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The volume of the body rounded with `radius` along the edge between the plane
// and the round face (one edge, or two that go on into one another with the
// seam on the side cut away); below zero where there is none or it is not valid.
double rounded(const TopoDS_Shape& body, double wall, double high, double radius, double lean) {
  const double turn = lean * kPi / 180.0;
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [turn, wall, high](const gp_Pnt& middle) {
    return std::abs((middle.X() + wall) * std::cos(turn) - (middle.Z() - high) * std::sin(turn)) < 1e-6;
  });
  CHECK(!edges.empty());
  const TopoDS_Shape shape = port::rounded(body, {edges.front()}, radius);
  if (!port::valid(shape)) {
    return -1.0;
  }
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    CHECK(port::area_of(face.Current()) > 1e-3);
  }
  return close_volume_of(shape);
}

double rounded(const Form& form, double degrees, double radius, double lean) {
  return rounded(cut_egg(form, degrees, lean), kWall, form.high, radius, lean);
}

// The value at `x` of the polynomial through the points.
double through(const std::vector<double>& xs, const std::vector<double>& ys, double x) {
  double sum = 0.0;
  for (std::size_t i = 0; i < xs.size(); ++i) {
    double term = ys[i];
    for (std::size_t j = 0; j < xs.size(); ++j) {
      if (j != i) {
        term *= (x - xs[j]) / (xs[i] - xs[j]);
      }
    }
    sum += term;
  }
  return sum;
}

// Each radius at each place of the seam, against the curve through the volumes
// of the radii `beside`, whose contacts pass the tips at a distance; those with
// the seam at `seam_beside`.
void on_the_curve(const Form& form, const std::vector<double>& radii, const std::vector<double>& seams,
                  const std::vector<double>& beside, double seam_beside, double lean) {
  std::vector<double> volumes;
  for (const double r : beside) {
    volumes.push_back(rounded(form, seam_beside, r, lean));
    CHECK(volumes.back() > 0.0);
  }
  for (const double r : radii) {
    const double want = through(beside, volumes, r);
    for (const double degrees : seams) {
      const double got = rounded(form, degrees, r, lean);
      std::printf("radius %.4f, the seam at %g degrees: volume %.7f, on the curve %.7f\n", r, degrees, got, want);
      CHECK(std::abs(got - want) < kNear);
    }
  }
}

const std::vector<double> kBeside = {0.26, 0.27, 0.28, 0.32, 0.33, 0.34};

void test_over_and_beside_both_tips() {
  on_the_curve(kEgg, {0.29, 0.3, 0.31}, {0.0, 90.0, 180.0, 270.0}, kBeside, 180.0, 0.0);
}

// Within a ten thousandth of the tips, on either side of them. (Not with the
// seam at 90 and 270 degrees: the contact runs that near beside the seam there,
// which is mitcad#6309's.)
void test_close_to_both_tips() { on_the_curve(kEgg, {0.2999, 0.3001}, {0.0, 180.0}, kBeside, 180.0, 0.0); }

void test_over_both_tips_of_a_tall_body() { on_the_curve(kTall, {0.3}, {0.0, 90.0, 180.0}, kBeside, 180.0, 0.0); }

// The ratio of the distances from the tips grows on the brim by 1.1e-3 of itself over
// the distance from the tip, and by 3.4e-4; the least it may is 6.7e-4. The first is
// rounded over both tips; for the second there may be none, but no wrong one.
void test_a_brim_between_the_tips() {
  for (const double level : {15.103, 15.107}) {
    const TopoDS_Shape body = brimmed(level, 90.0); // (the seam square to the plane)
    const std::vector<double> beside = {0.12, 0.13, 0.14, 0.16, 0.17, 0.18};
    std::vector<double> volumes;
    for (const double r : beside) {
      volumes.push_back(rounded(body, kBrimWall, 4.0, r, 0.0));
      CHECK(volumes.back() > 0.0);
    }
    const double want = through(beside, volumes, kBrimWall);
    const double got = rounded(body, kBrimWall, 4.0, kBrimWall, 0.0);
    std::printf("a brim at %.4f: volume %.7f (below zero: none), on the curve %.7f\n", level, got, want);
    CHECK(std::abs(got - want) < kNear || (level > 15.105 && got < 0.0));
  }
}

// Port patch 7502 (mitcad#7502): the seam on the side cut away, against the same body with
// it square to the plane. At 180 degrees the walk starts a few hundredths past the upper
// tip, at 170 a hair before it. (The volumes were 64.62 and 77.66 for 153.3, and 82.6
// for 214.5.)
void test_the_seam_on_the_side_cut_away() {
  const auto like_square = [](const TopoDS_Shape& body, const TopoDS_Shape& square, double wall, double radius) {
    const double want = rounded(square, wall, 4.0, radius, 0.0);
    const double got = rounded(body, wall, 4.0, radius, 0.0);
    std::printf("radius %.4f: volume %.7f (below zero: none), with the seam at 90 degrees %.7f\n", radius, got, want);
    CHECK(want > 0.0);
    CHECK(std::abs(got - want) < kNear);
  };
  for (const double radius : {0.14, 0.15, 0.16}) {
    like_square(brimmed(14.5, 180.0), brimmed(14.5, 90.0), kBrimWall, radius);
  }
  like_square(brimmed(14.5, 170.0), brimmed(14.5, 90.0), kBrimWall, 0.14);
  like_square(hat(180.0), hat(90.0), kWall, 0.29);
}

} // namespace

MITCAD_PORT_TEST("6344", test_over_and_beside_both_tips);
MITCAD_PORT_TEST("6344", test_close_to_both_tips);
MITCAD_PORT_TEST("6344", test_over_both_tips_of_a_tall_body);
MITCAD_PORT_TEST("6344", test_a_brim_between_the_tips);
MITCAD_PORT_TEST("6344", test_the_seam_on_the_side_cut_away);
