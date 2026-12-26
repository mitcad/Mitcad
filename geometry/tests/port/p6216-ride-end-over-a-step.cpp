// SPDX-License-Identifier: MIT
// Port patch 6216: a rounding whose ball rides on the far edge of a face
// narrower than its reach goes on over a step at its end (mitcad#6216,
// follow-up of mitcad#6209).
//
// A plate 5 thick (x 0..5) of the outline (y, z) = (0, 0), (0, 50), (5, 50),
// (5, 52.27), (83.5, 64.05), (83.5, 0). Its edge x = 0, y = 0 (z 0..50) is
// rounded with 6: the plate's side y = 0 is only 5 wide, so the ball rides on
// that side's far edge x = 5, y = 0: a cylinder of radius 6 about
// (6, sqrt 35), the side gone. At z = 50 the side ends at a ledge 5 deep, and
// the plate rises 2.27 past it; the contact on the face x = 0 lies at
// y = sqrt 35 = 5.916, past the ledge. The bodies a reported design stores
// have the cylinder go on over the ledge's plane there: the ledge cuts it up
// to the step's wall, the wall (y = 5) along the line x = 0.0703, and the
// raised part's sloped top up to the contact.
//
// The volume taken away is exact: the section's area (between the two faces
// and the circle) times 50, and past the ledge the corner of the raised part
// outside the circle up to the sloped top. As modelled, mirrored in x (the
// narrow side the other of the rounding's two), turned over in z (the step
// at the edge's other end) and both.
//
// Rounded with 4 the ledge holds the whole section and the rounding ends on
// it, with or without the patch.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kThick  = 5.0;   // the plate, and the ledge's depth
constexpr double kLength = 50.0;  // the rounded edge
constexpr double kRise   = 2.27;  // the step
constexpr double kSlope  = (64.05 - 52.27) / (83.5 - 5.0);

TopoDS_Shape plate() {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 0.0, 0.0));
  outline.Add(gp_Pnt(0.0, 0.0, kLength));
  outline.Add(gp_Pnt(0.0, kThick, kLength));
  outline.Add(gp_Pnt(0.0, kThick, kLength + kRise));
  outline.Add(gp_Pnt(0.0, 83.5, 64.05));
  outline.Add(gp_Pnt(0.0, 83.5, 0.0));
  outline.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(kThick, 0.0, 0.0)).Shape();
}

TopoDS_Shape mirrored(const TopoDS_Shape& shape, const gp_Dir& normal) {
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp::Origin(), normal));
  return BRepBuilderAPI_Transform(shape, mirror, true).Shape();
}

// What the ball of radius r riding on the narrow side's far edge takes
// away: along the edge, and past the ledge off the raised part.
double taken_away(double r) {
  const double c = std::sqrt(r * r - (r - kThick) * (r - kThick)); // the axis is at (r, c)
  // The circle's points (r - r cos t, c - r sin t), from the contact on x = 0.
  const auto   primitive = [r](double u) { return 0.5 * (u * std::sqrt(r * r - u * u) + r * r * std::asin(u / r)); };
  const double section   = kThick * c - (primitive(kThick - r) - primitive(-r));
  const double end       = std::asin((c - kThick) / r); // where the circle meets y = 5
  const int    n         = 200;
  double       corner    = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double t      = end * i / n;
    const double depth  = c - kThick - r * std::sin(t);
    const double value  = (kRise * depth + 0.5 * kSlope * depth * depth) * r * std::sin(t);
    const double weight = i == 0 || i == n ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    corner += weight * value * end / (3.0 * n);
  }
  return section * kLength + corner;
}

struct Found {
  int    cylinders = 0;
  double reach     = 0.0; // the cylinder's largest distance from z = 0
  bool   side      = false; // a face left in the narrow side's plane
};

