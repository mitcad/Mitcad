// SPDX-License-Identifier: MIT
// Port patch 3816: a rim's rounding carried across a torus' seam onto its
// end beside a notch whose edge the rounding consumes (mitcad#3816, after
// mitcad#3788 and mitcad#3304).
//
// The upper half of a small torus (1.8, 0.6) with a notch of 0.07 centred on
// its outer rim, both rims and the notch's edge on the flat face rounded
// 0.084. The rim's contact on the flat face (2.316 from the axis) runs inside
// the notch's reach (2.33): the notch's edge lies wholly in the rim's rounded
// band. With the notch away from the seam the rim's two ends are joined over
// the notch and the notch's own rounding is dropped (the volume of the rims
// rounded first and the notch cut afterwards). With the notch 1e-4 (the
// stress corpus' S9202 and S9875), 1e-3, 1e-2 or 0.05 from the seam the
// rim's end was walked across the seam (port patch 3304), and the join's
// check for an end carried across a seam (port patch 3433, meant for an
// analytic piece carried so) refused it: the notch's rounding was built at
// the corners and the result took 0.0437211 instead of 0.0434492. With the
// join, its walk from beyond the seam ran across the seam without the
// crossing the end piece carried (the notch 1e-2 and closer): an invalid
// solid. Now the walk's piece carries the crossing.
//
// Each result is one valid solid, and the volume it takes away is the one
// it takes with the notch turned 0.3 rad away from the seam (the bodies are
// the same all round), within 2e-5 of it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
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

constexpr double major_radius = 1.8;
constexpr double minor_radius = 0.6;
constexpr double notch_radius = 0.07;
constexpr double rounding     = 0.084;

// The half torus with the notch's near side `gap` past the angle `turn`
// from the seam, both rims and the notch's edge on the flat face rounded.
// The volume taken away, or -1 when it is not one valid solid.
double taken(double gap, double turn, const char* what) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major_radius, minor_radius).Shape();
  const double       b     = major_radius + minor_radius + 1.0;
  const TopoDS_Shape below =
    BRepPrimAPI_MakeBox(gp_Pnt(-b, -b, -minor_radius - 1.0), 2.0 * b, 2.0 * b, minor_radius + 1.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = major_radius + minor_radius;
  const double       angle = turn + (notch_radius + gap) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), notch_radius, 2.0 * minor_radius).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    if (std::abs(m.Z()) > 1e-6) {
      return false;
    }
    const double from_axis = std::hypot(m.X(), m.Y());
    const bool   on_notch  = std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - notch_radius) < 1e-6;
    return std::abs(from_axis - outer) < 1e-6 || on_notch
           || std::abs(from_axis - (major_radius - minor_radius)) < 1e-6;
  });
  CHECK(!edges.empty());
  const TopoDS_Shape result = rounded_as_mitcad(body, edges, rounding);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: took %.9f\n", what, volume);
  return volume;
}

void check_beside_and_away(double gap, const char* what) {
  const double beside = taken(gap, 0.0, what);
  const double away   = taken(gap, 0.3, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (In the OCCT lab: 0.0434493 beside the seam, 0.0434495 with the notch
  // turned away, 0.0434492 with the rims rounded first and the notch cut
  // afterwards; 0.0437211, 6e-3 more, beside the seam without the patch.
  // The notch-away results themselves vary by about 1e-5 of it with the
  // notch's place, the walked blend's approximation.)
  CHECK(std::abs(beside - away) <= 2e-5 * away);
}

void test_notch_1em4_clear_of_the_seam() {
  check_beside_and_away(1e-4, "small torus rounded 0.084, the notch 1e-4 clear of the seam (S9202, S9875)");
}

void test_notch_1em3_to_005_clear_of_the_seam() {
  check_beside_and_away(1e-3, "small torus rounded 0.084, the notch 1e-3 clear of the seam");
  check_beside_and_away(1e-2, "small torus rounded 0.084, the notch 1e-2 clear of the seam");
  check_beside_and_away(0.05, "small torus rounded 0.084, the notch 0.05 clear of the seam");
}

} // namespace

MITCAD_PORT_TEST("3816", test_notch_1em4_clear_of_the_seam);
MITCAD_PORT_TEST("3816", test_notch_1em3_to_005_clear_of_the_seam);
