// SPDX-License-Identifier: MIT
// A concave crease rounded up to its ends on two walls (mitcad#4033).
//
// A bar 100 wide (x from -50 to 50) and 30 high (y from -30 to 0), its
// ends slanted: z from y / 2 to 8 + y / 2 (8 long at its top, y = 0), its
// two top edges rounded with 15 first: a flat top 70 wide is left between
// the two roundings. On that top a boss stands, the whole flat top its
// foot, its ends the planes z = 0 and z = 8: the section between the foot
// and an arc of radius 129 through the foot's ends, (-35, 0) and (35, 0).
// Where the arc meets an earlier rounding (at the foot's ends, where the
// rounding leaves the flat top) a concave crease runs along z, the two
// cylinders 15.7 degrees from tangent there. Each crease is rounded with
// 100: the ball touches the earlier rounding 2.4 and the arc 5.0 from the
// crease.
//
// At each end of a crease four faces meet: the arc's and the earlier
// rounding's, the boss's end plane and the bar's slanted end, which meet
// along the foot's edge. The geometry kernel's rounding found no single
// face to end on there ("more than three sharp edges meet") at any size.
// As the bodies stored in the files hold it, the rounding ends on the
// boss's end plane, which the crease leaves squarely, and on the bar's
// slanted end's plane wherever that lies inside the boss's end: at the
// top (z = 8) the bar's end lies below the boss's end plane over the bar
// (y < 0), and the rounding's material there is cut off down to it; at
// the bottom (z = 0) the bar's end lies past the boss's end plane over
// the bar, and the rounding goes on down to it, while over the boss
// (y > 0) the bar's end's plane lies inside the boss's end, and the
// rounding is cut back up to it. So the rounding runs 8 over the bar and
// 8 - y / 2 over the boss: the volume grows by 8 times the section between
// the two cylinders and the ball's arc less half its first moment over
// the boss, per crease.
//
// Checked: one valid closed solid, every face named, the rounding's face a
// cylinder of radius 100 about the ball's centre, the volume the exact one
// within 1e-6, the rounding ending on z = y / 2 and z = 8 over the boss and
// on the bar's ends over the bar.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_XY.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The regions on the XY plane extruded along +Z from z = start to z = end
// (this program does not link the old suite's helpers).
ShapePtr prism_z(const std::string& feature, std::vector<Region> regions, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return mitcad::geometry::extrude(spec);
}

constexpr double kHalfWidth = 50.0; // the bar's half width
constexpr double kDepth = 30.0;     // the bar's height under its top
constexpr double kLength = 8.0;     // along z at the top
constexpr double kFirst = 15.0;     // the top edges rounded first
constexpr double kArc = 129.0;      // the boss's arc
constexpr double kRadius = 100.0;   // the creases rounded
constexpr double kPi = 3.14159265358979323846;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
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

// The name of the edge whose middle is at p (empty when none is).
std::string edge_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(shape.edge(i)))) {
      continue;
    }
    const BRepAdaptor_Curve curve(TopoDS::Edge(shape.edge(i)));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

// A region of straight lines c<first>.. through the points (closed).
Region polygon(int first, const std::vector<gp_Pnt2d>& points) {
  Region region;
  Loop loop;
  std::string name = "r{";
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(first + static_cast<int>(i));
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
    name += (i == 0 ? "" : ",") + segment.name;
  }
  region.loops.push_back(loop);
  region.name = name + "}";
  return region;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

bool all_faces_named(const Shape& shape) {
  bool all = true;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (shape.face_names(f).empty()) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(shape.face(f), props);
      const gp_Pnt c = props.CentreOfMass();
      std::fprintf(stderr, "face %d has no name (surface kind %d, area %.6g, centre %.4f %.4f %.4f)\n", f,
                   static_cast<int>(BRepAdaptor_Surface(shape.face(f)).GetType()), props.Mass(), c.X(), c.Y(),
                   c.Z());
      all = false;
    }
  }
  return all;
}

int face_holding(const Shape& shape, const std::string& name) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& held : shape.face_names(f)) {
      if (held == name || held.compare(0, name.size() + 1, name + "#") == 0) {
        return f;
      }
    }
  }
  return -1;
}

// The signed area x dy - y dx / 2 along an arc of a circle about c from a
// to b, the shorter way round.
double arc_area(const gp_XY& c, double r, const gp_XY& a, const gp_XY& b) {
  const double from = std::atan2(a.Y() - c.Y(), a.X() - c.X());
  double to = std::atan2(b.Y() - c.Y(), b.X() - c.X());
  while (to - from > kPi) {
    to -= 2.0 * kPi;
  }
  while (to - from < -kPi) {
    to += 2.0 * kPi;
  }
  return 0.5 * (r * r * (to - from) + c.X() * r * (std::sin(to) - std::sin(from)) -
                c.Y() * r * (std::cos(to) - std::cos(from)));
}

