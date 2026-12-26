// SPDX-License-Identifier: MIT
// Port patch 6419 (mitcad#6419): the walk of a rounding starts on the contact
// wherever the seam of the face lies, and not at the face's tip where the
// ball does not touch it.
//
// A half ball of 3, revolved from a quarter circle, is cut by a plane along
// its axis 0.3 from it, and the edge between the two is rounded with about 1.
// With the seam turned 70 to 80 degrees the first places tried for the start
// have their contact a little before the first turn of the ball's surface,
// where the face was not looked for a turn on, and in the middle of the edge
// the root search stops at the ball's tip, which was taken as a section
// though the ball does not touch it there: there was no rounding.
//
// The ball that rolls along the edge touches the half ball and the plane with
// its centre on a circle about the axis square to the plane: the rounded body
// is half of a body turned round that axis, so its volume is known, and does
// not depend on the seam.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBlend_Walking.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepTopAdaptor_TopolTool.hxx>
#include <BRep_Tool.hxx>
#include <BlendFunc_ConstRad.hxx>
#include <ChFiDS_ElSpine.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <math_Vector.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 3.0;
constexpr double kWall = 0.3;

// The half ball, revolved up to its tip, its seam `degrees` from x > 0, from
// the plane x = -kWall on.
TopoDS_Shape cut_half_ball(double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), kBall);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.0, 0.5 * kPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, gp_Pnt(kBall, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, kBall), centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape ball = BRepBuilderAPI_Transform(BRepPrimAPI_MakeRevol(half, axis).Shape(), turn).Shape();
  return BRepAlgoAPI_Common(ball, BRepPrimAPI_MakeBox(gp_Pnt(-kWall, -5.0, -5.0), 20.0, 10.0, 10.0).Shape()).Shape();
}

// The rounded body's volume. Turned round the x axis: from the plane to the
// contact on the ball at x = `contact` the rounding's circle, its centre at
// x = r - kWall and `out` from the axis, then the ball.
double exact_volume(double r) {
  const double centre = r - kWall;
  const double out = std::sqrt((kBall - r) * (kBall - r) - centre * centre);
  const double contact = centre * kBall / (kBall - r);
  // The integral of (out + sqrt(r^2 - s^2))^2 over s, the place along the
  // axis from the rounding's centre.
  const auto turned = [r, out](double s) {
    const double y = std::sqrt(std::max(0.0, r * r - s * s));
    const double angle = std::asin(std::clamp(s / r, -1.0, 1.0));
    return out * out * s + out * (s * y + r * r * angle) + r * r * s - s * s * s / 3.0;
  };
  const double rounding = turned(contact - centre) - turned(-r);
  const double rest =
      kBall * kBall * (kBall - contact) - (kBall * kBall * kBall - contact * contact * contact) / 3.0;
  return 0.5 * kPi * (rounding + rest);
}

void rounded_with_the_seam_at(const std::vector<double>& turns) {
  for (const double degrees : turns) {
    for (const double radius : {0.98, 0.99, 1.0, 1.001, 1.01}) {
      // (A body of its own: a rounding may raise tolerances of its body.)
      const TopoDS_Shape body = cut_half_ball(degrees);
      const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& middle) {
        return std::abs(middle.X() + kWall) < 1e-6 && std::abs(middle.Z()) > 0.5;
      });
      CHECK(!edges.empty());
      if (edges.empty()) {
        continue;
      }
      const TopoDS_Shape result = port::rounded(body, {edges.front()}, radius);
      const bool valid = port::valid(result);
      const double volume = valid ? port::volume_of(result) : -1.0;
      std::printf("the seam at %g, radius %g: volume %.7f, exact %.7f\n", degrees, radius, volume,
                  exact_volume(radius));
      CHECK(valid);
      CHECK(std::abs(volume - exact_volume(radius)) < 5e-5);
    }
  }
}

// The surface's normal in the middle of its parameters.
gp_Vec middle_normal(const BRepAdaptor_Surface& surface, gp_Pnt& at) {
  gp_Vec du, dv;
  surface.D1(0.5 * (surface.FirstUParameter() + surface.LastUParameter()),
             0.5 * (surface.FirstVParameter() + surface.LastVParameter()), at, du, dv);
  return du.Crossed(dv);
}

