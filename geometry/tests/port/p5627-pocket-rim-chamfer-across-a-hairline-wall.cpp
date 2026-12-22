// SPDX-License-Identifier: MIT
// Port patch 5627: a chamfer chain over a hairline wall face (mitcad#5627).
//
// A block 60 x 60 x 20 with a pocket 10 deep. One of the pocket's walls
// goes on in a face only 0.0002 wide, turned 1e-4 rad from it (a hairline
// sliver, as a cut that all but meets an earlier wall leaves), and the
// next wall turns off 45 degrees beyond it. The pocket's rim chamfered
// with 2.5 as MitCad chamfers (tangent edges, chains stopping where their
// edges turn): the wall's rim and the sliver's are one tangent chain, and
// that chain meets the next one at the corner beyond the sliver. The
// result is valid and has the volume of the same pocket without the
// sliver, chamfered alike, within 0.01 %.
//
// A guard, not a reproduction: this body, which the ticket describes,
// builds without the patch too. In the OCCT lab no synthetic body hit the
// patched code; neither did rims, floor edges, a second chamfer on the
// first one's edges, or an arc tangent to the sliver, with tilts of 1e-4
// to 6.7e-4 rad. The hair gaps between the pieces, the guide about a
// vertex and the corner a turn away appear only on the reported design's
// stored bodies (the lab case 5621-sliver-chamfers, port patch 5627's
// section in opencascade-patch-tests.md). The test keeps a rim chain over
// a hairline wall building as the patch leaves it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSize   = 2.5;    // the chamfer's
constexpr double kSliver = 0.0002; // the hairline wall's width
constexpr double kTilt   = 1.0e-4; // its turn from the wall it continues, rad

// The block with the pocket; with_sliver false leaves the hairline wall out.
TopoDS_Shape pocketed_block(bool with_sliver) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(10.0, 10.0, 20.0));
  outline.Add(gp_Pnt(50.0, 10.0, 20.0));
  outline.Add(gp_Pnt(50.0, 30.0, 20.0));
  if (with_sliver) {
    outline.Add(gp_Pnt(50.0 - kSliver * std::sin(kTilt), 30.0 + kSliver * std::cos(kTilt), 20.0));
  }
  outline.Add(gp_Pnt(30.0, 50.0002, 20.0));
  outline.Add(gp_Pnt(10.0, 50.0, 20.0));
  outline.Close();
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape pocket = BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 0.0, -10.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 60.0, 60.0, 20.0).Shape();
  BRepAlgoAPI_Cut cut(block, pocket);
  if (!cut.IsDone()) {
    return TopoDS_Shape();
  }
  return cut.Shape();
}

// The pocket's rim: the edges on the top inside the pocket's outline.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 20.0) < 1.0e-6 && p.X() > 9.9 && p.X() < 50.1 && p.Y() > 9.9 && p.Y() < 50.1;
  });
}

// The edges chamfered with kSize as MitCad chamfers: tangent edges in one
// chain, the chains stopping where their edges turn unless the next edge is
// chamfered too.
TopoDS_Shape chamfered_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const TopoDS_Edge& edge : edges) {
    selected.Add(edge);
  }
  chamfer.StopChainsAtTurns(selected);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(kSize, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

void test_pocket_rim_chamfered_across_a_hairline_wall() {
  const TopoDS_Shape plain = pocketed_block(false);
  const TopoDS_Shape body  = pocketed_block(true);
  CHECK(port::valid(plain));
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> plain_rim = rim_of(plain);
  const std::vector<TopoDS_Edge> rim       = rim_of(body);
  std::printf("pocket: %zu rim edges, with the hairline wall %zu\n", plain_rim.size(), rim.size());
  CHECK(plain_rim.size() == 5);
  CHECK(rim.size() == 6);
  if (plain_rim.size() != 5 || rim.size() != 6) {
    return;
  }

  const TopoDS_Shape expected = chamfered_as_mitcad(plain, plain_rim);
  CHECK(port::valid(expected));
  const TopoDS_Shape result = chamfered_as_mitcad(body, rim);
  std::printf("the rim chamfered: %s\n", result.IsNull() ? "not built" : port::valid(result) ? "valid" : "NOT VALID");
  CHECK(port::valid(result));
  if (expected.IsNull() || result.IsNull()) {
    return;
  }
  const double want = port::volume_of(expected);
  const double got  = port::volume_of(result);
  std::printf("volume %.4f, without the hairline wall %.4f\n", got, want);
  CHECK(std::abs(got - want) <= 1.0e-4 * want);
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(rim_of(body).size() == 6);
}

} // namespace

MITCAD_PORT_TEST("5627", test_pocket_rim_chamfered_across_a_hairline_wall);
