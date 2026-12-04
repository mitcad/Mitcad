// SPDX-License-Identifier: MIT
// Port patch 3165: a rounding's end cut across the seam of a sphere whose
// seam edge runs a period up in its parameters (mitcad#3165).
//
// A sphere cut flat (25 at z = 15; 2 at z = 1.2), a notch (a cylinder of
// 2.4, 20 deep; of 0.19, 1.6 deep) centred on the flat face's rim with its
// near side at the sphere's seam, and the notch's edge on the flat face
// rounded (2; 0.22, wider than the notch). The rounding's end is cut by the
// sphere, and the cut crosses the sphere's seam. After the cut at z = 15
// the seam's edge runs from -pi/2 + 2 pi to 0.6435 + 2 pi on its circle;
// the cut's point on it was found on the basis circle at 0.6307, a period
// below, so the end nearest to it was taken for the wrong one and the seam
// kept from 0.6307 to 6.9267, more than a period: an invalid solid of a
// negative volume. The point is now taken in the seam's own range.
//
// Each result is one valid solid, and the volume it takes away is the one
// it takes with the notch turned 0.3 rad away from the seam (the sphere is
// the same all round).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

struct Cap {
  double radius;      // the sphere's
  double flat;        // the z of the flat face
  double notch;       // the notch's radius
  double depth;       // the notch's depth below the flat face
  double rounding;    // the rounding's radius
};

// The sphere cut flat at cap.flat with the notch centred on the rim, its
// near side 1e-5 past the angle `turn` from the seam; the volume the
// rounding of the notch's edge on the flat face takes away, or -1 when it
// is not one valid solid.
double taken_by_rounding(const Cap& cap, double turn, const char* what) {
  const double       r      = cap.radius;
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(r).Shape();
  const TopoDS_Shape box    = BRepPrimAPI_MakeBox(gp_Pnt(-2.0 * r, -2.0 * r, -2.0 * r), 4.0 * r, 4.0 * r,
                                                  2.0 * r + cap.flat)
                             .Shape();
  const TopoDS_Shape flat   = BRepAlgoAPI_Common(sphere, box).Shape();
  const double       rim    = std::sqrt(r * r - cap.flat * cap.flat);
  const double       angle  = turn + (cap.notch + 1e-5) / rim;
  const gp_Pnt       foot(rim * std::cos(angle), rim * std::sin(angle), cap.flat - cap.depth);
  const TopoDS_Shape notch  = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), cap.notch, cap.depth).Shape();
  const TopoDS_Shape body   = BRepAlgoAPI_Cut(flat, notch).Shape();
  CHECK(port::valid(body));
  // The notch's edges on the flat face (one, or two where the notch's own
  // seam splits it): their middles lie on its circle.
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    return std::abs(m.Z() - cap.flat) < 1e-6 && std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - cap.notch) < 1e-6;
  });
  CHECK(!edges.empty());
  if (edges.empty()) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(body, edges, cap.rounding);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: took %.8f\n", what, taken);
  return taken;
}

void check_beside_seam(const Cap& cap, const char* what) {
  const double beside = taken_by_rounding(cap, 0.0, what);
  const double away   = taken_by_rounding(cap, 0.3, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (The two approximated roundings differ by 1.4e-4 of the volume.)
  CHECK(std::abs(beside - away) <= 5e-4 * away);
}

void test_notch_rounding_beside_the_seam() {
  check_beside_seam({25.0, 15.0, 2.4, 20.0, 2.0}, "sphere of 25, notch of 2.4 rounded 2");
}

void test_rounding_wider_than_the_notch_beside_the_seam() {
  check_beside_seam({2.0, 1.2, 0.19, 1.6, 0.22}, "sphere of 2, notch of 0.19 rounded 0.22");
}

} // namespace

MITCAD_PORT_TEST("3165", test_notch_rounding_beside_the_seam);
MITCAD_PORT_TEST("3165", test_rounding_wider_than_the_notch_beside_the_seam);
