// SPDX-License-Identifier: MIT
// Port patch 3788: a rim's rounding whose piece past a torus' seam, up to a
// notch's wall a sliver past the seam, was lost in the walk (mitcad#3788,
// after mitcad#3757).
//
// The upper half of a thin torus (500, 0.5) with a notch of 0.06 centred on
// its outer rim, its near side 1e-5 or 2e-5 clear of the torus' seam (the
// notch's near vertex merged with the seam's), rounded 0.05: the outer rim
// alone, with the notch's edge on the flat face, and both rims with the
// notch's edge. And the upper half of a small torus (1.8, 0.6) with a notch
// of 0.07 1e-5 over the seam, both rims and the notch's edge rounded 0.06.
// The rim's walk reaches the seam; the piece past it ends on the notch
// wall's edge 9e-5 further on, 1.8e-7 in the torus' u, under the
// classification's tolerance (2e-7). That piece was walked in two points
// and then lost when walked again with shorter steps (every step's end lay
// on the seam or the wall's edge within that tolerance), or, with a finer
// guide tolerance, its first step was halved until it no longer left the
// face. The stripe then ended at the seam with its contact on the flat face
// inside that face, and the corner met the seam's edge twice. Now the piece
// is kept, and the 3304 joining carries the rounding across the seam.
//
// Each result is one valid solid, and the volume it takes away is the one
// it takes with the notch turned 0.3 rad away from the seam (the bodies are
// the same all round).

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

enum class Rounded { rim, rim_and_notch, both_rims_and_notch };

struct Torus {
  double major;
  double minor;
  double notch_r;
  double rounding;
};

const Torus thin_torus{500.0, 0.5, 0.06, 0.05};
const Torus small_torus{1.8, 0.6, 0.07, 0.06};

// The half torus with the notch's near side `gap` past the angle `turn`
// from the seam (negative: over it); the edges `which` rounded. The volume
// taken away, or -1 when it is not one valid solid.
double taken(const Torus& t, double gap, double turn, Rounded which, const char* what) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(t.major, t.minor).Shape();
  const double       b     = t.major + t.minor + 1.0;
  const TopoDS_Shape below =
    BRepPrimAPI_MakeBox(gp_Pnt(-b, -b, -t.minor - 1.0), 2.0 * b, 2.0 * b, t.minor + 1.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = t.major + t.minor;
  const double       angle = turn + (t.notch_r + gap) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), t.notch_r, 2.0 * t.minor).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    if (std::abs(m.Z()) > 1e-6) {
      return false;
    }
    const double from_axis = std::hypot(m.X(), m.Y());
    const bool   on_notch  = std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - t.notch_r) < 1e-6;
    return std::abs(from_axis - outer) < 1e-6 || (which != Rounded::rim && on_notch)
           || (which == Rounded::both_rims_and_notch && std::abs(from_axis - (t.major - t.minor)) < 1e-6);
  });
  CHECK(!edges.empty());
  const TopoDS_Shape result = rounded_as_mitcad(body, edges, t.rounding);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: took %.8f\n", what, volume);
  return volume;
}

// The volume the same rounding takes with the notch turned 0.3 rad away from
// the seam (its near side 1e-5 or 2e-5 on: the bodies are the same all
// round, the two volumes within 1e-7).
double taken_away_from_the_seam(const Torus& t, Rounded which) {
  return taken(t, 1e-5, 0.3, which, "  the notch turned away from the seam");
}

void check_beside(const Torus& t, double gap, Rounded which, double away, const char* what) {
  const double beside = taken(t, gap, 0.0, which, what);
  CHECK(beside > 0.0 && away > 0.0);
  // (In the OCCT lab, the thin torus 1e-5 or 2e-5 clear: 1.99557, 1.99566
  // and 3.98744 taken, 1.99556, 1.99566 and 3.98743 with the notch 0.4 from
  // the seam; the small torus 1e-5 over: 0.0206999, 0.0206997 away.)
  CHECK(std::abs(beside - away) <= 2e-4 * away);
}

void test_thin_rim_beside_the_seam() {
  const double away = taken_away_from_the_seam(thin_torus, Rounded::rim);
  check_beside(thin_torus, 1e-5, Rounded::rim, away, "thin torus, the outer rim, the notch 1e-5 clear of the seam");
  check_beside(thin_torus, 2e-5, Rounded::rim, away, "thin torus, the outer rim, the notch 2e-5 clear of the seam");
}

void test_thin_rim_and_notch_beside_the_seam() {
  const double away = taken_away_from_the_seam(thin_torus, Rounded::rim_and_notch);
  check_beside(thin_torus, 1e-5, Rounded::rim_and_notch, away, "thin torus, the outer rim and the notch's edge");
}

void test_thin_both_rims_and_notch_beside_the_seam() {
  const double away = taken_away_from_the_seam(thin_torus, Rounded::both_rims_and_notch);
  check_beside(thin_torus, 1e-5, Rounded::both_rims_and_notch, away, "thin torus, both rims and the notch's edge");
  check_beside(thin_torus, 2e-5, Rounded::both_rims_and_notch, away,
               "thin torus, both rims and the notch's edge, 2e-5 clear");
}

void test_small_torus_over_the_seam() {
  const double away = taken_away_from_the_seam(small_torus, Rounded::both_rims_and_notch);
  check_beside(small_torus, -1e-5, Rounded::both_rims_and_notch, away,
               "small torus, both rims and the notch's edge, the notch 1e-5 over the seam");
}

} // namespace

MITCAD_PORT_TEST("3788", test_thin_rim_beside_the_seam);
MITCAD_PORT_TEST("3788", test_thin_rim_and_notch_beside_the_seam);
MITCAD_PORT_TEST("3788", test_thin_both_rims_and_notch_beside_the_seam);
MITCAD_PORT_TEST("3788", test_small_torus_over_the_seam);
