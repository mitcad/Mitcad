// SPDX-License-Identifier: MIT
// Port patch 4991: a chain rounded past a wall's convex corner that is
// rounded with less than the radius, where one wall beside the corner is a
// convex cylinder square to the face along the chain (mitcad#4991). No ball
// of the radius rolls round the corner's rounding K: OCCT walked the chain
// over K, its contact folding back, and the folded piece was filled between
// the neighbours with a B-spline. The bodies the `.f3d` designs store close
// the corner with the ball of K's radius rolled between the two roundings
// (the plane wall's, a cylinder, and the cylinder wall's, a torus), from K's
// section one radius below the face along the chain to the point where both
// roundings touch that face.
//
// A circular segment (the circle of 18.75 about x = 0, z = 12, below its
// chord z = 0) extruded 15 along -y, its two edges along y where the chord's
// plane meets the cylinder rounded with 0.5 (K), then the whole outline of
// the end face y = 0 rounded with 1. Each corner is then one face whose
// every point lies 0.5 from the ball's centre curve, the points 0.5 from
// both roundings' spines (the chord's rounding's axis y = -1, z = -1 and the
// torus's tube circle of 17.75 about the circle's axis at y = -1).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRw = 18.75; // the cylinder wall's radius
constexpr double kZc = 12.0;  // its axis at x = 0, z = 12, along y
constexpr double kR  = 1.0;   // the end's rounding
constexpr double kRk = 0.5;   // the corners' rounding K

// The segment, its edges along y rounded with kRk.
TopoDS_Shape segment_with_rounded_corners() {
  const TopoDS_Shape cylinder =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, kZc), gp_Dir(0.0, -1.0, 0.0)), kRw, 15.0).Shape();
  const TopoDS_Shape box     = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, -10.0), 60.0, 30.0, 10.0).Shape();
  const TopoDS_Shape segment = BRepAlgoAPI_Common(cylinder, box).Shape();
  const double       xs      = std::sqrt(kRw * kRw - kZc * kZc);
  const std::vector<TopoDS_Edge> corners = port::edges_where(segment, [xs](const gp_Pnt& p) {
    return std::abs(std::abs(p.X()) - xs) < 1e-6 && std::abs(p.Z()) < 1e-6;
  });
  CHECK(corners.size() == 2);
  return port::rounded(segment, corners, kRk);
}

occ::handle<Geom_Surface> basis_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return surface;
}

// The largest distance, less kRk, of a grid of the face's surface points
// from the ball's centre curve: the points kRho from the chord's rounding's
// axis and from the torus's tube circle, on the side of the corner at x's
// sign.
double off_canal(const occ::handle<Geom_Surface>& surface) {
  const double kRho = kR - kRk;
  const double rc   = kRw - kR; // the tube circle
  const double zc   = -kR;      // the chord's rounding's axis
  double       u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  surface->Bounds(u1, u2, v1, v2);
  double worst = 0.0;
  for (int i = 0; i <= 10; ++i) {
    for (int j = 0; j <= 10; ++j) {
      const gp_Pnt p    = surface->Value(u1 + (u2 - u1) * i / 10.0, v1 + (v2 - v1) * j / 10.0);
      const double side = p.X() >= 0.0 ? 1.0 : -1.0;
      double       best = 1e100;
      for (int k = 0; k <= 4000; ++k) {
        const double t = 0.5 * M_PI * k / 4000.0;
        const double c = std::cos(t), s = std::sin(t);
        // Centre: kRho (cos t (0, 0, 1) + sin t (0, 1, 0)) from the axis
        // y = -1, z = -1, and rc + kRho cos t from the circle's axis.
        const double z  = zc + kRho * c;
        const double r  = rc + kRho * c;
        const double x2 = r * r - (z - kZc) * (z - kZc);
        if (x2 < 0.0) {
          continue;
        }
        const gp_Pnt centre(side * std::sqrt(x2), -kR + kRho * s, z);
        best = std::min(best, p.Distance(centre));
      }
      worst = std::max(worst, std::abs(best - kRk));
    }
  }
  return worst;
}

void test_segment_end_rounded_past_its_corners() {
  const TopoDS_Shape body = segment_with_rounded_corners();
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> ends =
    port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Y()) < 1e-6; });
  // (The chord, the two corners' arcs and the circle's arc in its two
  // pieces at its seam.)
  CHECK(ends.size() == 5);
  const TopoDS_Shape result = port::rounded(body, ends, kR);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  int    bsplines = 0, tori = 0, cylinders = 0;
  double off = 0.0, corner_min = 1e100, corner_max = 0.0, torus_area = 0.0, cylinder_area = 0.0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face               face    = TopoDS::Face(f.Current());
    const occ::handle<Geom_Surface> surface = basis_of(face);
    const double                    area    = port::area_of(face);
    if (surface->DynamicType() == STANDARD_TYPE(Geom_BSplineSurface)) {
      ++bsplines;
      corner_min = std::min(corner_min, area);
      corner_max = std::max(corner_max, area);
      off        = std::max(off, off_canal(surface));
    } else if (const occ::handle<Geom_ToroidalSurface> torus = occ::down_cast<Geom_ToroidalSurface>(surface)) {
      if (std::abs(torus->MinorRadius() - kR) < 1e-9) {
        ++tori;
        torus_area += area;
      }
    } else if (const occ::handle<Geom_CylindricalSurface> cyl = occ::down_cast<Geom_CylindricalSurface>(surface)) {
      if (std::abs(cyl->Radius() - kR) < 1e-9) {
        ++cylinders;
        cylinder_area += area;
      }
    }
  }
  std::printf("end rounded 1 past corners of 0.5: valid %d, %d faces, %d B-spline corners (%.4f to %.4f mm2, "
              "%.2e off the ball's), tori %.4f mm2, cylinder %.4f mm2, volume %.4f\n",
              port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE), bsplines, corner_min, corner_max,
              off, torus_area, cylinder_area, port::volume_of(result));
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 12);
  // Two corners, each the rolled ball's face (the folded piece's fill was
  // 1.8693 mm2, the neighbours 45.2254 and 39.8711 mm2).
  CHECK(bsplines == 2);
  CHECK(std::abs(corner_min - 1.4302) < 1e-3 && std::abs(corner_max - 1.4302) < 1e-3);
  CHECK(off < 1e-4);
  CHECK(tori == 2 && std::abs(torus_area - 45.7907) < 1e-3);
  CHECK(cylinders == 1 && std::abs(cylinder_area - 40.4157) < 1e-3);
  // (The corners' points keep the tight corners' 1e-3, faces and edges
  // 1e-4.)
  CHECK(port::max_tolerance(result) < 2e-3);
}

} // namespace

MITCAD_PORT_TEST("4991", test_segment_end_rounded_past_its_corners);
