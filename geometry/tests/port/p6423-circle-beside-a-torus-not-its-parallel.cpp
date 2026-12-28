// SPDX-License-Identifier: MIT
// Port patch 6423: the p-curve on a torus of a circle that is parallel to the
// torus's plane but turns about another axis. ProjLib_Torus takes every
// circle parallel to that plane for one of the torus's parallels and gives it
// a straight p-curve along U. On a rounded wedge whose strips and bottom
// roundings are removed (mitcad#6423) that line lay 0.017 mm off the edge.
//
// With the patch the line is kept only where it follows the circle; else the
// circle is projected point by point: on one sheet of a torus that crosses
// its axis (the nearer one changed along the arc, and the p-curve jumped half
// a turn, up to 14 mm off), and with the derivatives at the circle's own
// points (those at the torus's gave p-curves of 7002 poles). A circle about
// the torus's own axis keeps its line, and the line's V is the circle's
// direction from the tube's centre: taken from the height alone, it lay 0.001
// mm off at the top of the tube, where a rounding meets the plane beside it.
// An arc whose axis lies up to 1e-4 mm beside the torus's keeps a line too,
// put in the middle of the arc's own U and V: with the circle's radius for
// the arc's distance from the torus's axis, it lay 2.4e-5 mm off the end of a
// rounding's contact, and the rounding stayed a B-spline
// (geometry.fillet_walked_surfaces).
//
// The wedge's removal itself: the tubes grown all the way round had their far
// sides among the pieces that fill the gap, and the solid was rebuilt with
// the right faces only thanks to that wrong line. Grown to half a turn from
// the plane they are tangent to, and with the seam away from the gap at both
// of the wedge's corners, they leave the pieces that belong there. The seams
// of two faces on one surface stay in one place, though: with one of them
// turned, a dent's sphere was filled in from the wrong side.

#include <algorithm>
#include <cmath>

#include <BOPTools_AlgoTools2D.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

struct Torus {
  double major, minor;
};

const gp_Pnt kCentre(3.0, 4.0, 5.0);

TopoDS_Face torus_face(const Torus& torus) {
  const occ::handle<Geom_ToroidalSurface> surface =
      new Geom_ToroidalSurface(gp_Ax3(kCentre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), torus.major, torus.minor);
  BRepBuilderAPI_MakeFace maker(surface, 0.0, 2.0 * kPi, 0.0, 2.0 * kPi, 1e-7);
  return maker.IsDone() ? maker.Face() : TopoDS_Face();
}

// The distance of a point from the torus: from the tube's circle on the
// point's own side of the axis or, `opposite`, on the other side.
double from_torus(const Torus& torus, const gp_Pnt& point, bool opposite) {
  const double rho = std::hypot(point.X() - kCentre.X(), point.Y() - kCentre.Y());
  const double out = (opposite ? -rho : rho) - torus.major;
  return std::abs(std::hypot(out, point.Z() - kCentre.Z()) - torus.minor);
}

// The p-curve as the boolean makes it for an edge of tolerance 1e-7; null
// where it fails.
occ::handle<Geom2d_Curve> pcurve_on(const TopoDS_Face& face, const occ::handle<Geom_Curve>& curve, double first,
                                    double last) {
  occ::handle<Geom2d_Curve> pcurve;
  double tolerance = 1e-7;
  try {
    OCC_CATCH_SIGNALS
    BOPTools_AlgoTools2D::MakePCurveOnFace(face, curve, first, last, pcurve, tolerance);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the p-curve: %s\n", failure.what());
    pcurve.Nullify();
  }
  return pcurve;
}

// How much farther the p-curve lies from the curve, on the face, than the
// torus itself does, the worst of 41 points with the ends among them. Of a
// torus that crosses its axis, than the sheet the p-curve is on (its two
// sheets lie up to twice the major radius apart).
double excess(const Torus& torus, const TopoDS_Face& face, const occ::handle<Geom_Curve>& curve,
              const occ::handle<Geom2d_Curve>& pcurve, double first, double last) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double worst = 0.0;
  double worst_opposite = 0.0;
  for (int i = 0; i <= 40; ++i) {
    const double t = first + (last - first) * i / 40.0;
    const gp_Pnt2d uv = pcurve->Value(t);
    const gp_Pnt point = curve->Value(t);
    const double off = surface->Value(uv.X(), uv.Y()).Distance(point);
    worst = std::max(worst, off - from_torus(torus, point, false));
    worst_opposite = std::max(worst_opposite, off - from_torus(torus, point, true));
  }
  return torus.major < torus.minor ? std::min(worst, worst_opposite) : worst;
}

