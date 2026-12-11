// SPDX-License-Identifier: MIT
// Rolling-ball blends of imported bodies stored without their approximation
// (mitcad#621): the surface a ball sweeps while its centre runs along a
// spine touching two supports, walked by OCCT and approximated.
//
// Two cases whose exact surfaces are known:
// - between two perpendicular planes, the ball's centre on the line at the
//   radius from both: a quarter of the cylinder about that line;
// - between a plane and a circle (the rim of a hole in a plate above it),
//   the centre on the circle at the radius from both: the torus about the
//   circle's axis, between the plane's contact and the rim.
// Rolled once round a closed spine, the surface is closed (mitcad#622).
// Every point of the surface lies at the radius from the spine, its edges
// u = 0 and u = 1 are the contacts on the first and the second support,
// and the sections are the minor arcs between them.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <Geom2d_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GeomConvert.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Standard_Failure.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include <cstdint>
#include <string>
#include <vector>

#include "../src/blend_surfaces.hpp"
#include "mitcad/geometry/brep_import.hpp"
#include "check.hpp"
#include "bundled_test.hpp"

namespace {

using mitcad::brep::BlendSupport;

// The largest distance from the spine of the surface's points less the
// radius, over a grid.
double off_the_ball(const Handle(Geom_Surface)& s, const Handle(Geom_Curve)& spine, double radius) {
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  double worst = 0.0;
  for (int i = 0; i <= 10; ++i) {
    for (int j = 0; j <= 10; ++j) {
      const double v = v0 + (v1 - v0) * j / 10.0;
      const gp_Pnt p = s->Value(u0 + (u1 - u0) * i / 10.0, v);
      // The centre of the section through p: the spine's point at v.
      worst = std::max(worst, std::abs(p.Distance(spine->Value(v)) - radius));
    }
  }
  return worst;
}

void between_two_planes() {
  // The floor z = 0 and the wall x = 0; the ball of radius 2 in the corner
  // between them, its centre on the line x = z = 2 along y.
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  BlendSupport wall;
  wall.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(2, 0, 2), gp_Dir(0, 1, 0));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, wall, spine, 2.0, 0.0, 10.0, 0.0, 10.0);
  CHECK(off_the_ball(s, spine, 2.0) < 1e-5);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  CHECK_NEAR(u0, 0.0);
  CHECK_NEAR(u1, 1.0);
  CHECK_NEAR(v0, 0.0);
  CHECK_NEAR(v1, 10.0);
  // u = 0 on the floor, u = 1 on the wall, v the spine's parameter.
  const gp_Pnt on_floor = s->Value(0.0, 4.0);
  CHECK(on_floor.Distance(gp_Pnt(2, 4, 0)) < 1e-5);
  const gp_Pnt on_wall = s->Value(1.0, 4.0);
  CHECK(on_wall.Distance(gp_Pnt(0, 4, 2)) < 1e-5);
  // The minor arc: its middle towards the corner.
  const gp_Pnt middle = s->Value(0.5, 4.0);
  CHECK(middle.X() < 2.0 && middle.Z() < 2.0);
  CHECK_NEAR_TOL(middle.Distance(gp_Pnt(2, 4, 2)), 2.0, 1e-5);
  // The same with the supports the other way round: u runs from the wall.
  const Handle(Geom_Surface) t = mitcad::brep::rolling_ball_surface(wall, floor, spine, 2.0, 0.0, 10.0, 0.0, 10.0);
  CHECK(t->Value(0.0, 4.0).Distance(gp_Pnt(0, 4, 2)) < 1e-5);
  CHECK(t->Value(1.0, 4.0).Distance(gp_Pnt(2, 4, 0)) < 1e-5);

  // Its contact on the floor as a curve on the surface (u = 0).
  NCollection_Array1<gp_Pnt2d> poles(1, 2);
  poles(1) = gp_Pnt2d(0.0, 1.0);
  poles(2) = gp_Pnt2d(0.0, 9.0);
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 1.0;
  knots(2) = 9.0;
  NCollection_Array1<int> mults(1, 2);
  mults(1) = 2;
  mults(2) = 2;
  const Handle(Geom2d_Curve) pcurve = new Geom2d_BSplineCurve(poles, knots, mults, 1);
  const Handle(Geom_Curve) contact = mitcad::brep::curve_on_surface(s, pcurve);
  CHECK(contact->Value(contact->FirstParameter()).Distance(gp_Pnt(2, 1, 0)) < 1e-5);
  CHECK(contact->Value(contact->LastParameter()).Distance(gp_Pnt(2, 9, 0)) < 1e-5);
  CHECK(contact->Value(5.0).Distance(gp_Pnt(2, 5, 0)) < 1e-5);
}

