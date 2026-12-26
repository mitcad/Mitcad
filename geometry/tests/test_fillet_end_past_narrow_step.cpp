// SPDX-License-Identifier: MIT
// A rounding that ends at a step narrower than its reach rolls on past the
// step's plane, as the bodies the `.f3d` files store have it and the
// geometry kernel builds it (port patch 4931), and the fillet keeps it so
// (mitcad#5102).
//
// The body: a tab x 0..3, y 9.25..12.75, z -5..0 joined to a step (its top
// z = -3, its bottom the tab's, z = -5) whose outline leaves the tab's wall
// y = 9.25 at x = 2.75 along the diagonal x + y = 12 (to (3.25, 8.75)),
// then runs x 3.25..6, y 8.75..12.75; on the side y = 12.75 the step's
// outline goes on along the tab's wall. The tab's end face x = 3 stands on
// the step from z = -3 up.
//
// The tab's upright edge x = 3, y = 9.25 (z -3..0) rounded with 1: beside
// the tab the step's top is a sliver (its edge with the wall ends a quarter
// of the ball's reach from the vertex, where the diagonal leaves the wall
// away from the end face), so the rounding, a cylinder about (2, 10.25),
// rolls on down the wall to the bottom, and the step's top and the
// diagonal, grown up to it, meet it at x = (7.5 + sqrt 7.75) / 4 = 2.5710.
// The fillet ended it on the step's plane, the wall left standing beside
// the end (the check that ends a rounding the kernel ran on past a chain's
// end into the material beyond, GitHub #722, took it for such a run; on a
// design's tab, 547b68ad #56, 0.13 mm off the stored body). The body loses
// 3 (1 - pi/4) above the step and, below it, twice the area between the
// wall, the cylinder and the diagonal.
//
// The edge x = 3, y = 12.75 rounded with 1 (as GitHub #722's block: the
// wall runs on along the step's side): the rounding ends on the step's
// plane, the body losing 3 (1 - pi/4).
//
// A plate 5 thick (z 0..5) whose long edge y = 0, z = 0 (x 0..50) ends at a
// ledge 5 deep below a step 2.27 high, rounded with 6 (mitcad#6216): the
// plate's narrow side is taken away, the ball riding on its far edge, and
// the rounding goes on over the ledge's plane and cuts the corner off the
// raised part, as a reported design's stored body has it (port patch 6216).
// Not built on the narrow side continued past its far edge (384.9 taken away
// here), nor ended on the ledge's plane (0.0494 less taken away).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

struct Box {
  double x0, y0, z0, x1, y1, z1;
};

Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box b;
  BRepBndLib::AddOptimal(shape, b, false, false);
  Box r{};
  b.Get(r.x0, r.y0, r.z0, r.x1, r.y1, r.z1);
  return r;
}

// The polygon of `points` (x, y) on z = 0 extruded from z0 up to z1.
ShapePtr prism(const std::string& feature, const std::vector<gp_Pnt2d>& points, double z0, double z1) {
  const int n = static_cast<int>(points.size());
  const auto name = [n](int i) {
    const auto c = [](int k) { return "c" + std::to_string(k + 1); };
    return c(i) + "[" + c((i + n - 1) % n) + "," + c((i + 1) % n) + "]";
  };
  Region region;
  Loop loop;
  region.name = "r{";
  for (int i = 0; i < n; ++i) {
    Segment s;
    s.name = name(i);
    s.kind = SegmentKind::Line;
    s.start = points[static_cast<std::size_t>(i)];
    s.end = points[static_cast<std::size_t>((i + 1) % n)];
    loop.segments.push_back(s);
    region.name += (i > 0 ? "," : "") + name(i);
  }
  region.name += "}";
  region.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {std::move(region)};
  spec.start = z0;
  spec.end = z1;
  return extrude(spec);
}

