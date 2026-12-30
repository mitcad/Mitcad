// SPDX-License-Identifier: MIT
// Port patch 7646: roundings that end at a corner where the seam of their wall
// lies, or the border between two faces of it (mitcad#7646).
//
// Two round posts joined, the body of OCCT's own blend/simple/P7: one of
// radius 50, 200 high, and one of radius 50 with its top at 150. Three edges
// run to each of the two corners on the lower top: the taller post's foot, the
// top's rim and the upright line between the posts. The foot alone is rounded
// with 5, and the foot, the rim and one of the lines together. The taller
// post's seam lies at one of the corners; or its side is two half faces whose
// border lies there. Each is one valid solid as large as with the seam on the
// free side: 2145330.36 mm3 with the foot alone, 2144320.58 mm3 with the three.
// There the corner's own patch differs a little from seam to seam.
//
// Without the patch the foot with the border there and the three with the seam
// or the border there were wrong: a body open at the corner, a third of it
// missing, 19676 mm3 too much, or none at all. The line alone is rounded too:
// its lower end lies on the same seam or border. The rim and the line without
// the foot, whose corner runs over the seam or the border past its end, are
// right at the border (port patch 7470 makes that corner; a crash without
// either) and at the seam either right or refused, never a body with a part
// missing. A second pair of posts has other radii.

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
constexpr double kTop    = 150.0; // the lower one's top
constexpr double kBottom = 30.0;  // and its bottom

struct Posts {
  const char* name;
  double      tall;   // the taller post's radius
  double      low;    // the lower one's
  double      apart;  // between their axes, along x
  double      radius; // of the roundings
  double      foot;   // the volume with the foot rounded, 0 where only compared
  double      all;    // and with the foot, the rim and a line
};

// The corners on the lower top: (x, y) and (x, -y).
gp_Pnt corner_of(const Posts& posts) {
  const double x =
      (posts.apart * posts.apart + posts.tall * posts.tall - posts.low * posts.low) / (2.0 * posts.apart);
  return gp_Pnt(x, std::sqrt(posts.tall * posts.tall - x * x), kTop);
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse join(a, b);
  return join.IsDone() && !join.HasErrors() ? join.Shape() : TopoDS_Shape();
}

// The posts joined, the taller one's seam at `turn`; `halves`: its side two
// half faces instead, their borders at `turn` and across from it.
TopoDS_Shape joined(const Posts& posts, double turn, bool halves) {
  const auto post = [&](double from, double angle) {
    const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(from), std::sin(from), 0));
    return BRepPrimAPI_MakeCylinder(axes, posts.tall, kTall, angle).Shape();
  };
  const TopoDS_Shape tall = halves ? fused(post(turn, kPi), post(turn + kPi, kPi)) : post(turn, 2.0 * kPi);
  const TopoDS_Shape low =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(posts.apart, 0, kBottom), gp_Dir(0, 0, 1)), posts.low, kTop - kBottom)
          .Shape();
  return tall.IsNull() ? tall : fused(tall, low);
}

struct Edges {
  std::vector<TopoDS_Edge> foot, rim, below, above; // below, above: the line at y < 0 and at y > 0
};

Edges edges_of(const TopoDS_Shape& body, const Posts& posts) {
  const auto on = [](const gp_Pnt& p, double x, double r) { return std::abs(std::hypot(p.X() - x, p.Y()) - r) < 1e-6; };
  const auto flat = [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6; };
  const auto line = [&](double side) {
    return port::edges_where(body, [&](const gp_Pnt& p) {
      return p.Y() * side > 0 && p.Z() > kBottom && p.Z() < kTop - 1e-3 && on(p, 0.0, posts.tall)
             && on(p, posts.apart, posts.low);
    });
  };
  Edges edges;
  edges.foot  = port::edges_where(body, [&](const gp_Pnt& p) { return flat(p) && on(p, 0.0, posts.tall); });
  edges.rim   = port::edges_where(body, [&](const gp_Pnt& p) { return flat(p) && on(p, posts.apart, posts.low); });
  edges.below = line(-1.0);
  edges.above = line(1.0);
  return edges;
}

std::vector<TopoDS_Edge> rim_and(const Edges& edges, const std::vector<TopoDS_Edge>& line) {
  std::vector<TopoDS_Edge> all = edges.rim;
  all.insert(all.end(), line.begin(), line.end());
  return all;
}