void between_a_plane_and_a_circle() {
  // The rim of a hole of radius 10 in a plate whose underside is z = 3,
  // the floor z = 0 below: a ball of radius 2 on the floor touching the
  // rim from inside has its centre at z = 2, 10 - sqrt(3) from the axis.
  const double r = 2.0;
  const double rho = 10.0 - std::sqrt(3.0);
  BlendSupport rim;
  rim.curve = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 3), gp_Dir(0, 0, 1)), 10.0);
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const Handle(Geom_Curve) spine = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 2), gp_Dir(0, 0, 1)), rho);
  const double quarter = test::kPi / 2;
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(rim, floor, spine, r, 0.0, quarter, 0.0, quarter);
  CHECK(off_the_ball(s, spine, r) < 1e-5);
  const double a = 0.3;
  // u = 0 on the rim (the first support), u = 1 on the floor.
  const gp_Pnt on_rim = s->Value(0.0, a);
  CHECK(on_rim.Distance(gp_Pnt(10 * std::cos(a), 10 * std::sin(a), 3)) < 1e-5);
  const gp_Pnt on_floor = s->Value(1.0, a);
  CHECK(on_floor.Distance(gp_Pnt(rho * std::cos(a), rho * std::sin(a), 0)) < 1e-5);
  // The minor arc (120 degrees): its middle away from the axis.
  const gp_Pnt middle = s->Value(0.5, a);
  CHECK(std::hypot(middle.X(), middle.Y()) > rho);
  // Supports the other way round.
  const Handle(Geom_Surface) t = mitcad::brep::rolling_ball_surface(floor, rim, spine, r, 0.0, quarter, 0.0, quarter);
  CHECK(t->Value(0.0, a).Distance(on_floor) < 1e-5);
  CHECK(t->Value(1.0, a).Distance(on_rim) < 1e-5);
}

// The same rim as a B-spline (a body's edge a blend rolls along, mitcad#2929):
// carried by a ruled surface following it towards the ball's centre, the
// same surface.
void between_a_plane_and_a_bspline_edge() {
  const double r = 2.0;
  const double rho = 10.0 - std::sqrt(3.0);
  const double quarter = test::kPi / 2;
  BlendSupport rim;
  rim.curve = GeomConvert::CurveToBSplineCurve(
      new Geom_TrimmedCurve(new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 3), gp_Dir(0, 0, 1)), 10.0), -0.5, quarter + 0.5));
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const Handle(Geom_Curve) spine = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 2), gp_Dir(0, 0, 1)), rho);
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, rim, spine, r, 0.0, quarter, 0.0, quarter);
  CHECK(off_the_ball(s, spine, r) < 1e-5);
  const double a = 0.3;
  CHECK(s->Value(0.0, a).Distance(gp_Pnt(rho * std::cos(a), rho * std::sin(a), 0)) < 1e-5);
  CHECK(s->Value(1.0, a).Distance(gp_Pnt(10 * std::cos(a), 10 * std::sin(a), 3)) < 1e-5);
  CHECK(std::hypot(s->Value(0.5, a).X(), s->Value(0.5, a).Y()) > rho);
}

// The rim as a B-spline over more than half a turn, and a closed one (a
// periodic B-spline) the ball rolls round the whole way: the curve's carrier
// follows it (mitcad#2929: an extrusion along the direction from the contact
// to the centre at the walk's start stopped the walk about a quarter of the
// way round, where the rim's tangent turns towards that direction).
void round_a_bspline_edge() {
  const double r = 2.0;
  const double rho = 10.0 - std::sqrt(3.0);
  const Handle(Geom_Circle) circle = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 3), gp_Dir(0, 0, 1)), 10.0);
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const Handle(Geom_Curve) spine = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 2), gp_Dir(0, 0, 1)), rho);
  // The ball's contacts at the spine's parameter a.
  auto on_floor = [&](double a) { return gp_Pnt(rho * std::cos(a), rho * std::sin(a), 0); };
  auto on_rim = [&](double a) { return gp_Pnt(10 * std::cos(a), 10 * std::sin(a), 3); };

  BlendSupport arc;
  arc.curve = GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(circle, -0.5, 3.5));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, arc, spine, r, 0.0, 3.0, 0.0, 3.0);
  CHECK(off_the_ball(s, spine, r) < 1e-5);
  for (const double a : {0.2, 1.5, 2.2, 3.0}) {
    CHECK(s->Value(0.0, a).Distance(on_floor(a)) < 1e-5);
    CHECK(s->Value(1.0, a).Distance(on_rim(a)) < 1e-5);
  }

  const Handle(Geom_BSplineCurve) closed = GeomConvert::CurveToBSplineCurve(circle);
  if (!closed->IsPeriodic()) {
    closed->SetPeriodic();
  }
  CHECK(closed->IsPeriodic());
  BlendSupport rim;
  rim.curve = closed;
  const double turn = 2 * test::kPi;
  for (const double start : {0.0, 2.0}) {
    // The rim second, and first (u then runs from the rim).
    const Handle(Geom_Surface) t =
        mitcad::brep::rolling_ball_surface(floor, rim, spine, r, start, start + turn, start, start + turn);
    CHECK(t->IsVPeriodic());
    CHECK(off_the_ball(t, spine, r) < 1e-5);
    const Handle(Geom_Surface) w =
        mitcad::brep::rolling_ball_surface(rim, floor, spine, r, start, start + turn, start, start + turn);
    CHECK(off_the_ball(w, spine, r) < 1e-5);
    for (const double a : {start, start + 1.6, start + 3.2, start + 4.8, start + 6.0}) {
      CHECK(t->Value(0.0, a).Distance(on_floor(a)) < 1e-5);
      CHECK(t->Value(1.0, a).Distance(on_rim(a)) < 1e-5);
      CHECK(w->Value(0.0, a).Distance(on_rim(a)) < 1e-5);
      CHECK(w->Value(1.0, a).Distance(on_floor(a)) < 1e-5);
    }
  }
}

