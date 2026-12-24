// SPDX-License-Identifier: MIT
// Port patch 6237 (mitcad#6237): the derivatives of a face's normal that
// roundings (BlendFunc::ComputeDNormal) and sections swept along a support
// face (GeomFill_Darboux) read have the sign of the normal also where the
// last side of the face's surface is one point.
//
// OCCT turned the normal over there, as the surface comes to that side from
// below, but not its derivatives: they were the exact opposite of the right
// ones, with no error. With the point on the first side of V both were right;
// on the first side of U the normal itself was turned over, which port patch
// 6232 mends (CSLib_NormalPolyDef): this test needs both.
//
// The surfaces and their exact normals:
// - domes revolved about the z axis from an arc that ends or starts on it, a
//   round one (the arc's centre on the axis) and a pointed one (beside it),
//   and a ball: the normal at the turn u and the arc's angle v is
//   (cos v cos u, cos v sin u, sin v);
// - a ruled Bezier surface without weights from a curve to a point, along U
//   or V: its normal does not change along a ruling, so the derivatives at
//   the point are those at the ruling's other end, where the first
//   derivatives give the normal.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <Adaptor2d_Curve2d.hxx>
#include <Adaptor3d_Curve.hxx>
#include <Adaptor3d_CurveOnSurface.hxx>
#include <Adaptor3d_Surface.hxx>
#include <BlendFunc.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomFill_Darboux.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHalfPi = 3.14159265358979323846 / 2.0;
constexpr double kRadius = 3.0;
constexpr double kNear = 1.0e-8;

double off(const gp_Vec& got, const gp_Vec& want) { return (got - want).Magnitude(); }

// A surface whose normal is that of a ball at the same parameters, with its
// tip on its last or first side, v = tip, and a v inside it.
struct Dome {
  const char* what;
  occ::handle<Geom_Surface> surface;
  bool last;
  double tip;
  double inside;
};

// The surface revolved about the z axis from the arc of a circle in the plane
// y = 0, its centre at x = centre, from one angle above the x axis to another.
// The angles are in [0, 2 pi]: Geom_TrimmedCurve moves others there, and the
// surface's v with them.
occ::handle<Geom_Surface> revolved_arc(double centre, double from, double to) {
  const gp_Ax2 position(gp_Pnt(centre, 0.0, 0.0), gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0));
  const occ::handle<Geom_Curve> arc = new Geom_TrimmedCurve(new Geom_Circle(position, kRadius), from, to);
  return new Geom_SurfaceOfRevolution(arc, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
}

// Calls `check` with each dome.
template <typename Check>
void on_each_dome(const Check& check) {
  const occ::handle<Geom_Surface> ball = new Geom_SphericalSurface(gp_Ax3(), kRadius);
  // The pointed dome's arc meets the axis at 60 degrees.
  const double pointed = 2.0 * kHalfPi / 3.0;
  const double turn = 4.0 * kHalfPi;
  const Dome domes[] = {
      {"round dome, its tip last", revolved_arc(0.0, 0.7, kHalfPi), true, kHalfPi, 0.8},
      {"round dome, its tip first", revolved_arc(0.0, turn - kHalfPi, turn - 0.7), false, turn - kHalfPi, turn - 0.8},
      {"pointed dome, its tip last", revolved_arc(-kRadius / 2.0, 0.2, pointed), true, pointed, 0.3},
      {"pointed dome, its tip first", revolved_arc(-kRadius / 2.0, turn - pointed, turn - 0.2), false, turn - pointed,
       turn - 0.3},
      {"ball, its last pole", ball, true, kHalfPi, 0.8},
      {"ball, its first pole", ball, false, -kHalfPi, -0.8},
  };
  for (const Dome& dome : domes) {
    // On the side, not a turn away: OCCT reads from the side which way the
    // normal points, and finds none at a tip it takes for an inner point.
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    dome.surface->Bounds(u1, u2, v1, v2);
    CHECK(std::abs((dome.last ? v2 : v1) - dome.tip) < 1.0e-12);
    CHECK(v1 < dome.inside && dome.inside < v2);
    check(dome);
  }
}

// The exact normal of a dome and its derivatives.
struct BallNormal {
  gp_Vec n, u, v, uu, uv, vv;
  BallNormal(double at_u, double at_v) {
    const double cu = std::cos(at_u), su = std::sin(at_u), cv = std::cos(at_v), sv = std::sin(at_v);
    n = gp_Vec(cv * cu, cv * su, sv);
    u = gp_Vec(-cv * su, cv * cu, 0.0);
    v = gp_Vec(-sv * cu, -sv * su, cv);
    uu = gp_Vec(-cv * cu, -cv * su, 0.0);
    uv = gp_Vec(sv * su, -sv * cu, 0.0);
    vv = -n;
  }
};

void test_roundings_normal_at_a_domes_tip() {
  on_each_dome([](const Dome& dome) {
    const occ::handle<Adaptor3d_Surface> surface = new GeomAdaptor_Surface(dome.surface);
    // At the tip, and a thousandth beside it, where the first derivatives
    // give the normal.
    for (const double v : {dome.tip, dome.tip + (dome.last ? -1.0e-3 : 1.0e-3)}) {
      double of_normal = 0.0;
      double of_derivatives = 0.0;
      for (const double u : {0.4, 1.7, 5.0}) {
        gp_Vec n, nu, nv;
        const bool found = BlendFunc::ComputeDNormal(surface, gp_Pnt2d(u, v), n, nu, nv);
        CHECK(found);
        const BallNormal want(u, v);
        of_normal = std::max(of_normal, off(n, want.n));
        of_derivatives = std::max({of_derivatives, off(nu, want.u), off(nv, want.v)});
      }
      std::printf("%s, %.3g beside it: the normal off by at most %.3g, its derivatives %.3g\n", dome.what,
                  std::abs(v - dome.tip), of_normal, of_derivatives);
      CHECK(of_normal < kNear);
      CHECK(of_derivatives < kNear);
    }
  });
}

