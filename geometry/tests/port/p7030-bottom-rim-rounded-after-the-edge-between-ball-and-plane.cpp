// SPDX-License-Identifier: MIT
// Port patch 7030 (mitcad#7030): the edges of a rounding get tolerances that
// cover their curves all along them, so the bottom rim of a half ball rounded
// after its upright edge is a valid body wherever the ball's seam lies.
//
// A half ball of 3, revolved from a quarter circle, is cut by a plane along
// its axis 0.3 from it. The edge between the two is rounded, then the edges
// of the bottom face, which run smoothly on from each other: the plane, the
// first rounding's end, the ball and the first rounding's other end. The body
// is the same wherever the seam lies, so its volume is too.
//
// The first rounding's contact on the ball is a fitted curve. It lay up to
// 4.63e-6 off the ball with a tolerance of 3.98e-6, taken from the 23 even
// places at which the usual check looks at an edge: the first body passed,
// and the second one, which cuts the contact's ends and so moves the places,
// did not where one of them came near the farthest place. OCCT's exact check
// looks for that place itself: both bodies have to pass it.
//
// The patch covers a distance up to the tolerance the rounding's curves are
// fitted to, 1e-4, or up to twice the edge's own. A plate with a rise in its
// top that the contact steps over has an edge just inside that limit, or just
// outside it (mitcad#7180). Wherever the rise lies along the contact, it is
// covered: the distance is looked for between the knots of the top too, not
// only between the contact's (mitcad#7253).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 3.0;
constexpr double kWall = 0.3;

// The half ball, revolved up to its tip, its seam `degrees` from x > 0, from
// the plane x = -kWall on.
TopoDS_Shape cut_half_ball(double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), kBall);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.0, 0.5 * kPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, gp_Pnt(kBall, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, kBall), centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape ball = BRepBuilderAPI_Transform(BRepPrimAPI_MakeRevol(half, axis).Shape(), turn).Shape();
  return BRepAlgoAPI_Common(ball, BRepPrimAPI_MakeBox(gp_Pnt(-kWall, -5.0, -5.0), 20.0, 10.0, 10.0).Shape()).Shape();
}

// Valid by the usual check, and by the one that looks for the largest distance
// of each edge from its faces.
bool valid_all_along(const TopoDS_Shape& shape) {
  return port::valid(shape) && BRepCheck_Analyzer(shape, true, false, true).IsValid();
}

// The edges of the bottom face, but for what the seam leaves inside it.
std::vector<TopoDS_Edge> bottom_rim(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& middle) {
    return std::abs(middle.Z()) < 1e-6 && (middle.X() < -kWall + 1e-6 || std::hypot(middle.X(), middle.Y()) > 1.0);
  });
}

// The turn, in degrees, at which the first rounding's contact on the ball meets
// the bottom rim: it lies at x = (first - kWall) * kBall / (kBall - first).
double turn_at_the_rim(double first) { return std::acos((first - kWall) / (kBall - first)) * 180.0 / kPi; }

// The volumes of the body whose first edge is rounded with `first` and then its
// bottom rim with each of `seconds`, the seam at `degrees`; both bodies have to
// be valid. -1 where there is none.
std::vector<double> volumes_with_the_seam_at(double degrees, double first, const std::vector<double>& seconds) {
  std::vector<double> volumes(seconds.size(), -1.0);
  const TopoDS_Shape body = cut_half_ball(degrees);
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& middle) {
    return std::abs(middle.X() + kWall) < 1e-6 && std::abs(middle.Z()) > 0.5;
  });
  // (Two past 96 degrees, where the seam crosses it: they run on smoothly,
  // so one of them takes both.)
  CHECK(!edges.empty());
  if (edges.empty()) {
    return volumes;
  }
  const TopoDS_Shape once = port::rounded(body, {edges.front()}, first);
  CHECK(valid_all_along(once));
  if (once.IsNull()) {
    return volumes;
  }
  const double before = port::volume_of(once);
  for (std::size_t i = 0; i < seconds.size(); ++i) {
    // (A body of its own: a rounding may raise tolerances of its body.)
    const TopoDS_Shape start = BRepBuilderAPI_Copy(once).Shape();
    const std::vector<TopoDS_Edge> rim = bottom_rim(start);
    CHECK(rim.size() >= 4U);
    const TopoDS_Shape twice = port::rounded(start, rim, seconds[i]);
    const bool valid = valid_all_along(twice);
    volumes[i] = twice.IsNull() ? -1.0 : port::volume_of(twice);
    std::printf("%g, the seam at %.5f, then %g: volume %.7f, %s\n", first, degrees, seconds[i], volumes[i],
                valid ? "valid" : "not valid");
    CHECK(valid);
    CHECK(volumes[i] > 0.0 && volumes[i] < before);
  }
  return volumes;
}

