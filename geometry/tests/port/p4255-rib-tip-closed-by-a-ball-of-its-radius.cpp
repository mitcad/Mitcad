// SPDX-License-Identifier: MIT
// Port patch 4255 (mitcad#4255): a rounding round a closed chain whose
// contact line folds at a rib's tip tighter than the ball closes the tip
// with a ball of the tip's own radius rolling between the roundings of
// the rib's foot (ChFi3d_TipBall), as the design of the report does.
//
// The case: a ring (bore 11.25, outside 14.25, 20 high, its floor z = 0)
// with a rib on its bore wall, a cylinder of radius 0.5 about (0, 11.25),
// its foot rounded with 0.5 on both sides; the floor's edge round the bore
// (the bore's arcs, the foot roundings' arcs and the tip's arc, one
// tangent loop) rounded with 2. Along each foot rounding the ball makes a
// torus (its centre circle 2.5 about the foot's axis, 2 above the floor);
// the two tori touch the floor and each other at A = (0, 13.0692, 0). The
// tip's arc (0.5) is tighter than the ball: the contact line on the floor
// folds there. The design closes the tip with a ball of radius 0.5
// between the two tori, its centre 1.5 from both centre circles, from A
// up to the tip's circle 2 above the floor, and ends the tori on its
// contact lines. Before, the piece over the tip was a constrained filling
// up to 0.05 from that ball's surface, the tori ended on straight lines
// of their parameters from A, and the volume the rounding takes was
// 63.331 where the design's is 63.351.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <BRepBndLib.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// The foot roundings' axes (+-foot_x, foot_y): 10.75 from the ring's axis
// and 1 from the tip's.
const double foot_y = 241.125 / 22.5;
const double foot_x = std::sqrt(10.75 * 10.75 - foot_y * foot_y);

// The ring with the rib, its foot rounded with 0.5.
TopoDS_Shape ribbed_ring() {
  const TopoDS_Shape outside = BRepPrimAPI_MakeCylinder(14.25, 20.0).Shape();
  const TopoDS_Shape bore = BRepPrimAPI_MakeCylinder(11.25, 20.0).Shape();
  const TopoDS_Shape rib = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 11.25, 0), gp::DZ()), 0.5, 20.0).Shape();
  BRepAlgoAPI_Cut ring(outside, bore);
  CHECK(ring.IsDone());
  BRepAlgoAPI_Fuse fused(ring.Shape(), rib);
  CHECK(fused.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fused.Shape());
  unify.Build();
  const TopoDS_Shape body = unify.Shape();
  // The rib's two concave edges with the bore (vertical lines at x = +-0.49991).
  const std::vector<TopoDS_Edge> feet = port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(std::abs(m.X()) - 0.49991) < 1e-3 && std::abs(m.Y() - 11.23889) < 1e-3
           && std::abs(m.Z() - 10.0) < 1e-6;
  });
  CHECK(feet.size() == 2);
  return port::rounded(body, feet, 0.5);
}

// The floor's edges round the bore: on z = 0, inside the outer circle.
std::vector<TopoDS_Edge> floor_loop(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(m.Z()) < 1e-9 && std::hypot(m.X(), m.Y()) < 12.0;
  });
}

// The centres (0, y, z) of the ball of radius 0.5 rolling between the two
// tori, 1.5 from both centre circles: 2.5 - 1.5 sin(a) from the foot's axis,
// 2 - 1.5 cos(a) high, a from 0 (over the point where the tori touch) to 90
// degrees. Sampled at most 7e-4 mm apart: a distance of 0.5 from the nearest
// of them is at most 1.2e-7 mm off, a small part of the 1e-5 checked.
std::vector<gp_Pnt> tip_ball_centres() {
  std::vector<gp_Pnt> centres;
  const int n = 4000;
  for (int k = 0; k <= n; ++k) {
    const double a = 0.5 * std::acos(-1.0) * k / n;
    const double rho = 2.5 - 1.5 * std::sin(a);
    const double z = 2.0 - 1.5 * std::cos(a);
    const double y = foot_y + std::sqrt(std::max(0.0, rho * rho - foot_x * foot_x));
    centres.emplace_back(0.0, y, z);
  }
  return centres;
}

