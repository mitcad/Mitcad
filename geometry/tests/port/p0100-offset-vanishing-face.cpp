// SPDX-License-Identifier: MIT
// Port patch 0100: BRepOffset_MakeOffset drops a face whose offset vanishes
// within the offset distance (a chamfer strip narrower than what the
// offsets of the faces beside it take from it) and intersects the offsets
// of the faces on both sides of it instead. Before, such a shell failed
// (fewer faces than the body), a closed offset gave no solid, or the
// result was wrong (with the arc join the body itself).
//
// A block 30 x 20 x 10 with its bottom front edge chamfered 0.5 (a strip
// 0.71 wide), shelled inwards from its open top. The strip's offset plane
// passes outside the corner where the offsets of the front and the bottom
// meet from a wall of c / (2 - sqrt 2) = 0.854 on: by 1 the strip vanishes
// (valid, 12 faces, the cavity that of the plain block), by 0.2 it keeps
// its offset, as stock (13 faces, the cavity cut by the strip's offset).
// Both joins. The closed offset inwards, both joins; a concave
// strip in an outside thickening; a front that ends smoothly in a rounding
// opened alone, with patch 6287 a wall.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <NCollection_List.hxx>

#include "port_test.hpp"

namespace {

constexpr double kW = 30.0, kD = 20.0, kH = 10.0, kC = 0.5;
constexpr double kTol = 1e-6;

// The first solid of a shape (null if none).
TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return TopoDS_Shape();
  }
  TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// The block with the edge whose middle is `middle` chamfered kC.
TopoDS_Shape chamfered_block(const gp_Pnt& middle) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(kW, kD, kH).Shape();
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(block, [&middle](const gp_Pnt& p) { return p.Distance(middle) < 1e-6; });
  CHECK(edges.size() == 1u);
  return solid_of(port::chamfered(block, edges, kC));
}

// The face of a shape whose centre of mass lies at z = kH (the top).
TopoDS_Shape top_of(const TopoDS_Shape& shape) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(faces.Current(), props);
    if (std::abs(props.CentreOfMass().Z() - kH) < 1e-6) {
      return faces.Current();
    }
  }
  return TopoDS_Shape();
}

// The body shelled inwards by `wall` from its open top; a null shape when
// the offset fails or throws.
TopoDS_Shape shelled(const TopoDS_Shape& body, double wall, GeomAbs_JoinType join) {
  const TopoDS_Shape top = top_of(body);
  CHECK(!top.IsNull());
  NCollection_List<TopoDS_Shape> open;
  open.Append(top);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -wall, kTol, BRepOffset_Skin, false, false, join, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "shell: %s\n", failure.what());
    return TopoDS_Shape();
  }
  if (!maker.IsDone()) {
    std::fprintf(stderr, "shell: not done (error %d)\n", static_cast<int>(maker.MakeOffset().Error()));
    return TopoDS_Shape();
  }
  return maker.Shape();
}

// The leg of the triangle the strip's offset plane cuts off the corner of
// the walls' offsets (none where it is not positive).
double leg(double wall) {
  return kC + wall * std::sqrt(2.0) - 2.0 * wall;
}

double cut_off(double wall, double length) {
  const double l = leg(wall);
  return l > 0.0 ? 0.5 * l * l * length : 0.0;
}

// The bottom front edge chamfered, the top open: by 1 the strip vanishes
// and the offsets of the front and the bottom meet; by 0.2 it stays.
void test_chamfer_strip_vanishes_within_the_wall() {
  const TopoDS_Shape body = chamfered_block(gp_Pnt(kW / 2, 0, 0));
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  const double outer = kW * kD * kH - 0.5 * kC * kC * kW;
  CHECK_NEAR(port::volume_of(body), outer);
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    for (const double wall : {1.0, 0.2}) {
      const TopoDS_Shape shell = shelled(body, wall, join);
      CHECK(port::valid(shell));
      if (!port::valid(shell)) {
        std::fprintf(stderr, "join %d, wall %g\n", static_cast<int>(join), wall);
        continue;
      }
      const double cavity = (kW - 2 * wall) * (kD - 2 * wall) * (kH - wall) - cut_off(wall, kW - 2 * wall);
      CHECK_NEAR(port::volume_of(shell), outer - cavity);
      CHECK(port::count_of(shell, TopAbs_FACE) == (wall > 0.854 ? 12 : 13));
    }
  }
}

// The closed offset inwards of the block with its bottom front edge
// chamfered: by 1 the plain block's offset (a solid of six faces), by 0.2
// with the strip's offset (seven).
void test_closed_offset_drops_the_vanishing_strip() {
  const TopoDS_Shape body = chamfered_block(gp_Pnt(kW / 2, 0, 0));
  if (body.IsNull()) {
    return;
  }
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    for (const double wall : {1.0, 0.2}) {
      BRepOffsetAPI_MakeOffsetShape maker;
      try {
        OCC_CATCH_SIGNALS
        maker.PerformByJoin(body, -wall, kTol, BRepOffset_Skin, false, false, join, false);
      } catch (const Standard_Failure& failure) {
        std::fprintf(stderr, "join %d, offset %g: %s\n", static_cast<int>(join), wall, failure.what());
      }
      CHECK(maker.IsDone());
      if (!maker.IsDone()) {
        continue;
      }
      const TopoDS_Shape inner = maker.Shape();
      const double expected = (kW - 2 * wall) * (kD - 2 * wall) * (kH - 2 * wall) - cut_off(wall, kW - 2 * wall);
      CHECK_NEAR_TOL(port::volume_of(inner), expected, 1e-7);
      CHECK(port::valid(inner));
      if (join == GeomAbs_Intersection) {
        CHECK(port::count_of(inner, TopAbs_SOLID) == 1);
        CHECK(port::count_of(inner, TopAbs_FACE) == (wall > 0.854 ? 6 : 7));
      }
    }
  }
}

