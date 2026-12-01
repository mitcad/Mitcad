// SPDX-License-Identifier: MIT
// Port patch 2698 (mitcad#2698, GitHub mitcad/Mitcad#800): a kept face whose
// offset lies on a removed face is closed by the line where the offset of
// the vanishing face between them meets both.
//
// Bodies with a flange 8 high, shelled inside 2 with Sharp corners (the
// intersection join), their top and bottom open, the flange's top (the face
// in the plane z = 8) at a wall of its own, OCCT's thick solid alone
// (SetOffsetOnFace): 7.99, and exactly 8, the flange's height. At 8 the
// flange's side has no inside (its offset vanishes between the open bottom
// and the flange top's offset, which lies in the bottom's plane); without
// the patch the thick solid came out invalid (the bottom's cap and the
// flange top's offset without their edges to the vanished side).
//   - A vase revolved about z: a boss of radius 15 from z = 80 to 92, a cone
//     from radius 23 at z = 80 to 52.7 at z = 8, a flange of radius 59 from
//     z = 0 to 8. Expected (Pappus, by hand over the r-z section of the
//     wall): 58878.851092 mm3 at 7.99, 58889.873391 at 8.
//   - The vase with five pockets of radius 9.5 about the radius 49.5 cut up
//     from z = 8 into the cone's foot, the faces unified (the pockets'
//     floors and the flange's top one face, as MitCad's booleans give it),
//     as the report's design has it: valid at both, 8 heavier by the 0.01
//     the flange's inside rises less than 0.01 times its area.
//   - A plate 60 x 40 x 8 with a block 30 x 20 x 22 on it, four flat sides
//     vanishing, each closing up to a line of its own: the body less the
//     cavity 26 x 16 x 30 and, at 7.99, the plate's inside 56 x 36 less the
//     block's 26 x 16, 0.01 high: 19904 and 19920 mm3.
// At 8, a point in the flange 0.005 above the bottom is wall, at 7.99 in the
// cavity. Since mitcad#2914 the vase with the flange's outer top corner
// chamfered, and since mitcad#2936 with it rounded (the flange's top a ring
// whose inside turns inside out).

#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// The vase's section in the plane y = 0 (r along x), from the axis round.
const std::vector<std::pair<double, double>> kVase = {{0, 0},  {59, 0},  {59, 8},  {52.7, 8},
                                                      {23, 80}, {15, 80}, {15, 92}, {0, 92}};

// The volume of the region (r, z) revolved about the axis (Pappus: 2 pi
// times the integral of r over the region).
double revolved(const std::vector<std::pair<double, double>>& section) {
  double sum = 0.0;
  for (std::size_t i = 0; i < section.size(); ++i) {
    const auto& [r0, z0] = section[i];
    const auto& [r1, z1] = section[(i + 1) % section.size()];
    sum += (r0 + r1) * (r0 * z1 - r1 * z0);
  }
  return std::abs(kPi / 3.0 * sum);
}

// The cone's inside 2 deep (the line through (52.7, 8) and (23, 80) moved 2
// towards the axis) at height z.
double cone_inside(double z) {
  const double dr = 23 - 52.7;
  const double dz = 80 - 8;
  const double length = std::hypot(dr, dz);
  const double r0 = 52.7 - 2 * dz / length;
  const double z0 = 8 + 2 * dr / length;
  return r0 + (z - z0) * dr / dz;
}

// The chamfered vase's section (mitcad#2914): the flange's outer top corner
// chamfered 1 (from (59, 7) to (58, 8)).
const std::vector<std::pair<double, double>> kChamferedVase = {{0, 0},  {59, 0},  {59, 7},  {58, 8}, {52.7, 8},
                                                               {23, 80}, {15, 80}, {15, 92}, {0, 92}};

// The vase's wall with the flange's top at `own`: the body (of `section`)
// less the cavity (open at both ends) under the boss's inside (r 13 from
// z = 78), the cone's inside, and the flange's inside up to z = 8 - own.
// The chamfer's inside (r + z = 66 - 2 sqrt 2) lies above the cavity's
// flange part: the chamfered vase's cavity is the vase's.
double vase_wall(double own, const std::vector<std::pair<double, double>>& section = kVase) {
  const double h = 8 - own;
  std::vector<std::pair<double, double>> cavity = {{0, 0}, {57, 0}, {57, h}, {cone_inside(h), h}};
  if (h <= 0) {
    cavity = {{0, 0}, {cone_inside(0), 0}};
  }
  cavity.emplace_back(cone_inside(78), 78.0);
  cavity.emplace_back(13.0, 78.0);
  cavity.emplace_back(13.0, 92.0);
  cavity.emplace_back(0.0, 92.0);
  return revolved(section) - revolved(cavity);
}

