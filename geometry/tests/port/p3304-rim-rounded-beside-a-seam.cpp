// SPDX-License-Identifier: MIT
// Port patch 3304: a rim rounded beside the seam of the curved face it
// meets, a notch in the rim there (mitcad#3304, after mitcad#3165).
//
// (1) A sphere cut flat (25 at z = 15; 2 at z = 1.2), a notch (a cylinder of
// 2.4; of 0.19) centred on the flat face's rim with its near side 1e-5 from
// the sphere's seam, and the rim rounded (2; 0.22), alone and with the
// notch's edge on the flat face. The rim's walk was split where its contact
// on the sphere crosses the seam, past the rim's end, and the notch wall's
// cut (and the corner with the notch's rounding, 2 mm back) reached back
// across that split: the end's face had a self-intersecting wire, the
// corner a face 100 mm across. Now the two pieces are walked again as one
// blend across the seam, its contact on the sphere split at the seam, and
// the corner's cut on the sphere is split there too.
// (2) The upper half of a torus (30, 8) with a notch of 0.95 on its outer
// rim beside the seam, rounded 0.8: the rim keeps both p-curves of the
// torus' other seam line, and was taken for the face's seam, so the end cut
// across the real seam left it whole and the face open.
//
// Each result is one valid solid, and the volume it takes away is the one
// it takes with the notch turned 0.3 rad away from the seam (the bodies are
// the same all round); the notch's edge alone on the torus takes its own
// volume (with the notch turned away it is an invalid solid of its own
// fault).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <NCollection_Map.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The edges rounded with radius r as MitCad's Fillet builds them: the
// contours stop where their edges turn and are carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The volume the rounding takes away, or -1 when it is not one valid solid.
double taken(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r, const char* what) {
  CHECK(!edges.empty());
  if (edges.empty()) {
    return -1.0;
  }
  const TopoDS_Shape result = rounded_as_mitcad(body, edges, r);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: took %.8f\n", what, volume);
  return volume;
}

struct Cap {
  double radius;    // the sphere's
  double flat;      // the z of the flat face
  double notch;     // the notch's radius
  double depth;     // the notch's depth below the flat face
  double rounding;  // the rounding's radius
};

// The sphere cut flat with the notch centred on the rim, its near side 1e-5
// past the angle `turn` from the seam; the rim (with the notch's edge when
// `with_notch`) rounded.
double taken_on_cap(const Cap& cap, double turn, bool with_notch, const char* what) {
  const double       r      = cap.radius;
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(r).Shape();
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(-2.0 * r, -2.0 * r, -2.0 * r), 4.0 * r, 4.0 * r, 2.0 * r + cap.flat).Shape();
  const TopoDS_Shape flat  = BRepAlgoAPI_Common(sphere, box).Shape();
  const double       rim   = std::sqrt(r * r - cap.flat * cap.flat);
  const double       angle = turn + (cap.notch + 1e-5) / rim;
  const gp_Pnt       foot(rim * std::cos(angle), rim * std::sin(angle), cap.flat - cap.depth);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), cap.notch, cap.depth).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(flat, notch).Shape();
  CHECK(port::valid(body));
  // The rim's edges and the notch's on the flat face (their middles lie on
  // their circles).
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    if (std::abs(m.Z() - cap.flat) > 1e-6) {
      return false;
    }
    const bool on_notch = std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - cap.notch) < 1e-6;
    const bool on_rim   = std::abs(std::hypot(m.X(), m.Y()) - rim) < 1e-6;
    return on_rim || (with_notch && on_notch);
  });
  return taken(body, edges, cap.rounding, what);
}

void check_cap(const Cap& cap, bool with_notch, const char* what) {
  const double beside = taken_on_cap(cap, 0.0, with_notch, what);
  const double away   = taken_on_cap(cap, 0.3, with_notch, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (The approximated roundings differ by 2e-5 of the volume.)
  CHECK(std::abs(beside - away) <= 5e-4 * away);
}

// The upper half of a torus (30, 8) with a notch of 0.95, 4 high, centred on
// its outer rim, its near side 1e-5 past the angle `turn` from the seam; the
// notch's edge on the flat face rounded 0.8 (with both rims when `rims`).
double taken_on_torus(double turn, bool rims, const char* what) {
  const double       major = 30.0, minor = 8.0, notch_r = 0.95, rounding = 0.8;
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const double       b     = major + minor + 1.0;
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-b, -b, -minor - 1.0), 2.0 * b, 2.0 * b, minor + 1.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = major + minor;
  const double       angle = turn + (notch_r + 1e-5) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), notch_r, 4.0).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    if (std::abs(m.Z()) > 1e-6) {
      return false;
    }
    const double from_axis = std::hypot(m.X(), m.Y());
    const bool   on_notch  = std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - notch_r) < 1e-6;
    const bool   on_rims   = std::abs(from_axis - outer) < 1e-6 || std::abs(from_axis - (major - minor)) < 1e-6;
    return on_notch || (rims && on_rims);
  });
  return taken(body, edges, rounding, what);
}

void test_sphere_rim_beside_the_seam() {
  check_cap({25.0, 15.0, 2.4, 20.0, 2.0}, false, "sphere of 25, rim rounded 2");
}

void test_sphere_rim_and_notch_beside_the_seam() {
  check_cap({25.0, 15.0, 2.4, 20.0, 2.0}, true, "sphere of 25, rim and notch of 2.4 rounded 2");
}

void test_small_sphere_rim_and_notch_beside_the_seam() {
  check_cap({2.0, 1.2, 0.19, 1.6, 0.22}, true, "sphere of 2, rim and notch of 0.19 rounded 0.22");
}

void test_torus_notch_beside_the_seam() {
  const double beside = taken_on_torus(0.0, false, "torus, notch's edge rounded 0.8");
  // (0.48134 beside the seam, 0.48126 with the notch 1e-5 farther; the
  // same rounding on a torus 50 times as large takes 50^3 times as much.)
  CHECK(beside > 0.0);
  CHECK(std::abs(beside - 0.48134) <= 2e-3 * 0.48134);
}

void test_torus_rims_and_notch_beside_the_seam() {
  const double beside = taken_on_torus(0.0, true, "torus, both rims and the notch's edge rounded 0.8");
  const double away   = taken_on_torus(0.3, true, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (61.3182 and 61.3135: the approximated roundings differ by 8e-5.)
  CHECK(std::abs(beside - away) <= 5e-4 * away);
}

} // namespace

MITCAD_PORT_TEST("3304", test_sphere_rim_beside_the_seam);
MITCAD_PORT_TEST("3304", test_sphere_rim_and_notch_beside_the_seam);
MITCAD_PORT_TEST("3304", test_small_sphere_rim_and_notch_beside_the_seam);
MITCAD_PORT_TEST("3304", test_torus_notch_beside_the_seam);
MITCAD_PORT_TEST("3304", test_torus_rims_and_notch_beside_the_seam);
