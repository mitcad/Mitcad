// SPDX-License-Identifier: MIT
// Port patch 6071 (mitcad#6071): the second and third derivatives of an
// offset surface evaluate the surface it is offset from only as far as they
// read it.
//
// At a point with a normal, OCCT computed the normal's derivatives up to
// (2, 2) for a second derivative of the offset and up to (3, 3) for a third,
// and for them the basis surface's of total orders up to 6 and 8, each by an
// EvalDN of its own, but read those of the normal up to total order 2 and 3
// only. The projections of an edge's curve onto the offset of a rounding
// (BRepOffset_Inter2d::ExtentEdge) spent two thirds of their evaluations so,
// and the shell of a rounded twisted tower (geometry.shell_twisted_tower)
// much of its time in them.
//
// The bound checked is the number of EvalDN calls on the basis surface: at
// most 3 for a second derivative (9 without the patch) and 12 for a third
// (22). The values are checked too, as the patch must not change them:
//  - a rational B-spline patch of a sphere about the origin: its offset is
//    the patch scaled by (R + d) / R, and so is every derivative;
//  - a rational twisted patch, whose derivatives are none of the others'
//    multiples: the offset's second derivatives against the differences of
//    its first (which OCCT computes by formulas of their own) and its third
//    against those of its second.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <GeomAdaptor_Surface.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_NotImplemented.hxx>
#include <Standard_Type.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// How often EvalDN was called on a CountedSurface.
int calls = 0;

// `basis`, counting the calls of its EvalDN. OCCT reads it as a surface of a
// kind it does not know, evaluated through these calls.
class CountedSurface final : public Geom_Surface {
public:
  explicit CountedSurface(const occ::handle<Geom_Surface>& basis) : m_basis(basis) {}

  void UReverse() override { throw Standard_NotImplemented("the test surface is not reversed"); }
  double UReversedParameter(const double u) const override { return u; }
  void VReverse() override { throw Standard_NotImplemented("the test surface is not reversed"); }
  double VReversedParameter(const double v) const override { return v; }
  void Bounds(double& u1, double& u2, double& v1, double& v2) const override { m_basis->Bounds(u1, u2, v1, v2); }
  bool IsUClosed() const override { return false; }
  bool IsVClosed() const override { return false; }
  bool IsUPeriodic() const override { return false; }
  bool IsVPeriodic() const override { return false; }
  occ::handle<Geom_Curve> UIso(const double u) const override { return m_basis->UIso(u); }
  occ::handle<Geom_Curve> VIso(const double v) const override { return m_basis->VIso(v); }
  GeomAbs_Shape Continuity() const override { return m_basis->Continuity(); }
  bool IsCNu(const int n) const override { return m_basis->IsCNu(n); }
  bool IsCNv(const int n) const override { return m_basis->IsCNv(n); }

  gp_Pnt EvalD0(const double u, const double v) const override { return m_basis->EvalD0(u, v); }
  ResD1 EvalD1(const double u, const double v) const override { return m_basis->EvalD1(u, v); }
  ResD2 EvalD2(const double u, const double v) const override { return m_basis->EvalD2(u, v); }
  ResD3 EvalD3(const double u, const double v) const override { return m_basis->EvalD3(u, v); }
  gp_Vec EvalDN(const double u, const double v, const int nu, const int nv) const override {
    ++calls;
    return m_basis->EvalDN(u, v, nu, nv);
  }

  void Transform(const gp_Trsf& t) override { m_basis->Transform(t); }
  occ::handle<Geom_Geometry> Copy() const override {
    return new CountedSurface(occ::down_cast<Geom_Surface>(m_basis->Copy()));
  }

  DEFINE_STANDARD_RTTI_INLINE(CountedSurface, Geom_Surface)

private:
  occ::handle<Geom_Surface> m_basis;
};

constexpr double kRadius = 3.0;
constexpr double kOffset = 0.75;

// A piece of the sphere of kRadius about the origin, clear of its poles, as
// a rational B-spline surface.
occ::handle<Geom_Surface> sphere_patch() {
  const occ::handle<Geom_Surface> sphere = new Geom_SphericalSurface(gp_Ax3(), kRadius);
  return GeomConvert::SurfaceToBSplineSurface(new Geom_RectangularTrimmedSurface(sphere, 0.2, 1.3, -0.5, 0.7));
}

// A twisted patch of degree 3 along u and 2 along v, with weights.
occ::handle<Geom_Surface> twisted_patch() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 3);
  NCollection_Array2<double> weights(1, 4, 1, 3);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 3; ++j) {
      const double x = 2.0 * (i - 1);
      const double y = 3.0 * (j - 1);
      poles.SetValue(i, j, gp_Pnt(x + 0.2 * y, y, 0.15 * x * y - 0.1 * x * x + 0.05 * y * y));
      weights.SetValue(i, j, 1.0 + 0.1 * i + 0.15 * (j == 2 ? 1 : 0));
    }
  }
  return new Geom_BezierSurface(poles, weights);
}

double off(const gp_Vec& got, const gp_Vec& want) { return (got - want).Magnitude(); }