// The first edge rounded with `first`, then the bottom rim with 0.05, 0.1, 0.2
// and 0.3: the volumes with the seam at 0, and at each of `turns` the same.
// Then with 0.1 and 0.3 the seam where the first contact meets the rim (its end
// lies in the corner of the two there, port patch 6516) and 0.001 degrees, or
// 5e-5, to both sides of it, at both ends of the first edge.
void rim_rounded_after(double first, const std::vector<double>& turns) {
  const std::vector<double> seconds = {0.05, 0.1, 0.2, 0.3};
  const std::vector<double> at_no_turn = volumes_with_the_seam_at(0.0, first, seconds);
  for (const double turn : turns) {
    const std::vector<double> volumes = volumes_with_the_seam_at(turn, first, seconds);
    for (std::size_t i = 0; i < seconds.size(); ++i) {
      CHECK(std::abs(volumes[i] - at_no_turn[i]) < 2e-5);
    }
  }
  for (const int side : {1, -1}) {
    for (const double beside : {-0.001, 0.0, 0.001}) {
      const double turn = side * (turn_at_the_rim(first) + beside);
      const std::vector<double> volumes = volumes_with_the_seam_at(turn, first, {seconds[1], seconds[3]});
      CHECK(std::abs(volumes[0] - at_no_turn[1]) < 2e-5);
      CHECK(std::abs(volumes[1] - at_no_turn[3]) < 2e-5);
    }
  }
}

// A curve that shoots off its face is no distance to cover: a cylinder of
// radius 8 with a crescent groove cut by a cylinder of 5.5 (port test 6340),
// the floor's edge with the wall rounded with 2, has one that is 3.7e7 off in
// the last 1e-5 of its range. No edge or vertex gets a tolerance like that.
void test_a_curve_that_shoots_off_gives_no_tolerance() {
  const gp_Dir up(0.0, 0.0, 1.0);
  const TopoDS_Shape post = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const TopoDS_Shape groove = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 12.0, 20.0), up), 5.5, 15.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(post, groove).Shape();
  // (The wall's middle on the floor.)
  const std::vector<TopoDS_Edge> edges = port::edges_where(
      body, [](const gp_Pnt& middle) { return middle.Distance(gp_Pnt(0.0, 6.5, 20.0)) < 1e-4; });
  CHECK(edges.size() == 1U);
  if (edges.size() != 1U) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, 2.0);
  CHECK(port::valid(result));
  const double loosest = result.IsNull() ? -1.0 : port::max_tolerance(result);
  std::printf("the groove's floor rounded: the largest tolerance %.3g\n", loosest);
  CHECK(loosest > 0.0 && loosest < 2.5e-3);
}

// Where the limit tests' rise is along the edge of 22: at an eighth of it, one
// of the eight even places where the patch looks at a contact without knots of
// its own. The fit's 30 places (Gauss) are at 2.554 and 3.324 there, those of
// the usual check and of the rounding's own at whole and half millimetres. (A
// rise elsewhere is found between the knots of the plate's top: mitcad#7253.)
constexpr double kRise = 2.75;

// A plate of 22 by 10, 3 thick, its top a spline surface at z = 0 but for a
// smooth rise to `height` at x = `middle`, y = 1, `half` to each side along x.
TopoDS_Shape plate_with_a_rise(double middle, double half, double height) {
  const auto knots_of = [](double from, double first, double step, double to) {
    NCollection_Array1<double> knots(1, 7);
    knots(1) = from;
    for (int i = 0; i < 5; ++i) {
      knots(i + 2) = first + i * step;
    }
    knots(7) = to;
    return knots;
  };
  const NCollection_Array1<double> along = knots_of(-1.0, middle - half, half / 2.0, 23.0);
  const NCollection_Array1<double> across = knots_of(-1.0, 0.6, 0.2, 11.0);
  NCollection_Array1<int> times(1, 7);
  times.Init(1);
  times(1) = 4;
  times(7) = 4;
  // (Each pole over the middle of its three knots: the surface's parameters
  // are x and y.)
  const auto place = [](const NCollection_Array1<double>& knots, int pole) {
    double sum = 0.0;
    for (int i = pole + 1; i <= pole + 3; ++i) {
      sum += knots(i <= 4 ? 1 : (i >= 10 ? 7 : i - 3));
    }
    return sum / 3.0;
  };
  NCollection_Array2<gp_Pnt> poles(1, 9, 1, 9);
  for (int i = 1; i <= 9; ++i) {
    for (int j = 1; j <= 9; ++j) {
      // (The middle pole's share at its top is 2/3 each way.)
      poles(i, j) = gp_Pnt(place(along, i), place(across, j), i == 5 && j == 5 ? 2.25 * height : 0.0);
    }
  }
  const occ::handle<Geom_BSplineSurface> top = new Geom_BSplineSurface(poles, along, across, times, times, 3, 3);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(top, 1e-7).Face();
  const TopoDS_Shape block = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, -5.0)).Shape();
  return BRepAlgoAPI_Common(block, BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, -3.0), 22.0, 10.0, 6.0).Shape()).Shape();
}