// A blend's surface as another blend's support, continued past its contacts
// along the ball (mitcad#2929: a ball rolling on a blend touched it a hair
// beyond the blend's contact with its own support, outside the surface as
// built): the floor and wall blend of between_two_planes, its sections
// quarter circles about the spine x = z = 2, run on round the ball past
// both contacts, the surface between the contacts unchanged.
void continued_past_its_contacts() {
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  BlendSupport wall;
  wall.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(2, 0, 2), gp_Dir(0, 1, 0));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, wall, spine, 2.0, 0.0, 10.0, 0.0, 10.0);
  const Handle(Geom_Surface) c = mitcad::brep::continued_past_contacts(s);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  c->Bounds(u0, u1, v0, v1);
  CHECK(u0 < -0.1);
  CHECK(u1 > 1.1);
  CHECK_NEAR_TOL(v0, 0.0, 1e-9);
  CHECK_NEAR_TOL(v1, 10.0, 1e-9);
  for (const double v : {0.0, 3.0, 10.0}) {
    for (const double u : {0.0, 0.25, 0.5, 1.0}) {
      CHECK(c->Value(u, v).Distance(s->Value(u, v)) < 1e-9);
    }
    // Past the contacts: on the ball's circle about the spine, running on
    // from its lowest point (the floor's contact) to x > 2 before u = 0 and
    // from its point nearest the wall up to z > 2 after u = 1.
    for (const double u : {u0, 0.5 * u0, 1.0 + 0.5 * (u1 - 1.0), u1}) {
      const gp_Pnt p = c->Value(u, v);
      CHECK(std::abs(std::hypot(p.X() - 2.0, p.Z() - 2.0) - 2.0) < 1e-6);
      CHECK_NEAR_TOL(p.Y(), v, 1e-6);
      CHECK(u < 0.0 ? p.X() > 2.0 + 1e-6 : p.Z() > 2.0 + 1e-6);
    }
  }
  // Another surface is returned as it is.
  CHECK(mitcad::brep::continued_past_contacts(floor.surface) == floor.surface);
}

void past_a_quarter_turn_and_over_a_seam() {
  // The floor z = 0 and the inside of a cylinder of radius 10 about z: a
  // ball of radius 2 in the corner has its centre on the circle of radius 8
  // at z = 2. Walked across the cylinder's seam (its angle 0).
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  BlendSupport wall;
  wall.surface = new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0);
  const Handle(Geom_Curve) round = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 2), gp_Dir(0, 0, 1)), 8.0);
  const Handle(Geom_Surface) s =
      mitcad::brep::rolling_ball_surface(floor, wall, round, 2.0, -0.6, 0.6, -0.5, 0.5);
  CHECK(off_the_ball(s, round, 2.0) < 1e-5);
  CHECK(s->Value(0.0, 0.0).Distance(gp_Pnt(8, 0, 0)) < 1e-5);
  CHECK(s->Value(1.0, 0.0).Distance(gp_Pnt(10, 0, 2)) < 1e-5);
  CHECK(s->Value(0.5, 0.0).X() > 8.0);

  // A floor and a wall leaning over it at 60 degrees: the sections are
  // arcs of 120 degrees, still the minor ones (towards the corner).
  BlendSupport leaning;
  const gp_Dir leaning_normal(std::sin(test::kPi / 3), 0, std::cos(test::kPi / 3));
  leaning.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), leaning_normal));
  // The centre at 2 from both: on the bisector of the 60-degree wedge.
  const double d = 2.0 / std::tan(test::kPi / 6);
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(-d, 0, 2), gp_Dir(0, 1, 0));
  const Handle(Geom_Surface) t = mitcad::brep::rolling_ball_surface(floor, leaning, spine, 2.0, 0.0, 5.0, 0.0, 5.0);
  CHECK(off_the_ball(t, spine, 2.0) < 1e-5);
  const gp_Pnt middle = t->Value(0.5, 2.0);
  CHECK(middle.X() > -d);
  CHECK_NEAR_TOL(middle.Distance(gp_Pnt(-d, 2, 2)), 2.0, 1e-5);
}

