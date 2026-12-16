// SPDX-License-Identifier: MIT
// Port patch 4421: a concave rounding along the inner outline of a narrow
// strip whose far edge is a sharp convex rim, the strip ending in points on
// the rim: the ball rolls on the rim all along, the strip goes, and at each
// end the rounding is closed by the face beyond the rim, which grows over
// the strip's tip (mitcad#4421).
//
// A hexagonal nut (across flats 8, z 0..1) widening above z = 1 in six
// sloped faces (a frustum from apothem 4 at z = 1 to apothem 8 at z = 4,
// trimmed by the cylinder of radius 8.5) under a disc of radius 8.5 (z
// 4..6). The underside of the disc keeps six thin lens-shaped strips (at
// most 0.5 wide) between the sloped faces and the rim, each ending in two
// points on the rim. The sloped faces' corner edges are rounded with 6, so
// each strip's inner outline is a line on a sloped face between two short
// curves on the roundings of 6. Each strip's outline is then rounded with 5
// (the edges given as MitCad gives them: the contours stopped at turns,
// carried across notches): the ball's contact on the underside would lie
// 1.67 past the outline, past the rim, so it rolls on the rim (a convex
// edge of 90 degrees) and takes the strip away. At the strip's ends the
// walk's last section lies on the disc's side, short of the strip's tips:
// the end has no face to be cut by and no corner to be made at the tip, a
// vertex of the sloped face (or rounding), the strip and the disc's side
// only. Without the patch the corner there gives no valid solid (in the
// lab: one strip 30 faces, 2.999 taken away instead of 0.400 added; all six
// 45 faces, 17.888 taken away; both invalid). Now the rounding is closed
// where it meets the disc's side between the section's ends (the two
// surfaces' intersection), the disc's side growing up to it over the
// strip's tip; the rim and the outline's edge are cut at the section's
// ends. One strip, then all six: one valid solid of 29 and 39 faces, 0.4005
// and 2.4031 added (within 1e-3; the lab's DRAW case of the same body: 0.400524
// and 2.403141).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

// The rounding as MitCad builds it (geometry/src/dressup.cpp): the contours
// stopped where the given edges turn, carried across notches.
TopoDS_Shape rounded(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.SetParams(1e-2, 1e-4, 1e-5, 1e-4, 1e-5, 1e-3);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// A regular hexagon of apothem a at height z, its corners at 0, 60, ...
// degrees.
TopoDS_Wire hexagon(double a, double z) {
  const double               r = a / std::cos(kPi / 6.0);
  BRepBuilderAPI_MakePolygon polygon;
  for (int k = 0; k < 6; ++k) {
    polygon.Add(gp_Pnt(r * std::cos(k * kPi / 3.0), r * std::sin(k * kPi / 3.0), z));
  }
  polygon.Close();
  return polygon.Wire();
}

// The nut: the hexagonal prism, the frustum trimmed by the cylinder of 8.5
// and the disc on top, joined, its faces in one plane or surface merged.
TopoDS_Shape nut() {
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(hexagon(4.0, 0.0)).Face(),
                                                   gp_Vec(0.0, 0.0, 1.0))
                               .Shape();
  BRepOffsetAPI_ThruSections frustum(true, true);
  frustum.AddWire(hexagon(4.0, 1.0));
  frustum.AddWire(hexagon(8.0, 4.0));
  frustum.Build();
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin(), gp::DZ(), gp::DX()), 8.5, 4.0).Shape();
  const TopoDS_Shape bevel    = BRepAlgoAPI_Common(frustum.Shape(), cylinder).Shape();
  const TopoDS_Shape disc =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 4.0), gp::DZ(), gp::DX()), 8.5, 2.0).Shape();
  const TopoDS_Shape           joined = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(prism, bevel).Shape(), disc).Shape();
  ShapeUpgrade_UnifySameDomain unify(joined);
  unify.Build();
  return unify.Shape();
}

// The sloped faces' corner edges: their middles at radius (r + 8.5) / 2
// from the axis, at the corners' angles.
std::vector<TopoDS_Edge> corner_edges(const TopoDS_Shape& body) {
  const double r  = 4.0 / std::cos(kPi / 6.0);
  const double xm = 0.5 * (r + 8.5);
  const double zm = 0.5 * (2.0 + 3.0 * (8.5 - r) / r);
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    for (int k = 0; k < 6; ++k) {
      const double a = k * kPi / 3.0;
      if (mid.Distance(gp_Pnt(xm * std::cos(a), xm * std::sin(a), zm)) < 1e-3) {
        return true;
      }
    }
    return false;
  });
}

// The strips' inner outlines: edges in the underside's plane z = 4 nearer
// the axis than the rim; with `one`, those of the strip about 30 degrees.
std::vector<TopoDS_Edge> strip_edges(const TopoDS_Shape& body, bool one) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    if (std::abs(mid.Z() - 4.0) > 1e-6 || std::hypot(mid.X(), mid.Y()) > 8.49) {
      return false;
    }
    const double angle = std::atan2(mid.Y(), mid.X()) * 180.0 / kPi;
    return !one || (angle > 5.0 && angle < 55.0);
  });
}

void check_rounded(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, int faces,
                   double added) {
  const TopoDS_Shape result = rounded(body, edges, 5.0);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double change = port::volume_of(result) - port::volume_of(body);
  std::printf("%s: %d faces (expected %d), %.5f added (expected %.4f)\n", what,
              port::count_of(result, TopAbs_FACE), faces, change, added);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(std::abs(change - added) <= 1e-3);
}

void test_strip_rounding_rolled_on_the_rim_closed_by_the_disc_side() {
  const TopoDS_Shape bevelled = nut();
  CHECK(port::valid(bevelled));
  CHECK(port::count_of(bevelled, TopAbs_FACE) == 21);
  const std::vector<TopoDS_Edge> corners = corner_edges(bevelled);
  CHECK(corners.size() == 6);
  const TopoDS_Shape body = rounded(bevelled, corners, 6.0);
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 27);
  if (!port::valid(body)) {
    return;
  }
  const std::vector<TopoDS_Edge> all = strip_edges(body, false);
  const std::vector<TopoDS_Edge> one = strip_edges(body, true);
  CHECK(all.size() == 18);
  CHECK(one.size() == 3);
  check_rounded("one strip's outline rounded with 5", body, one, 29, 0.4005);
  check_rounded("all six strips' outlines rounded with 5", body, all, 39, 2.4031);
}

} // namespace

MITCAD_PORT_TEST("4421", test_strip_rounding_rolled_on_the_rim_closed_by_the_disc_side);
