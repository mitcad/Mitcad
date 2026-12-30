// SPDX-License-Identifier: MIT
// Port patch 6246 (mitcad#6246): a rounding whose contact line runs over the
// tip of a revolved dome.
//
// The dome of an ellipse, 3 across and 2 high, is cut by a plane along its
// axis 0.3 from it, and the edge between the two is rounded. With a radius of
// 0.3 the ball touches the dome at its tip half way along the edge. On the
// dome's surface the tip is a whole side of the parameters: the contact's
// turn jumps by half a turn there, and the walk found no way over it, nor
// with radii of 0.2999 and 0.3001, which pass 1e-4 beside the tip.
//
// The volume a rounding leaves is a smooth function of its radius, so the
// volumes at the tip are compared with the curve through those of radii
// beside it, whose contacts pass the tip at a distance. (Not every one of
// them can be rounded where the dome's seam lies on the kept side: 0.312, 0.32
// and 0.35 keep the wrong piece of the seam or fail, with the patch and
// without it.)
//
// And the body a rounding was made from: one that failed left it with
// tolerances of 120, and a cut of the dome it shares its faces with took
// nothing away.
//
// Other bodies than that dome (mitcad#6826): half a ball, whose rounded volume
// is known exactly (all of it turns about the line through the ball's middle
// square to the wall), and a slim dome, 1 across and 3 high, whose tip is bent
// far more sharply than the dome is long. Port patch 6826 derives the limits of
// this one; its test has the cases on either side of them.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHalfPi = 3.14159265358979323846 / 2.0;
constexpr double kWall = 0.3;

// The dome, its tip on the last side of its surface (tip_last: the ellipse
// runs up to the axis) or on the first one (it runs from it: the mirror
// image). Its seam lies at x > 0. `across`, `high`: its half axes.
TopoDS_Shape whole_dome(bool tip_last, double across = 3.0, double high = 2.0) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt rim(across, 0.0, 0.0);
  const gp_Pnt tip(0.0, 0.0, tip_last ? high : -high);
  // (An ellipse's first axis is its longer one: a slim dome's runs up.)
  const bool slim = high > across;
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), slim ? gp_Dir(0.0, 0.0, 1.0) : gp_Dir(1.0, 0.0, 0.0)),
                         std::max(across, high), std::min(across, high));
  const double rim_at = slim ? -kHalfPi : 0.0;
  const double from = tip_last ? rim_at : rim_at - kHalfPi;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, from, from + kHalfPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, rim).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  return BRepPrimAPI_MakeRevol(half, gp_Ax1(centre, gp_Dir(0.0, 0.0, 1.0))).Shape();
}

// The dome's part from the plane x = `wall` on, to the side of the axis: with
// the seam (wall < 0), or without it (wall > 0), where the seam cuts the edge
// between the two in two.
TopoDS_Shape cut_dome(const TopoDS_Shape& dome, double wall) {
  const gp_Pnt corner(wall < 0.0 ? wall : wall - 20.0, -5.0, -5.0);
  return BRepAlgoAPI_Common(dome, BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape()).Shape();
}

// The edge between the dome and the plane x = `wall` that cuts it, or its
// first piece: its ends lie in that plane, and its middle well away from the
// flat end.
TopoDS_Edge edge_of(const TopoDS_Shape& body, double wall) {
  TopoDS_Edge found;
  int count = 0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(edges(i));
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, from, to);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt middle = curve->Value(0.5 * (from + to));
    if (std::abs(curve->Value(from).X() - wall) < 1e-6 && std::abs(curve->Value(to).X() - wall) < 1e-6 &&
        std::abs(middle.X() - wall) < 1e-6 && std::abs(middle.Z()) > 0.5) {
      found = count == 0 ? edge : found;
      ++count;
    }
  }
  CHECK(count == (wall < 0.0 ? 1 : 2));
  return found;
}

bool built(BRepFilletAPI_MakeFillet& fillet) {
  try {
    OCC_CATCH_SIGNALS
    fillet.Build();
  } catch (const Standard_Failure&) {
    return false;
  }
  return fillet.IsDone();
}

