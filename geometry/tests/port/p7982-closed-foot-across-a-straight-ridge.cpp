// SPDX-License-Identifier: MIT
// Port patch 7982: a closed chain rounded from a vertex it goes on tangentially
// at, whichever of its edges is named first (mitcad#7982).
//
// A round boss of radius 10 stands across the straight line x = 0 between two
// flat slopes, its whole foot rounded. The foot turns by a few degrees where it
// crosses the line and is walked as one closed chain, which started at the edge
// named first: each of them here.
//
// Without the patch the body was not valid, and 1000 mm3 too large, where the
// chain started at an end of a ridge; and not valid where the boss's seam stands
// at one end of a valley and the chain started at the other.
//
// The volumes are the block's and the boss's, and what the ball leaves in the
// corner under it, integrated without OCCT.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kBoss   = 10.0; // the boss's radius

// A block 80 by 80 whose top rises by `left` and `right` degrees from the line
// x = 0 (negative: it falls), the boss in its middle, its seam at `seam` degrees
// from the x axis: 0 across the line, 90 at the line's end.
TopoDS_Shape boss_across_line(double left, double right, double seam) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-40, -40, -30));
  outline.Add(gp_Pnt(-40, -40, 40.0 * std::tan(left * kDegree)));
  outline.Add(gp_Pnt(0, -40, 0));
  outline.Add(gp_Pnt(40, -40, 40.0 * std::tan(right * kDegree)));
  outline.Add(gp_Pnt(40, -40, -30));
  outline.Close();
  const TopoDS_Shape block =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 80, 0)).Shape();
  const gp_Dir       from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  const TopoDS_Shape boss =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -10), gp_Dir(0, 0, 1), from), kBoss, 30.0).Shape();
  BRepAlgoAPI_Fuse fuse(block, boss);
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

struct Rounded {
  TopoDS_Shape shape;
  gp_Pnt       start; // the vertex the chain starts at
};

// The foot rounded with `radius` as one chain. `as_named`: with the radius given
// after the chain is made, which leaves the chain's start where the first edge
// has its own.
Rounded round_foot(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& foot, double radius, bool as_named) {
  BRepFilletAPI_MakeFillet fillet(body);
  if (as_named) {
    fillet.Add(foot.front());
    if (fillet.NbContours() == 1) {
      fillet.SetRadius(radius, 1, 1);
    }
  } else {
    for (const TopoDS_Edge& edge : foot) {
      fillet.Add(radius, edge);
    }
  }
  CHECK(fillet.NbContours() == 1);
  if (fillet.NbContours() != 1) {
    return {};
  }
  Rounded result;
  result.start = BRep_Tool::Pnt(fillet.FirstVertex(1));
  result.shape = port::built(fillet, "fillet");
  return result;
}

bool is_one_valid_solid(const TopoDS_Shape& shape) {
  return port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
}

// From each edge of the foot on in turn: one valid solid of the volume `wanted`.
void check_from_each_edge(double left, double right, double seam, double radius, double wanted) {
  const TopoDS_Shape body = boss_across_line(left, right, seam);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y()) - kBoss) < 1e-6 && std::abs(p.Z()) < 6.0;
  });
  CHECK(foot.size() >= 2);
  for (std::size_t first = 0; first < foot.size(); ++first) {
    const Rounded result = round_foot(body, foot, radius, false);
    const bool    right_kind = is_one_valid_solid(result.shape);
    const double  volume     = result.shape.IsNull() ? 0.0 : port::volume_of(result.shape);
    const bool    is_right   = right_kind && std::abs(volume - wanted) <= 1.0;
    std::printf("slopes %g and %g, seam %g, radius %g, edge %zu of %zu: from (%.3f %.3f) %.4f mm3, %.4f wanted%s\n",
                left, right, seam, radius, first + 1, foot.size(), result.start.X(), result.start.Y(), volume, wanted,
                right_kind ? "" : ", not one valid solid");
    if (!is_right) {
      // Which starts are right tells whether the choice of the start is wrong or
      // the walk from it.
      const Rounded named = round_foot(body, foot, radius, true);
      std::printf("  started where the edge does, (%.3f %.3f): %.4f mm3%s\n", named.start.X(), named.start.Y(),
                  named.shape.IsNull() ? 0.0 : port::volume_of(named.shape),
                  is_one_valid_solid(named.shape) ? "" : ", not one valid solid");
    }
    CHECK(is_right);
    std::rotate(foot.begin(), foot.begin() + 1, foot.end());
  }
}