void round_a_whole_closed_spine() {
  // mitcad#622: a ball rolled once round a closed spine (a blend round the
  // whole rim of a hole, a face across the surface's seam) makes a surface
  // closed in v, periodic, its seam where the walk started; also where the
  // ball rolls on a circle, round its whole length (across its seam).
  const double r = 2.0;
  const double rho = 10.0 - std::sqrt(3.0);
  const double turn = 2 * test::kPi;
  BlendSupport rim;
  rim.curve = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 3), gp_Dir(0, 0, 1)), 10.0);
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const Handle(Geom_Curve) spine = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 2), gp_Dir(0, 0, 1)), rho);
  for (const double start : {0.0, 1.0}) {
    const Handle(Geom_Surface) s =
        mitcad::brep::rolling_ball_surface(rim, floor, spine, r, start, start + turn, start, start + turn);
    CHECK(s->IsVPeriodic());
    CHECK_NEAR_TOL(s->VPeriod(), turn, 1e-9);
    CHECK(off_the_ball(s, spine, r) < 1e-5);
    for (const double a : {start, start + 1.0, start + 3.0, start + 6.0}) {
      CHECK(s->Value(0.0, a).Distance(gp_Pnt(10 * std::cos(a), 10 * std::sin(a), 3)) < 1e-5);
      CHECK(s->Value(1.0, a).Distance(gp_Pnt(rho * std::cos(a), rho * std::sin(a), 0)) < 1e-5);
    }
    // The seam: the same section at both ends.
    for (const double u : {0.0, 0.3, 1.0}) {
      CHECK(s->Value(u, start).Distance(s->Value(u, start + turn)) < 1e-9);
    }
  }
  // Between two surfaces: the floor and the inside of a cylinder.
  BlendSupport wall;
  wall.surface = new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0);
  const Handle(Geom_Curve) round = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 2), gp_Dir(0, 0, 1)), 8.0);
  const Handle(Geom_Surface) t = mitcad::brep::rolling_ball_surface(floor, wall, round, r, 0.0, turn, 0.0, turn);
  CHECK(t->IsVPeriodic());
  CHECK(off_the_ball(t, round, r) < 1e-5);
  CHECK(t->Value(0.0, 4.0).Distance(gp_Pnt(8 * std::cos(4.0), 8 * std::sin(4.0), 0)) < 1e-5);
  CHECK(t->Value(1.0, 4.0).Distance(gp_Pnt(10 * std::cos(4.0), 10 * std::sin(4.0), 2)) < 1e-5);
  // Less than a whole turn: not closed.
  const Handle(Geom_Surface) part = mitcad::brep::rolling_ball_surface(floor, wall, round, r, 0.0, 3.0, 0.0, 3.0);
  CHECK(!part->IsVPeriodic());
}

void between_a_circle_and_a_torus() {
  // mitcad#639: a ball of radius 5 rolling on a circular edge of radius 13
  // (z = 0) and on the outside of a coaxial torus (tube radius 5 round the
  // circle of radius 10.8 at z = 9.6), its centre on the circle of radius 8
  // in the edge's own plane: the contact on the edge is straight out from
  // the centre, the one on the torus 5 along (2.8, 9.6) / 10 from it. Once
  // round the whole edge (as a rim's blend is), and over part of it; the
  // spine running either way round (whether OCCT took the ball for leaving
  // the edge at the start depended on that and on rounding).
  const double r = 5.0;
  const double rho = 8.0;
  BlendSupport edge;
  edge.curve = new Geom_Circle(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 13.0);
  BlendSupport torus;
  torus.surface = new Geom_ToroidalSurface(gp_Ax3(gp_Pnt(0, 0, 9.6), gp_Dir(0, 0, 1)), 10.8, 5.0);
  const double turn = 2 * test::kPi;
  for (const double sense : {1.0, -1.0}) {
    const gp_Ax2 frame(gp_Pnt(0, 0, 0), gp_Dir(0, 0, sense), gp_Dir(1, 0, 0));
    const Handle(Geom_Curve) spine = new Geom_Circle(frame, rho);
    // At the spine's parameter a.
    const auto on_edge = [sense](double a) { return gp_Pnt(13 * std::cos(a), 13 * sense * std::sin(a), 0); };
    const auto on_torus = [sense](double a) {
      return gp_Pnt(9.4 * std::cos(a), 9.4 * sense * std::sin(a), 4.8);
    };
    const Handle(Geom_Surface) s =
        mitcad::brep::rolling_ball_surface(edge, torus, spine, r, 0.0, turn, 0.0, turn);
    CHECK(s->IsVPeriodic());
    CHECK(off_the_ball(s, spine, r) < 1e-5);
    for (const double a : {0.0, 1.0, 3.0, 6.0}) {
      // u = 0 on the edge (the first support), u = 1 on the torus.
      CHECK(s->Value(0.0, a).Distance(on_edge(a)) < 1e-5);
      CHECK(s->Value(1.0, a).Distance(on_torus(a)) < 1e-5);
      // The minor arc (74 degrees): its middle above the edge's plane,
      // away from the axis.
      const gp_Pnt middle = s->Value(0.5, a);
      CHECK(middle.Z() > 0.0 && std::hypot(middle.X(), middle.Y()) > rho);
    }
    // The supports the other way round, over part of the edge.
    const Handle(Geom_Surface) t = mitcad::brep::rolling_ball_surface(torus, edge, spine, r, 1.0, 3.0, 1.0, 3.0);
    CHECK(!t->IsVPeriodic());
    CHECK(off_the_ball(t, spine, r) < 1e-5);
    CHECK(t->Value(0.0, 2.0).Distance(on_torus(2.0)) < 1e-5);
    CHECK(t->Value(1.0, 2.0).Distance(on_edge(2.0)) < 1e-5);
  }
}

