// SPDX-License-Identifier: MIT
// Port patch 5109: a rounding whose contact on a face runs along that face's
// own boundary edge (mitcad#5109, a follow-up of mitcad#5058).
//
// A block 6 x 4 x 30 stands on a floor against a wall (the plane x = 0).
// The floor and the wall start at y = y0; the block's side y = -4 meets the
// wall at a concave edge (x = 0, y = -4, z from 0 to 30), rounded with 1.
// The rounding's contact on the wall lies at y = -5. With y0 = -5 that is
// exactly where the wall face ends, at its convex edge with the wall's
// front face y = -5: the wall's strip between the contact and that edge has
// no width, the blend meets the front face along the edge, and its ends at
// the floor and at the block's top share the corner vertices there. The
// rounding was built with the right volume, 30 (1 - pi / 4) = 6.4381 mm3,
// but the floor face's wire did not close at the corner (0 -5 0)
// (BRepCheck_NotClosed), the shell was not orientable.
//
// The boundary cases: the wall a little wider (y0 = -5.5, the contact inside
// the wall face, always valid), the same body mirrored (the block's side
// y = 0 against a wall ending at y = 1), and both of the block's edges with
// the wall rounded together on a wall exactly as wide as the block and the
// two contacts (y from -5 to 1).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRound = 1.0;
// The volume a concave rounding of radius 1 adds along 30 mm.
const double kAdded = 30.0 * (1.0 - std::acos(-1.0) / 4.0);

// The floor and the wall from y = y0 to y = y1, the block against the wall.
TopoDS_Shape block_body(double y0, double y1) {
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-5, y0, -3), gp_Pnt(15, y1, 0)).Shape();
  const TopoDS_Shape wall  = BRepPrimAPI_MakeBox(gp_Pnt(-5, y0, 0), gp_Pnt(0, y1, 40)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, -4, 0), gp_Pnt(6, 0, 30)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(floor, wall).Shape(), block).Shape());
  unify.Build();
  return unify.Shape();
}

// The wall's edges with the block's side y = y.
std::vector<TopoDS_Edge> wall_edges(const TopoDS_Shape& body, double y) {
  return port::edges_where(body, [y](const gp_Pnt& p) {
    return std::abs(p.X()) < 1e-7 && std::abs(p.Y() - y) < 1e-7 && p.Z() > 0.5 && p.Z() < 29.5;
  });
}

struct Case {
  const char*         what;
  double              y0, y1;
  std::vector<double> sides; // the block's sides whose edges with the wall are rounded
};

void check_case(const Case& c) {
  const TopoDS_Shape body = block_body(c.y0, c.y1);
  CHECK(port::valid(body));
  const double             before = port::volume_of(body);
  std::vector<TopoDS_Edge> edges;
  for (const double y : c.sides) {
    const std::vector<TopoDS_Edge> found = wall_edges(body, y);
    CHECK(found.size() == 1);
    edges.insert(edges.end(), found.begin(), found.end());
  }
  if (edges.size() != c.sides.size()) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, kRound);
  const bool         ok     = port::valid(result);
  std::printf("%s: %s", c.what, result.IsNull() ? "not built\n" : (ok ? "valid" : "built, not valid\n"));
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double added = port::volume_of(result) - before;
  const double want  = kAdded * static_cast<double>(edges.size());
  std::printf(", %d faces, %.4f mm3 added (%.4f)\n", port::count_of(result, TopAbs_FACE), added, want);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) ==
        port::count_of(body, TopAbs_FACE) + static_cast<int>(edges.size()));
  CHECK(std::abs(added - want) < 1e-3);
}

void test_rounding_whose_contact_runs_along_the_wall_s_edge() {
  // The reported case: the contact along the wall's edge with its front face.
  check_case({"the wall from y = -5", -5, 10, {-4}});
  // The same mirrored: the block's side y = 0, the wall ending at y = 1.
  check_case({"the wall up to y = 1", -10, 1, {0}});
  // Both edges together, both contacts along the wall's edges.
  check_case({"the wall from y = -5 to 1, both edges", -5, 1, {-4, 0}});
  // The boundary case: the contact half a millimetre inside the wall face.
  check_case({"the wall from y = -5.5", -5.5, 10, {-4}});
}

} // namespace

MITCAD_PORT_TEST("5109", test_rounding_whose_contact_runs_along_the_wall_s_edge);
