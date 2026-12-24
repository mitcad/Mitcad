// SPDX-License-Identifier: MIT
// Port patch 6188 (mitcad#6188): an offset surface's EvalDN is right also
// with more derivatives along u than along v.
//
// The derivative (nu, nv) of an offset surface takes the derivatives of the
// surface it is offset from up to nu + 1 along u and nv + 1 along v. OCCT
// left out those with more than nv + 1 along u and read them as null, so that
// with nu > nv the vector was off by up to a fifth of its length:
// EvalDN(1, 0), (2, 0), (3, 0) and (2, 1).
//
// A B-spline piece of a sphere about the origin, clear of its poles, offset
// by d is the piece scaled by (R + d) / R, and so is every derivative of it.
// Every order up to a total of 3 is checked at 25 points, its borders among
// them, as the kernel's algorithms read it: on Geom_OffsetSurface, through
// GeomAdaptor_Surface and through the grid evaluator.

#include <algorithm>
#include <cstdio>

#include <GeomAdaptor_Surface.hxx>
#include <GeomConvert.hxx>
#include <GeomGridEval_Surface.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 3.0;
constexpr double kOffset = 0.75;
constexpr int kPoints = 5;

void test_every_derivative_of_an_offset_sphere_patch() {
  const occ::handle<Geom_Surface> sphere = new Geom_SphericalSurface(gp_Ax3(), kRadius);
  const occ::handle<Geom_Surface> basis =
      GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(sphere, 0.2, 1.3, -0.5, 0.7));
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(basis, kOffset);
  const GeomAdaptor_Surface adaptor(offset);
  const GeomGridEval_Surface grid(offset);
  const double scale = (kRadius + kOffset) / kRadius;

  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  basis->Bounds(u1, u2, v1, v2);
  NCollection_Array1<double> us(1, kPoints);
  NCollection_Array1<double> vs(1, kPoints);
  for (int i = 1; i <= kPoints; ++i) {
    us.SetValue(i, u1 + (u2 - u1) * (i - 1) / (kPoints - 1));
    vs.SetValue(i, v1 + (v2 - v1) * (i - 1) / (kPoints - 1));
  }

  for (int total = 1; total <= 3; ++total) {
    for (int nu = 0; nu <= total; ++nu) {
      const int nv = total - nu;
      const NCollection_Array2<gp_Vec> on_grid = grid.EvaluateGridDN(us, vs, nu, nv);
      CHECK(on_grid.Length() == kPoints * kPoints);
      double of_surface = 0.0;
      double of_adaptor = 0.0;
      double of_grid = 0.0;
      for (int i = 1; i <= kPoints; ++i) {
        for (int j = 1; j <= kPoints; ++j) {
          const double u = us.Value(i);
          const double v = vs.Value(j);
          const gp_Vec want = scale * basis->EvalDN(u, v, nu, nv);
          of_surface = std::max(of_surface, (offset->EvalDN(u, v, nu, nv) - want).Magnitude());
          of_adaptor = std::max(of_adaptor, (adaptor.EvalDN(u, v, nu, nv) - want).Magnitude());
          of_grid = std::max(of_grid, (on_grid.Value(i, j) - want).Magnitude());
        }
      }
      std::printf("EvalDN(%d, %d) off by at most %.3g, through the adaptor %.3g, on a grid %.3g\n", nu, nv, of_surface,
                  of_adaptor, of_grid);
      CHECK(of_surface < 1.0e-8);
      CHECK(of_adaptor < 1.0e-8);
      CHECK(of_grid < 1.0e-8);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6188", test_every_derivative_of_an_offset_sphere_patch);