void test_roundings_normal_where_a_ruled_surface_ends_in_a_point() {
  const gp_Pnt curve[3] = {gp_Pnt(1.0, 0.0, 2.0), gp_Pnt(1.0, 1.0, 2.0), gp_Pnt(0.0, 1.0, 2.0)};
  for (const bool along_u : {false, true}) {
    for (const bool last : {false, true}) {
      NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
      for (int i = 0; i < 3; ++i) {
        poles.SetValue(i + 1, last ? 2 : 1, gp_Pnt(0.0, 0.0, 0.0));
        poles.SetValue(i + 1, last ? 1 : 2, curve[i]);
      }
      const occ::handle<Geom_BezierSurface> ruled = new Geom_BezierSurface(poles);
      if (along_u) {
        ruled->ExchangeUV();
      }
      const occ::handle<Adaptor3d_Surface> surface = new GeomAdaptor_Surface(ruled);
      const double tip = last ? 1.0 : 0.0;
      double worst = 0.0;
      for (const double part : {0.1, 0.5, 0.8}) {
        const auto at = [&](double across) { return along_u ? gp_Pnt2d(across, part) : gp_Pnt2d(part, across); };
        gp_Vec n, nu, nv, want_n, want_nu, want_nv;
        CHECK(BlendFunc::ComputeDNormal(surface, at(tip), n, nu, nv));
        CHECK(BlendFunc::ComputeDNormal(surface, at(1.0 - tip), want_n, want_nu, want_nv));
        // The normal turns along the curve, so that a wrong sign shows.
        CHECK((along_u ? want_nv : want_nu).Magnitude() > 0.1);
        worst = std::max({worst, off(n, want_n), off(nu, want_nu), off(nv, want_nv)});
      }
      std::printf("ruled to a point, %s along %s: off by at most %.3g\n", last ? "last" : "first", along_u ? "u" : "v",
                  worst);
      CHECK(worst < kNear);
    }
  }
}

// The frame along a curve on the dome that ends at its tip, turning about the
// axis as it goes there: its binormal is the dome's normal.
void test_swept_sections_frame_at_a_domes_tip() {
  on_each_dome([](const Dome& dome) {
    const bool last = dome.last;
    NCollection_Array1<gp_Pnt2d> poles(1, 3);
    poles.SetValue(last ? 1 : 3, gp_Pnt2d(0.3, dome.inside));
    poles.SetValue(2, gp_Pnt2d(0.5, 0.7 * dome.inside + 0.3 * dome.tip));
    poles.SetValue(last ? 3 : 1, gp_Pnt2d(1.1, dome.tip));
    const occ::handle<Geom2d_BezierCurve> path = new Geom2d_BezierCurve(poles);
    const occ::handle<Adaptor2d_Curve2d> path_on_surface = new Geom2dAdaptor_Curve(path);
    const occ::handle<Adaptor3d_Surface> surface = new GeomAdaptor_Surface(dome.surface);
    const occ::handle<Adaptor3d_Curve> curve = new Adaptor3d_CurveOnSurface(path_on_surface, surface);
    const occ::handle<GeomFill_Darboux> frame = new GeomFill_Darboux();
    frame->SetCurve(curve);

    // At the tip and at the path's other end.
    for (const bool at_tip : {true, false}) {
      const double at = at_tip == last ? 1.0 : 0.0;
      gp_Pnt2d p;
      gp_Vec2d p1, p2;
      path->D2(at, p, p1, p2);
      const BallNormal ball(p.X(), p.Y());
      const gp_Vec b1 = ball.u * p1.X() + ball.v * p1.Y();
      const gp_Vec b2 = ball.u * p2.X() + ball.v * p2.Y() + ball.uu * (p1.X() * p1.X()) +
                        ball.uv * (2.0 * p1.X() * p1.Y()) + ball.vv * (p1.Y() * p1.Y());

      gp_Vec t, dt, n, dn, b, db;
      CHECK(frame->D1(at, t, dt, n, dn, b, db));
      const double by_d1 = std::max({off(b, ball.n), off(db, b1), off(n, ball.n.Crossed(t)),
                                     off(dn, ball.n.Crossed(dt) + b1.Crossed(t))});
      gp_Vec d2t, d2n, d2b;
      CHECK(frame->D2(at, t, dt, d2t, n, dn, d2n, b, db, d2b));
      const double by_d2 =
          std::max({off(b, ball.n), off(db, b1), off(d2b, b2), off(n, ball.n.Crossed(t)),
                    off(dn, ball.n.Crossed(dt) + b1.Crossed(t)),
                    off(d2n, ball.n.Crossed(d2t) + 2.0 * b1.Crossed(dt) + b2.Crossed(t))});
      std::printf("%s, a path's %s: the frame off by at most %.3g by D1, %.3g by D2\n", dome.what,
                  at_tip ? "end at it" : "other end", by_d1, by_d2);
      CHECK(by_d1 < kNear);
      CHECK(by_d2 < kNear);
    }
  });
}

} // namespace

MITCAD_PORT_TEST("6237", test_roundings_normal_at_a_domes_tip);
MITCAD_PORT_TEST("6237", test_roundings_normal_where_a_ruled_surface_ends_in_a_point);
MITCAD_PORT_TEST("6237", test_swept_sections_frame_at_a_domes_tip);
