// SPDX-License-Identifier: MIT
// Port patch 7535: a rounding's end at a wall tangent to its face, where that
// face's seam cuts the rounding's edge near the wall (mitcad#7535).
//
// An arm 5 thick over z = 12 and a boss of radius 10 that hangs under it. The
// arm's two walls are tangent to the boss a little past its middle, and the
// arm ends there in the boss's own circle. The boss's foot on the arm's
// underside is rounded with 2 between the two tangent points. The walls cut
// the underside off before the ball's contact on it, from 29.7 degrees before
// the boss's middle on: there the ball's torus runs on past the underside's
// edge, cut by the wall, up to the tangent point.
//
// The foot is one edge, or two where the boss's seam meets it. Without the
// patch the ball rode on the underside's edge past a seam in one of the last
// stretches: 23.50 mm3 added with a strip of the boss's side left bare, or a
// body that is not valid. Each seam gives the same body now: one valid solid
// with the exact volume added, the underside and the boss's end one face each.
// The boss hangs 2 below the arm, as deep as the ball reaches (the rounding
// takes that side of it away exactly, its contact along the boss's own edge),
// and 5, where the contact crosses the seam inside the side.
//
// Where the edge that the ball's contact leaves across is rounded too, up to
// the same corner, the wall does not cut the ball there: the two roundings
// meet, and their corner closes the end. Two joined posts, the taller one's
// foot on the lower one's top and that top's rim (the body of OCCT's own
// blend/simple/P7), are rounded alike wherever the taller post's seam lies.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi        = 3.14159265358979323846;
constexpr double kBoss      = 10.0; // the boss's radius
constexpr double kMiddle    = 75.0; // its axis, along y
constexpr double kUnderside = 12.0; // the arm's underside
constexpr double kThick     = 5.0;  // and its thickness
constexpr double kTop       = 19.0; // the boss's top
constexpr double kSplit     = 18.0; // where a seam in two pieces is divided
constexpr double kRadius    = 2.0;
constexpr double kNear      = 0.01;
constexpr double kPlainNear = 0.0005; // the same measured with a few points a span
constexpr double kPost      = 50.0;  // two posts' radius
constexpr double kPostTop   = 150.0; // and the lower one's top

// The angle of the tangent points past the boss's middle.
double past_the_middle() { return std::asin(1.0 / 15.0); }

// A cylinder of the boss from `low` to `high`, its seam at `turn`; `down`: its
// axis, and with it the seam's curve, runs down.
TopoDS_Shape cylinder(double low, double high, double turn, bool down) {
  const gp_Dir start(std::cos(turn), std::sin(turn), 0);
  const gp_Ax2 axes(gp_Pnt(0, kMiddle, down ? high : low), gp_Dir(0, 0, down ? -1 : 1), start);
  return BRepPrimAPI_MakeCylinder(axes, kBoss, high - low).Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse join(a, b);
  return join.IsDone() && !join.HasErrors() ? join.Shape() : TopoDS_Shape();
}

// Faces and edges merged; the seam's vertex at kSplit kept with `keep_split`.
TopoDS_Shape merged(const TopoDS_Shape& shape, bool keep_split) {
  if (shape.IsNull()) {
    return shape;
  }
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  if (keep_split) {
    for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
      if (std::abs(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z() - kSplit) < 1e-6) {
        unify.KeepShape(v.Current());
      }
    }
  }
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape arm() {
  const double a  = past_the_middle();
  const double tx = kBoss * std::cos(a), ty = kMiddle + kBoss * std::sin(a);
  const double wy = 48.0, wx = tx + (ty - wy) * std::tan(a);

  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-wx, wy, kUnderside), gp_Pnt(wx, wy, kUnderside),
                                     gp_Pnt(tx, ty, kUnderside), gp_Pnt(-tx, ty, kUnderside), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, kThick)).Shape();
}

// The arm and the boss from `bottom`, the seam at `turn`; `opposite`: the
// seam above the arm in two pieces whose curves run opposite ways.
TopoDS_Shape arm_with_boss(double bottom, double turn, bool opposite) {
  if (!opposite) {
    return merged(fused(arm(), cylinder(bottom, kTop, turn, false)), false);
  }
  const TopoDS_Shape boss = fused(cylinder(bottom, kSplit, turn, false), cylinder(kSplit, kTop, turn, true));
  return boss.IsNull() ? boss : merged(fused(arm(), boss), true);
}

