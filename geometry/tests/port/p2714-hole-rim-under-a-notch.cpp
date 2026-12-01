// SPDX-License-Identifier: MIT
// Port patch 2714: a closed contact on a face that runs along an arc of the
// face's boundary for part of its length and inside the face for the rest
// (mitcad#2714).
//
// The case, with OCCT's chamfer alone: a plate 20 x 20 x 6 (its top the
// floor, z = 0), a block 4 high on half of it whose wall has a half-round
// notch of radius 3 about the z axis, a hole of radius 1.5 and depth 4 on
// that axis; the hole's top rim chamfered with 1.5. The chamfer's contact on
// the floor is the circle of radius 3: along the notch's foot for half of it
// (the floor there a half ring exactly as wide as the chamfer, which the
// chamfer takes away), inside the floor for the other half. The exact result
// is the body less the cone frustum from radius 3 at z = 0 to radius 1.5 at
// z = -1.5: 3200 - 18 pi - 9 pi - 4.5 pi. The block on three sides of the
// axis puts the rim's seam (at +x) at an end of the notch's arc, in its
// middle, and inside the floor. Before the patch the chamfer failed (the
// part of the contact along the arc went to the walk, "Chaining is
// impossible"); with the hatching alone, the build failed or gave an
// unorientable face. The same with the contours stopped at turns, as
// MitCad's chamfer builds it. A design's base with six such hole rims among
// 31 chamfered edges failed the same way (the import's case
// chamfer-far-edge-touch-at-once, geometry.chamfer_far_edge_touch_case).
//
// The boundary, the same before and after: the chamfer of 1.49, its contact
// inside the floor all round (a ring 0.02 wide left along the notch's foot).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// Where the block stands: beyond y = 0 (the rim's seam at an end of the
// notch's arc), beyond x = 0 (in its middle), before x = 0 (inside the
// floor).
enum class Block { BeyondY, BeyondX, BeforeX };

TopoDS_Shape cut_of(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Cut cut(a, b);
  return cut.IsDone() ? cut.Shape() : TopoDS_Shape();
}

// The plate with the notched block and the hole, its faces of one surface
// merged.
TopoDS_Shape notched_body(Block where) {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-10, -10, -6), 20.0, 20.0, 6.0).Shape();
  TopoDS_Shape block;
  switch (where) {
  case Block::BeyondY:
    block = BRepPrimAPI_MakeBox(gp_Pnt(-10, 0, 0), 20.0, 10.0, 4.0).Shape();
    break;
  case Block::BeyondX:
    block = BRepPrimAPI_MakeBox(gp_Pnt(0, -10, 0), 10.0, 20.0, 4.0).Shape();
    break;
  case Block::BeforeX:
    block = BRepPrimAPI_MakeBox(gp_Pnt(-10, -10, 0), 10.0, 20.0, 4.0).Shape();
    break;
  }
  const TopoDS_Shape notched = cut_of(block, BRepPrimAPI_MakeCylinder(3.0, 4.0).Shape());
  BRepAlgoAPI_Fuse fuse(plate, notched);
  if (notched.IsNull() || !fuse.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -4), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1.5, 4.0).Shape();
  const TopoDS_Shape holed = cut_of(fuse.Shape(), hole);
  if (holed.IsNull()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(holed, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The hole's top rim: the edge whose middle lies at z = 0, 1.5 from the axis.
std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z()) < 1e-7 && std::abs(std::hypot(p.X(), p.Y()) - 1.5) < 1e-7;
  });
}

// The rim chamfered with d with the contours stopped at turns (as MitCad's
// chamfer calls it); a null shape when it fails.
TopoDS_Shape chamfered_stopping(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double d) {
  BRepFilletAPI_MakeChamfer chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> through;
  for (const TopoDS_Edge& edge : edges) {
    through.Add(edge);
  }
  chamfer.StopChainsAtTurns(through);
  for (const TopoDS_Edge& edge : edges) {
    chamfer.Add(d, edge);
  }
  return port::built(chamfer, "chamfer");
}

