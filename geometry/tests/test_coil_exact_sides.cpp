// SPDX-License-Identifier: MIT
// A coil of a turn or more whose section has sides along the axis
// (mitcad#4461): those sides are exact cylinders about the axis, so that a
// later cut's cylinder of the same radius and axis merges with them into
// one face, as in the bodies stored in files.
//
// A square of side 3 outside the diameter 15.5 (its inner side on the
// diameter, its outer side 3 further out), 6 turns of pitch 5 from z = -10
// up: the sides along the axis (side1 inside, side3 outside) are pieces of
// the cylinders of radius 7.75 and 10.75 about the axis, a third of a turn
// each (18 pieces), the sides across the axis (side0, side2) are not
// cylinders. Its volume is the square's area times the turns of its
// centroid (9 * 2 pi 9.25 * 6). Clockwise the same.
//
// Cut from a tube of bore 7.75 and outside 12.5, z = 0 to 10, which it
// threads through (its inner side on the bore): at every angle the groove
// covers 6 of the tube's 10 mm (two pitches, 3 each), so the cut removes
// 6 pi (10.75^2 - 7.75^2); every face on the radius 10.75 (the groove's
// bottom) is an exact cylinder. Then a cylinder of radius 10.75 bored from
// below to z = 3, on the same axis: it takes the 3 - 3 * 3/5 mm the groove
// leaves there on average over the angle, and every face on the radius is
// the cylinder; bored through instead, the same (the swept coil's bottom
// was a B-spline within 1e-6 mm of the cylinder).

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
constexpr double kOutside = 12.5;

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

// Whether the face is closed round its surface: an edge of it is its seam.
bool closed_round(const TopoDS_Face& face) {
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), face)) {
      return true;
    }
  }
  return false;
}

// The faces that are not planes and whose surface passes at `radius` from
// the z axis at the middle of their parameters: how many, and how many of
// them are exact cylinders about the axis. `label` given: each such face
// printed (its turns round the axis, closed or not, its height, its area).
struct AtRadius {
  int faces = 0;
  int cylinders = 0;
};

AtRadius at_radius(const Shape& shape, double radius, const char* label = nullptr) {
  AtRadius out;
  for (int i = 0; i < shape.face_count(); ++i) {
    const TopoDS_Face& face = shape.face(i);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Plane) {
      continue;
    }
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const gp_Pnt middle = surface.Value((u0 + u1) / 2.0, (v0 + v1) / 2.0);
    if (std::abs(gp_Lin(gp::OZ()).Distance(middle) - radius) > 1e-4) {
      continue;
    }
    ++out.faces;
    const bool cylinder = on_z_cylinder(face, radius);
    if (cylinder) {
      ++out.cylinders;
    }
    if (label) {
      GProp_GProps area;
      BRepGProp::SurfaceProperties(face, area);
      std::printf("%s: face %d %s, %.4f turns (u %.4f to %.4f turns), %s, v %.4f to %.4f, area %.4f, %s\n", label,
                  i, cylinder ? "cylinder" : "not a cylinder", (u1 - u0) / (2.0 * kPi), u0 / (2.0 * kPi),
                  u1 / (2.0 * kPi), closed_round(face) ? "closed" : "open", v0, v1, area.Mass(),
                  face.Orientation() == TopAbs_REVERSED ? "reversed" : "forward");
    }
  }
  return out;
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

ShapePtr cylinder(const std::string& feature, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(0, 0, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

ShapePtr cut(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Cut, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? nullptr : result.pieces.front().shape;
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

void test_cut_through_a_tube_then_bored() {
  const ShapePtr outside = cylinder("F1", 0, kOutside, 10);
  const ShapePtr bore = cylinder("F2", -1, kBore, 12);
  const ShapePtr tube = cut(*outside, *bore);
  if (!tube) {
    return;
  }
  const double ring = kPi * (kBottom * kBottom - kBore * kBore); // the groove's ring, per mm
  CHECK_NEAR_TOL(volume(*tube), kPi * (kOutside * kOutside - kBore * kBore) * 10, 1e-9);
  const ShapePtr threaded = cut(*tube, *coil(groove(false)));
  if (!threaded) {
    return;
  }
  CHECK(valid(*threaded));
  CHECK_NEAR_TOL(volume(*tube) - volume(*threaded), 6 * ring, 1e-5);
  const AtRadius bottom = at_radius(*threaded, kBottom, "coil cut");
  std::printf("coil cut: %d faces on the groove's bottom, %d of them cylinders\n", bottom.faces, bottom.cylinders);
  CHECK(bottom.faces >= 1 && bottom.cylinders == bottom.faces);
  // Bored to z = 3, and bored through below: the bore's wall and the
  // groove's bottom lie on one cylinder, and every face on the radius must
  // be that cylinder. They stay faces of their own: the groove's bottom
  // winds round the axis (2.6 turns; the bore's seam cuts it into whole
  // turns), which the face merge after a boolean leaves apart
  // (detail::join_same_surfaces, winds_round), and OCCT's face merge alone
  // makes an invalid body of such strips over several periods. One face
  // there, as the bodies stored in files have it, needs a join of its own
  // (mitcad#4461, open).
  const ShapePtr bored = cut(*threaded, *cylinder("F4", -1, kBottom, 4));
  if (!bored) {
    return;
  }
  CHECK(valid(*bored));
  CHECK_NEAR_TOL(volume(*threaded) - volume(*bored), (3 - 3 * 3.0 / 5.0) * ring, 1e-5);
  const AtRadius wall = at_radius(*bored, kBottom, "bored to z = 3");
  std::printf("bored to z = 3: %d faces on the radius %.2f, %d of them cylinders\n", wall.faces, kBottom,
              wall.cylinders);
  CHECK(wall.faces >= 1 && wall.cylinders == wall.faces);
  // Bored through: the tube from 10.75 to 12.5.
  const ShapePtr through = cut(*threaded, *cylinder("F5", -1, kBottom, 12));
  if (!through) {
    return;
  }
  CHECK(valid(*through));
  CHECK_NEAR_TOL(volume(*through), kPi * (kOutside * kOutside - kBottom * kBottom) * 10, 1e-5);
  const AtRadius inner = at_radius(*through, kBottom, "bored through");
  std::printf("bored through: %d faces in all, %d on the radius %.2f, %d of them cylinders\n",
              through->face_count(), inner.faces, kBottom, inner.cylinders);
  CHECK(inner.faces >= 1 && inner.cylinders == inner.faces);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(coil_exact_sides) {
  test::guarded("test_sides_on_cylinders", test::test_sides_on_cylinders);
  test::guarded("test_cut_through_a_tube_then_bored", test::test_cut_through_a_tube_then_bored);
  if (test::failures == 0) {
    std::puts("test_coil_exact_sides: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
