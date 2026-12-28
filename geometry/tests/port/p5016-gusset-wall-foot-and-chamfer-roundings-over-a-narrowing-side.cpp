// SPDX-License-Identifier: MIT
// Port patch 5016 (mitcad#5016, after port patch 1780): a concave and a
// convex rounding of one fillet along a face that narrows until their
// contacts on it meet, far below the face's edge that joins their ends.
//
// A gusset 6 x 4 x 30 stands on a floor against a wall (the plane x = 0).
// Its long edge is chamfered by the plane 60 x - 7.5 y + 9.5 z = 270, so its
// side y = 4 narrows from 5 at the floor to 0.25 at its top (z = 30), and
// its top is a triangle of the wall, the side and the chamfer (the chamfer
// meets the wall from (0 0 28.42) up to (0 2 30)), as the gussets of the
// design of mitcad#4981 are. The wall's edge with the side (concave) and the
// chamfer's edge with the side (convex, 97 degrees) are rounded with 1:
// their contacts on the side cross at about z = 18, 12 below the side's top
// edge, which joins the two edges' top vertices; the convex rounding's
// contact alone reaches the wall at about z = 24.4.
//
// - Both together: port patch 1780 took such a pair for overlapping only
//   where the crossing lies within a radius of the joining edge. The
//   contacts cross once, on the two stripes' end pieces, and stay crossed
//   up to the joining edge: both contours are now reported as overlapping
//   (Failure_Overlap), and MitCad's fillet builds the convex one first and
//   the concave one on its result.
// - The convex one alone: its blend runs on over the side's surface past
//   the wall's edge and is cut by the wall and the top. The top's edge with
//   the wall (one end on the chamfer, the other on the side) is to keep its
//   part towards the chamfer; its part under the blend, at the side, goes.
// - The concave one on that result: valid, its ball rolling on from the
//   side onto the convex rounding's blend where the side runs out.
//
// (mitcad#5058) The same gussets mirrored in y
// (geometry.fillet_gusset_narrowing_side): the convex rounding's spine then
// runs from the top down. Its analytic piece started where the side's contact
// reaches the wall's edge, the stretch up to the top left to a walk, which
// failed where the side is narrower than the contact strip; the piece now
// starts with the chamfer's contact at the
// top, as with the sides the other way round, and the end is cut by the wall
// and the top as above.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <ChFi3d_Builder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRound = 1.0; // the roundings'

// Where point p lies from the chamfer's plane 60 x - 7.5 y + 9.5 z = 270
// (along its normal).
double from_chamfer(const gp_Pnt& p) {
  return (60 * p.X() - 7.5 * p.Y() + 9.5 * p.Z() - 270) / std::sqrt(60 * 60 + 7.5 * 7.5 + 9.5 * 9.5);
}

// The floor, the wall and the chamfered gusset, as one body.
TopoDS_Shape gusset_body() {
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-5, -5, -3), gp_Pnt(15, 10, 0)).Shape();
  const TopoDS_Shape wall  = BRepPrimAPI_MakeBox(gp_Pnt(-5, -5, 0), gp_Pnt(0, 10, 40)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(6, 4, 30)).Shape();
  const TopoDS_Face  plane =
    BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(4.5, 0, 0), gp_Dir(60, -7.5, 9.5)), -200, 200, -200, 200).Face();
  const TopoDS_Shape cut    = BRepPrimAPI_MakeHalfSpace(plane, gp_Pnt(20, 20, 20)).Solid();
  const TopoDS_Shape gusset = BRepAlgoAPI_Cut(block, cut).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(floor, wall).Shape(), gusset).Shape());
  unify.Build();
  return unify.Shape();
}

// The wall's edge with the gusset's side (its middle below z_max), and the
// chamfer's edge with the side.
std::vector<TopoDS_Edge> wall_edge(const TopoDS_Shape& body, double z_max) {
  return port::edges_where(body, [z_max](const gp_Pnt& p) {
    return std::abs(p.X()) < 1e-7 && std::abs(p.Y() - 4) < 1e-7 && p.Z() > 0.5 && p.Z() < z_max;
  });
}
std::vector<TopoDS_Edge> chamfer_edge(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - 4) < 1e-7 && p.X() > 0.1 && p.Z() > 0.5 && p.Z() < 29.5 &&
           std::abs(from_chamfer(p)) < 1e-6;
  });
}

void test_wall_foot_and_chamfer_roundings_over_a_narrowing_side() {
  const TopoDS_Shape body = gusset_body();
  CHECK(port::valid(body));
  const double                   before  = port::volume_of(body);
  const std::vector<TopoDS_Edge> concave = wall_edge(body, 29.5);
  const std::vector<TopoDS_Edge> convex  = chamfer_edge(body);
  std::printf("gusset: %d faces, volume %.4f, %d wall edges, %d chamfer edges\n", port::count_of(body, TopAbs_FACE),
              before, static_cast<int>(concave.size()), static_cast<int>(convex.size()));
  CHECK(concave.size() == 1);
  CHECK(convex.size() == 1);
  if (concave.size() != 1 || convex.size() != 1) {
    return;
  }

  // Both together: reported as overlapping.
  {
    BRepFilletAPI_MakeFillet both(body);
    both.Add(kRound, concave.front());
    both.Add(kRound, convex.front());
    const TopoDS_Shape result = port::built(both, "both roundings");
    std::printf("  both together: %s, failure %d, %d faulty contours\n", result.IsNull() ? "not built" : "built",
                static_cast<int>(both.Failure()), both.NbFaultyContours());
    CHECK(result.IsNull());
    CHECK(both.Failure() == ChFi3d_Builder::Failure_Overlap);
    CHECK(both.NbFaultyContours() == 2);
  }

  // The convex one alone: valid, its blend cut by the wall and the top.
  const TopoDS_Shape first = port::rounded(body, convex, kRound);
  const bool         ok    = port::valid(first);
  CHECK(ok);
  if (!ok) {
    std::printf("  the chamfer's rounding: no valid result\n");
    return;
  }
  const double removed = port::volume_of(first) - before;
  std::printf("  the chamfer's rounding: %d faces, %.4f mm3 added\n", port::count_of(first, TopAbs_FACE), removed);
  CHECK(port::count_of(first, TopAbs_SOLID) == 1);
  CHECK(port::count_of(first, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
  CHECK(removed > -8.47 && removed < -8.43);

  // The concave one on that result: valid.
  const std::vector<TopoDS_Edge> later = wall_edge(first, 20.0);
  CHECK(later.size() == 1);
  if (later.size() != 1) {
    return;
  }
  const TopoDS_Shape second = port::rounded(first, later, kRound);
  const bool         ok2    = port::valid(second);
  CHECK(ok2);
  if (!ok2) {
    std::printf("  the wall's rounding on it: no valid result\n");
    return;
  }
  const double added = port::volume_of(second) - before;
  std::printf("  the wall's rounding on it: %d faces, %.4f mm3 added in all\n", port::count_of(second, TopAbs_FACE),
              added);
  CHECK(port::count_of(second, TopAbs_SOLID) == 1);
  CHECK(port::count_of(second, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 3);
  CHECK(added > -3.39 && added < -3.35);
}

} // namespace

MITCAD_PORT_TEST("5016", test_wall_foot_and_chamfer_roundings_over_a_narrowing_side);
