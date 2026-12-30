// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its classifier part: a point of a strip
// hardly wider than its vertices' tolerances is told inside or outside it.
//
// The reported ring piece has strips 1.6e-5 mm wide between vertices with a
// tolerance of 1.2e-5 mm (8.0e-6 and 5.7e-6 in the strip's parameters). The
// ray that tells whether a point is inside goes to a point an eighth of an
// edge from its end, 1e-6 from the strip's corner. It met the vertex there,
// all but along the strip's long side, and the points inside were told
// outside: the union of the piece and its moved copy lost small parts of the
// copy, 0.03 mm3 together.
//
// Here such strips on a plane and on a cylinder, along its axis and round it.
// Beside the case: vertices with the least tolerance and with one wider than
// the strip, the strips of port patch 7327 (1.6e-5 and up), widths on both
// sides of its limit (4e-5) and of the present one (8.1e-5), and a strip far
// wider. No limit may show: every point inside is inside, every one beside
// the strip outside.

#include <cstdio>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_State.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kFrom = 0.8159831; // the strip's ends, in its parameter
constexpr double kTo   = 3.1415927;

struct Strip {
  double width;
  double tolerance; // mm, of its edges and vertices
};

constexpr Strip kStrips[] = {{8.006e-6, 5.746e-6}, {8.006e-6, 1.0e-7}, {8.006e-6, 2.0e-5}, {4.0e-6, 3.0e-6},
                             {1.6e-5, 1.2e-6},     {2.0e-5, 9.0e-6},   {3.9e-5, 9.0e-6},   {4.1e-5, 9.0e-6},
                             {8.0e-5, 9.0e-6},     {8.3e-5, 9.0e-6},   {1.0e-3, 9.0e-6}};

void check_strip(const char* what, const occ::handle<Geom_Surface>& surface, bool along_u, const Strip& strip) {
  BRepBuilderAPI_MakeFace make = along_u
                                     ? BRepBuilderAPI_MakeFace(surface, kFrom, kTo, 0.0, strip.width, 1.0e-7)
                                     : BRepBuilderAPI_MakeFace(surface, 0.0, strip.width, kFrom, kTo, 1.0e-7);
  CHECK(make.IsDone());
  if (!make.IsDone()) {
    return;
  }
  const TopoDS_Face face = make.Face();
  ShapeFix_ShapeTolerance().SetTolerance(face, strip.tolerance);
  int wrong_inside = 0, wrong_outside = 0;
  for (const double part : {0.1, 0.3, 0.5, 0.7, 0.9, -0.5, 1.5}) {
    for (int i = 1; i < 20; ++i) {
      const double   length = kFrom + (kTo - kFrom) * i / 20.0;
      const double   across = part * strip.width;
      const gp_Pnt2d point  = along_u ? gp_Pnt2d(length, across) : gp_Pnt2d(across, length);
      const BRepClass_FaceClassifier classifier(face, point, 1.0e-9);
      const bool                     inside = classifier.State() == TopAbs_IN;
      if (part > 0.0 && part < 1.0) {
        wrong_inside += inside ? 0 : 1;
      } else {
        wrong_outside += inside ? 1 : 0;
      }
    }
  }
  std::printf("%s, %.3e wide, tolerance %.1e: told wrongly %d of 95 inside, %d of 38 outside\n", what,
              strip.width, strip.tolerance, wrong_inside, wrong_outside);
  CHECK(wrong_inside == 0);
  CHECK(wrong_outside == 0);
}

void test_points_in_a_strip_narrower_than_its_vertices() {
  const occ::handle<Geom_Surface> flat  = new Geom_Plane(gp::XOY());
  const occ::handle<Geom_Surface> round = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), 2.0);
  for (const Strip& strip : kStrips) {
    check_strip("on a plane", flat, true, strip);
    check_strip("round a cylinder", round, true, strip);
    check_strip("along a cylinder", round, false, strip);
  }
}

} // namespace

MITCAD_PORT_TEST("7122", test_points_in_a_strip_narrower_than_its_vertices);