// The tab on its step; null where the join fails.
ShapePtr tab_on_step() {
  const ShapePtr tab =
      prism("F1", {gp_Pnt2d(0.0, 9.25), gp_Pnt2d(3.0, 9.25), gp_Pnt2d(3.0, 12.75), gp_Pnt2d(0.0, 12.75)}, -5.0, 0.0);
  const ShapePtr step = prism("F2",
                              {gp_Pnt2d(2.75, 9.25), gp_Pnt2d(3.25, 8.75), gp_Pnt2d(6.0, 8.75), gp_Pnt2d(6.0, 12.75),
                               gp_Pnt2d(2.75, 12.75)},
                              -5.0, -3.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {tab.get()}, *step);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

// The name of the body's upright edge x = 3, y = `y` from z = -3 to 0;
// empty where there is none.
std::string upright_edge(const Shape& body, double y) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    if (std::abs(a.X() - 3.0) < 1e-7 && std::abs(b.X() - 3.0) < 1e-7 && std::abs(a.Y() - y) < 1e-7 &&
        std::abs(b.Y() - y) < 1e-7 && std::abs(std::min(a.Z(), b.Z()) + 3.0) < 1e-7 &&
        std::abs(std::max(a.Z(), b.Z())) < 1e-7) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The lowest z of the result's cylinders of radius 1 about the upright axis
// through (cx, cy).
double cylinder_low(const TopoDS_Shape& shape, double cx, double cy) {
  double low = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder c = surface.Cylinder();
    const gp_Pnt o = c.Location();
    if (std::abs(c.Radius() - 1.0) < 1e-7 && c.Axis().Direction().IsParallel(gp::DZ(), 1e-9) &&
        std::hypot(o.X() - cx, o.Y() - cy) < 1e-7) {
      low = std::min(low, box_of(f.Current()).z0);
    }
  }
  return low;
}

// The largest x of the result's faces on the wall y = 9.25 that reach below
// the step's top (z < -3): 2 where the rounding rolls on down the wall, 3
// where the wall stands beside its end.
double wall_below_step(const TopoDS_Shape& shape) {
  double x = -std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln p = surface.Plane();
    const Box b = box_of(f.Current());
    if (p.Axis().Direction().IsParallel(gp::DY(), 1e-9) && std::abs(p.Location().Y() - 9.25) < 1e-7 &&
        b.z0 < -3.0 - 1e-6) {
      x = std::max(x, b.x1);
    }
  }
  return x;
}

