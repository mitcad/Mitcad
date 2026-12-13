// SPDX-License-Identifier: MIT
// Holes cut into the flat face of half a thin torus through the torus's
// seam (mitcad#4518, follow-up of mitcad#4487; port patch 4518; the
// geometry rebuilt here from the stress corpus items' description, not
// their files).
//
// A torus 1000 across with a tube 1 across (its seam meridian on its frame's
// x axis), the part above z = 0 kept, as two thin half-torus stress items
// build it with MitCad's primitives and Cut:
// - a hole 0.12 across and 0.25 deep whose side lies 0.02 micrometres inside
//   the outer rim, and a groove 0.2 across along the tube at the centre
//   circle, half below the flat face, 0.8 long;
// - the same hole 0.1 micrometres inside the rim, and six holes 0.1 across
//   and 0.2 deep round the centre circle's point at 0.15.
// Both holes near the rim lie on the seam meridian. The section of the
// hole's side with the torus crosses the seam within 1.2e-4 rad of it, and
// the geometry kernel's intersection found none of it: the Cut left the
// torus face whole and part of the hole's floor outside it (an edge of three
// faces, one face too many), and every shell of the body failed. Now each
// body is valid, of the faces it has with the torus turned 30 degrees about
// its axis (its seam away from the holes), and of the same volume; the hole
// is open through the torus at its far side.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The largest number of faces an edge of the shape bounds.
int most_faces_at_an_edge(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  int most = 0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    most = std::max(most, faces_of(i).Extent());
  }
  return most;
}

// A point (x, y, z) turned by `turn` radians about the z axis.
gp_Pnt turned(double x, double y, double z, double turn) {
  return gp_Pnt(x * std::cos(turn) - y * std::sin(turn), x * std::sin(turn) + y * std::cos(turn), z);
}

gp_Dir turned_dir(double x, double y, double z, double turn) {
  const gp_Pnt p = turned(x, y, z, turn);
  return gp_Dir(p.X(), p.Y(), p.Z());
}

Frame frame(const gp_Pnt& origin, const gp_Dir& x_axis, const gp_Dir& y_axis) {
  Frame result;
  result.origin = origin;
  result.x_axis = x_axis;
  result.y_axis = y_axis;
  return result;
}

// An upright frame at (x, y, z), its axes turned by `turn`.
Frame upright(double x, double y, double z, double turn) {
  return frame(turned(x, y, z, turn), turned_dir(1, 0, 0, turn), turned_dir(0, 1, 0, turn));
}

ShapePtr made(const std::string& feature, PrimitiveKind kind, const Frame& at, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame = at;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr cut(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Cut, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// Half the torus less the hole near the rim at x = rim_hole, turned by
// `turn`, with the groove (groove) or the six holes.
ShapePtr body(double rim_hole, bool groove, double turn) {
  ShapePtr shape = made("F1", PrimitiveKind::Torus, upright(0, 0, 0, turn), 500.0, 0.5, 0.0);
  shape = cut(shape, made("F2", PrimitiveKind::Box, upright(-501.5, -501.5, -1.5, turn), 1003.0, 1003.0, 1.5));
  shape = cut(shape, made("F3", PrimitiveKind::Cylinder, upright(rim_hole, 0, 0, turn), 0.06, 0.0, 0.25));
  if (groove) {
    // along the frame's normal (y), its x axis up
    const Frame along = frame(turned(500.0, -0.4, 0.05, turn), gp_Dir(0, 0, 1), turned_dir(1, 0, 0, turn));
    shape = cut(shape, made("F4", PrimitiveKind::Cylinder, along, 0.1, 0.0, 0.8));
  } else {
    for (int i = 0; i < 6 && shape; ++i) {
      const double a = i * kPi / 3.0;
      const std::string name = "F4." + std::to_string(i);
      shape = cut(shape, made(name, PrimitiveKind::Cylinder,
                              upright(500.0 + 0.15 * std::cos(a), 0.15 * std::sin(a), 0, turn), 0.05, 0.0, 0.2));
    }
  }
  return shape;
}

void check_item(const char* what, double rim_hole, bool groove) {
  const ShapePtr on_seam = body(rim_hole, groove, 0.0);
  const ShapePtr away = body(rim_hole, groove, kPi / 6.0);
  CHECK(on_seam != nullptr && away != nullptr);
  if (!on_seam || !away) {
    return;
  }
  const TopoDS_Shape& shape = on_seam->occt();
  const int faces = count_of(shape, TopAbs_FACE);
  const int faces_away = count_of(away->occt(), TopAbs_FACE);
  const double volume = volume_of(shape);
  const double volume_away = volume_of(away->occt());
  std::printf("%s: %d faces, %.9f mm3; with the seam turned away %d faces, %.9f mm3\n", what, faces, volume,
              faces_away, volume_away);
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(count_of(shape, TopAbs_SOLID) == 1);
  CHECK(most_faces_at_an_edge(shape) <= 2);
  CHECK(faces == faces_away);
  CHECK(std::abs(volume - volume_away) <= 1e-8 * volume_away);
  // In the hole near the rim, in the wall beside it, and over the hole's
  // far side, outside the torus there: the hole is open through the torus.
  const auto state = [&](double x, double z) {
    return BRepClass3d_SolidClassifier(shape, gp_Pnt(x, 0, z), 1e-7).State();
  };
  CHECK(state(rim_hole, 0.1) == TopAbs_OUT);
  CHECK(state(rim_hole - 0.1, 0.1) == TopAbs_IN);
  CHECK(state(500.47, 0.24) == TopAbs_OUT);
}

void test_holes_through_the_torus_seam() {
  check_item("the hole 0.02 micrometres inside the rim and the groove", 500.43998, true);
  check_item("the hole 0.1 micrometres inside the rim and the six holes", 500.4399, false);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(torus_seam_hole_cut) {
  test::guarded("test_holes_through_the_torus_seam", test::test_holes_through_the_torus_seam);
  if (test::failures == 0) {
    std::puts("test_torus_seam_hole_cut: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
