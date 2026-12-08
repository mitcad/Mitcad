// SPDX-License-Identifier: MIT
// Port patch 3484: the corner of a rim's rounding walked across a torus'
// seam and the rounding of a notch wall's edge on the torus beside it
// (mitcad#3484, after mitcad#3304).
//
// The upper half of a torus (30, 8) with a notch of 0.95, 4 high, centred on
// its outer rim, its near side 1e-5 over the torus' seam or 2e-5 clear of
// it; the outer rim and the notch wall's edge on the torus (from the notch's
// vertex beside the seam up to the seam) rounded 0.8, and with the inner rim
// too. Port patch 3304 walks the rim's end across the seam as one blend, its
// contact on the torus in the period centred on the seam; the wall
// rounding's contact lies in the face's own period, a whole period on. The
// bevel corner of the two at the notch's vertex looked for the crossing of
// those contacts as they were, found none and filled the corner: the torus
// face's wire crossed itself, the solid was not valid. Now the second
// contact is taken into the first's period.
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

// The half torus with the notch's near side `gap` past the angle `turn`
// from the seam (a negative gap: over it); the outer rim (with the inner
// rim when `inner`) and the notch wall's edge on the torus nearest the seam
// rounded 0.8. The volume taken away, or -1 when it is not one valid solid.
double taken_on_torus(double turn, double gap, bool inner, const char* what) {
  const double       major = 30.0, minor = 8.0, notch_r = 0.95, rounding = 0.8;
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(major, minor).Shape();
  const double       b     = major + minor + 1.0;
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-b, -b, -minor - 1.0), 2.0 * b, 2.0 * b, minor + 1.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Cut(torus, below).Shape();
  const double       outer = major + minor;
  const double       angle = turn + (notch_r + gap) / outer;
  const gp_Pnt       foot(outer * std::cos(angle), outer * std::sin(angle), 0.0);
  const TopoDS_Shape notch = BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ()), notch_r, 4.0).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(half, notch).Shape();
  CHECK(port::valid(body));
  std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& m) {
    if (std::abs(m.Z()) > 1e-6) {
      return false;
    }
    const double from_axis = std::hypot(m.X(), m.Y());
    return std::abs(from_axis - outer) < 1e-6 || (inner && std::abs(from_axis - (major - minor)) < 1e-6);
  });
  // The notch wall's edges on the torus (above the flat face, on the
  // notch's cylinder): the one whose middle lies nearest round the axis to
  // the notch's near side (beside the seam: the piece from the notch's
  // vertex up to the seam).
  std::vector<double>            round_from_side;
  const std::vector<TopoDS_Edge> walls = port::edges_where(body, [&](const gp_Pnt& m) {
    const bool on_wall = m.Z() > 1e-6 && std::abs(std::hypot(m.X() - foot.X(), m.Y() - foot.Y()) - notch_r) < 1e-6;
    if (on_wall) {
      round_from_side.push_back(std::abs(std::atan2(m.Y(), m.X()) - turn));
    }
    return on_wall;
  });
  CHECK(!walls.empty() && walls.size() == round_from_side.size());
  if (walls.empty() || walls.size() != round_from_side.size()) {
    return -1.0;
  }
  std::size_t nearest = 0;
  for (std::size_t i = 1; i < walls.size(); ++i) {
    if (round_from_side[i] < round_from_side[nearest]) {
      nearest = i;
    }
  }
  edges.push_back(walls[nearest]);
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

void check_beside_and_away(double gap, bool inner, const char* what) {
  const double beside = taken_on_torus(0.0, gap, inner, what);
  const double away   = taken_on_torus(0.3, gap, inner, "  the notch turned away from the seam");
  CHECK(beside > 0.0 && away > 0.0);
  // (In the OCCT lab 38.5176 and 61.1716 over the seam, 38.5174 and
  // 61.1714 clear of it, 38.5159 and 61.1699 away: within 5e-5.)
  CHECK(std::abs(beside - away) <= 2e-4 * away);
}

void test_rim_and_wall_over_the_seam() {
  check_beside_and_away(-1e-5, false, "notch 1e-5 over the seam, the rim and the wall's edge");
}

void test_rims_and_wall_over_the_seam() {
  check_beside_and_away(-1e-5, true, "notch 1e-5 over the seam, both rims and the wall's edge");
}

void test_rims_and_wall_clear_of_the_seam() {
  check_beside_and_away(2e-5, true, "notch 2e-5 clear of the seam, both rims and the wall's edge");
}

} // namespace

MITCAD_PORT_TEST("3484", test_rim_and_wall_over_the_seam);
MITCAD_PORT_TEST("3484", test_rims_and_wall_over_the_seam);
MITCAD_PORT_TEST("3484", test_rims_and_wall_clear_of_the_seam);