void a_blend_not_walked_is_its_stored_approximation_and_said() {
  // mitcad#622: a blend made from its definition with the file's
  // approximation (too far off) beside it, for when OCCT cannot walk it:
  // the approximation is then the surface, and the build's report says so
  // for that surface. Surface 0's spine lies off the supports (its walk
  // fails), surface 1's on them.
  mitcad::brep::Body body;
  const auto blend = [&](double spine_x) {
    mitcad::brep::Geometry g;
    g.kind = 9; // rolling ball
    g.int_offset = static_cast<std::uint32_t>(body.ints.size());
    g.real_offset = static_cast<std::uint32_t>(body.reals.size());
    // The two supports (planes), the spine (a line), then the stored
    // approximation (a plane).
    const std::vector<std::int32_t> ints{0, 0, 0, 0, 0, 1, 0};
    const std::vector<double> reals{2.0, 0.0, 10.0, 0.0, 10.0,       // radius, range, needed
                                    0,   0,   0,    0,   0,    1, 1, 0, 0, // the floor z = 0
                                    0,   0,   0,    1,   0,    0, 0, 0, 1, // the wall x = 0
                                    spine_x, 0, 2, 0, 1, 0,              // the spine
                                    0,   0,   0,    0,   0,    1, 1, 0, 0}; // stored
    body.ints.insert(body.ints.end(), ints.begin(), ints.end());
    body.reals.insert(body.reals.end(), reals.begin(), reals.end());
    g.int_count = static_cast<std::uint32_t>(ints.size());
    g.real_count = static_cast<std::uint32_t>(reals.size());
    body.surfaces.push_back(g);
  };
  blend(3.0);
  blend(2.0);
  const mitcad::brep::BuildResult built = mitcad::brep::build_body(body);
  int said = 0;
  for (const std::string& m : built.report.messages) {
    if (m.rfind("stored approximation of surface 0: ", 0) == 0) {
      CHECK(m.find("off the radius") != std::string::npos);
      ++said;
    }
    CHECK(m.rfind("stored approximation of surface 1", 0) != 0);
  }
  CHECK(said == 1);
  CHECK(built.report.surfaces_failed == 0);
}

void a_spine_off_the_supports_is_refused() {
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  BlendSupport wall;
  wall.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(3, 0, 2), gp_Dir(0, 1, 0));
  CHECK(test::throws_with([&] { mitcad::brep::rolling_ball_surface(floor, wall, spine, 2.0, 0.0, 10.0, 0.0, 10.0); },
                          "off the radius"));
}

// A support whose surface ends where the face does (the floor's extent
// y >= 0, a stored extent): the ball centred on the spine's start before it,
// the margin before the face, is off the floor; the walk starts in the
// middle of the face instead, goes to the end and back to where the floor
// ends, and covers the face (mitcad#2929; OCCT's walk does not start on the
// floor's boundary).
void a_support_ending_where_the_face_does() {
  BlendSupport floor;
  floor.surface = new Geom_RectangularTrimmedSurface(new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1))),
                                                     -20.0, 20.0, 0.0, 10.0);
  BlendSupport wall;
  wall.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(2, 0, 2), gp_Dir(0, 1, 0));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, wall, spine, 2.0, -2.0, 10.0, 0.0, 10.0);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  // Walked from the middle both ways, to where the floor ends (y = 0) and
  // to the spine's end.
  CHECK(std::abs(v0) < 1e-5);
  CHECK(v1 > 10.0 - 1e-5);
  // Its sections a quarter of the cylinder about the spine.
  for (const double v : {0.0, 5.0, 10.0}) {
    const gp_Pnt p = s->Value(0.5 * (u0 + u1), std::min(v, v1));
    CHECK(std::abs(std::hypot(p.X() - 2.0, p.Z() - 2.0) - 2.0) < 1e-4);
  }
}

