// SPDX-License-Identifier: MIT
// Port patch 6497 (mitcad#6497): a rounding whose contact line runs over the one
// tip of a closed surface of revolution, or close beside it.
//
// Half an ellipse, 3 across and 2 high to either side, is turned round its axis
// to an egg-shaped body, which is cut by a plane that leans by 20 degrees, 0.3
// beside the axis at the upper tip; the round edge between the two is rounded.
// The rolling ball touches the body on a line over that tip at 0.428444, at the
// radii beside it on one that turns by nearly half a turn close to the tip. At
// 0.4286 the crossing of the seam a hair beside the tip was taken for the tip,
// and at 0.428444 with the seam along the contact there the contact was cut
// beside the tip and at it: bodies of the right volume that were not valid.
//
// A half ball has its seam a little before the corner where the contact ends on
// the rim: the walk's second piece starts on the seam and passes close to the
// tip. Walked again over the tip it was started at the rim, and the first piece
// was rounded twice.
//
// The volume a rounding leaves is a smooth function of its radius, and does not
// depend on where the seam lies.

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
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 0.3;
constexpr double kLean = 20.0;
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

// The body with its seam turned by `degrees` (at 0 it lies at x > 0, on the
// side kept), from the plane x = -0.3 on, which leans by `kLean` degrees round
// its line at the upper tip's height.
TopoDS_Shape cut_egg(const Form& form, double degrees) {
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
  leaning.SetRotation(gp_Ax1(gp_Pnt(-kWall, 0.0, form.high), gp_Dir(0.0, 1.0, 0.0)), kLean * kPi / 180.0);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape();
  return BRepAlgoAPI_Common(turned, BRepBuilderAPI_Transform(box, leaning, true).Shape()).Shape();
}