void test_foot_of_a_boss_across_a_straight_ridge() {
  // The reported body, and the seam on the other slope.
  check_from_each_edge(-2, -3, 0, 1.5, 192781.756);
  check_from_each_edge(-2, -3, 180, 1.5, 192781.756);
  // Another radius, equal slopes, and slight ones.
  check_from_each_edge(-2, -3, 0, 3.0, 192873.573);
  check_from_each_edge(-2, -2, 0, 1.5, 193889.646);
  check_from_each_edge(-0.5, -0.5, 0, 1.5, 197208.728);
}

void test_foot_of_a_boss_across_a_valley_with_its_seam_at_the_end() {
  check_from_each_edge(2, 3, 90, 1.5, 203847.500);
}

// The radii of a varying rounding are given from the chain's first vertex on:
// that stays the start of the edge named, wherever the chain turns.
void test_varying_radius_keeps_its_start() {
  const TopoDS_Shape       body = boss_across_line(-2, -3, 0);
  std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y()) - kBoss) < 1e-6 && std::abs(p.Z()) < 6.0;
  });
  CHECK(foot.size() == 3);
  for (const TopoDS_Edge& edge : foot) {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.Add(1.0, 2.0, edge);
    CHECK(fillet.NbContours() == 1);
    if (fillet.NbContours() == 1) {
      CHECK(fillet.FirstVertex(1).IsSame(TopExp::FirstVertex(edge)));
    }
  }
}

// (W-252) The seam at the ridge's end, the reported slopes: the foot is two
// arcs that turn at both of their vertices. Asked as MitCad asks
// (StopChainsAtTurns) the contours end at the ridge and meet over it. One
// closed walk is not valid there or not made: on the wall the ball steps over
// the seam between its two places at the ridge's end.
void test_seam_at_the_ridges_end_with_contours_that_stop_at_it() {
  const TopoDS_Shape       body = boss_across_line(-2, -3, 90);
  std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y()) - kBoss) < 1e-6 && std::abs(p.Z()) < 6.0;
  });
  CHECK(foot.size() == 2);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : foot) {
    given.Add(edge);
  }
  for (std::size_t first = 0; first < foot.size(); ++first) {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : foot) {
      fillet.Add(1.5, edge);
    }
    CHECK(fillet.NbContours() == 2);
    const TopoDS_Shape result = port::built(fillet, "fillet");
    CHECK(is_one_valid_solid(result));
    if (!result.IsNull()) {
      std::printf("seam at the ridge's end, edge %zu first: %.4f mm3, tolerance %.2g\n", first + 1,
                  port::volume_of(result), port::max_tolerance(result));
      CHECK(std::abs(port::volume_of(result) - 192781.756) < 0.01);
      CHECK(port::max_tolerance(result) < 0.005);
    }
    std::rotate(foot.begin(), foot.begin() + 1, foot.end());
  }
}

} // namespace

MITCAD_PORT_TEST("7982", test_foot_of_a_boss_across_a_straight_ridge);
MITCAD_PORT_TEST("7982", test_foot_of_a_boss_across_a_valley_with_its_seam_at_the_end);
MITCAD_PORT_TEST("7982", test_varying_radius_keeps_its_start);
MITCAD_PORT_TEST("7982", test_seam_at_the_ridges_end_with_contours_that_stop_at_it);
