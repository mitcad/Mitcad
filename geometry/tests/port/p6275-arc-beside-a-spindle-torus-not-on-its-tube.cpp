// SPDX-License-Identifier: MIT
// Port patch 6275: the p-curve on a torus of an arc that is close to it but is
// not one of its tube's circles. ProjLib_Torus takes every circle that is not
// parallel to the torus's plane for a circle of the tube and measures V from
// the direction in which the circle's centre lies from the torus's. On a
// rounded wedge whose bottom roundings are removed (mitcad#6275) the bottom's
// corner rounding is a spindle torus of radii 0.01 and 9.99, and arcs of
// radius 10 of the top's rounding, centred on the torus's axis 0.01 above its
// centre, lie within 5e-6 to 0.02 mm of it. The direction of their centre is
// the axis itself, so U and V came from a rounding error: the p-curve lay a
// quarter of a turn off along the tube, and the removal gave the edge a
// tolerance of 14.15 mm on a body 20 mm thick.
//
// With the patch the line is kept only where it follows the circle; else the
// circle is projected point by point, and where it ends on the axis of a
// spindle torus, where U is not defined, U is taken where it leaves the axis.
//
// The whole removal (about a minute) is the OCCT lab's case
// 6275-wedge-strips-and-bottom-roundings-tolerance.

#include <algorithm>
#include <cmath>

#include <BOPTools_AlgoTools2D.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The whole torus of the given radii about the vertical axis through `centre`.
TopoDS_Face torus_face(const gp_Pnt& centre, double major, double minor) {
  const occ::handle<Geom_ToroidalSurface> surface =
      new Geom_ToroidalSurface(gp_Ax3(centre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), major, minor);
  BRepBuilderAPI_MakeFace maker(surface, 0.0, 2.0 * kPi, 0.0, 2.0 * kPi, 1e-7);
  return maker.IsDone() ? maker.Face() : TopoDS_Face();
}

// A circle in the vertical plane through its centre in the direction `angle`:
// parameter 0 points that way, a quarter of a turn on points up.
occ::handle<Geom_Circle> upright_circle(const gp_Pnt& centre, double angle, double radius) {
  const gp_Dir out(std::cos(angle), std::sin(angle), 0.0);
  return new Geom_Circle(gp_Ax2(centre, out.Crossed(gp_Dir(0, 0, 1)), out), radius);
}

// The p-curve as the boolean makes it for an edge of the given tolerance, and
// that tolerance after it; null where it fails.
occ::handle<Geom2d_Curve> pcurve_on(const TopoDS_Face& face, const occ::handle<Geom_Curve>& curve, double first,
                                    double last, double& tolerance) {
  occ::handle<Geom2d_Curve> pcurve;
  try {
    OCC_CATCH_SIGNALS
    BOPTools_AlgoTools2D::MakePCurveOnFace(face, curve, first, last, pcurve, tolerance);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the p-curve: %s\n", failure.what());
    pcurve.Nullify();
  }
  return pcurve;
}

// The largest distance of the p-curve, on the face, from the curve at 41
// points, its ends among them.
double deviation(const TopoDS_Face& face, const occ::handle<Geom_Curve>& curve,
                 const occ::handle<Geom2d_Curve>& pcurve, double first, double last) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double worst = 0.0;
  for (int i = 0; i <= 40; ++i) {
    const double t = first + (last - first) * i / 40.0;
    const gp_Pnt2d uv = pcurve->Value(t);
    worst = std::max(worst, surface->Value(uv.X(), uv.Y()).Distance(curve->Value(t)));
  }
  return worst;
}

// The wedge's corners: the torus's centre and the direction of the arcs' foot.
struct Corner {
  gp_Pnt centre;
  double angle;
};
const Corner kCorners[] = {{gp_Pnt(99.868329805051, 46.112001659, 9.99), 2.0 * kPi / 3.0},
                           {gp_Pnt(99.868329805051, -46.112001659, 9.99), -2.0 * kPi / 3.0},
                           {gp_Pnt(20.0, 0.0, 9.99), -2.0 * kPi / 3.0},
                           {gp_Pnt(0.0, 0.0, 0.0), 0.3},
                           {gp_Pnt(0.0, 0.0, 0.0), 1.0}};

// An arc of the top's rounding, `first` to `last`, on the bottom's corner
// torus: its p-curve lies within `reach` of it, and so does the edge's tolerance.
void check_arc(double first, double last, double edge_tolerance, double reach) {
  for (const Corner& corner : kCorners) {
    const TopoDS_Face face = torus_face(corner.centre, 0.01, 9.99);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    const gp_Pnt above(corner.centre.X(), corner.centre.Y(), corner.centre.Z() + 0.01);
    const occ::handle<Geom_Circle> circle = upright_circle(above, corner.angle, 10.0);
    double tolerance = edge_tolerance;
    const occ::handle<Geom2d_Curve> pcurve = pcurve_on(face, circle, first, last, tolerance);
    CHECK(!pcurve.IsNull());
    if (pcurve.IsNull()) {
      continue;
    }
    const double off = deviation(face, circle, pcurve, first, last);
    std::printf("arc %.6f to %.6f: p-curve %.3e mm off, tolerance %.3e\n", first, last, off, tolerance);
    CHECK(off < reach);
    CHECK(tolerance < reach);
  }
}

// The 0.005 mm long piece under the arc's foot: 5e-6 mm off the torus (14.13
// mm off without the patch).
void test_short_arc_at_the_foot() { check_arc(-0.000500125, 0.0, 4.688e-6, 1e-5); }

// The arc from its foot up to the torus's axis, 0.02 mm off the torus there
// (14.15 mm off without the patch, 0.056 without U taken beside the axis).
void test_quarter_arc_up_to_the_axis() { check_arc(0.0, 0.5 * kPi, 1.862e-2, 2.1e-2); }

// Circles of the tube keep their straight p-curve along V: exactly on the
// torus and 1e-5 mm off it, of an ordinary torus and of the spindle one.
void test_tube_circles_keep_their_line() {
  struct Torus {
    double major, minor;
  };
  for (const Torus& torus : {Torus{100.0, 5.0}, Torus{10.0, 9.0}, Torus{0.01, 9.99}}) {
    const TopoDS_Face face = torus_face(gp_Pnt(3, 4, 5), torus.major, torus.minor);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    for (const double off : {0.0, 1e-5}) {
      for (const double angle : {0.5, 2.5}) {
        const gp_Pnt centre(3 + (torus.major + off) * std::cos(angle), 4 + (torus.major + off) * std::sin(angle), 5);
        const occ::handle<Geom_Circle> circle = upright_circle(centre, angle, torus.minor);
        double tolerance = 1e-7;
        const occ::handle<Geom2d_Curve> pcurve = pcurve_on(face, circle, 0.2, 1.4, tolerance);
        CHECK(!pcurve.IsNull());
        if (pcurve.IsNull()) {
          continue;
        }
        CHECK(Geom2dAdaptor_Curve(pcurve).GetType() == GeomAbs_Line);
        CHECK(std::abs(pcurve->Value(0.7).X() - angle) < 1e-6);
        CHECK(deviation(face, circle, pcurve, 0.2, 1.4) < off + 1e-7);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6275", test_short_arc_at_the_foot);
MITCAD_PORT_TEST("6275", test_quarter_arc_up_to_the_axis);
MITCAD_PORT_TEST("6275", test_tube_circles_keep_their_line);
