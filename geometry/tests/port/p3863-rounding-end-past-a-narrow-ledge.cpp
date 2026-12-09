// SPDX-License-Identifier: MIT
// Port patch 3863: a rounding whose end section passes a ledge narrower than
// its reach is closed there by a cap in the ledge's plane (mitcad#3863).
//
// With OCCT alone, a plate as a reported knob's shaft gives it: the plate
// (x from -6 to 6, y from -d up, z from 0 to 10) with a bore of radius R
// about the z axis, and above z = 7.4 a wider opening, the box |x| < R,
// -3 < y < 0. At z = 7.4 that leaves a ledge between the bore's circle and
// the line x = -R (and x = R), from y = -d to 0. The two straight edges
// between the plate's face y = -d and the bore (x = -+sqrt(R^2 - d^2),
// z from 0 to 7.4) are convex, their faces 77 degrees apart for R = 3.59,
// d = 0.81, and a rounding of 0.1 touches y = -d 0.126 from each, past the
// ledge (0.093 wide there), under the plate that goes on above z = 7.4.
// Both edges rounded with 0.1:
// - valid, one solid, and the volume taken away the same as the same
//   rounding takes from the plate cut off at z = 7.4 (no ledge, nothing
//   above: the same region).
// - four faces more: the two roundings and a cap at each end, in the
//   ledge's plane with the plate above it, between the rounding, the face
//   y = -d and the opening's wall.
// - the same with the opening's wall at x = -R leaning over the ledge at
//   45 degrees (as in the reported design).
// Before the patch the corner (three convex edges) was not OnSame: the
// contact on y = -d, past the ledge's edge with that face, was walked on up
// the plate and the end cut with the faces round the corner: a groove up to
// the plate's top along the opening's wall (valid, two faces more, more
// taken away than the rounding); the reported design's body was open.
// - unchanged where the ledge is wider than the reach (R = 3.30, d = 1.10:
//   0.189 wide) and for a rounding of 0.05: two faces more, valid.
// (The OCCT lab's case 3863-d-bore-ledge-narrower-than-the-rounding: the
// same.)

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

enum class Top { CutOff, Wall, LeaningWall };

TopoDS_Shape cut(const TopoDS_Shape& from, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut op(from, tool);
  CHECK(op.IsDone() && !op.HasErrors());
  return op.Shape();
}

// The plate with its bore, and above z = 7.4 the wider opening (or the
// plate cut off there).
TopoDS_Shape plate(double R, double d, Top top) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-6.0, -d, 0.0), 12.0, 6.0 + d, 10.0).Shape();
  // (The bore's seam at +y, away from the ledges.)
  body = cut(body, BRepPrimAPI_MakeCylinder(
                       gp_Ax2(gp_Pnt(0.0, 0.0, -1.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0)), R, 12.0)
                       .Shape());
  switch (top) {
  case Top::CutOff:
    return cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-7.0, -7.0, 7.4), 14.0, 14.0, 5.0).Shape());
  case Top::Wall:
    return cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-R, -3.0, 7.4), 2.0 * R, 3.0, 3.0).Shape());
  case Top::LeaningWall: {
    // The opening's side at x = -R leans over the ledge: x = -R + (z - 7.4).
    BRepBuilderAPI_MakePolygon outline(gp_Pnt(-R, -3.0, 7.4), gp_Pnt(R, -3.0, 7.4), gp_Pnt(R, -3.0, 10.5),
                                       gp_Pnt(-R + 3.1, -3.0, 10.5), true);
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
    return cut(body, BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 3.0, 0.0)).Shape());
  }
  }
  return body;
}

// The two straight edges between the face y = -d and the bore.
std::vector<TopoDS_Edge> spine(const TopoDS_Shape& body, double R, double d) {
  const double x = std::sqrt(R * R - d * d);
  return port::edges_where(body, [x, d](const gp_Pnt& p) {
    return std::abs(std::abs(p.X()) - x) < 1e-4 && std::abs(p.Y() + d) < 1e-4 && std::abs(p.Z() - 3.7) < 1e-4;
  });
}

struct Case {
  const char* name;
  double      R, d, r;
  Top         top;
  int         added; // faces added
};

void check_case(const Case& c) {
  const TopoDS_Shape body = plate(c.R, c.d, c.top);
  const TopoDS_Shape ref  = plate(c.R, c.d, Top::CutOff);
  const std::vector<TopoDS_Edge> edges = spine(body, c.R, c.d);
  const std::vector<TopoDS_Edge> ref_edges = spine(ref, c.R, c.d);
  CHECK(edges.size() == 2 && ref_edges.size() == 2);
  if (edges.size() != 2 || ref_edges.size() != 2) {
    return;
  }
  const TopoDS_Shape made = port::rounded(body, edges, c.r);
  const TopoDS_Shape made_ref = port::rounded(ref, ref_edges, c.r);
  std::printf("%s: %s\n", c.name, port::valid(made) ? "valid" : "not valid");
  CHECK(port::valid(made));
  CHECK(port::valid(made_ref));
  if (!port::valid(made) || !port::valid(made_ref)) {
    return;
  }
  CHECK(port::count_of(made, TopAbs_SOLID) == 1);
  CHECK(port::count_of(made, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + c.added);
  const double taken = port::volume_of(body) - port::volume_of(made);
  const double taken_ref = port::volume_of(ref) - port::volume_of(made_ref);
  std::printf("%s: taken %.7f, without the ledge %.7f\n", c.name, taken, taken_ref);
  CHECK(taken_ref > 0.0);
  CHECK(test::near(taken / taken_ref, 1.0, 1e-5));
}

void test_rounding_end_past_a_narrow_ledge_capped() {
  check_case({"narrow ledge", 3.59, 0.81, 0.1, Top::Wall, 4});
}

void test_rounding_end_past_a_narrow_ledge_under_a_leaning_wall() {
  // One end under the leaning wall, the other under the upright one.
  check_case({"narrow ledge, leaning wall", 3.59, 0.81, 0.1, Top::LeaningWall, 4});
}

void test_rounding_end_on_a_ledge_wider_than_its_reach() {
  check_case({"wider ledge", 3.30, 1.10, 0.1, Top::Wall, 2});
  check_case({"smaller rounding", 3.59, 0.81, 0.05, Top::Wall, 2});
}

} // namespace

MITCAD_PORT_TEST("3863", test_rounding_end_past_a_narrow_ledge_capped);
MITCAD_PORT_TEST("3863", test_rounding_end_past_a_narrow_ledge_under_a_leaning_wall);
MITCAD_PORT_TEST("3863", test_rounding_end_on_a_ledge_wider_than_its_reach);