// A circle parallel to the torus's plane as large and as high as its parallel
// at `v`, its axis `beside` away from the torus's and `raised` above it.
occ::handle<Geom_Circle> flat_circle(const Torus& torus, double v, double beside, double raised) {
  const gp_Pnt centre(kCentre.X() + beside * std::cos(0.7), kCentre.Y() + beside * std::sin(0.7),
                      kCentre.Z() + torus.minor * std::sin(v) + raised);
  return new Geom_Circle(gp_Ax2(centre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), torus.major + torus.minor * std::cos(v));
}

const Torus kTori[] = {{0.01, 9.99}, {10.0, 3.0}, {100.0, 5.0}};

// The number of poles of a B-spline p-curve, trimmed or not; 0 for another.
int poles_of(const occ::handle<Geom2d_Curve>& pcurve) {
  const Geom2dAdaptor_Curve adaptor(pcurve);
  return adaptor.GetType() == GeomAbs_BSplineCurve ? adaptor.NbPoles() : 0;
}

// About another axis: the p-curve lies no more than 1e-4 mm farther from the
// circle than the torus does, point by point, with 6 or 7 poles (135 to 7002
// with the derivatives at the torus's points).
void test_circle_about_another_axis() {
  for (const Torus& torus : kTori) {
    const TopoDS_Face face = torus_face(torus);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    for (const double beside : {0.002, 0.017, 0.2}) {
      for (const double v : {0.0, 0.6, 1.2}) {
        const occ::handle<Geom_Circle> circle = flat_circle(torus, v, beside, 0.0);
        for (const double first : {0.3, 2.0, 3.6}) {
          const double last = first + 1.2;
          const occ::handle<Geom2d_Curve> pcurve = pcurve_on(face, circle, first, last);
          CHECK(!pcurve.IsNull());
          if (pcurve.IsNull()) {
            continue;
          }
          const double over = excess(torus, face, circle, pcurve, first, last);
          std::printf("torus %g %g, axis %g beside, v %g, from %g: %.3e mm over the torus's distance\n", torus.major,
                      torus.minor, beside, v, first, over);
          CHECK(over < 1e-4);
          CHECK(poles_of(pcurve) < 20);
        }
      }
    }
  }
}

// About the torus's own axis: a line along U, on the circle or as far from it
// as the torus, also at the top of the tube and 1e-5 mm above it.
void test_parallels_keep_their_line() {
  for (const Torus& torus : kTori) {
    const TopoDS_Face face = torus_face(torus);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    for (const double v : {0.0, 0.6, 1.2, 0.5 * kPi}) {
      for (const double raised : {0.0, -1e-7, 1e-5}) {
        const occ::handle<Geom_Circle> circle = flat_circle(torus, v, 0.0, raised);
        const occ::handle<Geom2d_Curve> pcurve = pcurve_on(face, circle, 0.2, 1.4);
        CHECK(!pcurve.IsNull());
        if (pcurve.IsNull()) {
          continue;
        }
        const double over = excess(torus, face, circle, pcurve, 0.2, 1.4);
        std::printf("torus %g %g, parallel at %g, %g raised: %.3e mm over the torus's distance\n", torus.major,
                    torus.minor, v, raised, over);
        CHECK(Geom2dAdaptor_Curve(pcurve).GetType() == GeomAbs_Line);
        CHECK(over < 1e-7);
      }
    }
  }
}