// A ball of 0.01 mm in the corner of the floor z = 0 and the wall x = 0,
// its spine kept 0.006 mm off the line of its centre (x = z = 0.01) as a
// file's approximated spine may be: the walk solves the true ball, and its
// quarter-circle sections are minor arcs, judged by the sections themselves
// (about the spine's point they looked like major arcs, mitcad#2929).
void a_small_ball_whose_spine_is_off_by_much_of_its_radius() {
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  BlendSupport wall;
  wall.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const double r = 0.01;
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(r + 0.006, 0, r), gp_Dir(0, 1, 0));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, wall, spine, r, 0.0, 1.0, 0.0, 1.0);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  for (const double v : {v0, 0.5 * (v0 + v1), v1}) {
    for (const double u : {u0, 0.5 * (u0 + u1), u1}) {
      const gp_Pnt p = s->Value(u, v);
      // On the true ball about (r, y, r), between its contacts.
      CHECK(std::abs(std::hypot(p.X() - r, p.Z() - r) - r) < 1e-6);
      CHECK(p.X() <= r + 1e-6 && p.Z() <= r + 1e-6);
    }
  }
}

// A ball of 2 mm between the floor z = 0 and a wall that is the plane y = 0
// up to x = 6.25 and then bends towards the ball (a parabola, 0.5 mm by
// x = 10), the two joined with
// their tangents but not their curvature, as a B-surface and its linear
// continuation are at the edge of its domain (mitcad#2929: OCCT's walk
// stopped at such an edge, the ball a step on still touching both): the
// blend covers the face's whole extent across the joint, and on the flat
// part it is the quarter cylinder about the line x = s, y = z = 2.
void across_a_supports_curvature_jump() {
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  // The wall's section in the plane z = 0: degree 2, the line's two poles,
  // then the parabola's (from x = 6.25, where the two spans meet, to 10).
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(-5, 0, 0);
  poles(2) = gp_Pnt(5, 0, 0);
  poles(3) = gp_Pnt(7.5, 0, 0);
  poles(4) = gp_Pnt(10, 0.5, 0);
  NCollection_Array1<double> knots(1, 3);
  knots(1) = 0.0;
  knots(2) = 1.0;
  knots(3) = 2.0;
  NCollection_Array1<int> mults(1, 3);
  mults(1) = 3;
  mults(2) = 1;
  mults(3) = 3;
  NCollection_Array2<gp_Pnt> wall_poles(1, 4, 1, 2);
  for (int i = 1; i <= 4; ++i) {
    wall_poles(i, 1) = gp_Pnt(poles(i).X(), poles(i).Y(), -10.0);
    wall_poles(i, 2) = gp_Pnt(poles(i).X(), poles(i).Y(), 10.0);
  }
  NCollection_Array1<double> vknots(1, 2);
  vknots(1) = 0.0;
  vknots(2) = 1.0;
  NCollection_Array1<int> vmults(1, 2);
  vmults(1) = 2;
  vmults(2) = 2;
  BlendSupport wall;
  wall.surface = new Geom_BSplineSurface(wall_poles, knots, vknots, mults, vmults, 2, 1);
  // The spine: the ball's centre along the flat part, x = s, y = z = 2.
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(0, 2, 2), gp_Dir(1, 0, 0));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, wall, spine, 2.0, 0.0, 9.0, 0.5, 8.5);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  CHECK(v0 <= 0.5 + 1e-6);
  CHECK(v1 >= 8.5 - 1e-6);
  for (const double v : {1.0, 3.0}) {
    const gp_Pnt p = s->Value(0.5 * (u0 + u1), v);
    CHECK(std::abs(std::hypot(p.Y() - 2.0, p.Z() - 2.0) - 2.0) < 1e-4);
  }
}

