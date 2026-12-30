// SPDX-License-Identifier: MIT
// Port patch 7710: two edges rounded to a corner where the seam of the wall
// they share ends, or the border between two faces of it (mitcad#7710).
//
// Two round posts joined, the body of OCCT's own blend/simple/P7: one of
// radius 50, 200 high, and one of radius 50 with its top at 150. Three edges
// run to each of the two corners on the lower top: the taller post's foot, the
// top's rim and the upright line between the posts. The rim and the line are
// rounded with 5, and the foot and the line, the third edge left sharp. The
// taller post's seam lies at the corner; or its side is two half faces whose
// border lies there. Each is one valid solid as large as with the seam on the
// far side: 2143798.14 mm3 with the rim and the line, 2145462.62 mm3 with the
// foot and the line. A second pair of posts has other radii.
//
// Without the patch the rim and the line at the seam were not built, nor were
// the foot and the line at the border at y > 0; at y < 0 those gave a body that
// was not valid.
//
// Then the taller post's side in two parts that meet at both corners, and both
// lines rounded with the foot or with the rim: the foot's contact goes over a
// border at each of its ends.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kTall   = 200.0; // the taller post's height
constexpr double kTop    = 150.0; // the lower post's top
constexpr double kBottom = 30.0;  // and its bottom

using Edges = std::vector<TopoDS_Edge>;

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

// The side and ends of a round post about the z axis over `angle` from `from`;
// a whole turn has its seam at `from`.
TopoDS_Shape post(double radius, double height, double from, double angle) {
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(from), std::sin(from), 0));
  return BRepPrimAPI_MakeCylinder(axes, radius, height, angle).Shape();
}

Edges with(Edges edges, const Edges& more) {
  edges.insert(edges.end(), more.begin(), more.end());
  return edges;
}

// Rounds `edges` of `body`; the volume, 0 where the result is not one valid solid.
double rounded_volume(const TopoDS_Shape& body, const Edges& edges, double radius, const char* where,
                      const char* what) {
  const double       before = port::volume_of(body);
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  const bool         right  = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s, %s: %.4f mm3%s\n", where, what, volume, right ? "" : ", not one valid solid");
  CHECK(right);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return right ? volume : 0.0;
}

struct Posts {
  double tall;   // the taller post's radius
  double low;    // the lower one's
  double apart;  // between their axes, along x
  double radius; // of the roundings
  double rim;    // the volume with the rim and the line rounded, 0 where only compared
  double foot;   // and with the foot and the line
};

// The corners on the lower top, at this x and at y and -y.
double corner_x(const Posts& posts) {
  return (posts.apart * posts.apart + posts.tall * posts.tall - posts.low * posts.low) / (2.0 * posts.apart);
}

TopoDS_Shape lower_post(const Posts& posts) {
  const gp_Ax2 axes(gp_Pnt(posts.apart, 0, kBottom), gp_Dir(0, 0, 1));
  return BRepPrimAPI_MakeCylinder(axes, posts.low, kTop - kBottom).Shape();
}

bool on_circle(const gp_Pnt& p, double x, double r) { return std::abs(std::hypot(p.X() - x, p.Y()) - r) < 1e-6; }

bool on_top(const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6; }

Edges rim_of(const TopoDS_Shape& body, const Posts& posts) {
  return port::edges_where(body, [&](const gp_Pnt& p) { return on_top(p) && on_circle(p, posts.apart, posts.low); });
}

Edges foot_of(const TopoDS_Shape& body, const Posts& posts) {
  return port::edges_where(body, [&](const gp_Pnt& p) { return on_top(p) && on_circle(p, 0.0, posts.tall); });
}

// The upright line between the posts at y < 0 (side -1) or y > 0.
Edges line_of(const TopoDS_Shape& body, const Posts& posts, double side) {
  return port::edges_where(body, [&](const gp_Pnt& p) {
    return p.Y() * side > 0 && p.Z() > kBottom && p.Z() < kTop - 1e-3 && on_circle(p, 0.0, posts.tall)
           && on_circle(p, posts.apart, posts.low);
  });
}