TopoDS_Shape vase(const std::vector<std::pair<double, double>>& section = kVase) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const auto& [r, z] : section) {
    polygon.Add(gp_Pnt(r, 0, z));
  }
  polygon.Close();
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  BRepPrimAPI_MakeRevol revolve(profile, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2 * kPi);
  return revolve.Shape();
}

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The vase with five pockets of radius 9.5 about the radius 49.5, from
// z = 8 up 32.95 (out through the cone), the faces unified.
TopoDS_Shape notched_vase(const std::vector<std::pair<double, double>>& section = kVase) {
  TopoDS_Shape body = vase(section);
  for (int i = 0; i < 5; ++i) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2 * kPi * i / 5);
    const TopoDS_Shape pocket = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-49.5, 0, 8), gp_Dir(0, 0, 1)), 9.5, 32.95).Shape();
    BRepAlgoAPI_Cut cut(body, BRepBuilderAPI_Transform(pocket, turn, true).Shape());
    body = cut.Shape();
  }
  return unified(body);
}

// The plate 60 x 40 x 8 with the block 30 x 20 x 22 on it, from (15, 10).
TopoDS_Shape plate() {
  BRepAlgoAPI_Fuse fuse(BRepPrimAPI_MakeBox(60, 40, 8).Shape(),
                        BRepPrimAPI_MakeBox(gp_Pnt(15, 10, 8), 30, 20, 22).Shape());
  return unified(fuse.Shape());
}

// The faces of the shape lying in the plane z = h.
std::vector<TopoDS_Face> faces_at(const TopoDS_Shape& shape, double h) {
  std::vector<TopoDS_Face> found;
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(faces.Current(), box, false, false);
    double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
    box.Get(x1, y1, z1, x2, y2, z2);
    if (std::abs(z1 - h) < 1e-6 && std::abs(z2 - h) < 1e-6) {
      found.push_back(TopoDS::Face(faces.Current()));
    }
  }
  return found;
}

// The thick solid inside 2 of the body, its faces at z = 0 and z = top
// open, the faces at z = 8 at `own` inside; null where it fails.
TopoDS_Shape shelled(const TopoDS_Shape& body, double top, double own, const char* what) {
  const std::vector<TopoDS_Face> bottom = faces_at(body, 0);
  const std::vector<TopoDS_Face> cap = faces_at(body, top);
  const std::vector<TopoDS_Face> ledge = faces_at(body, 8);
  CHECK(bottom.size() == 1 && cap.size() == 1 && ledge.size() == 1);
  BRepOffset_MakeOffset maker;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(body, -2, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    for (const TopoDS_Face& face : bottom) {
      maker.AddFace(face);
    }
    for (const TopoDS_Face& face : cap) {
      maker.AddFace(face);
    }
    for (const TopoDS_Face& face : ledge) {
      maker.SetOffsetOnFace(face, -own);
    }
    maker.MakeThickSolid();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s at %g: the thick solid raised '%s'\n", what, own, failure.what());
    CHECK(false);
    return TopoDS_Shape();
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "%s at %g: the thick solid not done: error %d\n", what, own,
                 static_cast<int>(maker.Error()));
    return TopoDS_Shape();
  }
  const TopoDS_Shape result = maker.Shape();
  const bool valid = port::valid(result);
  if (!valid) {
    std::fprintf(stderr, "%s at %g: an invalid shape\n", what, own);
  }
  CHECK(valid);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  return result;
}

void check_volume(const TopoDS_Shape& shape, double expected, const char* what, double own) {
  const double v = port::volume_of(shape);
  if (std::abs(v - expected) > 1e-6 * expected) {
    std::fprintf(stderr, "%s at %g: %.6f mm3, expected %.6f\n", what, own, v, expected);
  }
  CHECK(std::abs(v - expected) <= 1e-6 * expected);
}

TopAbs_State state_of(const TopoDS_Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid, p, 1e-7);
  return classifier.State();
}