// A spine checked against a hundredth of the ball's radius (mitcad#2929: a
// 10 mm ball's spine started 0.012 mm off in a part): 0.05 mm off a 10 mm
// ball in the corner of the floor and the wall, it is the blend's, and the
// walk solves the true ball about x = z = 10; 0.05 mm off a 2 mm ball, it is
// not.
void a_spine_off_by_less_than_a_hundredth_of_the_radius() {
  BlendSupport floor;
  floor.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  BlendSupport wall;
  wall.surface = new Geom_Plane(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const Handle(Geom_Curve) spine = new Geom_Line(gp_Pnt(10.05, 0, 10), gp_Dir(0, 1, 0));
  const Handle(Geom_Surface) s = mitcad::brep::rolling_ball_surface(floor, wall, spine, 10.0, 0.0, 20.0, 0.0, 20.0);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  for (const double u : {u0, 0.5 * (u0 + u1), u1}) {
    const gp_Pnt p = s->Value(u, 10.0);
    CHECK(std::abs(std::hypot(p.X() - 10.0, p.Z() - 10.0) - 10.0) < 1e-4);
  }
  const Handle(Geom_Curve) small = new Geom_Line(gp_Pnt(2.05, 0, 2), gp_Dir(0, 1, 0));
  CHECK(test::throws_with([&] { mitcad::brep::rolling_ball_surface(floor, wall, small, 2.0, 0.0, 10.0, 0.0, 10.0); },
                          "off the radius"));
}

// The approximation is measured against its sections, not by OCCT's bound
// for rational sweeps (mitcad#2929): a quarter of the cylinder about the
// line x = z = 2 along y as the rational arcs from the floor to the wall,
// swept from y = 0 to y = 10, lies on its own sections; a section 0.05 mm
// off, also only between the surface's knots, is found; a section that is
// not there makes it infinite.
void approximation_measured_against_its_sections() {
  const double w = std::sqrt(0.5);
  const auto arc = [&](double y, double lift) {
    NCollection_Array1<gp_Pnt> poles(1, 3);
    poles(1) = gp_Pnt(2, y, lift);
    poles(2) = gp_Pnt(0, y, lift);
    poles(3) = gp_Pnt(0, y, 2 + lift);
    NCollection_Array1<double> weights(1, 3);
    weights(1) = 1.0;
    weights(2) = w;
    weights(3) = 1.0;
    NCollection_Array1<double> knots(1, 2);
    knots(1) = 0.0;
    knots(2) = 1.0;
    NCollection_Array1<int> mults(1, 2);
    mults(1) = 3;
    mults(2) = 3;
    return Handle(Geom_Curve)(new Geom_BSplineCurve(poles, weights, knots, mults, 2));
  };
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  NCollection_Array2<double> weights(1, 3, 1, 2);
  for (int j = 1; j <= 2; ++j) {
    const double y = j == 1 ? 0.0 : 10.0;
    poles(1, j) = gp_Pnt(2, y, 0);
    poles(2, j) = gp_Pnt(0, y, 0);
    poles(3, j) = gp_Pnt(0, y, 2);
    weights(1, j) = 1.0;
    weights(2, j) = w;
    weights(3, j) = 1.0;
  }
  NCollection_Array1<double> uknots(1, 2);
  uknots(1) = 0.0;
  uknots(2) = 1.0;
  NCollection_Array1<int> umults(1, 2);
  umults(1) = 3;
  umults(2) = 3;
  NCollection_Array1<double> vknots(1, 2);
  vknots(1) = 0.0;
  vknots(2) = 10.0;
  NCollection_Array1<int> vmults(1, 2);
  vmults(1) = 2;
  vmults(2) = 2;
  const Handle(Geom_BSplineSurface) surface =
      new Geom_BSplineSurface(poles, weights, uknots, vknots, umults, vmults, 2, 1);
  using mitcad::brep::distance_from_sections;
  CHECK(distance_from_sections([&](double v) { return arc(v, 0.0); }, surface, 0.0, 10.0) < 1e-9);
  CHECK_NEAR_TOL(distance_from_sections([&](double v) { return arc(v, 0.05); }, surface, 0.0, 10.0), 0.05, 1e-9);
  // Off only about the middle of the one span.
  CHECK_NEAR_TOL(
      distance_from_sections([&](double v) { return arc(v, std::abs(v - 5.0) < 0.1 ? 0.05 : 0.0); }, surface, 0.0,
                             10.0),
      0.05, 1e-9);
  CHECK(std::isinf(distance_from_sections(
      [&](double v) { return v > 7.0 ? Handle(Geom_Curve)() : arc(v, 0.0); }, surface, 0.0, 10.0)));
}

// A ball rolled between two crossing cylinders from where they touch
// (mitcad#2929): cylinders of radius 10 about the x axis and about the axis
// 60 degrees from it in the xy plane, a ball of 2 outside both. Its centre
// runs on the ellipse where the offset cylinders (radius 12) meet in the
// plane y = x tan 30 degrees: 24 along (cos 30, sin 30, 0), 12 along z. At
// its parameter -pi/2 and pi/2 (z = -12, 12) the cylinders touch, the
// contacts meet and the face pinches; at 0 the arc between them is 120
// degrees. The walk starts where the contacts meet, which do not tell the
// arc's turn; taken from the rounding, the arcs past a quarter turn came
// out the major ones. The section at 0 is the minor arc: its middle 2 from
// the centre towards the crotch, at (19.05, 11, 0), not at (22.52, 13, 0).
void a_blend_from_where_its_supports_touch() {
  constexpr double kPi = 3.14159265358979323846;
  BlendSupport along_x;
  along_x.surface = new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 10.0);
  BlendSupport across;
  across.surface =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(std::cos(kPi / 3), std::sin(kPi / 3), 0)), 10.0);
  const gp_Dir major(std::cos(kPi / 6), std::sin(kPi / 6), 0);
  const gp_Dir normal = gp_Dir(major.XYZ().Crossed(gp_XYZ(0, 0, 1)));
  const Handle(Geom_Curve) spine = new Geom_Ellipse(gp_Ax2(gp_Pnt(0, 0, 0), normal, major), 24.0, 12.0);
  CHECK(spine->Value(0.5 * kPi).Distance(gp_Pnt(0, 0, 12)) < 1e-9);
  const Handle(Geom_Surface) s =
      mitcad::brep::rolling_ball_surface(along_x, across, spine, 2.0, -0.5 * kPi, 0.5 * kPi, -0.5 * kPi, 0.5 * kPi);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  s->Bounds(u0, u1, v0, v1);
  const gp_Pnt middle = s->Value(0.5 * (u0 + u1), 0.0);
  const gp_Pnt centre = spine->Value(0.0);
  CHECK(std::abs(middle.Distance(centre) - 2.0) < 0.01);
  CHECK(middle.Distance(gp_Pnt(19.053, 11.0, 0.0)) < 0.3);
}