// The exact result: the body less the frustum from radius 3 at z = 0 to 1.5
// at z = -1.5; the chamfered body must be it (no boolean difference either
// way), valid, with one face more than the body.
void check_exact(const char* what, const TopoDS_Shape& body, const TopoDS_Shape& shape) {
  CHECK(!shape.IsNull());
  if (shape.IsNull()) {
    std::fprintf(stderr, "%s: the chamfer failed\n", what);
    return;
  }
  CHECK(port::valid(shape));
  CHECK_NEAR_TOL(port::volume_of(shape), 3200.0 - 31.5 * kPi, 1e-9);
  CHECK(port::count_of(shape, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
  const TopoDS_Shape frustum =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, -1.5), gp_Dir(0, 0, 1)), 1.5, 3.0, 1.5).Shape();
  const TopoDS_Shape exact = cut_of(body, frustum);
  CHECK(!exact.IsNull());
  if (exact.IsNull()) {
    return;
  }
  const TopoDS_Shape more = cut_of(shape, exact);
  const TopoDS_Shape less = cut_of(exact, shape);
  CHECK(!more.IsNull() && !less.IsNull());
  if (!more.IsNull() && !less.IsNull()) {
    const double off = std::abs(port::volume_of(more)) + std::abs(port::volume_of(less));
    if (off > 1e-6) {
      std::fprintf(stderr, "%s: %.9g mm3 off the exact result\n", what, off);
    }
    CHECK(off <= 1e-6);
  }
}

void check_placing(const char* what, Block where) {
  const TopoDS_Shape body = notched_body(where);
  CHECK(port::valid(body));
  CHECK_NEAR_TOL(port::volume_of(body), 3200.0 - 27.0 * kPi, 1e-9);
  const std::vector<TopoDS_Edge> rim = rim_of(body);
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return;
  }
  check_exact(what, body, port::chamfered(body, rim, 1.5));
  check_exact(what, body, chamfered_stopping(body, rim, 1.5));
}

void test_rim_seam_at_an_end_of_the_arc() { check_placing("seam at an end of the arc", Block::BeyondY); }

void test_rim_seam_in_the_middle_of_the_arc() { check_placing("seam in the middle of the arc", Block::BeyondX); }

void test_rim_seam_inside_the_floor() { check_placing("seam inside the floor", Block::BeforeX); }

// The boundary: a chamfer of 1.49 stays inside the floor all round and
// builds as before, a little less taken away than at 1.5.
void test_narrower_chamfer_unchanged() {
  for (const Block where : {Block::BeyondY, Block::BeyondX, Block::BeforeX}) {
    const TopoDS_Shape body = notched_body(where);
    const std::vector<TopoDS_Edge> rim = rim_of(body);
    CHECK(rim.size() == 1);
    if (rim.size() != 1) {
      continue;
    }
    const TopoDS_Shape shape = port::chamfered(body, rim, 1.49);
    CHECK(port::valid(shape));
    if (!shape.IsNull()) {
      // (A chamfer of distance d on a rim of radius 1.5 between a plane and
      // a cylinder at a right angle takes 2 pi (1.5 + d / 3) d^2 / 2.)
      const double taken = kPi * (1.5 + 1.49 / 3.0) * 1.49 * 1.49;
      CHECK_NEAR_TOL(port::volume_of(shape), 3200.0 - 27.0 * kPi - taken, 1e-9);
      CHECK(port::count_of(shape, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("2714", test_rim_seam_at_an_end_of_the_arc);
MITCAD_PORT_TEST("2714", test_rim_seam_in_the_middle_of_the_arc);
MITCAD_PORT_TEST("2714", test_rim_seam_inside_the_floor);
MITCAD_PORT_TEST("2714", test_narrower_chamfer_unchanged);
