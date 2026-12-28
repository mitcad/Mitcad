// SPDX-License-Identifier: MIT
// Port patch 5380: the search for three blends that meet (port patch 4821)
// looks only at stripes whose end pieces' contacts lie near one another; the
// contacts' boxes are taken once, and lines and circles have theirs too
// (mitcad#5380, a reported design whose spur gear has every edge of both
// side faces rounded).
//
// The gear: module 1.5, 34 teeth, pressure angle 20 degrees, backlash 0.2,
// 10 wide, a bore of 10.5, its outline as MitCad's gear makes it
// (core/model-leaves/src/features/gear_profile.rs): per tooth the root rounding
// the generating rack's tip cuts, the involute flank (cubic B-splines
// through the curves within 1e-7, C1 Hermite pieces), the tip arc, the
// other flank and rounding, and the root arc. Every edge of its bottom side
// face (205: 34 tips, 170 edges of 34 chains from tip to tip, the bore) is
// rounded with 0.75 as MitCad rounds (contours stopped at turns, carried
// across notches, the lab's mitcadblend): 69 stripes, every one ending on
// that face.
//
// Without the patch the search asked the crossings of some 13 000 pairs of
// the stripes' contacts, each the extrema of two contact lines (the tips'
// and roots' contacts are circles, which had no box), and the build took
// over 250 s in the OCCT lab (the stripes 8 s). With it 10.4 s. Checks: the
// build is done within 60 s (times MITCAD_TEST_TIME_SCALE), valid, with a
// face for each rounded edge (412 faces), the side faces and the volume the
// OCCT lab gives (19244.8489) within 1e-4 of it: the walk's result moves by
// some 1e-5 of it with the body's construction, the edges' order and the
// build of OCCT (19244.8448 to 19244.8489 in the lab, 19245.0609 in a check
// with the bore's wire added to the face).

#include <chrono>
#include <cmath>
#include <vector>

#include <NCollection_Map.hxx>

#include "port_test.hpp"
#include "spur_gear.hpp"

namespace {

constexpr double kRadius = 0.75;

// The edges rounded with kRadius as MitCad rounds them (dressup.cpp,
// round_edges; the lab's mitcadblend): contours stopped where their edges
// turn, the given edges passed through, an edge added only when no contour
// holds it yet, the contours carried across notches (on this gear the same
// 69 contours a plain Add makes: the flanks meet the tip arcs at an angle).
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, int& contours) {
  BRepFilletAPI_MakeFillet maker(body);
  maker.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(kRadius, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  contours = maker.NbContours();
  return port::built(maker, "fillet");
}

void test_gear_side_face_rounding() {
  const TopoDS_Shape body = port::spur_gear::gear();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 207);
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1.0e-6; });
  CHECK(edges.size() == 205);
  int                contours = 0;
  const auto         start   = std::chrono::steady_clock::now();
  const TopoDS_Shape result  = rounded_as_mitcad(body, edges, contours);
  const double       seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("the gear's side face rounded in %.2f s, %d contours\n", seconds, contours);
  // 34 tips, 34 chains from tip to tip (root rounding, flank, root arc,
  // flank, root rounding), the bore.
  CHECK(contours == 69);
  CHECK(!result.IsNull());
  CHECK(mitcad::test_time::within(seconds, 60.0, "the rounding of the gear's side face"));
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 412);
  CHECK_NEAR_TOL(port::volume_of(result), 19244.8489, 1.0e-4);
}

} // namespace

MITCAD_PORT_TEST("5380", test_gear_side_face_rounding);