// Two approximations of one blend's sections joined along v (mitcad#2929):
// the quarter of the cylinder about the line x = z = 2 along y as rational
// arcs from the floor to the wall, from y = 0 to 5 as a surface of degree
// 1 in v and from 5 to 10 of degree 2. The join runs from 0 to 10, every
// point on the cylinder at y = v, of degree 2 in v, C0 at 5.
void pieces_of_a_blend_joined_along_v() {
  const double w = std::sqrt(0.5);
  const auto piece = [&](const std::vector<double>& ys, int vdegree) {
    const int nv = static_cast<int>(ys.size());
    NCollection_Array2<gp_Pnt> poles(1, 3, 1, nv);
    NCollection_Array2<double> weights(1, 3, 1, nv);
    for (int j = 1; j <= nv; ++j) {
      const double y = ys[static_cast<std::size_t>(j - 1)];
      poles(1, j) = gp_Pnt(2, y, 0);
      poles(2, j) = gp_Pnt(0, y, 0);
      poles(3, j) = gp_Pnt(0, y, 2);
      weights(1, j) = 1.0;
      weights(2, j) = w;
      weights(3, j) = 1.0;
    }
    NCollection_Array1<double> uknots(1, 2);
    uknots(1) = 0.0;
    uknots(2) = 1.0;
    NCollection_Array1<int> umults(1, 2);
    umults(1) = 3;
    umults(2) = 3;
    NCollection_Array1<double> vknots(1, 2);
    vknots(1) = ys.front();
    vknots(2) = ys.back();
    NCollection_Array1<int> vmults(1, 2);
    vmults(1) = vdegree + 1;
    vmults(2) = vdegree + 1;
    return Handle(Geom_BSplineSurface)(
        new Geom_BSplineSurface(poles, weights, uknots, vknots, umults, vmults, 2, vdegree));
  };
  const Handle(Geom_BSplineSurface) joined =
      mitcad::brep::joined_along_v({piece({0.0, 5.0}, 1), piece({5.0, 7.5, 10.0}, 2)});
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  joined->Bounds(u0, u1, v0, v1);
  CHECK_NEAR_TOL(v0, 0.0, 1e-12);
  CHECK_NEAR_TOL(v1, 10.0, 1e-12);
  CHECK(joined->VDegree() == 2);
  for (const double v : {0.0, 1.3, 4.99, 5.0, 5.01, 8.7, 10.0}) {
    for (const double u : {0.0, 0.3, 0.5, 0.8, 1.0}) {
      const gp_Pnt p = joined->Value(u, v);
      CHECK_NEAR_TOL(p.Y(), v, 1e-9);
      CHECK_NEAR_TOL(std::hypot(p.X() - 2.0, p.Z() - 2.0), 2.0, 1e-9);
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(blend_surfaces) {
  try {
    test::guarded("between_two_planes", between_two_planes);
    test::guarded("between_a_plane_and_a_circle", between_a_plane_and_a_circle);
    test::guarded("between_a_plane_and_a_bspline_edge", between_a_plane_and_a_bspline_edge);
    test::guarded("past_a_quarter_turn_and_over_a_seam", past_a_quarter_turn_and_over_a_seam);
    test::guarded("round_a_whole_closed_spine", round_a_whole_closed_spine);
    test::guarded("between_a_circle_and_a_torus", between_a_circle_and_a_torus);
    test::guarded("a_spine_off_the_supports_is_refused", a_spine_off_the_supports_is_refused);
    test::guarded("a_support_ending_where_the_face_does", a_support_ending_where_the_face_does);
    test::guarded("round_a_bspline_edge", round_a_bspline_edge);
    test::guarded("continued_past_its_contacts", continued_past_its_contacts);
    test::guarded("a_blend_not_walked_is_its_stored_approximation_and_said",
                  a_blend_not_walked_is_its_stored_approximation_and_said);
    test::guarded("approximation_measured_against_its_sections", approximation_measured_against_its_sections);
    test::guarded("a_small_ball_whose_spine_is_off_by_much_of_its_radius",
                  a_small_ball_whose_spine_is_off_by_much_of_its_radius);
    test::guarded("across_a_supports_curvature_jump", across_a_supports_curvature_jump);
    test::guarded("a_spine_off_by_less_than_a_hundredth_of_the_radius",
                  a_spine_off_by_less_than_a_hundredth_of_the_radius);
    test::guarded("a_blend_from_where_its_supports_touch", a_blend_from_where_its_supports_touch);
    test::guarded("pieces_of_a_blend_joined_along_v", pieces_of_a_blend_joined_along_v);
  } catch (const Standard_Failure& e) {
    std::fprintf(stderr, "blend surfaces threw: %s\n", e.what());
    ++test::failures;
  }
  return test::failures == 0 ? 0 : 1;
}