void test_vase_flange_top_as_thick_as_the_flange() {
  // A body of its own for each thick solid: the offset alters its input.
  for (const double own : {7.99, 8.0}) {
    const TopoDS_Shape wall = shelled(vase(), 92, own, "vase");
    if (wall.IsNull()) {
      continue;
    }
    check_volume(wall, vase_wall(own), "vase", own);
    // In the flange between the cone's inside and the flange's (r 55),
    // 0.005 above the bottom: wall at 8, cavity at 7.99.
    CHECK(state_of(wall, gp_Pnt(55, 0, 0.005)) == (own == 8.0 ? TopAbs_IN : TopAbs_OUT));
  }
}

void test_notched_vase_flange_top_as_thick_as_the_flange() {
  double volumes[2] = {0.0, 0.0};
  int i = 0;
  for (const double own : {7.99, 8.0}) {
    const TopoDS_Shape wall = shelled(notched_vase(), 92, own, "notched vase");
    if (!wall.IsNull()) {
      volumes[i] = port::volume_of(wall);
      CHECK(state_of(wall, gp_Pnt(55, 0, 0.005)) == (own == 8.0 ? TopAbs_IN : TopAbs_OUT));
    }
    ++i;
  }
  // 0.01 more of the flange at 8, at most the flange's whole inside.
  const double more = volumes[1] - volumes[0];
  if (!(more > 0.0 && more < 0.01 * kPi * 57 * 57)) {
    std::fprintf(stderr, "notched vase: %.6f mm3 at 7.99, %.6f at 8\n", volumes[0], volumes[1]);
  }
  CHECK(more > 0.0 && more < 0.01 * kPi * 57 * 57);
}

void test_plate_four_sides_as_high_as_its_top_is_thick() {
  for (const double own : {7.99, 8.0}) {
    const TopoDS_Shape wall = shelled(plate(), 30, own, "plate");
    if (wall.IsNull()) {
      continue;
    }
    const double cavity = 26.0 * 16.0 * 30.0 + (56.0 * 36.0 - 26.0 * 16.0) * (8.0 - own);
    check_volume(wall, 60.0 * 40.0 * 8.0 + 30.0 * 20.0 * 22.0 - cavity, "plate", own);
    // Beside the block's inside, 0.005 above the bottom.
    CHECK(state_of(wall, gp_Pnt(30, 5, 0.005)) == (own == 8.0 ? TopAbs_IN : TopAbs_OUT));
  }
}

// mitcad#2914: a chain of two vanishing faces between the open bottom and
// the flange's top. The flange's outer top corner chamfered 1: the chamfer's
// offset turns inside out at any wall over 0.7, and at 8 the side's offset
// has no height once it meets the flange top's offset beyond the chamfer
// (FindVanishingFaces judges the side again against the face kept beyond the
// chamfer; ContextIntByInt closes the flange top's offset where the side's
// offset meets the bottom). Before, at 8, the thick solid came out invalid
// (the side's offset kept with no height, the flange top's offset with a
// self-intersecting wire). Expected: the vase's wall less the chamfer's ring
// (the triangle 0.5 about r 176/3, 176 pi / 3 mm3), 58694.544323 at 7.99 and
// 58705.566622 at 8.
void test_chamfered_vase_flange_top_as_thick_as_the_flange() {
  for (const double own : {7.99, 8.0}) {
    const TopoDS_Shape wall = shelled(vase(kChamferedVase), 92, own, "chamfered vase");
    if (wall.IsNull()) {
      continue;
    }
    check_volume(wall, vase_wall(own, kChamferedVase), "chamfered vase", own);
    CHECK(std::abs(vase_wall(own) - vase_wall(own, kChamferedVase) - 176.0 * kPi / 3.0) < 1e-9);
    CHECK(state_of(wall, gp_Pnt(55, 0, 0.005)) == (own == 8.0 ? TopAbs_IN : TopAbs_OUT));
    // At 8 the side's offset is gone: the faces of the wall are those of
    // the body less its bottom and top, their two caps and the insides of
    // the flange's top, the cone, the boss's step and the boss (12); at
    // 7.99 the side's inside 0.01 high too (13).
    CHECK(port::count_of(wall, TopAbs_FACE) == (own == 8.0 ? 12 : 13));
  }
}