// The volume, integrated closely enough to be compared within 1e-6: with
// port::volume_of's 1e-9 it is 2.5e-6 off for some of these bodies, and not
// for others; from 1e-10 on it stays the same.
double close_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The volume left by a rounding of one radius, or of one growing along the
// edge; below zero where there is none or it is not valid.
double rounded_edge(const TopoDS_Shape& body, double from, double to, double wall) {
  BRepFilletAPI_MakeFillet fillet(body);
  if (from == to) {
    fillet.Add(from, edge_of(body, wall));
  } else {
    fillet.Add(from, to, edge_of(body, wall));
  }
  if (!built(fillet) || !port::valid(fillet.Shape())) {
    return -1.0;
  }
  return close_volume_of(fillet.Shape());
}

double rounded(bool tip_last, double from, double to, double wall = -kWall) {
  return rounded_edge(cut_dome(whole_dome(tip_last), wall), from, to, wall);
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

// `ends` gives a rounding's two radii for a number; the volumes at the
// numbers `at` lie on the curve through those at the numbers `beside`.
template <typename Ends>
void on_the_curve(const char* what, bool tip_last, const std::vector<double>& beside, const std::vector<double>& at,
                  const Ends& ends) {
  std::vector<double> volumes;
  for (const double x : beside) {
    const std::pair<double, double> radii = ends(x);
    volumes.push_back(rounded(tip_last, radii.first, radii.second));
    CHECK(volumes.back() > 0.0);
  }
  for (const double x : at) {
    const std::pair<double, double> radii = ends(x);
    const double got = rounded(tip_last, radii.first, radii.second);
    const double want = through(beside, volumes, x);
    std::printf("%s, the tip %s, from %g to %g: volume %.7f, on the curve %.7f\n", what, tip_last ? "last" : "first",
                radii.first, radii.second, got, want);
    CHECK(std::abs(got - want) < 2e-6);
  }
}

void of_one_radius(bool tip_last) {
  on_the_curve("one radius", tip_last, {0.27, 0.28, 0.29, 0.31, 0.33, 0.34}, {0.2999, 0.3, 0.3001},
               [](double r) { return std::pair<double, double>(r, r); });
}

// The seam on the side cut away: the same volumes, by the dome's symmetry. At
// 0.2998 and 0.2999 the contact crosses the seam beside the tip, and the walk's
// end was found at the tip on the seam, not on the edge the tip is.
void with_the_seam_away(bool tip_last) {
  for (const double r : {0.2998, 0.2999, 0.3, 0.3001}) {
    const double got = rounded(tip_last, r, r, kWall);
    const double want = rounded(tip_last, r, r);
    std::printf("the seam cut away, the tip %s, %g: volume %.7f, with it %.7f\n", tip_last ? "last" : "first", r, got,
                want);
    CHECK(want > 0.0);
    CHECK(std::abs(got - want) < 2e-6);
  }
}

// The tolerances of a body's vertices, edges and faces, in its order.
std::vector<double> tolerances_of(const TopoDS_Shape& body) {
  std::vector<double> all;
  for (TopExp_Explorer at(body, TopAbs_VERTEX); at.More(); at.Next()) {
    all.push_back(BRep_Tool::Tolerance(TopoDS::Vertex(at.Current())));
  }
  for (TopExp_Explorer at(body, TopAbs_EDGE); at.More(); at.Next()) {
    all.push_back(BRep_Tool::Tolerance(TopoDS::Edge(at.Current())));
  }
  for (TopExp_Explorer at(body, TopAbs_FACE); at.More(); at.Next()) {
    all.push_back(BRep_Tool::Tolerance(TopoDS::Face(at.Current())));
  }
  return all;
}

// The body a rounding was made from, and the dome it shares its faces with,
// after it: beside the tip, where it failed before, no tolerance is larger
// than a rounding's own (1e-4), and another cut of the dome is right; and
// after one that fails (the dome's edge rounded over the tip, another edge
// too widely) the tolerances are the ones before.
void leaves_its_body(bool tip_last) {
  const TopoDS_Shape fresh = whole_dome(tip_last);
  const double want = port::volume_of(cut_dome(fresh, -0.4));
  for (const double r : {0.2999, 0.3, 0.3001}) {
    const TopoDS_Shape dome = whole_dome(tip_last);
    const TopoDS_Shape body = cut_dome(dome, -kWall);
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.Add(r, edge_of(body, -kWall));
    CHECK(built(fillet));
    for (const double tolerance : tolerances_of(body)) {
      CHECK(tolerance < 2e-4);
    }
    CHECK(std::abs(port::volume_of(cut_dome(dome, -0.4)) - want) < 1e-6);
  }
  const TopoDS_Shape counted = cut_dome(fresh, -kWall);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(counted, TopAbs_EDGE, edges);
  int failed = 0;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Shape body = cut_dome(whole_dome(tip_last), -kWall);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> own;
    TopExp::MapShapes(body, TopAbs_EDGE, own);
    const TopoDS_Edge at_tip = edge_of(body, -kWall);
    if (i > own.Extent() || own(i).IsSame(at_tip) || BRep_Tool::Degenerated(TopoDS::Edge(own(i)))) {
      continue;
    }
    const std::vector<double> before = tolerances_of(body);
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.Add(kWall, at_tip);
    fillet.Add(2.5, TopoDS::Edge(own(i)));
    if (built(fillet)) {
      continue;
    }
    ++failed;
    CHECK(tolerances_of(body) == before);
  }
  CHECK(failed > 0);
}