// The first section alone, asked for at places all along the edge, from the
// edge's own point as a rounding does: where one is found, the ball of 1
// touches the half ball and the plane, also in the middle of the edge, where
// the search stops at the tip; and near the edge's start, before the middle
// comes near, there is one wherever the seam lies.
void test_a_start_is_a_section_of_the_ball() {
  constexpr double radius = 1.0;
  constexpr double tolerance = 1e-4;
  for (const double degrees : {60.0, 70.0, 80.0}) {
    const TopoDS_Shape body = cut_half_ball(degrees);
    const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& middle) {
      return std::abs(middle.X() + kWall) < 1e-6 && std::abs(middle.Z()) > 0.5;
    });
    CHECK(edges.size() == 1U);
    if (edges.size() != 1U) {
      continue;
    }
    // The two faces of the edge.
    occ::handle<BRepAdaptor_Surface> ball, plane;
    double first = 0.0, last = 0.0;
    for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face face = TopoDS::Face(f.Current().Oriented(TopAbs_FORWARD));
      bool has_edge = false;
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        has_edge = has_edge || e.Current().IsSame(edges.front());
      }
      if (has_edge) {
        const occ::handle<BRepAdaptor_Surface> surface = new BRepAdaptor_Surface(face);
        (surface->GetType() == GeomAbs_Plane ? plane : ball) = surface;
      }
    }
    CHECK(!ball.IsNull() && !plane.IsNull());
    if (ball.IsNull() || plane.IsNull()) {
      continue;
    }
    // The side the ball's centre lies on: into the half ball, and from the
    // plane towards x > 0.
    gp_Pnt at;
    const gp_Vec of_ball = middle_normal(*ball, at);
    const bool outward = of_ball.Dot(gp_Vec(at.XYZ())) > 0.0;
    const bool from_wall = middle_normal(*plane, at).X() > 0.0;
    const int side = outward ? (from_wall ? 3 : 5) : (from_wall ? 1 : 7);
    // The guide: the edge's circle, from y > 0 over the top.
    const gp_Ax2 position(gp_Pnt(-kWall, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0));
    const occ::handle<ChFiDS_ElSpine> guide = new ChFiDS_ElSpine();
    guide->SetCurve(new Geom_Circle(position, std::sqrt(kBall * kBall - kWall * kWall)));
    guide->FirstParameter(0.0);
    guide->LastParameter(kPi);

    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edges.front(), first, last);
    const occ::handle<Geom2d_Curve> on_ball = BRep_Tool::CurveOnSurface(edges.front(), ball->Face(), first, last);
    const occ::handle<Geom2d_Curve> on_plane = BRep_Tool::CurveOnSurface(edges.front(), plane->Face(), first, last);
    int found_early = 0;
    int early = 0;
    int wrong = 0;
    for (int i = 1; i < 40; ++i) {
      const double t = first + (last - first) * i / 40.0;
      const gp_Pnt place = curve->Value(t);
      const double along = std::atan2(place.Z(), place.Y());
      const gp_Pnt2d p1 = on_ball->Value(t);
      const gp_Pnt2d p2 = on_plane->Value(t);
      math_Vector contacts(1, 4);
      contacts(1) = p1.X();
      contacts(2) = p1.Y();
      contacts(3) = p2.X();
      contacts(4) = p2.Y();
      const occ::handle<BRepTopAdaptor_TopolTool> in_ball = new BRepTopAdaptor_TopolTool(ball);
      const occ::handle<BRepTopAdaptor_TopolTool> in_plane = new BRepTopAdaptor_TopolTool(plane);
      BlendFunc_ConstRad rolling(ball, plane, guide);
      rolling.Set(radius, side);
      BRepBlend_Walking walk(ball, plane, in_ball, in_plane, guide);
      TopAbs_State state1 = TopAbs_UNKNOWN;
      TopAbs_State state2 = TopAbs_UNKNOWN;
      const bool found = walk.PerformFirstSection(rolling, along, contacts, tolerance, guide->Resolution(tolerance),
                                                  state1, state2);
      const bool near_an_end = along < kPi / 6.0 || along > 5.0 * kPi / 6.0;
      early += near_an_end ? 1 : 0;
      found_early += near_an_end && found ? 1 : 0;
      if (found) {
        const gp_Pnt touches_ball = ball->Value(contacts(1), contacts(2));
        const gp_Pnt touches_plane = plane->Value(contacts(3), contacts(4));
        const gp_Pnt centre(touches_ball.XYZ() * ((kBall - radius) / kBall));
        const gp_Pnt from_plane(touches_plane.X() + radius, touches_plane.Y(), touches_plane.Z());
        if (centre.Distance(from_plane) > 1e-3) {
          ++wrong;
          std::printf("the seam at %g, %g degrees along: a start at (%.4f %.4f %.4f), %.3g off the ball\n", degrees,
                      along * 180.0 / kPi, touches_ball.X(), touches_ball.Y(), touches_ball.Z(),
                      centre.Distance(from_plane));
        }
      }
    }
    std::printf("the seam at %g: a start at %d of %d places near the ends, %d wrong ones\n", degrees, found_early,
                early, wrong);
    CHECK(early > 0);
    CHECK(found_early == early);
    CHECK(wrong == 0);
  }
}

void test_the_seam_near_the_contact_at_the_edges_start() { rounded_with_the_seam_at({60.0, 65.0, 69.0, 70.0, 71.0}); }

void test_the_seam_farther_from_it() { rounded_with_the_seam_at({75.0, 80.0, 90.0, 100.0, 110.0}); }

}  // namespace

MITCAD_PORT_TEST("6419", test_a_start_is_a_section_of_the_ball);
MITCAD_PORT_TEST("6419", test_the_seam_near_the_contact_at_the_edges_start);
MITCAD_PORT_TEST("6419", test_the_seam_farther_from_it);