void test_creases_rounded_on_two_walls() {
  const double foot = kHalfWidth - kFirst;
  // The bar: its section in the plane x = 0 (sketch x along z, sketch y
  // along y), swept along x.
  ExtrudeSpec bar;
  bar.feature = "F1";
  bar.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  bar.frame.x_axis = gp_Dir(0.0, 0.0, 1.0);
  bar.frame.y_axis = gp_Dir(0.0, 1.0, 0.0);
  bar.direction = gp_Dir(1.0, 0.0, 0.0);
  bar.start = -kHalfWidth;
  bar.end = kHalfWidth;
  bar.regions = {polygon(1, {gp_Pnt2d(-0.5 * kDepth, -kDepth), gp_Pnt2d(kLength - 0.5 * kDepth, -kDepth),
                             gp_Pnt2d(kLength, 0.0), gp_Pnt2d(0.0, 0.0)})};
  const ShapePtr block = mitcad::geometry::extrude(bar);
  const std::string left = edge_at(*block, gp_Pnt(-kHalfWidth, 0.0, 0.5 * kLength));
  const std::string right = edge_at(*block, gp_Pnt(kHalfWidth, 0.0, 0.5 * kLength));
  CHECK(!left.empty() && !right.empty());
  if (left.empty() || right.empty()) {
    return;
  }
  const ShapePtr rounded = fillet("F2", *block, {left, right}, kFirst);
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  // The boss: the foot and the arc through its ends, about (0, -below).
  const double below = std::sqrt(kArc * kArc - foot * foot);
  const double start = std::atan2(below, foot);
  Region boss;
  boss.name = "r{c5,c6}";
  Loop loop;
  Segment base;
  base.name = "c5";
  base.start = gp_Pnt2d(-foot, 0.0);
  base.end = gp_Pnt2d(foot, 0.0);
  Segment arc;
  arc.name = "c6";
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(0.0, -below);
  arc.radius = kArc;
  arc.start_angle = start;
  arc.end_angle = kPi - start;
  loop.segments = {base, arc};
  boss.loops.push_back(loop);
  const ShapePtr standing = prism_z("F3", {boss}, 0.0, kLength);
  const BooleanResult joined = boolean(BooleanOp::Join, {rounded.get()}, *standing);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const std::string crease_right = edge_at(*body, gp_Pnt(foot, 0.0, 0.5 * kLength));
  const std::string crease_left = edge_at(*body, gp_Pnt(-foot, 0.0, 0.5 * kLength));
  CHECK(!crease_right.empty() && !crease_left.empty());
  if (crease_right.empty() || crease_left.empty()) {
    return;
  }
  ShapePtr made;
  try {
    made = fillet("F4", *body, {crease_right, crease_left}, kRadius);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the creases: fail: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& shape = made->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(all_faces_named(*made));

  // The ball at the right crease, outside both cylinders: 15 + 100 from
  // the earlier rounding's axis, 129 + 100 from the arc's, the one of the
  // two such points nearer the crease.
  const gp_XY crease(foot, 0.0);
  const gp_XY first_axis(foot, -kFirst);
  const gp_XY arc_axis(0.0, -below);
  const double r1 = kArc + kRadius;
  const double r2 = kFirst + kRadius;
  const gp_XY between = first_axis - arc_axis;
  const double d = between.Modulus();
  const double a = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
  const double h = std::sqrt(r1 * r1 - a * a);
  const gp_XY along = between / d;
  const gp_XY across(-along.Y(), along.X());
  const gp_XY one = arc_axis + along * a + across * h;
  const gp_XY other = arc_axis + along * a - across * h;
  const gp_XY centre = (one - crease).Modulus() < (other - crease).Modulus() ? one : other;
  const gp_XY on_first = first_axis + (centre - first_axis) * (kFirst / r2);
  const gp_XY on_arc = arc_axis + (centre - arc_axis) * (kArc / r1);
  std::printf("the creases: the ball touches %.4f and %.4f from the crease\n", (on_first - crease).Modulus(),
              (on_arc - crease).Modulus());

  // The rounding: a cylinder of the radius about the ball's centre.
  const int rounding = face_holding(*made, "F4:fillet(" + crease_right + ")");
  CHECK(rounding >= 0);
  if (rounding >= 0) {
    const BRepAdaptor_Surface surface(TopoDS::Face(made->face(rounding)));
    double worst = 0.0;
    for (int i = 0; i <= 10; ++i) {
      for (int j = 0; j <= 10; ++j) {
        const double u = surface.FirstUParameter() + (surface.LastUParameter() - surface.FirstUParameter()) * i / 10.0;
        const double v = surface.FirstVParameter() + (surface.LastVParameter() - surface.FirstVParameter()) * j / 10.0;
        const gp_Pnt p = surface.Value(u, v);
        worst = std::max(worst, std::abs(std::hypot(p.X() - centre.X(), p.Y() - centre.Y()) - kRadius));
      }
    }
    std::printf("the creases: the rounding up to %.3g off the ball\n", worst);
    CHECK(worst < 1e-6);
  }

  // The section the rounding fills: from the crease along the earlier
  // rounding to its contact, along the ball to the contact on the arc,
  // back along the arc; 8 long, at both creases.
  const double section = std::abs(arc_area(first_axis, kFirst, crease, on_first) +
                                  arc_area(centre, kRadius, on_first, on_arc) + arc_area(arc_axis, kArc, on_arc, crease));
  // Its first moment over the boss, the integral of y dA where y > 0
  // (Simpson's rule, on each side of the crease, where the lower bound
  // turns from the arc to the earlier rounding).
  const auto ball = [&](double x) {
    return centre.Y() - std::sqrt(kRadius * kRadius - (x - centre.X()) * (x - centre.X()));
  };
  const auto lower = [&](double x) {
    return x <= foot ? -below + std::sqrt(kArc * kArc - x * x)
                     : -kFirst + std::sqrt(kFirst * kFirst - (x - foot) * (x - foot));
  };
  const auto moment_at = [&](double x) {
    const double high_y = std::max(ball(x), 0.0);
    const double low_y = std::min(std::max(lower(x), 0.0), high_y);
    return 0.5 * (high_y * high_y - low_y * low_y);
  };
  const auto simpson = [&](double from, double to) {
    const int steps = 20000;
    const double step = (to - from) / steps;
    double sum = moment_at(from) + moment_at(to);
    for (int i = 1; i < steps; ++i) {
      sum += (i % 2 == 1 ? 4.0 : 2.0) * moment_at(from + step * i);
    }
    return sum * step / 3.0;
  };
  const double moment = simpson(on_arc.X(), foot) + simpson(foot, on_first.X());
  // Over the bar (y < 0) the rounding runs between the bar's slanted ends,
  // 8 long; over the boss (y > 0) from the bar's end's plane, z = y / 2,
  // to the boss's end, z = 8: 8 - y / 2 long.
  const double before = volume_of(body->occt());
  const double after = volume_of(shape);
  const double exact = before + 2.0 * (kLength * section - 0.5 * moment);
  std::printf("the creases: section %.6f, its moment over the boss %.6f, volume %.6f -> %.6f, exact %.6f\n", section,
              moment, before, after, exact);
  CHECK_NEAR_TOL(after, exact, 1e-6);

  // Over the boss (y > 0): half way from the crease to the ball, the
  // rounding's material from the bar's end's plane, z = y / 2, to z = 8.
  const gp_XY to_centre = (centre - crease) / (centre - crease).Modulus();
  const gp_XY high = crease + to_centre * (0.5 * ((centre - crease).Modulus() - kRadius));
  CHECK(high.Y() > 0.0);
  CHECK(inside(*made, gp_Pnt(high.X(), high.Y(), 0.5 * kLength)));
  CHECK(inside(*made, gp_Pnt(high.X(), high.Y(), 0.5 * high.Y() + 0.01)));
  CHECK(!inside(*made, gp_Pnt(high.X(), high.Y(), 0.5 * high.Y() - 0.01)));
  CHECK(inside(*made, gp_Pnt(high.X(), high.Y(), kLength - 0.01)));
  CHECK(!inside(*made, gp_Pnt(high.X(), high.Y(), kLength + 0.01)));
  // Over the bar (y < 0): half way between the crease and the contact on
  // the earlier rounding, between that rounding and the ball's arc, the
  // rounding's material between the bar's slanted ends, z = y / 2 and
  // z = 8 + y / 2.
  const double x = foot + 0.5 * (on_first.X() - foot);
  const double y_first = -kFirst + std::sqrt(kFirst * kFirst - (x - foot) * (x - foot));
  const double y_ball = centre.Y() - std::sqrt(kRadius * kRadius - (x - centre.X()) * (x - centre.X()));
  CHECK(y_first < 0.0 && y_ball > y_first);
  const double y = 0.5 * (y_first + std::min(y_ball, 0.0));
  std::printf("the creases: over the bar at (%.4f, %.5f), the ends %.5f below the boss's\n", x, y, -0.5 * y);
  CHECK(inside(*made, gp_Pnt(x, y, 0.5 * kLength)));
  CHECK(inside(*made, gp_Pnt(x, y, kLength + 0.75 * y)));
  CHECK(!inside(*made, gp_Pnt(x, y, kLength + 0.25 * y)));
  CHECK(inside(*made, gp_Pnt(x, y, 0.25 * y)));
  CHECK(!inside(*made, gp_Pnt(x, y, 0.75 * y)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_crease_two_walls) {
  test::guarded("creases rounded up to two walls", test::test_creases_rounded_on_two_walls);
  if (test::failures == 0) {
    std::puts("test_fillet_crease_two_walls: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
