// SPDX-License-Identifier: MIT
// Port patch 3782: a half torus's rim chamfered round the torus's seam to a
// notch 1e-5 past it, the rim's last piece a sliver of 7.5e-6 (mitcad#3782,
// the stress corpus' item S3204, after mitcad#3756).
//
// The upper half of a torus (centre circle 3.6, tube 1.2) cut at z = 0, a
// notch of 0.14, 0.3 deep, centred on the flat face's outer rim with its
// near side 1e-5 clear of the torus's seam. The rim is a long edge round to
// the seam's vertex and a sliver of 7.5e-6 from there to the notch; the
// flat face's outer loop (the rim's two edges and the notch's edge) is
// chamfered 0.12 across the flat face and 0.06 down the torus, and the other
// way round. Before, the guide of the rim's chamfer ended in a span the
// sliver's length and its extension ran off the rim (the walk's line was
// approximated within 3.6 only, or the walk took thousands of steps), and
// the stretch past the seam, within the walk's tolerance of the torus
// face's boundary, could not be walked: the chamfer failed.
//
// Each result is one valid solid, and its volume is the one the same body
// gets with the notch 1e-3 clear of the seam (the bodies are the same all
// round; the lab's 6.34023 and 6.3369 for both).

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

// The half torus with the notch's near side `gap` clear of the seam (on the
// seam's other side for `mirror`), its flat face's outer loop chamfered
// `across` across the flat face and `down` down the torus as MitCad's
// Chamfer builds it (tangent chains). Its volume, or -1 when it is not one
// valid solid.
double chamfered_volume(double gap, bool mirror, double across, double down, const char* what) {
  const double       major = 1.8, minor = 0.6, notch_r = 0.07;
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-3.4, -3.4, -1.6), 6.8, 6.8, 1.6).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = major + minor;
  const double       angle = (mirror ? -1.0 : 1.0) * (notch_r + gap) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), notch_r, 0.3).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  // The flat face (the plane z = 0; with the notch clear of the seam the
  // torus face's vertices all lie at z = 0 too) and its outer loop (the
  // edges away from the inner rim).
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

// (The control is the notch 1e-3 past the seam either way: the body with the
// notch before the seam is its mirror image; the notch 1e-3 before the seam
// is port patch 3876's case, geometry.port.3876.)
void check_beside_and_clear(bool mirror, double across, double down, const char* what) {
  const double beside = chamfered_volume(1e-5, mirror, across, down, what);
  const double clear  = chamfered_volume(1e-3, false, across, down, "  the notch 1e-3 clear of the seam");
  CHECK(beside > 0.0 && clear > 0.0);
  CHECK(std::abs(beside - clear) <= 1e-4 * clear);
}

void test_chamfered_wide_across_the_flat_face() {
  check_beside_and_clear(false, 0.12, 0.06, "0.12 across, 0.06 down, the notch 1e-5 past the seam");
}

void test_chamfered_wide_down_the_torus() {
  check_beside_and_clear(false, 0.06, 0.12, "0.06 across, 0.12 down, the notch 1e-5 past the seam");
}

void test_chamfered_with_the_notch_before_the_seam() {
  check_beside_and_clear(true, 0.12, 0.06, "0.12 across, 0.06 down, the notch 1e-5 before the seam");
}

} // namespace

MITCAD_PORT_TEST("3782", test_chamfered_wide_across_the_flat_face);
MITCAD_PORT_TEST("3782", test_chamfered_wide_down_the_torus);
MITCAD_PORT_TEST("3782", test_chamfered_with_the_notch_before_the_seam);