// The tolerance of the contact on the plate's top, its edge at y = 0 rounded
// with 1, the rise as plate_with_a_rise takes it; -1 where there is none. The
// contact has to run straight on under the rise, `height` off the top there.
double contact_tolerance_at_a_rise(double middle, double half, double height) {
  const TopoDS_Shape plate = plate_with_a_rise(middle, half, height);
  const std::vector<TopoDS_Edge> edges = port::edges_where(plate, [](const gp_Pnt& place) {
    return std::abs(place.X() - 11.0) < 1.0 && std::abs(place.Y()) < 1e-5 && std::abs(place.Z()) < 1e-5;
  });
  CHECK(edges.size() == 1U);
  if (edges.size() != 1U) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(plate, edges, 1.0);
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return -1.0;
  }
  const std::vector<TopoDS_Edge> contacts = port::edges_where(result, [](const gp_Pnt& place) {
    return std::abs(place.X() - 11.0) < 1.0 && std::abs(place.Y() - 1.0) < 1e-3 && std::abs(place.Z()) < 1e-3;
  });
  CHECK(contacts.size() == 1U);
  if (contacts.size() != 1U) {
    return -1.0;
  }
  double from = 0.0, to = 0.0;
  const occ::handle<Geom_Curve> contact = BRep_Tool::Curve(contacts.front(), from, to);
  const gp_Pnt one = contact->Value(from + (to - from) / 8.0);
  const gp_Pnt other = contact->Value(to - (to - from) / 8.0);
  const gp_Pnt under = one.X() < other.X() ? one : other;
  const double tolerance = BRep_Tool::Tolerance(contacts.front());
  const bool all_along = valid_all_along(result);
  std::printf("a contact %.3g off its face, the rise at %g: at (%.6f, %.6f, %.3g) an eighth along, tolerance %.4g, "
              "%s all along\n",
              height, middle, under.X(), under.Y(), under.Z(), tolerance, all_along ? "valid" : "not valid");
  if (middle == kRise) {
    CHECK(under.Distance(gp_Pnt(kRise, 1.0, 0.0)) < 1e-6);
  }
  // (Not the other way round: the exact check looks for the farthest place
  // with a swarm, which can miss a rise as narrow as this one.)
  CHECK(all_along || tolerance < height);
  return tolerance;
}

// The upper limit, 1e-4 here: twice the edge's own tolerance is 2e-7.
void test_a_distance_just_inside_the_limit_is_covered() {
  const double tolerance = contact_tolerance_at_a_rise(kRise, 0.18, 0.99e-4);
  CHECK(tolerance >= 0.99e-4 && tolerance < 1.0e-4);
}

void test_a_distance_just_outside_the_limit_is_left() {
  const double tolerance = contact_tolerance_at_a_rise(kRise, 0.18, 1.01e-4);
  CHECK(tolerance > 0.0 && tolerance < 1e-6);
}

// The contact has four knots, the rise lies between the places they give but
// at 2.25: it is found between the knots of the plate's top (mitcad#7253).
void test_a_rise_between_the_places_of_the_contacts_knots_is_covered() {
  for (const double middle : {2.25, 4.75, 8.75, 11.25, 14.25, 16.25}) {
    const double tolerance = contact_tolerance_at_a_rise(middle, 0.24, 0.95e-4);
    CHECK(tolerance >= 0.95e-4 && tolerance < 1.0e-4);
  }
}

// The turns: those at which the second body was not valid without the patch.
void test_rim_after_1() { rim_rounded_after(1.0, {75.0, 90.0, 180.0}); }

}  // namespace

MITCAD_PORT_TEST("7030", test_rim_after_1);
MITCAD_PORT_TEST("7030", test_a_curve_that_shoots_off_gives_no_tolerance);
MITCAD_PORT_TEST("7030", test_a_distance_just_inside_the_limit_is_covered);
MITCAD_PORT_TEST("7030", test_a_distance_just_outside_the_limit_is_left);
MITCAD_PORT_TEST("7030", test_a_rise_between_the_places_of_the_contacts_knots_is_covered);