Found look(const TopoDS_Shape& shape, double r) {
  Found found;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face         face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - r) < 1e-7) {
      Bnd_Box box;
      BRepBndLib::AddOptimal(face, box, false, false);
      double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
      box.Get(x0, y0, z0, x1, y1, z1);
      ++found.cylinders;
      found.reach = std::max(found.reach, std::max(std::abs(z0), std::abs(z1)));
    }
    if (surface.GetType() == GeomAbs_Plane && surface.Plane().Axis().Direction().IsParallel(gp::DY(), 1e-9) &&
        std::abs(surface.Plane().Location().Y()) < 1e-7) {
      found.side = true;
    }
  }
  return found;
}

std::vector<TopoDS_Edge> long_edge(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& q) {
    return std::abs(q.X()) < 1e-7 && std::abs(q.Y()) < 1e-7 && std::abs(std::abs(q.Z()) - 0.5 * kLength) < 1e-7;
  });
}

void test_ride_goes_on_over_a_step() {
  const double exact = taken_away(6.0);
  // (Where the contact on x = 0 leaves the raised part.)
  const double top = kLength + kRise + kSlope * (std::sqrt(35.0) - kThick);
  for (const bool in_x : {false, true}) {
    for (const bool in_z : {false, true}) {
      TopoDS_Shape body = plate();
      if (in_x) {
        body = mirrored(body, gp::DX());
      }
      if (in_z) {
        body = mirrored(body, gp::DZ());
      }
      CHECK(port::valid(body));
      const std::vector<TopoDS_Edge> edge = long_edge(body);
      CHECK(edge.size() == 1);
      if (edge.size() != 1) {
        continue;
      }
      const TopoDS_Shape rounded = port::rounded(body, edge, 6.0);
      CHECK(!rounded.IsNull());
      if (rounded.IsNull()) {
        std::printf("mirrored in x %d, in z %d, rounded 6: failed\n", in_x ? 1 : 0, in_z ? 1 : 0);
        continue;
      }
      const double taken = std::abs(port::volume_of(body)) - std::abs(port::volume_of(rounded));
      const Found  found = look(rounded, 6.0);
      std::printf("mirrored in x %d, in z %d, rounded 6: valid %d, %d faces, taken away %.6f (exact %.6f), "
                  "the cylinder on to %.6f (exact %.6f), largest tolerance %.3g\n",
                  in_x ? 1 : 0, in_z ? 1 : 0, port::valid(rounded) ? 1 : 0, port::count_of(rounded, TopAbs_FACE), taken,
                  exact, found.reach, top, port::max_tolerance(rounded));
      CHECK(port::valid(rounded));
      CHECK(port::count_of(rounded, TopAbs_SOLID) == 1);
      // (The narrow side gone, the rounding in its place.)
      CHECK(port::count_of(rounded, TopAbs_FACE) == 8);
      CHECK(found.cylinders == 1);
      CHECK(!found.side);
      CHECK(std::abs(found.reach - top) < 1e-5);
      CHECK(std::abs(taken - exact) < 1e-4);
      // (1e-7 in the OCCT lab.)
      CHECK(port::max_tolerance(rounded) < 1e-6);
    }
  }
}

void test_rounding_within_the_ledge_ends_on_it() {
  const TopoDS_Shape             body = plate();
  const std::vector<TopoDS_Edge> edge = long_edge(body);
  CHECK(edge.size() == 1);
  if (edge.size() != 1) {
    return;
  }
  const TopoDS_Shape rounded = port::rounded(body, edge, 4.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return;
  }
  const double taken = std::abs(port::volume_of(body)) - std::abs(port::volume_of(rounded));
  const Found  found = look(rounded, 4.0);
  std::printf("rounded 4: valid %d, taken away %.6f, the cylinder on to %.6f\n", port::valid(rounded) ? 1 : 0, taken,
              found.reach);
  CHECK(port::valid(rounded));
  CHECK(std::abs(taken - kLength * 16.0 * (1.0 - 0.25 * kPi)) < 1e-6);
  CHECK(std::abs(found.reach - kLength) < 1e-6);
}

} // namespace

MITCAD_PORT_TEST("6216", test_ride_goes_on_over_a_step);
MITCAD_PORT_TEST("6216", test_rounding_within_the_ledge_ends_on_it);
