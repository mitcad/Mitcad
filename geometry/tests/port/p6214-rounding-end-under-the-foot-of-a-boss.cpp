// SPDX-License-Identifier: MIT
// Port patch 6214: a rounding whose contact on one face runs under the foot
// of a boss just before its end, at a face square to the edge, ends there cut
// by the foot (mitcad#6214).
//
// A floor (z = 3) and a wall (its inner face at y = 3). A rib 3 wide (x = 0 to
// 3) and 5 high stands on the floor square against the wall; the edge between
// the rib's top (z = 8) and the wall is rounded with 10, so the contact on the
// wall lies at z = 18. A round boss of radius 10.5 stands on the wall, 3 high,
// its foot a cone out to a radius of 13.5, its axis at z = 30 and x = 6.5 (or
// mirrored, x = -3.5): the foot covers the wall at the contact's end on one of
// the rib's sides and leaves it free at the other. The contact leaves the wall
// across the foot's circle and does not come back before the end.
//
// The rounding runs on straight up to the rib's side, one cylinder face; the
// foot cuts it, and the rib's side grows up to the rounding, the wall and the
// foot. It adds 3 x 100 (1 - pi/4) less what the foot already fills. Before
// the patch the corner at that end failed ("OneCorner : bouchon non ecrit").

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius  = 10.0; // the rounding
constexpr double kBoss    = 10.5; // the boss
constexpr double kFoot    = 13.5; // its foot on the wall
constexpr double kAxisZ   = 30.0;
constexpr double kContact = 18.0; // z of the contact on the wall
constexpr double kSpacing = 60.0; // from one rib to the next

// The floor and the wall with a rib at x = 60 i and a boss beside each, its
// axis at offsets[i] from the rib's side. With ribs_first the ribs are fused
// as the first body, their faces before the wall's.
TopoDS_Shape ribs_beside_bosses(const std::vector<double>& offsets, bool ribs_first) {
  const double end = kSpacing * static_cast<double>(offsets.size());
  TopoDS_Shape body =
      BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 0.0, 0.0), gp_Pnt(end, 60.0, 3.0)).Shape(),
                       BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 0.0, 0.0), gp_Pnt(end, 3.0, 60.0)).Shape())
          .Shape();
  for (std::size_t i = 0; i < offsets.size(); ++i) {
    const double x = kSpacing * static_cast<double>(i);
    const TopoDS_Shape rib = BRepPrimAPI_MakeBox(gp_Pnt(x, 1.0, 1.0), gp_Pnt(x + 3.0, 40.0, 8.0)).Shape();
    body = ribs_first ? BRepAlgoAPI_Fuse(rib, body).Shape() : BRepAlgoAPI_Fuse(body, rib).Shape();
    // (Their seams at the top, away from the rounding.)
    const gp_Ax2 inside(gp_Pnt(x + offsets[i], 1.0, kAxisZ), gp::DY(), gp::DZ());
    const gp_Ax2 on_wall(gp_Pnt(x + offsets[i], 3.0, kAxisZ), gp::DY(), gp::DZ());
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeCylinder(inside, kBoss, 5.0).Shape()).Shape();
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeCone(on_wall, kFoot, kBoss, 3.0).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The edges between the ribs' tops and the wall.
std::vector<TopoDS_Edge> rib_tops(const TopoDS_Shape& body, std::size_t ribs) {
  return port::edges_where(body, [ribs](const gp_Pnt& p) {
    for (std::size_t i = 0; i < ribs; ++i) {
      if (p.Distance(gp_Pnt(kSpacing * static_cast<double>(i) + 1.5, 3.0, 8.0)) < 1e-6) {
        return true;
      }
    }
    return false;
  });
}

// What the foot already fills of the rounding over a rib: over the rib's
// width, from the foot's circle up to the contact, the lower of the two
// heights over the wall (midpoint rule).
double foot_overlap(double offset) {
  const int nx = 1500;
  const int nz = 400;
  double    sum = 0.0;
  for (int i = 0; i < nx; ++i) {
    const double dx = 3.0 * (i + 0.5) / nx - offset;
    if (std::abs(dx) >= kFoot) {
      continue;
    }
    const double z0 = kAxisZ - std::sqrt(kFoot * kFoot - dx * dx);
    if (z0 >= kContact) {
      continue;
    }
    const double dz = (kContact - z0) / nz;
    for (int j = 0; j < nz; ++j) {
      const double z        = z0 + (j + 0.5) * dz;
      const double rounding = kRadius - std::sqrt(kRadius * kRadius - (kContact - z) * (kContact - z));
      const double foot     = kFoot - std::hypot(dx, kAxisZ - z);
      sum += std::min(rounding, foot) * dz;
    }
  }
  return sum * 3.0 / nx;
}

// How many cylinder faces of the rounding's radius the shape has.
int rounding_faces(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kRadius) < 1e-7) {
      ++n;
    }
  }
  return n;
}

void test_rounding_ends_under_the_foot() {
  // The foot over the end at x = 3, over the end at x = 0, off the rib, and
  // the first two in one rounding; each fused in both orders.
  const std::vector<std::vector<double>> cases = {{6.5}, {-3.5}, {30.0}, {6.5, -3.5}};
  for (std::size_t c = 0; c < 2 * cases.size(); ++c) {
    const std::vector<double>& offsets    = cases[c / 2];
    const bool                 ribs_first = c % 2 == 1;
    const int                  ribs       = static_cast<int>(offsets.size());
    const TopoDS_Shape         body       = ribs_beside_bosses(offsets, ribs_first);
    CHECK(port::valid(body));
    const std::vector<TopoDS_Edge> edges = rib_tops(body, offsets.size());
    CHECK(static_cast<int>(edges.size()) == ribs);
    if (static_cast<int>(edges.size()) != ribs) {
      continue;
    }
    const TopoDS_Shape result = port::rounded(body, edges, kRadius);
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    double expected = ribs * 3.0 * kRadius * kRadius * (1.0 - 0.25 * test::kPi);
    for (const double offset : offsets) {
      expected -= foot_overlap(offset);
    }
    const double added = port::volume_of(result) - port::volume_of(body);
    std::printf("%d rib(s)%s, the first boss's axis %.1f from the rib: valid %d, faces %+d, roundings %d, added %.6f "
                "(run on straight and cut by the foot: %.6f)\n",
                ribs, ribs_first ? " fused first" : "", offsets.front(), port::valid(result) ? 1 : 0,
                port::count_of(result, TopAbs_FACE) - port::count_of(body, TopAbs_FACE), rounding_faces(result), added,
                expected);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + ribs);
    CHECK(rounding_faces(result) == ribs);
    CHECK(test::near(added, expected, 1e-4));
  }
}

MITCAD_PORT_TEST("6214", test_rounding_ends_under_the_foot);

} // namespace