// What lies between the ball's torus, the boss's side and the underside,
// within the walls, up to the tangent points. At the angle t before a tangent
// point the wall lies kBoss / cos t from the axis.
double added_exactly() {
  constexpr int steps = 200000;
  const double  R     = kBoss + kRadius; // the ball's centres
  // The integral of rho * (height filled at rho) from the boss out to rho,
  // the height being r - sqrt(r^2 - (R - rho)^2).
  const auto up_to = [R](double rho) {
    // (With s = R - rho: rho = R - s, from s to r.)
    const auto part = [R](double s) {
      const double root = std::sqrt(std::max(0.0, kRadius * kRadius - s * s));
      return kRadius * (R * s - 0.5 * s * s)
             - R * 0.5 * (s * root + kRadius * kRadius * std::asin(std::min(1.0, s / kRadius)))
             - root * root * root / 3.0;
    };
    return part(kRadius) - part(R - rho);
  };
  const double half = 0.5 * kPi + past_the_middle(); // from the arm's middle to a tangent point
  double       sum  = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double t    = (i + 0.5) * half / steps;
    const double wall = t < 0.5 * kPi ? kBoss / std::cos(t) : 2.0 * R;
    sum += up_to(std::min(R, wall));
  }
  return 2.0 * sum * half / steps;
}

// The volume as BRepGProp gives it without a tolerance, from a few points a
// span of the edges' curves.
double plain_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The body's faces that lie flat at the height z.
int flat_faces_at(const TopoDS_Shape& body, double z) {
  int count = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9
        && std::abs(surface.Plane().Location().Z() - z) < 1e-6) {
      ++count;
    }
  }
  return count;
}

// The shape's edges shorter than `length`.
int edges_shorter_than(const TopoDS_Shape& shape, double length) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, TopAbs_EDGE, all);
  int count = 0;
  for (int i = 1; i <= all.Extent(); ++i) {
    GProp_GProps props;
    BRepGProp::LinearProperties(all(i), props);
    count += props.Mass() < length ? 1 : 0;
  }
  return count;
}

TopoDS_Shape check_foot(double bottom, double degrees, bool opposite) {
  const TopoDS_Shape body = arm_with_boss(bottom, degrees * kPi / 180.0, opposite);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return body;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> foot   = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kUnderside) < 1e-6 && std::abs(std::hypot(p.X(), p.Y() - kMiddle) - kBoss) < 1e-6;
  });
  // (One edge with the seam on the boss's free side, over the arm's end.)
  CHECK(foot.size() == (degrees == 90.0 ? 1u : 2u));
  const TopoDS_Shape result = port::rounded(body, foot, kRadius);
  CHECK(port::valid(result));
  if (result.IsNull()) {
    std::printf("bottom %.7f, seam at %g%s: not built\n", bottom, degrees, opposite ? ", two pieces" : "");
    return result;
  }
  const double added = port::volume_of(result) - before;
  std::printf("bottom %.7f, seam at %g%s: %.5f mm3 added of %.5f, %d faces\n", bottom, degrees,
              opposite ? ", two pieces" : "", added, added_exactly(), port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(added - added_exactly()) <= kNear);
  // (The wall touches the torus where their cut ends. The points of the
  // intersection crowded there, and the parameter of the spline through them
  // ran unevenly: 0.002 mm3 off with the seam at 230 degrees, the body itself
  // right.)
  CHECK(std::abs(plain_volume_of(result) - plain_volume_of(body) - added_exactly()) <= kPlainNear);
  CHECK(flat_faces_at(result, kUnderside) == 1);
  CHECK(flat_faces_at(result, bottom) == 1);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return result;
}

void test_foot_as_high_as_the_ball_reaches() {
  for (const double degrees : {0.0, 90.0, 180.0, 200.0, 230.0, 270.0, 340.0, 350.0}) {
    check_foot(kUnderside - kRadius, degrees, false);
  }
}

void test_foot_of_a_deeper_boss() {
  for (const int degrees : {200, 340}) {
    check_foot(kUnderside - 5.0, degrees, false);
  }
}

// The ball's contact on the boss runs along the boss's end edge where it lies
// within 0.00001 mm of it. Just inside that limit it was given to the edge, but
// its point on the seam was not the edge's vertex: a stub of the seam stayed, a
// face of no width (mitcad#7957). Just outside, a strip of the boss's side stays,
// the seam across it the one edge that short. A boss less deep than the ball
// reaches comes to the limit from inside: from 0.000001 mm on the ball rolls on the
// boss's end edge, port patch 8286's test.
void test_foot_of_a_boss_a_hair_deeper_or_less_deep() {
  for (const double degrees : {200.0, 230.0, 340.0}) {
    CHECK(edges_shorter_than(check_foot(kUnderside - kRadius - 9e-6, degrees, false), 2e-5) == 0);
    CHECK(edges_shorter_than(check_foot(kUnderside - kRadius - 1.1e-5, degrees, false), 2e-5) == 1);
  }
  CHECK(edges_shorter_than(check_foot(kUnderside - kRadius + 1e-7, 230.0, false), 2e-5) == 0);
}