// How far a point lies from the surface of that ball.
double off_the_tip_ball(const std::vector<gp_Pnt>& centres, const gp_Pnt& p) {
  double best = 1e9;
  for (const gp_Pnt& centre : centres) {
    best = std::min(best, p.Distance(centre));
  }
  return std::abs(best - 0.5);
}

// The largest distance from that ball's surface of a grid of points inside
// the face.
double face_off_the_tip_ball(const TopoDS_Face& face) {
  BRepAdaptor_Surface surface(face);
  BRepTopAdaptor_FClass2d inside(face, 1e-9);
  const std::vector<gp_Pnt> centres = tip_ball_centres();
  double worst = 0.0;
  const int n = 12;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      const double u = surface.FirstUParameter()
                       + (surface.LastUParameter() - surface.FirstUParameter()) * (0.01 + 0.98 * i / n);
      const double v = surface.FirstVParameter()
                       + (surface.LastVParameter() - surface.FirstVParameter()) * (0.01 + 0.98 * j / n);
      if (inside.Perform(gp_Pnt2d(u, v)) != TopAbs_IN) {
        continue;
      }
      worst = std::max(worst, off_the_tip_ball(centres, surface.Value(u, v)));
    }
  }
  return worst;
}

void test_rib_tip_closed_by_a_ball_of_its_radius() {
  const TopoDS_Shape body = ribbed_ring();
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  const std::vector<TopoDS_Edge> loop = floor_loop(body);
  CHECK(loop.size() == 5);
  const TopoDS_Shape rounded = port::rounded(body, loop, 2.0);
  CHECK(port::valid(rounded));
  if (!port::valid(rounded)) {
    return;
  }
  // The volume the rounding takes: 63.350850, the design's 63.351140 within
  // 5e-6 (its own pieces stored to about 1e-4 mm); before, 63.330830.
  const double removed = port::volume_of(body) - port::volume_of(rounded);
  std::printf("  the rounding takes %.6f\n", removed);
  CHECK_NEAR_TOL(removed, 63.350850, 1e-6);
  CHECK_NEAR_TOL(removed, 63.351140, 1e-5);
  // The rounding's edges and vertices get the fillet's 3D approximation
  // tolerance, 1e-4 up to rounding (the largest is 1.0000000000000003e-4),
  // and nothing above it.
  const double tolerance = port::max_tolerance(rounded);
  std::printf("  the largest tolerance %.17g\n", tolerance);
  CHECK(tolerance <= 1e-4 * (1.0 + 1e-12));
  CHECK(port::count_of(rounded, TopAbs_FACE) == 13);
  // Over the tip: the ball's surface, 1.577931 (the design's 1.578173;
  // before, the filling's 1.510459, up to 0.056 off it); each foot piece
  // ending on its contact line, 2.433404 (the design's 2.433250; before
  // 2.570563 on one side).
  int patches = 0, feet_left = 0, feet_right = 0;
  for (TopExp_Explorer f(rounded, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 < -1e-3 || z1 > 2.0 + 1e-3 || y0 < 10.7 || y1 > 13.3 || x0 < -1.5 || x1 > 1.5) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props, 1e-9);
    const double area = props.Mass();
    const double x = props.CentreOfMass().X();
    if (x0 > -0.45 && x1 < 0.45) {
      ++patches;
      CHECK_NEAR_TOL(area, 1.577931, 1e-5);
      CHECK_NEAR_TOL(area, 1.578173, 2e-4);
      const double off = face_off_the_tip_ball(face);
      std::printf("  the tip's piece %.3g from the ball's surface\n", off);
      CHECK(off < 1e-5);
    } else {
      ++(x > 0.0 ? feet_right : feet_left);
      CHECK_NEAR_TOL(area, 2.433404, 1e-5);
      CHECK_NEAR_TOL(area, 2.433250, 1e-4);
    }
  }
  CHECK(patches == 1);
  CHECK(feet_left == 1 && feet_right == 1);
}

} // namespace

MITCAD_PORT_TEST("4255", test_rib_tip_closed_by_a_ball_of_its_radius);