// The chamfered vase with the five pockets cut up from the flange's top,
// the faces unified: valid at both, 8 heavier by less than the flange's
// whole inside 0.01 high.
void test_notched_chamfered_vase_flange_top_as_thick_as_the_flange() {
  double volumes[2] = {0.0, 0.0};
  int i = 0;
  for (const double own : {7.99, 8.0}) {
    const TopoDS_Shape wall = shelled(notched_vase(kChamferedVase), 92, own, "notched chamfered vase");
    if (!wall.IsNull()) {
      volumes[i] = port::volume_of(wall);
      CHECK(state_of(wall, gp_Pnt(55, 0, 0.005)) == (own == 8.0 ? TopAbs_IN : TopAbs_OUT));
    }
    ++i;
  }
  const double more = volumes[1] - volumes[0];
  if (!(more > 0.0 && more < 0.01 * kPi * 57 * 57)) {
    std::fprintf(stderr, "notched chamfered vase: %.6f mm3 at 7.99, %.6f at 8\n", volumes[0], volumes[1]);
  }
  CHECK(more > 0.0 && more < 0.01 * kPi * 57 * 57);
}

// mitcad#2936: the vase with the flange's outer top edge (the circle r 59 at
// z = 8) rounded 1 instead, the rounding tangent to the flange's side and
// top; null where the rounding fails.
TopoDS_Shape rounded_vase() {
  const TopoDS_Shape body = vase();
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 8) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - 59) < 1e-6;
  });
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = port::rounded(body, rim, 1.0);
  CHECK(!result.IsNull());
  return result;
}

// The rounded vase's wall with the flange's top at `own`. The offset gives
// faces met smoothly one offset (UpdateFaceOffset): the side and the
// rounding take the top's own wall too. The rounding's inside turns inside
// out (radius 1 - own), and so does the top's, between the side's inside
// (r = 59 - own) and the cone's inside across its inner edge (r 53.83 at
// z = 8 - own): the side's inside meets the cone's instead. The body is the
// vase less the rounding's corner (the unit square less the quarter disc
// about (58, 7): the integral of r over it is 58.5 - 14.5 pi - 1/3); the
// cavity's flange part ends at r = 59 - own, up to the cone's inside.
// Expected 61971.698247 mm3 at 7.99, 61993.696541 at 8.
double rounded_vase_wall(double own) {
  const double r = 59 - own;
  // the height where the cone's inside (linear in z) is at r
  const double z = 78 * (r - cone_inside(0)) / (cone_inside(78) - cone_inside(0));
  const std::vector<std::pair<double, double>> cavity = {{0, 0}, {r, 0}, {r, z}, {cone_inside(78), 78},
                                                         {13, 78}, {13, 92}, {0, 92}};
  const double corner = 2 * kPi * (58.5 - 14.5 * kPi - 1.0 / 3.0);
  return revolved(kVase) - corner - revolved(cavity);
}

// Before 2936 the flange's top (a ring of two wires, not a strip of four
// edges) was not found vanishing: the cone's inside ran down to the top's
// inside turned over, the thick solid came out invalid
// (BRepCheck_BadOrientationOfSubshape) at 7.99 and 8, 3152 mm3 short of
// the wall (its cavity took the wall between the side's inside and the
// cone's).
void test_rounded_vase_flange_top_as_thick_as_the_flange() {
  for (const double own : {7.99, 8.0}) {
    const TopoDS_Shape body = rounded_vase();
    if (body.IsNull()) {
      continue;
    }
    const TopoDS_Shape wall = shelled(body, 92, own, "rounded vase");
    if (wall.IsNull()) {
      continue;
    }
    check_volume(wall, rounded_vase_wall(own), "rounded vase", own);
    // Between the side's inside and the cone's: wall; nearer the axis than
    // the side's inside, under the cone's: cavity.
    CHECK(state_of(wall, gp_Pnt(52.3, 0, 3)) == TopAbs_IN);
    CHECK(state_of(wall, gp_Pnt(50, 0, 3)) == TopAbs_OUT);
    // The body's faces less its bottom and top, their two caps and the
    // insides of the side, the cone, the boss's step and the boss: the
    // insides of the rounding and of the flange's top are gone.
    CHECK(port::count_of(wall, TopAbs_FACE) == 12);
  }
}

} // namespace

MITCAD_PORT_TEST("2698", test_vase_flange_top_as_thick_as_the_flange);
MITCAD_PORT_TEST("2698", test_notched_vase_flange_top_as_thick_as_the_flange);
MITCAD_PORT_TEST("2698", test_plate_four_sides_as_high_as_its_top_is_thick);
MITCAD_PORT_TEST("2698", test_chamfered_vase_flange_top_as_thick_as_the_flange);
MITCAD_PORT_TEST("2698", test_notched_chamfered_vase_flange_top_as_thick_as_the_flange);
MITCAD_PORT_TEST("2698", test_rounded_vase_flange_top_as_thick_as_the_flange);