std::vector<TopoDS_Edge> foot_rim_and(const Edges& edges, const std::vector<TopoDS_Edge>& line) {
  std::vector<TopoDS_Edge> all = edges.foot;
  const std::vector<TopoDS_Edge> others = rim_and(edges, line);
  all.insert(all.end(), others.begin(), others.end());
  return all;
}

// Rounds `edges` of `body`; the volume, 0 where the result is not one valid solid.
double rounded_volume(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, const Posts& posts,
                      const char* where, const char* what) {
  const double       before = port::volume_of(body);
  const TopoDS_Shape result = port::rounded(body, edges, posts.radius);
  const bool         right  = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s, %s, %s: %.4f mm3%s\n", posts.name, where, what, volume, right ? "" : ", not one valid solid");
  CHECK(right);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return right ? volume : 0.0;
}

void check_posts(const Posts& posts) {
  const TopoDS_Shape plain = joined(posts, kPi, false);
  CHECK(port::valid(plain));
  if (plain.IsNull()) {
    return;
  }
  const Edges at_free = edges_of(plain, posts);
  CHECK(at_free.foot.size() == 1 && at_free.below.size() == 1 && at_free.above.size() == 1);
  const double foot = rounded_volume(plain, at_free.foot, posts, "seam on the free side", "foot");
  const double all =
      rounded_volume(plain, foot_rim_and(at_free, at_free.below), posts, "seam on the free side", "foot, rim and line");
  const double line_alone = rounded_volume(plain, at_free.below, posts, "seam on the free side", "line");
  const double rim_line =
      rounded_volume(plain, rim_and(at_free, at_free.below), posts, "seam on the free side", "rim and line");
  if (posts.foot > 0.0) {
    CHECK(std::abs(foot - posts.foot) <= 0.01);
    CHECK(std::abs(all - posts.all) <= 50.0);
  }

  const gp_Pnt corner = corner_of(posts);
  const double angle  = std::atan2(corner.Y(), corner.X());
  for (const bool halves : {false, true}) {
    for (const double side : {-1.0, 1.0}) {
      const char* where = halves ? (side < 0.0 ? "border at y < 0" : "border at y > 0")
                                 : (side < 0.0 ? "seam at y < 0" : "seam at y > 0");
      const TopoDS_Shape body = joined(posts, side * angle, halves);
      CHECK(port::valid(body));
      if (body.IsNull()) {
        continue;
      }
      const Edges edges = edges_of(body, posts);
      CHECK(!edges.foot.empty() && !edges.rim.empty() && edges.below.size() == 1 && edges.above.size() == 1);
      const std::vector<TopoDS_Edge>& line = side < 0.0 ? edges.below : edges.above;
      CHECK(std::abs(rounded_volume(body, edges.foot, posts, where, "foot") - foot) <= 0.01);
      const double three = rounded_volume(body, foot_rim_and(edges, line), posts, where, "foot, rim and line");
      CHECK(std::abs(three - all) <= 50.0);
      CHECK(std::abs(rounded_volume(body, line, posts, where, "line") - line_alone) <= 0.01);
      const TopoDS_Shape two = port::rounded(body, rim_and(edges, line), posts.radius);
      const double two_volume = port::valid(two) ? port::volume_of(two) : 0.0;
      std::printf("%s, %s, rim and line: %.4f mm3%s\n", posts.name, where, two_volume,
                  two_volume > 0.0 ? "" : ", refused or not valid");
      CHECK((!halves && !port::valid(two)) || std::abs(two_volume - rim_line) <= 50.0);
    }
  }
}

void test_foot_rim_and_line_of_two_equal_posts() {
  check_posts({"equal posts", 50.0, 50.0, 50.0, 5.0, 2145330.36, 2144320.58});
}

void test_foot_rim_and_line_of_two_other_posts() {
  check_posts({"other posts", 40.0, 50.0, 60.0, 4.0, 0.0, 0.0});
}

} // namespace

MITCAD_PORT_TEST("7646", test_foot_rim_and_line_of_two_equal_posts);
MITCAD_PORT_TEST("7646", test_foot_rim_and_line_of_two_other_posts);