// The face of a shape whose centre of mass is nearest to the point.
TopoDS_Shape face_near(const TopoDS_Shape& shape, const gp_Pnt& point) {
  TopoDS_Shape best;
  double nearest = 1e100;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(faces.Current(), props);
    const double distance = props.CentreOfMass().Distance(point);
    if (distance < nearest) {
      nearest = distance;
      best = faces.Current();
    }
  }
  return best;
}

// A concave strip: an L block whose inner edge is chamfered 0.2, thickened
// outside by 1 with its bottom open. The strip vanishes in the outside
// offset, whose walls meet in a sharp corner (before the patch: an error).
void test_concave_strip_vanishes_in_the_thickening() {
  const double w = 60.0, d = 40.0, h = 20.0, c = 0.2, t = 1.0;
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(w, d, h).Shape();
  const TopoDS_Shape step = BRepPrimAPI_MakeBox(gp_Pnt(30, -1, 10), gp_Pnt(w + 1, d + 1, h + 1)).Shape();
  BRepAlgoAPI_Cut cut(box, step);
  CHECK(cut.IsDone() && !cut.HasErrors());
  const gp_Pnt middle(30, d / 2, 10);
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(cut.Shape(), [&middle](const gp_Pnt& p) { return p.Distance(middle) < 1e-6; });
  CHECK(edges.size() == 1u);
  const TopoDS_Shape body = port::chamfered(cut.Shape(), edges, c);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  const double inside = w * d * h - 30 * d * 10 + c * c / 2 * d;
  CHECK_NEAR(port::volume_of(body), inside);
  NCollection_List<TopoDS_Shape> open;
  open.Append(face_near(body, gp_Pnt(w / 2, d / 2, 0)));
  BRepOffsetAPI_MakeThickSolid grown;
  try {
    OCC_CATCH_SIGNALS
    grown.MakeThickSolidByJoin(body, open, t, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the L block thickened: %s\n", failure.what());
  }
  CHECK(grown.IsDone());
  if (grown.IsDone()) {
    const double outside = (w + 2 * t) * (d + 2 * t) * (h + t) - 30 * (d + 2 * t) * 10;
    CHECK_NEAR(port::volume_of(grown.Shape()), outside - inside);
    CHECK(port::valid(grown.Shape()));
  }
}

// A block with a vertical edge rounded 5, opened at its front only, which
// ends smoothly in the kept rounding: the wall ends on a strip square to the
// front along that edge (patch 6287; before it an error, and before this
// patch done, with the block as it was).
void test_smooth_front_alone_removed() {
  const double w = 60.0, d = 40.0, h = 20.0;
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(w, d, h).Shape();
  const gp_Pnt middle(60, 0, 10);
  const std::vector<TopoDS_Edge> edges =
      port::edges_where(block, [&middle](const gp_Pnt& p) { return p.Distance(middle) < 1e-6; });
  CHECK(edges.size() == 1u);
  const TopoDS_Shape body = port::rounded(block, edges, 5.0);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  NCollection_List<TopoDS_Shape> front;
  front.Append(face_near(body, gp_Pnt(27.5, 0, 10)));
  BRepOffsetAPI_MakeThickSolid hollowed;
  try {
    OCC_CATCH_SIGNALS
    hollowed.MakeThickSolidByJoin(body, front, -1.0, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the rounded block opened at its front: %s\n", failure.what());
  }
  CHECK(hollowed.IsDone());
  if (hollowed.IsDone()) {
    // The cavity: the block inside its walls, the rounding's offset 4 mm in
    // radius, and the opening's 1 mm up to the front.
    const double pi = std::acos(-1.0);
    const double rounded_block = w * d * h - h * (25.0 - pi * 25.0 / 4.0);
    const double cavity = (h - 2.0) * ((w - 2.0) * (d - 2.0) - (16.0 - pi * 16.0 / 4.0) + (w - 6.0));
    CHECK_NEAR(port::volume_of(hollowed.Shape()), rounded_block - cavity);
    CHECK(port::valid(hollowed.Shape()));
  }
}

} // namespace

MITCAD_PORT_TEST("0100", test_chamfer_strip_vanishes_within_the_wall);
MITCAD_PORT_TEST("0100", test_closed_offset_drops_the_vanishing_strip);
MITCAD_PORT_TEST("0100", test_concave_strip_vanishes_in_the_thickening);
MITCAD_PORT_TEST("0100", test_smooth_front_alone_removed);