// The underside ends at 209.7348 and 330.2652 degrees. With the seam a little
// past there the wall's cut has a short piece up to the seam, which rises off
// the underside by its square only: 0.001 mm at half a degree, 0.000001 mm at
// 0.005. It was taken for no cut, and nearer still for a contact along the
// underside's edge.
void test_seam_beside_the_end_of_the_underside() {
  for (const double degrees : {209.5, 209.7, 209.73, 330.3, 330.5}) {
    check_foot(kUnderside - kRadius, degrees, false);
  }
}

void test_foot_with_the_seam_in_two_opposite_pieces() {
  for (const int degrees : {200, 340}) {
    check_foot(kUnderside - kRadius, degrees, true);
  }
}

// Two posts of radius 50, 200 high and with its top at 150, joined: the
// taller one's foot on the other's top, that top's rim, and the upright line
// between the posts that both start at, rounded with 5. The taller post's
// seam at `degrees`; at 180 it lies on the free side, the foot one edge.
TopoDS_Shape posts_rounded(int degrees) {
  const double       turn = degrees * kPi / 180.0;
  const TopoDS_Shape tall =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0)),
                               kPost, 200.0)
          .Shape();
  const TopoDS_Shape low =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kPost, 0, 30.0), gp_Dir(0, 0, 1)), kPost, kPostTop - 30.0).Shape();
  const TopoDS_Shape body = fused(tall, low);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return body;
  }
  const auto on = [](const gp_Pnt& p, double x) { return std::abs(std::hypot(p.X() - x, p.Y()) - kPost) < 1e-6; };
  const std::vector<TopoDS_Edge> foot = port::edges_where(
      body, [&](const gp_Pnt& p) { return std::abs(p.Z() - kPostTop) < 1e-6 && on(p, 0.0); });
  const std::vector<TopoDS_Edge> rim = port::edges_where(
      body, [&](const gp_Pnt& p) { return std::abs(p.Z() - kPostTop) < 1e-6 && on(p, kPost); });
  const std::vector<TopoDS_Edge> line = port::edges_where(body, [&](const gp_Pnt& p) {
    return p.Y() < 0 && p.Z() > 30.0 - 1e-6 && p.Z() < kPostTop + 1e-6 && on(p, 0.0) && on(p, kPost);
  });
  CHECK(foot.size() == (degrees == 180 ? 1u : 2u));
  CHECK(rim.size() == 2);
  CHECK(line.size() == 1);
  std::vector<TopoDS_Edge> edges = foot;
  edges.insert(edges.end(), rim.begin(), rim.end());
  edges.insert(edges.end(), line.begin(), line.end());
  return port::rounded(body, edges, 5.0);
}

void test_foot_and_rim_rounded_to_one_corner() {
  const TopoDS_Shape one_edge = posts_rounded(180);
  CHECK(port::valid(one_edge));
  if (one_edge.IsNull()) {
    return;
  }
  for (const int degrees : {0, 25}) {
    const TopoDS_Shape result = posts_rounded(degrees);
    CHECK(port::valid(result));
    if (result.IsNull()) {
      std::printf("two posts, seam at %d: not built\n", degrees);
      continue;
    }
    std::printf("two posts, seam at %d: %.4f mm3, %.4f with the foot one edge\n", degrees, port::volume_of(result),
                port::volume_of(one_edge));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(port::volume_of(result) - port::volume_of(one_edge)) <= kNear);
  }
}

} // namespace

MITCAD_PORT_TEST("7535", test_foot_as_high_as_the_ball_reaches);
MITCAD_PORT_TEST("7535", test_foot_of_a_deeper_boss);
MITCAD_PORT_TEST("7535", test_foot_of_a_boss_a_hair_deeper_or_less_deep);
MITCAD_PORT_TEST("7535", test_seam_beside_the_end_of_the_underside);
MITCAD_PORT_TEST("7535", test_foot_with_the_seam_in_two_opposite_pieces);
MITCAD_PORT_TEST("7535", test_foot_and_rim_rounded_to_one_corner);