// The volume, integrated to 1e-10: with port::volume_of's 1e-9 such bodies'
// volumes come out up to 1.4e-5 off, by where the seam lies (port test 6344).
double close_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The volume of the body rounded with `radius` along the edge between the plane
// and the round face (one edge, or two that go on into one another with the
// seam on the side cut away); below zero where there is none or it is not valid.
double rounded(const Form& form, double degrees, double radius) {
  const TopoDS_Shape body = cut_egg(form, degrees);
  const double turn = kLean * kPi / 180.0;
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [turn, &form](const gp_Pnt& middle) {
    return std::abs((middle.X() + kWall) * std::cos(turn) - (middle.Z() - form.high) * std::sin(turn)) < 1e-6;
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

// The radii whose contacts pass the tip at a distance, and their volumes with
// the seam at 90 degrees: the curve the others are compared with.
struct Curve {
  std::vector<double> radii = {0.39, 0.40, 0.41, 0.42, 0.44, 0.45, 0.46};
  std::vector<double> volumes;
  explicit Curve(const Form& form) {
    for (const double r : radii) {
      volumes.push_back(rounded(form, 90.0, r));
      CHECK(volumes.back() > 0.0);
    }
  }
};

const Curve& curve() {
  static const Curve once(kEgg);
  return once;
}

// The curve is smooth itself: without its middle radius it runs there too.
void test_the_curve() {
  std::vector<double> radii = curve().radii;
  std::vector<double> volumes = curve().volumes;
  radii.erase(radii.begin() + 3);
  volumes.erase(volumes.begin() + 3);
  CHECK(std::abs(through(radii, volumes, 0.42) - curve().volumes[3]) < kNear);
}

// Each radius at one place of the seam.
void seam_at(double degrees, const std::vector<double>& radii) {
  for (const double r : radii) {
    const double want = through(curve().radii, curve().volumes, r);
    const double got = rounded(kEgg, degrees, r);
    std::printf("radius %.6f, the seam at %g degrees: volume %.7f, on the curve %.7f\n", r, degrees, got, want);
    CHECK(std::abs(got - want) < kNear);
  }
}

const std::vector<double> kAll = {0.39, 0.40, 0.41, 0.42, 0.4283, 0.4284444020, 0.4286, 0.44, 0.45, 0.46};

void test_seam_on_the_side_kept() { seam_at(0.0, kAll); }
void test_seam_along_the_contact() { seam_at(90.0, {0.4283, 0.4284444020, 0.4286}); }
// The contact crosses the seam at a small angle beside the tip: the piece between
// the two runs near the seam all along, and over it.
void test_seam_a_little_past_the_contact() {
  seam_at(90.1, {0.4284444020});
  seam_at(-90.1, {0.4284444020});
}
void test_seam_on_the_side_cut_away() { seam_at(180.0, kAll); }
void test_seam_across_the_contact() { seam_at(37.0, kAll); }

// A body taller than it is wide: a ball that rolls on the plane touches every
// smooth tip at the same radius.
void test_a_tall_body() {
  const Curve tall(kTall);
  for (const double degrees : {0.0, 90.0}) {
    for (const double r : {0.4283, 0.4284444020, 0.4286}) {
      const double want = through(tall.radii, tall.volumes, r);
      const double got = rounded(kTall, degrees, r);
      std::printf("tall, radius %.6f, the seam at %g degrees: volume %.7f, on the curve %.7f\n", r, degrees, got, want);
      CHECK(std::abs(got - want) < kNear);
    }
  }
}

// A half ball of 3 with its rim at z = 0, from the plane x = -0.3 on, its seam
// turned by `degrees`.
TopoDS_Shape cut_half_ball(double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt rim(3.0, 0.0, 0.0);
  const gp_Pnt tip(0.0, 0.0, 3.0);
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(centre, rim).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.0, kPi / 2.0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  const TopoDS_Face quarter = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape whole = BRepPrimAPI_MakeRevol(quarter, axis).Shape();
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole, turn, true).Shape();
  return BRepAlgoAPI_Common(turned, BRepPrimAPI_MakeBox(gp_Pnt(-kWall, -5.0, -5.0), 20.0, 10.0, 10.0).Shape()).Shape();
}

// Half the volume of the whole ball rounded so (port test 6310's): from the
// plane to the contact a piece of a ring, from there on the ball.
double exact_half_ball(double radius) {
  const double ball = 3.0;
  const double centre = radius - kWall;
  const double ring = std::sqrt((ball - radius) * (ball - radius) - centre * centre);
  const double contact = centre * ball / (ball - radius);
  const auto part = [&](double s) {
    const double y = std::sqrt(std::max(radius * radius - s * s, 0.0));
    const double turn = std::asin(std::max(-1.0, std::min(1.0, s / radius)));
    return ring * ring * s + ring * (s * y + radius * radius * turn) + radius * radius * s - s * s * s / 3.0;
  };
  const double rest = ball * ball * (ball - contact) - (ball * ball * ball - contact * contact * contact) / 3.0;
  return 0.5 * kPi * (part(contact - centre) - part(-radius) + rest);
}

// The seam 0.003 to 0.03 degrees (1.6e-4 to 1.6e-3) before the corner at either
// end of the contact: the one is the walk's first, the other its last.
void test_from_the_seam_on_close_to_the_tip() {
  for (const double radius : {0.32, 0.35, 0.45}) {
    const double corner = std::acos((radius - kWall) / (3.0 - radius)) * 180.0 / kPi;
    const double want = exact_half_ball(radius);
    for (const double before : {0.003, 0.005, 0.01, 0.03}) {
      for (const double side : {-1.0, 1.0}) {
        const TopoDS_Shape body = cut_half_ball(side * (corner - before));
        const std::vector<TopoDS_Edge> edges = port::edges_where(
            body, [](const gp_Pnt& middle) { return std::abs(middle.X() + kWall) < 1e-6 && middle.Z() > 1.0; });
        CHECK(edges.size() == 1);
        const TopoDS_Shape shape = port::rounded(body, {edges.front()}, radius);
        const double got = port::valid(shape) ? close_volume_of(shape) : -1.0;
        std::printf("half ball, radius %.2f, the seam %g degrees before the corner, side %g: volume %.7f, exact %.7f\n",
                    radius, before, side, got, want);
        CHECK(std::abs(got - want) < kNear);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6497", test_the_curve);
MITCAD_PORT_TEST("6497", test_seam_on_the_side_kept);
MITCAD_PORT_TEST("6497", test_seam_along_the_contact);
MITCAD_PORT_TEST("6497", test_seam_a_little_past_the_contact);
MITCAD_PORT_TEST("6497", test_seam_on_the_side_cut_away);
MITCAD_PORT_TEST("6497", test_seam_across_the_contact);
MITCAD_PORT_TEST("6497", test_a_tall_body);
MITCAD_PORT_TEST("6497", test_from_the_seam_on_close_to_the_tip);
