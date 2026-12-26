// SPDX-License-Identifier: MIT
// Port patch 6343 (mitcad#6343): thick solids with sharp joins whose removed
// face is one half of a round made with one cylinder and split where the
// cylinder's seam runs along it. Both halves lie on the one surface, and the
// edge between them, smooth, has the two curves of a seam there, though each
// half holds it once. Without the patch it was left out as the removed face's
// own seam, the wall got no strip to end at along it (patch 6287), and the
// offset was not done.
//
// Two bodies shelled 2 mm inside: a block 40 x 30 x 20 with a U groove cut
// along it (8 wide, a half round bottom of radius 4) whose round is split
// along its lowest line, a hollow round; and a block of that size with a long
// top edge rounded 4, the rounding split at its middle, a round of the other
// kind. Either half of each removed: the split line is at the start of the
// cylinder's period for the one and at its end for the other.
//
// Expected: a valid solid of the body's volume less its cavity, from the
// bodies' dimensions. Two halves on cylinders of their own build without the
// patch too, by patch 6287.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kLength = 40.0;
constexpr double kWidth  = 30.0;
constexpr double kHeight = 20.0;
constexpr double kRadius = 4.0;
constexpr double kWall   = 2.0;

TopoDS_Shape block() { return BRepPrimAPI_MakeBox(kLength, kWidth, kHeight).Shape(); }

// The cylinder of radius kRadius along the block round (y, z), its seam at an
// angle from +y towards +z.
TopoDS_Shape cylinder(double y, double z, double seam) {
  const gp_Ax2 axes(gp_Pnt(0, y, z), gp_Dir(1, 0, 0), gp_Dir(0, std::cos(seam), std::sin(seam)));
  return BRepPrimAPI_MakeCylinder(axes, kRadius, kLength).Shape();
}

// The half of the round about (y, z) whose middle line lies at the angle
// `middle`: its centre of area is on the ray there, nearer to the axis.
TopoDS_Shape half_at(const TopoDS_Shape& body, double y, double z, double middle) {
  for (TopExp_Explorer faces(body, TopAbs_FACE); faces.More(); faces.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(faces.Current(), props);
    const gp_Pnt centre = props.CentreOfMass();
    const double along  = (centre.Y() - y) * std::cos(middle) + (centre.Z() - z) * std::sin(middle);
    const double across = (centre.Z() - z) * std::cos(middle) - (centre.Y() - y) * std::sin(middle);
    if (std::abs(across) < 1e-6 && along > 0.8 * kRadius && along < kRadius) {
      return faces.Current();
    }
  }
  return TopoDS_Shape();
}

void check_shell(const TopoDS_Shape& body, const TopoDS_Shape& open, const char* what, double expected) {
  CHECK(port::valid(body));
  CHECK(!open.IsNull());
  if (body.IsNull() || open.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> closing;
  closing.Append(open);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, closing, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: raised '%s'\n", what, failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return;
  }
  const TopoDS_Shape wall   = maker.Shape();
  const double       volume = port::volume_of(wall);
  std::printf("%s: volume %.6f, expected %.6f, valid %d\n", what, volume, expected, port::valid(wall) ? 1 : 0);
  CHECK(port::valid(wall));
  CHECK(port::count_of(wall, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - expected) < 1e-6 * expected);
}

void test_half_of_a_grooves_round_removed() {
  const double middle = 0.5 * kWidth;
  const double low    = 10.0; // the round's centre
  // (the box over the round's centre stands out of the block's top)
  const TopoDS_Shape walls =
    BRepPrimAPI_MakeBox(gp_Pnt(0, middle - kRadius, low), gp_Pnt(kLength, middle + kRadius, kHeight + 2.0)).Shape();
  const TopoDS_Shape groove = BRepAlgoAPI_Fuse(walls, cylinder(middle, low, 1.5 * kPi)).Shape();
  const TopoDS_Shape body   = BRepAlgoAPI_Cut(block(), groove).Shape();
  // The ends, the bottom, two sides, the top in two, the groove's walls and
  // its round in two halves.
  CHECK(port::count_of(body, TopAbs_FACE) == 11);
  // The cavity's section: the rectangle less the groove widened by the wall,
  // but for the removed quarter, where it reaches the round itself.
  const double wide    = kRadius + kWall;
  const double section = (kWidth - 2.0 * kWall) * (kHeight - 2.0 * kWall) - 2.0 * wide * (kHeight - kWall - low)
                         - 0.25 * kPi * (wide * wide + kRadius * kRadius);
  const double whole =
    (kWidth * kHeight - 2.0 * kRadius * (kHeight - low) - 0.5 * kPi * kRadius * kRadius) * kLength;
  const double expected = whole - section * (kLength - 2.0 * kWall);
  check_shell(body, half_at(body, middle, low, 1.75 * kPi), "the groove's right half round removed", expected);
  check_shell(body, half_at(body, middle, low, 1.25 * kPi), "the groove's left half round removed", expected);
}

void test_half_of_an_edges_rounding_removed() {
  const double y = kWidth - kRadius;
  const double z = kHeight - kRadius;
  // What the rounding takes off the block's edge.
  const TopoDS_Shape edge =
    BRepPrimAPI_MakeBox(gp_Pnt(0, y, z), gp_Pnt(kLength, kWidth + 6.0, kHeight + 6.0)).Shape();
  const TopoDS_Shape off  = BRepAlgoAPI_Cut(edge, cylinder(y, z, 0.25 * kPi)).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(block(), off).Shape();
  // The block's six and the rounding in two halves.
  CHECK(port::count_of(body, TopAbs_FACE) == 8);
  // The cavity's section: the rectangle with a corner rounded kRadius -
  // kWall, and beside the removed half the eighth of a ring up to the round.
  const double inner   = kRadius - kWall;
  const double section = (kWidth - 2.0 * kWall) * (kHeight - 2.0 * kWall) - (1.0 - 0.25 * kPi) * inner * inner
                         + 0.125 * kPi * (kRadius * kRadius - inner * inner);
  const double whole    = (kWidth * kHeight - (1.0 - 0.25 * kPi) * kRadius * kRadius) * kLength;
  const double expected = whole - section * (kLength - 2.0 * kWall);
  check_shell(body, half_at(body, y, z, 0.375 * kPi), "the rounding's upper half removed", expected);
  check_shell(body, half_at(body, y, z, 0.125 * kPi), "the rounding's lower half removed", expected);
}

} // namespace

MITCAD_PORT_TEST("6343", test_half_of_a_grooves_round_removed);
MITCAD_PORT_TEST("6343", test_half_of_an_edges_rounding_removed);
