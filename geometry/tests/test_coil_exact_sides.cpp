// SPDX-License-Identifier: MIT
// A coil of a turn or more whose section has sides along the axis
// (mitcad#4461): those sides are exact cylinders about the axis, so that a
// later cut's cylinder of the same radius and axis lies on one surface with
// them, as in the bodies stored in files (bored through, they are one face:
// geometry.join_coil_band).
//
// A square of side 3 outside the diameter 15.5 (its inner side on the
// diameter, its outer side 3 further out), 6 turns of pitch 5 from z = -10
// up: the sides along the axis (side1 inside, side3 outside) are pieces of
// the cylinders of radius 7.75 and 10.75 about the axis, a third of a turn
// each (18 pieces), the sides across the axis (side0, side2) are not
// cylinders. Its volume is the square's area times the turns of its
// centroid (9 * 2 pi 9.25 * 6). Clockwise the same.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kBore = 7.75;
constexpr double kBottom = 10.75; // the groove's bottom: the coil's outer side

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// The faces with a name beginning with `prefix`.
std::vector<int> faces_from(const Shape& shape, const std::string& prefix) {
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& name : shape.face_names(i)) {
      if (name.rfind(prefix, 0) == 0) {
        found.push_back(i);
        break;
      }
    }
  }
  return found;
}

// Whether the face is a cylinder of `radius` about the z axis.
bool on_z_cylinder(const TopoDS_Face& face, double radius) {
  const BRepAdaptor_Surface surface(face, false);
  if (surface.GetType() != GeomAbs_Cylinder) {
    return false;
  }
  const gp_Cylinder cylinder = surface.Cylinder();
  return std::abs(cylinder.Radius() - radius) < 1e-9 && cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-12) &&
         gp_Lin(gp::OZ()).Distance(cylinder.Location()) < 1e-9;
}

CoilSpec groove(bool clockwise) {
  CoilSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(0, 0, -10);
  spec.diameter = 2 * kBore;
  spec.revolutions = 6;
  spec.pitch = 5;
  spec.size = 3;
  spec.section = CoilSection::Square;
  spec.position = CoilPosition::Outside;
  spec.clockwise = clockwise;
  return spec;
}

void test_sides_on_cylinders() {
  for (const bool clockwise : {false, true}) {
    const ShapePtr coil_shape = coil(groove(clockwise));
    CHECK(valid(*coil_shape));
    CHECK_NEAR_TOL(volume(*coil_shape), 9 * 2 * kPi * 9.25 * 6, 1e-5);
    CHECK(faces_from(*coil_shape, "F3:start").size() == 1 && faces_from(*coil_shape, "F3:end").size() == 1);
    const std::vector<int> inner = faces_from(*coil_shape, "F3:side1");
    const std::vector<int> outer = faces_from(*coil_shape, "F3:side3");
    CHECK(inner.size() == 18 && outer.size() == 18);
    for (const int i : inner) {
      CHECK(on_z_cylinder(coil_shape->face(i), kBore));
    }
    for (const int i : outer) {
      CHECK(on_z_cylinder(coil_shape->face(i), kBottom));
    }
    for (const char* across : {"F3:side0", "F3:side2"}) {
      const std::vector<int> faces = faces_from(*coil_shape, across);
      CHECK(!faces.empty());
      for (const int i : faces) {
        CHECK(BRepAdaptor_Surface(coil_shape->face(i), false).GetType() != GeomAbs_Cylinder);
      }
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(coil_exact_sides) {
  test::guarded("test_sides_on_cylinders", test::test_sides_on_cylinders);
  if (test::failures == 0) {
    std::puts("test_coil_exact_sides: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