void check_posts(const Posts& posts) {
  const double angle = std::acos(corner_x(posts) / posts.tall);

  // The seam at `turn`, or with `halves` borders there and across from it.
  const auto round_both = [&](double turn, bool halves, double side, const char* where, double& rim, double& foot) {
    const TopoDS_Shape tall = halves ? joined(post(posts.tall, kTall, turn, kPi), post(posts.tall, kTall, turn + kPi, kPi))
                                     : post(posts.tall, kTall, turn, 2.0 * kPi);
    const TopoDS_Shape body = tall.IsNull() ? tall : joined(tall, lower_post(posts));
    CHECK(port::valid(body));
    rim = foot = 0.0;
    if (body.IsNull()) {
      return;
    }
    const Edges line = line_of(body, posts, side);
    CHECK(line.size() == 1);
    rim  = rounded_volume(body, with(rim_of(body, posts), line), posts.radius, where, "rim and line");
    foot = rounded_volume(body, with(foot_of(body, posts), line), posts.radius, where, "foot and line");
  };

  double rim = 0.0, foot = 0.0;
  round_both(kPi, false, -1.0, "seam on the far side", rim, foot);
  if (posts.rim > 0.0) {
    CHECK(std::abs(rim - posts.rim) <= 0.1);
    CHECK(std::abs(foot - posts.foot) <= 0.1);
  }
  for (const bool halves : {false, true}) {
    for (const double side : {-1.0, 1.0}) {
      const char* where = halves ? (side < 0.0 ? "border at y < 0" : "border at y > 0")
                                 : (side < 0.0 ? "seam at y < 0" : "seam at y > 0");
      double rim_here = 0.0, foot_here = 0.0;
      round_both(side * angle, halves, side, where, rim_here, foot_here);
      CHECK(std::abs(rim_here - rim) <= 1.0);
      CHECK(std::abs(foot_here - foot) <= 1.0);
    }
  }
}

void test_two_of_three_edges_of_two_equal_posts() { check_posts({50.0, 50.0, 50.0, 5.0, 2143798.14, 2145462.62}); }

void test_two_of_three_edges_of_two_other_posts() { check_posts({40.0, 50.0, 60.0, 4.0, 0.0, 0.0}); }

// Both lines and the foot, and both lines and the rim, of the other posts: with
// the taller one's side one face, its seam on the far side, and in two parts
// that meet at both corners.
void test_both_lines_with_a_border_at_each_corner() {
  const Posts  posts  = {40.0, 50.0, 60.0, 4.0, 0.0, 0.0};
  const double angle  = std::acos(corner_x(posts) / posts.tall);
  const auto   volume = [&](const TopoDS_Shape& tall, const char* where, double& rim, double& foot) {
    const TopoDS_Shape body = tall.IsNull() ? tall : joined(tall, lower_post(posts));
    CHECK(port::valid(body));
    rim = foot = 0.0;
    if (body.IsNull()) {
      return;
    }
    const Edges lines = with(line_of(body, posts, -1.0), line_of(body, posts, 1.0));
    CHECK(lines.size() == 2);
    rim  = rounded_volume(body, with(rim_of(body, posts), lines), posts.radius, where, "rim and both lines");
    foot = rounded_volume(body, with(foot_of(body, posts), lines), posts.radius, where, "foot and both lines");
  };
  double rim = 0.0, foot = 0.0, rim_there = 0.0, foot_there = 0.0;
  volume(post(posts.tall, kTall, kPi, 2.0 * kPi), "seam on the far side", rim, foot);
  volume(joined(post(posts.tall, kTall, -angle, 2.0 * angle), post(posts.tall, kTall, angle, 2.0 * (kPi - angle))),
         "borders at both corners", rim_there, foot_there);
  CHECK(std::abs(rim_there - rim) <= 1.0);
  CHECK(std::abs(foot_there - foot) <= 1.0);
}

} // namespace

MITCAD_PORT_TEST("7710", test_two_of_three_edges_of_two_equal_posts);
MITCAD_PORT_TEST("7710", test_two_of_three_edges_of_two_other_posts);
MITCAD_PORT_TEST("7710", test_both_lines_with_a_border_at_each_corner);
