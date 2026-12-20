// SPDX-License-Identifier: MIT
// Port patch 5400: the ends of a fin's full round where the fin stands on a
// ring (mitcad#5400, a ring with fins in a reported design).
//
// The ring: a cylinder of radius 90 (z 70 to 300) on a cone narrowing
// downwards (semi-angle 0.6327, its radius 90 at z 70), both with their
// seam at +y and flattened across the fin's footprint by the root plane
// y = yc = sqrt(90^2 - 0.75^2), the cylinder's chord at x = +-0.75. The
// fin, 1.5 thick (x -0.75 to 0.75), its profile in the yz plane from the
// root plane: its top on the ring's top (z 300) out to y 95, an arc of 5
// down to its outer edge y = 100, an arc of 30 into a slope parallel to the
// cone that meets the root plane on the cylinder's bottom edge (yc, 70), so
// that the flat shows below the slope as a sliver (0.0043 mm2) down to where
// the cone leaves the root plane. The three edges of each side (the top, the
// arc of 30, the slope; tangent chains on over the arc of 5 and the outer
// edge) are rounded with 0.75, the +x side's first: a full round in two
// stripes.
//
// Without the patch the foot's two ends are spline corners of their own
// that do not meet at the fin's middle and the top roots both are cut by
// the cylinder. With it the sliver's plane cuts the full round at the foot
// and the sliver grows up to the cut (0.4125 mm2), and at the top root the
// later stripe's ball turns about its root edge into the ring, a horn torus
// of 1.005 mm2 cut by the cylinder, the earlier stripe's end cut by the
// cylinder; the two stripes' contacts on the top are one edge.
//
// Checks: built, valid, one solid; one torus at the top root (radii 0.75
// and 0.75, its axis the root edge x = -0.75, y = yc) of 1.0052 mm2; the
// root plane's face at the foot of 0.4125 mm2; no face under 0.001 mm2.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kAngle = 0.6327;
constexpr double kRadius = 0.75;
constexpr double kX = 0.75;

const double kTan = std::tan(kAngle);
const double kYc = std::sqrt(90.0 * 90.0 - kX * kX);
// The arc of 30 about (70, kZd), tangent to y = 100 at D and to the slope at
// E; the slope y = kYc + (z - 70) tan(kAngle).
const double kZd = 70.0 + (30.0 / std::cos(kAngle) - (kYc - 70.0)) / kTan;
const double kEy = 70.0 + 30.0 * std::cos(kAngle);
const double kEz = kZd - 30.0 * std::sin(kAngle);

gp_Pnt at(double y, double z) { return gp_Pnt(-kX, y, z); }

// A circle in the plane x = -kX about (y, z): its parameter t at the point
// (y + r cos t, z + r sin t).
gp_Circ circle(double y, double z, double r) { return gp_Circ(gp_Ax2(at(y, z), gp::DX(), gp::DY()), r); }

TopoDS_Shape fin() {
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(at(kYc, 300.0), at(95.0, 300.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle(95.0, 295.0, 5.0), 0.0, 0.5 * test::kPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(100.0, 295.0), at(100.0, kZd)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle(70.0, kZd, 30.0), -kAngle, 0.0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(kEy, kEz), at(kYc, 70.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(kYc, 70.0), at(kYc, 300.0)).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(2.0 * kX, 0.0, 0.0)).Shape();
}

// The ring flattened across the fin's footprint, the fin on it, the faces on
// one surface joined.
TopoDS_Shape ring_with_fin() {
  const TopoDS_Shape cylinder =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 70.0), gp::DZ(), gp::DY()), 90.0, 230.0).Shape();
  const TopoDS_Shape cone =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 10.0), gp::DZ(), gp::DY()), 90.0 - 60.0 * kTan, 90.0, 60.0).Shape();
  const TopoDS_Shape flat = BRepPrimAPI_MakeBox(gp_Pnt(-kX, kYc, 0.0), 2.0 * kX, 20.0, 400.0).Shape();
  const TopoDS_Shape ring = BRepAlgoAPI_Cut(BRepAlgoAPI_Fuse(cylinder, cone).Shape(), flat).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(ring, fin()).Shape());
  unify.Build();
  return unify.Shape();
}

// The edges of one side x = sign kX: the top, the arc of 30 and the slope,
// by their middle points.
std::vector<TopoDS_Edge> side_edges(const TopoDS_Shape& body, double sign) {
  const double x = sign * kX;
  const gp_Pnt middles[3] = {
    gp_Pnt(x, 0.5 * (kYc + 95.0), 300.0),
    gp_Pnt(x, 70.0 + 30.0 * std::cos(0.5 * kAngle), kZd - 30.0 * std::sin(0.5 * kAngle)),
    gp_Pnt(x, 0.5 * (kEy + kYc), 0.5 * (kEz + 70.0)),
  };
  std::vector<TopoDS_Edge> edges;
  for (const gp_Pnt& middle : middles) {
    const std::vector<TopoDS_Edge> found =
      port::edges_where(body, [&](const gp_Pnt& p) { return p.Distance(middle) < 1.0e-3; });
    CHECK(found.size() == 1);
    edges.insert(edges.end(), found.begin(), found.end());
  }
  return edges;
}

void test_fin_full_round_ends_at_its_root() {
  const TopoDS_Shape body = ring_with_fin();
  CHECK(port::valid(body));
  std::vector<TopoDS_Edge> edges = side_edges(body, 1.0);
  const std::vector<TopoDS_Edge> minus = side_edges(body, -1.0);
  edges.insert(edges.end(), minus.begin(), minus.end());
  const TopoDS_Shape result = port::rounded(body, edges, kRadius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  int tori = 0;
  int small = 0;
  double torus = 0.0;
  double foot = 0.0;
  for (TopExp_Explorer faces(result, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    const double area = port::area_of(face);
    if (area < 0.001) {
      ++small;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Torus && z1 > 299.0 && y1 < 90.01) {
      ++tori;
      torus = area;
      const gp_Torus t = surface.Torus();
      CHECK(std::abs(t.MajorRadius() - kRadius) < 1.0e-7 && std::abs(t.MinorRadius() - kRadius) < 1.0e-7);
      CHECK(std::abs(t.Location().X() + kX) < 1.0e-6 && std::abs(t.Location().Y() - kYc) < 1.0e-6);
    }
    if (surface.GetType() == GeomAbs_Plane && std::abs(y0 - kYc) < 1.0e-6 && std::abs(y1 - kYc) < 1.0e-6
        && z1 < 75.0) {
      foot = area;
    }
  }
  std::printf("the fin's full round: valid %d, %d solids, %d faces, %d tori at the top root (%.4f mm2), the root "
              "plane at the foot %.4f mm2, %d faces under 0.001 mm2\n",
              port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_SOLID), port::count_of(result, TopAbs_FACE),
              tori, torus, foot, small);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(tori == 1);
  CHECK(std::abs(torus - 1.0052) < 0.002);
  CHECK(std::abs(foot - 0.4125) < 0.001);
  CHECK(small == 0);
}

} // namespace

MITCAD_PORT_TEST("5400", test_fin_full_round_ends_at_its_root);
