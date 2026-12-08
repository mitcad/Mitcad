// SPDX-License-Identifier: MIT
// Port patch 3757: the walk of a rim's rounding that stepped over a notch and
// a seam in one step (mitcad#3757, after mitcad#3484).
//
// The upper half of a thin torus (500, 0.5) with a notch of 0.06, 1 high,
// centred on its outer rim, its near side 0.4 from the torus' seam; the
// outer rim rounded 0.05, alone, with the notch's edge on the flat face,
// and with the inner rim too. The rim is two edges (split at the seam's
// vertex), 3144 long, and its walk takes steps of several millimetres: a
// step from beside the notch's far side went over the notch and on past the
// seam, its end outside the torus' face, and the reframing onto the face's
// arcs took the notch wall's crossing at its near side. The rounding then
// ran on through the notch: the rim alone failed at both of the notch's
// vertices, with the notch's edge the solid was not valid. Now such a step
// is too large and halved, as a step over a cut-out with both its ends
// inside the face already was (mitcad#2970).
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

// The thin half torus with the notch's near side 0.4 past the angle `turn`
// from the seam; the edges `which` rounded 0.05. The volume taken away, or
// -1 when it is not one valid solid.
double taken_on_thin_torus(double turn, Rounded which, const char* what) {
  const double       major = 500.0, minor = 0.5, notch_r = 0.06, gap = 0.4, rounding = 0.05;
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const double       b     = major + minor + 1.0;
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-b, -b, -minor - 1.0), 2.0 * b, 2.0 * b, minor + 1.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = major + minor;
  const double       angle = turn + (notch_r + gap) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), notch_r, 1.0).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    if (std::abs(m.Z()) > 1e-6) {
      return false;
    }
    const double from_axis = std::hypot(m.X(), m.Y());
    const bool   on_notch  = std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - notch_r) < 1e-6;
    return std::abs(from_axis - outer) < 1e-6 || (which != Rounded::rim && on_notch)
           || (which == Rounded::both_rims_and_notch && std::abs(from_axis - (major - minor)) < 1e-6);
  });
  CHECK(!edges.empty());
  const TopoDS_Shape result = rounded_as_mitcad(body, edges, rounding);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
    return -1.0;
  }
  const double volume = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: took %.8f\n", what, volume);
  return volume;
}

void check_beside_and_away(Rounded which, const char* what) {
  const double beside = taken_on_thin_torus(0.0, which, what);
  const double away   = taken_on_thin_torus(0.3, which, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (In the OCCT lab 1.99556, 1.99566 and 3.98743 taken 0.4 from the seam,
  // 1.9956, 1.99569 and 3.98747 turned away: within 2e-5.)
  CHECK(std::abs(beside - away) <= 2e-4 * away);
}

void test_rim_beside_the_notch() {
  check_beside_and_away(Rounded::rim, "the outer rim, the notch 0.4 from the seam");
}

void test_rim_and_notch() {
  check_beside_and_away(Rounded::rim_and_notch, "the outer rim and the notch's edge");
}

void test_both_rims_and_notch() {
  check_beside_and_away(Rounded::both_rims_and_notch, "both rims and the notch's edge");
}

} // namespace

MITCAD_PORT_TEST("3757", test_rim_beside_the_notch);
MITCAD_PORT_TEST("3757", test_rim_and_notch);
MITCAD_PORT_TEST("3757", test_both_rims_and_notch);
