// SPDX-License-Identifier: MIT
// Port patch 3876: a half torus's rim chamfered with a notch just before the
// torus's seam, the rim's short piece from the notch to the seam's vertex
// first on the rim's chain (mitcad#3876, after mitcad#3782).
//
// The upper half of a torus (centre circle 3.6, tube 1.2) cut at z = 0, a
// notch of 0.14, 0.3 deep, centred on the flat face's outer rim with its
// near side 1e-5 or 1e-3 clear of the torus's seam on the seam's negative
// side. The flat face's outer loop (the rim's two edges and the notch's
// edge) is chamfered 0.12 across the flat face and 0.06 down the torus, or
// 0.06 across and 0.12 down. Before, the rim's chamfer was walked in two
// pieces split at the seam, and the walk joining the short end piece to the
// long one across the seam started outside the torus face it was walked on
// (its range moved a period on): it ran off the wrong way, the pieces stayed
// apart and the corner with the notch's chamfer failed.
//
// Each result is one valid solid, and its volume is the one the same body
// gets with the notch 1e-3 clear of the seam on its positive side (the
// lab's 6.3402 and 6.3369).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The half torus with the notch's near side `gap` clear of the seam, before
// it (`before`) or past it, its flat face's outer loop chamfered `across`
// across the flat face and `down` down the torus as MitCad's Chamfer builds
// it (tangent chains). Its volume, or -1 when it is not one valid solid.
double chamfered_volume(double gap, bool before, double across, double down, const char* what) {
  const double       major = 1.8, minor = 0.6, notch_r = 0.07;
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-3.4, -3.4, -1.6), 6.8, 6.8, 1.6).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = major + minor;
  const double       angle = (before ? -1.0 : 1.0) * (notch_r + gap) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), notch_r, 0.3).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  // The flat face (the plane z = 0) and its outer loop (the edges away
  // from the inner rim).
  TopoDS_Face flat;
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More() && flat.IsNull(); ex.Next()) {
    const TopoDS_Face         face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z()) < 1e-6 &&
        surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9)) {
      flat = face;
    }
  }
  CHECK(!flat.IsNull());
  const std::vector<TopoDS_Edge> loop =
    port::edges_where(flat, [](const gp_Pnt& m) { return std::hypot(m.X(), m.Y()) > 2.0; });
  CHECK(loop.size() == 3);
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : loop) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(across, down, edge, flat);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = port::volume_of(result);
  std::printf("%s: %.8f\n", what, volume);
  return volume;
}

// The notch `gap` before the seam against the notch 1e-3 past it (the
// body's mirror image).
void check_before_and_past(double gap, double across, double down, const char* what) {
  const double before = chamfered_volume(gap, true, across, down, what);
  const double past   = chamfered_volume(1e-3, false, across, down, "  the notch 1e-3 past the seam");
  CHECK(before > 0.0 && past > 0.0);
  CHECK(std::abs(before - past) <= 1e-4 * past);
}

void test_notch_1e5_before_the_seam_wide_down_the_torus() {
  check_before_and_past(1e-5, 0.06, 0.12, "0.06 across, 0.12 down, the notch 1e-5 before the seam");
}

void test_notch_1e3_before_the_seam_wide_across_the_flat_face() {
  check_before_and_past(1e-3, 0.12, 0.06, "0.12 across, 0.06 down, the notch 1e-3 before the seam");
}

void test_notch_1e3_before_the_seam_wide_down_the_torus() {
  check_before_and_past(1e-3, 0.06, 0.12, "0.06 across, 0.12 down, the notch 1e-3 before the seam");
}

} // namespace

MITCAD_PORT_TEST("3876", test_notch_1e5_before_the_seam_wide_down_the_torus);
MITCAD_PORT_TEST("3876", test_notch_1e3_before_the_seam_wide_across_the_flat_face);
MITCAD_PORT_TEST("3876", test_notch_1e3_before_the_seam_wide_down_the_torus);