void test_offset_of_a_sphere_patch_is_the_patch_scaled() {
  const occ::handle<Geom_Surface> basis = sphere_patch();
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(new CountedSurface(basis), kOffset);
  // (The B-spline itself too, as the adaptors of OCCT's algorithms read it.)
  const GeomAdaptor_Surface adaptor(new Geom_OffsetSurface(basis, kOffset));
  const double scale = (kRadius + kOffset) / kRadius;
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  basis->Bounds(u1, u2, v1, v2);
  int most_second = 0;
  int most_third = 0;
  double worst_second = 0.0;
  double worst_third = 0.0;
  double worst_dn = 0.0;
  // (The patch's borders with them.)
  for (int i = 0; i <= 4; ++i) {
    for (int j = 0; j <= 4; ++j) {
      const double u = u1 + (u2 - u1) * i / 4.0;
      const double v = v1 + (v2 - v1) * j / 4.0;
      const Geom_Surface::ResD3 of_basis = basis->EvalD3(u, v);
      calls = 0;
      const Geom_Surface::ResD2 second = offset->EvalD2(u, v);
      most_second = std::max(most_second, calls);
      calls = 0;
      const Geom_Surface::ResD3 third = offset->EvalD3(u, v);
      most_third = std::max(most_third, calls);
      const Geom_Surface::ResD2 adapted = adaptor.EvalD2(u, v);
      for (const Geom_Surface::ResD2& got : {second, adapted}) {
        worst_second = std::max({worst_second, off(gp_Vec(got.Point.XYZ()), scale * gp_Vec(of_basis.Point.XYZ())),
                                 off(got.D1U, scale * of_basis.D1U), off(got.D1V, scale * of_basis.D1V),
                                 off(got.D2U, scale * of_basis.D2U), off(got.D2V, scale * of_basis.D2V),
                                 off(got.D2UV, scale * of_basis.D2UV)});
      }
      worst_third =
          std::max({worst_third, off(third.D2U, scale * of_basis.D2U), off(third.D2V, scale * of_basis.D2V),
                    off(third.D2UV, scale * of_basis.D2UV), off(third.D3U, scale * of_basis.D3U),
                    off(third.D3V, scale * of_basis.D3V), off(third.D3UUV, scale * of_basis.D3UUV),
                    off(third.D3UVV, scale * of_basis.D3UVV)});
      // (EvalDN keeps every derivative it reads. With more derivatives along
      // u than along v that takes patch 6188, whose test checks every order.)
      worst_dn = std::max(worst_dn, off(offset->EvalDN(u, v, 1, 2), scale * of_basis.D3UVV));
    }
  }
  std::printf("sphere patch: at most %d and %d EvalDN calls for a second and a third derivative, off by %.3g and "
              "%.3g, EvalDN(1, 2) by %.3g\n",
              most_second, most_third, worst_second, worst_third, worst_dn);
  CHECK(most_second <= 3);
  CHECK(most_third <= 12);
  CHECK(worst_second < 1.0e-8);
  CHECK(worst_third < 1.0e-8);
  CHECK(worst_dn < 1.0e-8);
}

void test_offset_of_a_twisted_patch_has_the_derivatives_of_its_derivatives() {
  const occ::handle<Geom_Surface> offset = new Geom_OffsetSurface(twisted_patch(), kOffset);
  constexpr double kStep = 1.0e-4;
  double worst_second = 0.0;
  double worst_third = 0.0;
  for (int i = 1; i <= 3; ++i) {
    for (int j = 1; j <= 3; ++j) {
      const double u = i / 4.0;
      const double v = j / 4.0;
      const Geom_Surface::ResD3 at = offset->EvalD3(u, v);
      const Geom_Surface::ResD2 second = offset->EvalD2(u, v);
      const Geom_Surface::ResD2 up = offset->EvalD2(u + kStep, v);
      const Geom_Surface::ResD2 down = offset->EvalD2(u - kStep, v);
      const Geom_Surface::ResD2 right = offset->EvalD2(u, v + kStep);
      const Geom_Surface::ResD2 left = offset->EvalD2(u, v - kStep);
      const auto along = [](const gp_Vec& after, const gp_Vec& before) { return (after - before) / (2.0 * kStep); };
      const Geom_Surface::ResD1 up1 = offset->EvalD1(u + kStep, v);
      const Geom_Surface::ResD1 down1 = offset->EvalD1(u - kStep, v);
      const Geom_Surface::ResD1 right1 = offset->EvalD1(u, v + kStep);
      const Geom_Surface::ResD1 left1 = offset->EvalD1(u, v - kStep);
      worst_second = std::max({worst_second, off(second.D2U, along(up1.D1U, down1.D1U)),
                               off(second.D2V, along(right1.D1V, left1.D1V)),
                               off(second.D2UV, along(up1.D1V, down1.D1V)), off(at.D2U, second.D2U),
                               off(at.D2V, second.D2V), off(at.D2UV, second.D2UV)});
      worst_third = std::max({worst_third, off(at.D3U, along(up.D2U, down.D2U)),
                              off(at.D3V, along(right.D2V, left.D2V)), off(at.D3UUV, along(right.D2U, left.D2U)),
                              off(at.D3UVV, along(up.D2V, down.D2V))});
    }
  }
  std::printf("twisted patch: second derivatives off by %.3g, third by %.3g\n", worst_second, worst_third);
  // (A difference over a step h is off by h^2 / 6 of the derivative two
  // orders up, here some hundreds: 1e-6.)
  CHECK(worst_second < 1.0e-4);
  CHECK(worst_third < 1.0e-4);
}

} // namespace

MITCAD_PORT_TEST("6071", test_offset_of_a_sphere_patch_is_the_patch_scaled);
MITCAD_PORT_TEST("6071", test_offset_of_a_twisted_patch_has_the_derivatives_of_its_derivatives);