// Half a ball of `radius`, its tip on the last side of its surface, its seam at
// x > 0.
TopoDS_Shape half_ball(double radius) {
  const gp_Ax2 axes(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  return BRepPrimAPI_MakeSphere(axes, radius, 0.0, kHalfPi).Shape();
}

// The volume of half a ball about the origin, cut at x = -kWall and that edge
// rounded with r. It is half of a body turned about the x axis: the circle of
// the rounding, about (-kWall + r, h) with h * h = (radius - r)^2 - (r - kWall)^2,
// from the wall to where it touches the ball's, and the ball's from there on.
double half_ball_rounded(double radius, double r) {
  const double x = r - kWall;
  const double h = std::sqrt((radius - r) * (radius - r) - x * x);
  const double touch = x * radius / (radius - r);
  const auto ball = [&](double at) { return radius * radius * at - at * at * at / 3.0; };
  const auto ring = [&](double at) { // (the primitive of (h + sqrt(r * r - at * at))^2)
    const double root = std::sqrt(std::max(r * r - at * at, 0.0));
    const double turn = std::asin(std::min(std::max(at / r, -1.0), 1.0));
    return h * h * at + h * (at * root + r * r * turn) + r * r * at - at * at * at / 3.0;
  };
  return kHalfPi * (ball(radius) - ball(touch) + ring(touch - x) - ring(-r));
}

void test_half_a_ball() {
  const double radius = 2.0;
  for (const double r : {0.2999, 0.3, 0.3001}) {
    const double got = rounded_edge(cut_dome(half_ball(radius), -kWall), r, r, -kWall);
    const double want = half_ball_rounded(radius, r);
    std::printf("half a ball, %g: volume %.7f, exactly %.7f\n", r, got, want);
    CHECK(std::abs(got - want) < 2e-6);
  }
}

// A dome 1 across and 3 high: its tip's radius of curvature is 1/3, a tenth of
// its length, and it is by that radius that the chart's polynomials begin.
void test_a_slim_dome() {
  const auto volume = [&](double r) {
    return rounded_edge(cut_dome(whole_dome(true, 1.0, 3.0), -kWall), r, r, -kWall);
  };
  const std::vector<double> beside = {0.27, 0.28, 0.29, 0.31, 0.32, 0.325};
  std::vector<double> volumes;
  for (const double r : beside) {
    volumes.push_back(volume(r));
    CHECK(volumes.back() > 0.0);
  }
  for (const double r : {0.2999, 0.3, 0.3001}) {
    const double got = volume(r);
    const double want = through(beside, volumes, r);
    std::printf("a slim dome, %g: volume %.7f, on the curve %.7f\n", r, got, want);
    CHECK(std::abs(got - want) < 2e-6);
  }
}

void test_the_seam_away_the_tip_last() { with_the_seam_away(true); }

void test_the_body_the_tip_last() { leaves_its_body(true); }

void test_one_radius_the_tip_last() {
  of_one_radius(true);
  // A radius growing along the edge, 0.3 half way: a branch of its own.
  on_the_curve("growing", true, {0.33, 0.34, 0.35, 0.37, 0.38, 0.39}, {0.36},
               [](double r) { return std::pair<double, double>(0.24, r); });
}
void test_one_radius_the_tip_first() { of_one_radius(false); }

} // namespace

MITCAD_PORT_TEST("6246", test_one_radius_the_tip_last);
MITCAD_PORT_TEST("6246", test_one_radius_the_tip_first);
MITCAD_PORT_TEST("6246", test_the_seam_away_the_tip_last);
MITCAD_PORT_TEST("6246", test_the_body_the_tip_last);
MITCAD_PORT_TEST("6246", test_half_a_ball);
MITCAD_PORT_TEST("6246", test_a_slim_dome);