ShapePtr rounded(const Shape& body, const std::string& edge, double radius = 1.0) {
  FilletSet set;
  set.edges = {edge};
  set.radius = radius;
  try {
    return fillet("F3", body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the fillet failed: %s\n", error.what());
    return nullptr;
  }
}

void test_rounding_rolls_on_past_a_narrow_step() {
  const ShapePtr body = tab_on_step();
  if (!body) {
    return;
  }
  const std::string edge = upright_edge(*body, 9.25);
  CHECK(!edge.empty());
  if (edge.empty()) {
    return;
  }
  const ShapePtr result = rounded(*body, edge);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  // Below the step: between the wall (y = 9.25), the circle about
  // (2, 10.25) and the diagonal x + y = 12, which crosses the circle at
  // x = 2 + a.
  const double a = (7.5 + std::sqrt(7.75)) / 4.0 - 2.0;
  const double under_circle = a - 0.5 * (a * std::sqrt(1.0 - a * a) + std::asin(a));
  const double under_diagonal = 0.5 * (0.75 - a) * (0.75 - a);
  const double exact = 3.0 * (1.0 - kPi / 4.0) + 2.0 * (under_circle + under_diagonal);
  const double lost = volume_of(body->occt()) - volume_of(shape);
  const double low = cylinder_low(shape, 2.0, 10.25);
  const double wall = wall_below_step(shape);
  std::printf("the edge at the narrow step rounded 1: lost %.6f (exact %.6f), the cylinder down to %.4f, "
              "the wall below the step up to x = %.4f\n",
              lost, exact, low, wall);
  // (Ended on the step's plane it lost 3 (1 - pi/4) = 0.6438.)
  CHECK_NEAR_TOL(lost, exact, 2e-4);
  CHECK(std::abs(low + 5.0) < 1e-6);
  CHECK(wall < 2.0 + 1e-5);
}

void test_rounding_beside_a_wall_going_on_ends_on_the_step() {
  const ShapePtr body = tab_on_step();
  if (!body) {
    return;
  }
  const std::string edge = upright_edge(*body, 12.75);
  CHECK(!edge.empty());
  if (edge.empty()) {
    return;
  }
  const ShapePtr result = rounded(*body, edge);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  const double lost = volume_of(body->occt()) - volume_of(shape);
  const double low = cylinder_low(shape, 2.0, 11.75);
  std::printf("the edge beside the wall going on rounded 1: lost %.6f (exact %.6f), the cylinder down to %.4f\n", lost,
              3.0 * (1.0 - kPi / 4.0), low);
  CHECK_NEAR_TOL(lost, 3.0 * (1.0 - kPi / 4.0), 1e-6);
  CHECK(std::abs(low + 3.0) < 1e-6);
}

void test_ride_on_a_narrow_side_goes_on_over_the_step() {
  constexpr double kThick = 5.0;
  constexpr double kLength = 50.0;
  constexpr double kRise = 2.27;
  constexpr double kRadius = 6.0;
  constexpr double kSlope = (64.05 - 52.27) / (83.5 - kThick);
  const ShapePtr body =
      prism("F1", {gp_Pnt2d(0.0, 0.0), gp_Pnt2d(kLength, 0.0), gp_Pnt2d(kLength, kThick),
                   gp_Pnt2d(kLength + kRise, kThick), gp_Pnt2d(64.05, 83.5), gp_Pnt2d(0.0, 83.5)},
            0.0, kThick);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  std::string edge;
  for (int e = 0; e < body->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body->edge(e));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (middle.Distance(gp_Pnt(0.5 * kLength, 0.0, 0.0)) < 1e-7) {
      edge = body->edge_name(e);
    }
  }
  CHECK(!edge.empty());
  if (edge.empty()) {
    return;
  }
  const ShapePtr result = rounded(*body, edge, kRadius);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shape = result->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  // The cylinder's axis lies at y = c, z = 6; the section between the two
  // faces and the circle, and past the ledge the raised part's corner
  // outside the circle, up to its sloped top.
  const double c = std::sqrt(kRadius * kRadius - (kRadius - kThick) * (kRadius - kThick));
  const auto primitive = [](double u) {
    return 0.5 * (u * std::sqrt(kRadius * kRadius - u * u) + kRadius * kRadius * std::asin(u / kRadius));
  };
  const double section = kThick * c - (primitive(kThick - kRadius) - primitive(-kRadius));
  const double end = std::asin((c - kThick) / kRadius);
  const int n = 200;
  double corner = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double t = end * i / n;
    const double depth = c - kThick - kRadius * std::sin(t);
    const double weight = i == 0 || i == n ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    corner += weight * (kRise * depth + 0.5 * kSlope * depth * depth) * kRadius * std::sin(t) * end / (3.0 * n);
  }
  const double exact = section * kLength + corner;
  const double lost = volume_of(body->occt()) - volume_of(shape);
  double reach = 0.0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kRadius) < 1e-7) {
      reach = std::max(reach, box_of(f.Current()).x1);
    }
  }
  std::printf("the plate's long edge rounded 6: lost %.6f (exact %.6f, %.6f of it past the ledge), "
              "the cylinder on to %.6f\n",
              lost, exact, corner, reach);
  CHECK_NEAR_TOL(lost, exact, 1e-4);
  CHECK(std::abs(reach - (kLength + kRise + kSlope * (c - kThick))) < 1e-5);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_end_past_narrow_step) {
  test::guarded("test_rounding_rolls_on_past_a_narrow_step", test::test_rounding_rolls_on_past_a_narrow_step);
  test::guarded("test_rounding_beside_a_wall_going_on_ends_on_the_step",
                test::test_rounding_beside_a_wall_going_on_ends_on_the_step);
  test::guarded("test_ride_on_a_narrow_side_goes_on_over_the_step",
                test::test_ride_on_a_narrow_side_goes_on_over_the_step);
  if (test::failures == 0) {
    std::puts("test_fillet_end_past_narrow_step: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
