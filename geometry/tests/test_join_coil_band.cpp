// SPDX-License-Identifier: MIT
// A band on one cylinder tiled by pieces of which some wind round the axis
// is one face after the join of faces on one surface (mitcad#4611): a
// square coil's groove cut through a tube, its bottom on the cylinder of
// radius 10.75, then a bore of that radius through the tube. The bore's
// seam cuts the groove's bottom into whole turns, and the bore's wall lies
// between them on the same cylinder; the bodies stored in files have the
// band as one face closed round the axis. The face merge after a boolean
// leaves faces winding round their axis apart (a thread's turns), and
// OCCT's face merge makes an invalid body of such strips; the band is made
// anew from the pieces' outer edges (detail::join_same_surfaces,
// joined_bands in geometry/src/face_join.cpp).
//
// The tube: bore 7.75, outside 12.5, z = 0 to 10. The groove: a square of
// side 3 outside the diameter 15.5, 6 turns of pitch 5 from z = -10 up (as
// geometry.coil_exact_sides). Bored through with radius 10.75, the body is
// the tube from 10.75 to 12.5: its outer wall, the band and two ends.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kBore = 7.75;
constexpr double kBottom = 10.75; // the groove's bottom, and the second bore
constexpr double kOutside = 12.5;
constexpr double kHeight = 10.0;

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

// Whether the face is closed round its surface: an edge of it is its seam.
bool closed_round(const TopoDS_Face& face) {
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), face)) {
      return true;
    }
  }
  return false;
}

// The faces on the cylinder of `radius` about the z axis (exact cylinders),
// each printed under `label` (its turns of parameters, closed or not, its
// area).
std::vector<int> on_radius(const Shape& shape, double radius, const char* label) {
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    const TopoDS_Face& face = shape.face(i);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    if (std::abs(cylinder.Radius() - radius) > 1e-6 || !cylinder.Axis().Direction().IsParallel(gp::DZ(), 1e-9) ||
        gp_Lin(gp::OZ()).Distance(cylinder.Location()) > 1e-6) {
      continue;
    }
    found.push_back(i);
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area);
    std::printf("%s: face %d, %.4f turns of parameters, %s, area %.6f\n", label, i, (u1 - u0) / (2.0 * kPi),
                closed_round(face) ? "closed" : "open", area.Mass());
  }
  return found;
}

double face_area(const TopoDS_Face& face) {
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  return area.Mass();
}

bool has_name_from(const Shape& shape, int face, const std::string& prefix) {
  for (const std::string& name : shape.face_names(face)) {
    if (name.rfind(prefix, 0) == 0) {
      return true;
    }
  }
  return false;
}

CoilSpec groove() {
  CoilSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(0, 0, -10);
  spec.diameter = 2 * kBore;
  spec.revolutions = 6;
  spec.pitch = 5;
  spec.size = 3;
  spec.section = CoilSection::Square;
  spec.position = CoilPosition::Outside;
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

// The tube with the groove cut through it.
ShapePtr threaded_tube() {
  const ShapePtr tube = cut(*cylinder("F1", 0, kOutside, kHeight), *cylinder("F2", -1, kBore, kHeight + 2));
  return tube ? cut(*tube, *coil(groove())) : nullptr;
}

const double kBand = 2 * kPi * kBottom * kHeight;
const double kRest = kPi * (kOutside * kOutside - kBottom * kBottom) * kHeight;

// The bore cut by OCCT's boolean alone leaves the band in pieces; the join
// makes it one face closed round the axis, with the band's area, the body
// valid and its volume as it was.
void test_join_makes_the_band_one_face() {
  const ShapePtr threaded = threaded_tube();
  if (!threaded) {
    return;
  }
  const ShapePtr bore = cylinder("F5", -1, kBottom, kHeight + 2);
  BRepAlgoAPI_Cut raw(threaded->occt(), bore->occt());
  CHECK(raw.IsDone());
  if (!raw.IsDone()) {
    return;
  }
  const ShapePtr pieces = std::make_shared<Shape>(raw.Shape());
  CHECK(valid(*pieces));
  const std::vector<int> before = on_radius(*pieces, kBottom, "raw cut");
  std::printf("raw cut: %d faces, %zu on the radius %.2f\n", pieces->face_count(), before.size(), kBottom);
  CHECK(before.size() > 1);
  double area = 0.0;
  bool winding = false;
  for (const int f : before) {
    area += face_area(pieces->face(f));
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(pieces->face(f), u0, u1, v0, v1);
    winding = winding || (u1 - u0 > 2 * kPi - 1e-6 && !closed_round(pieces->face(f)));
  }
  // (The pieces tile the band, and a turn of the groove's bottom among
  // them winds round the axis.)
  CHECK_NEAR_TOL(area, kBand, 1e-6);
  CHECK(winding);
  const ShapePtr joined = detail::join_same_surfaces(pieces);
  CHECK(joined != nullptr);
  if (!joined) {
    return;
  }
  CHECK(valid(*joined));
  CHECK_NEAR_TOL(volume(*joined), volume(*pieces), 1e-9);
  CHECK_NEAR_TOL(volume(*joined), kRest, 1e-5);
  const std::vector<int> after = on_radius(*joined, kBottom, "joined");
  std::printf("joined: %d faces, %zu on the radius %.2f\n", joined->face_count(), after.size(), kBottom);
  CHECK(after.size() == 1);
  if (after.size() == 1) {
    CHECK(closed_round(joined->face(after.front())));
    CHECK_NEAR_TOL(face_area(joined->face(after.front())), kBand, 1e-6);
  }
}

// Through the boolean (whose result is joined so): one face on the radius,
// holding the names of the groove's bottom and of the bore's wall, the body
// the tube's four faces.
void test_bored_through_has_one_face_on_the_radius() {
  const ShapePtr threaded = threaded_tube();
  if (!threaded) {
    return;
  }
  const ShapePtr through = cut(*threaded, *cylinder("F5", -1, kBottom, kHeight + 2));
  if (!through) {
    return;
  }
  CHECK(valid(*through));
  CHECK_NEAR_TOL(volume(*through), kRest, 1e-5);
  const std::vector<int> band = on_radius(*through, kBottom, "bored through");
  std::printf("bored through: %d faces, %zu on the radius %.2f\n", through->face_count(), band.size(), kBottom);
  CHECK(band.size() == 1);
  CHECK(through->face_count() == 4);
  if (band.size() == 1) {
    const int face = band.front();
    CHECK(closed_round(through->face(face)));
    CHECK_NEAR_TOL(face_area(through->face(face)), kBand, 1e-6);
    CHECK(has_name_from(*through, face, "F3:side3"));
    CHECK(has_name_from(*through, face, "F5:"));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(join_coil_band) {
  test::guarded("test_join_makes_the_band_one_face", test::test_join_makes_the_band_one_face);
  test::guarded("test_bored_through_has_one_face_on_the_radius", test::test_bored_through_has_one_face_on_the_radius);
  if (test::failures == 0) {
    std::puts("test_join_coil_band: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