// About an axis a little beside the torus's: a line still, as near a quarter
// of a turn as a line along U comes, no more than 0.71 times the distance of
// the axes farther than the torus. (The line of the whole circle, with its
// radius, is up to that whole distance off.)
void test_arc_a_little_beside_keeps_a_line_on_it() {
  const Torus tori[] = {{0.01, 9.99}, {9.0, 1.0}, {10.0, 3.0}, {100.0, 5.0}};
  for (const Torus& torus : tori) {
    const TopoDS_Face face = torus_face(torus);
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      continue;
    }
    for (const double beside : {1e-5, 4e-5, 9e-5}) {
      for (const double v : {0.0, 0.6, 1.4}) {
        const occ::handle<Geom_Circle> circle = flat_circle(torus, v, beside, 0.0);
        for (const double first : {0.3, 0.7, 2.0, 3.6}) {
          const double last = first + 0.5 * kPi;
          const occ::handle<Geom2d_Curve> pcurve = pcurve_on(face, circle, first, last);
          CHECK(!pcurve.IsNull());
          if (pcurve.IsNull()) {
            continue;
          }
          const double over = excess(torus, face, circle, pcurve, first, last);
          std::printf("torus %g %g, axis %g beside, v %g, from %g: %.3e mm over the torus's distance\n", torus.major,
                      torus.minor, beside, v, first, over);
          CHECK(Geom2dAdaptor_Curve(pcurve).GetType() == GeomAbs_Line);
          CHECK(over < 0.75 * beside);
        }
      }
    }
  }
}

// A 10 x 20 x 1 plate with a notch of 2 x 2 in one side and a dent, a sphere
// of radius 1 about a point 0.5 above the plate, on the notch's inner corner;
// the notch's three walls removed. The sphere's seam at five angles round the
// dent: on a kept part of it, which it cuts in two faces, or in the notch.
// The dent is whole again: 200 - 5 pi / 24, the upper part of the sphere not
// added (4 pi / 3 more).
void test_dent_on_the_corner_of_a_notch() {
  for (const double angle : {0.0, 45.0, 135.0, 180.0, 250.0}) {
    const TopoDS_Shape plate = BRepPrimAPI_MakeBox(10.0, 20.0, 1.0).Shape();
    const gp_Ax2 frame(gp_Pnt(2.0, 10.0, 1.5), gp::DZ(),
                       gp_Dir(std::cos(angle * kPi / 180.0), std::sin(angle * kPi / 180.0), 0.0));
    const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(frame, 1.0).Shape();
    const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 10.0, 0.0), 2.0, 2.0, 1.0).Shape();
    const TopoDS_Shape body = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, ball).Shape(), notch).Shape();
    NCollection_List<TopoDS_Shape> walls;
    for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
      const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
      if (surface.GetType() != GeomAbs_Plane) {
        continue;
      }
      const gp_Pnt at = surface.Plane().Location();
      const gp_Dir normal = surface.Plane().Axis().Direction();
      const bool across_x = std::abs(normal.X()) > 0.5 && std::abs(at.X() - 2.0) < 1e-6;
      const bool across_y =
          std::abs(normal.Y()) > 0.5 && (std::abs(at.Y() - 10.0) < 1e-6 || std::abs(at.Y() - 12.0) < 1e-6);
      if (across_x || across_y) {
        walls.Append(ex.Current());
      }
    }
    CHECK(walls.Extent() == 3);
    BRepAlgoAPI_Defeaturing defeaturing;
    defeaturing.SetShape(body);
    defeaturing.AddFacesToRemove(walls);
    defeaturing.SetRunParallel(false);
    defeaturing.Build();
    CHECK(defeaturing.IsDone() && !defeaturing.HasErrors() && !defeaturing.HasWarnings());
    if (!defeaturing.IsDone() || defeaturing.HasErrors()) {
      continue;
    }
    const double volume = port::volume_of(defeaturing.Shape());
    std::printf("the dent, its seam at %g degrees: volume %.4f\n", angle, volume);
    CHECK(port::valid(defeaturing.Shape()));
    CHECK(std::abs(volume - (200.0 - 5.0 * kPi / 24.0)) < 1e-3);
  }
}

} // namespace

MITCAD_PORT_TEST("6423", test_circle_about_another_axis);
MITCAD_PORT_TEST("6423", test_parallels_keep_their_line);
MITCAD_PORT_TEST("6423", test_arc_a_little_beside_keeps_a_line_on_it);
MITCAD_PORT_TEST("6423", test_dent_on_the_corner_of_a_notch);
