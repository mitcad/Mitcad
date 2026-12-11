// SPDX-License-Identifier: MIT
// A plate of 4 with a wall along one side, rounded by half the plate's
// thickness where the corners' roundings meet (mitcad#4129, a reported
// cover's first rounding). The body is an L-shaped prism 30 long along X:
// the plate y 0..20, z 0..4, the wall y 20..24, z 0..12. Rounded by 2: the
// plate's whole bottom rim (with the wall's outer foot, y 24, z 0), its top
// rim on the three sides away from the wall, and the two 4 mm corner edges
// at the plate's free side (y 0). The roundings at both ends of those
// corner edges meet with none of them left between, which the kernel's
// rounding cannot build; the exact construction (cored_dressup.cpp) takes
// it now that it accepts
// - a rounded side whose edges on the ends are not rounded (the wall's
//   outer face: its foot's rounding runs straight to the end faces, cut by
//   them, and meets the bottom's rounding along the end in a mitre), and
// - a side left alone that the section reaches past (the wall's inner
//   face, concave in the section: the plate's top rounding along the ends
//   runs into it and the result ends on it as the body does).
// Valid, every face named, no note, the volume exact: the plate's half
// capsule along its free side, the plate's stadium section up to the wall,
// the wall with its bottom rounded along the ends, less the foot's
// rounding counted once where it meets those (per end the common part of
// the two corners taken away, r^3 (5/3 - pi/2)):
// (9560 + 478 pi) / 3.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props, 1e-10, true);
  return props.Mass();
}

bool inside(const Shape& shape, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), p, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The name of the edge whose middle is at p (empty when none is).
std::string edge_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

// The L-shaped prism: its section in the plane x = 0 swept 30 along X.
ShapePtr plate_with_wall() {
  BRepBuilderAPI_MakePolygon section;
  for (const auto& p : std::vector<std::pair<double, double>>{{0, 0}, {24, 0}, {24, 12}, {20, 12}, {20, 4}, {0, 4}}) {
    section.Add(gp_Pnt(0, p.first, p.second));
  }
  section.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire(), true).Face();
  return import_body(BRepPrimAPI_MakePrism(face, gp_Vec(30, 0, 0)).Shape(), "F1", 0);
}

void test_plate_with_wall_rounded_where_corners_meet() {
  const ShapePtr body = plate_with_wall();
  CHECK(body->face_count() == 8);
  CHECK_NEAR_TOL(volume_of(*body), 30.0 * (20.0 * 4.0 + 4.0 * 12.0), 1e-9);
  FilletSet round;
  // The bottom rim (the free side's, the wall's foot, the two along the
  // ends), the top rim away from the wall (the free side's, the two along
  // the ends) and the free side's two corner edges.
  for (const gp_Pnt& m : {gp_Pnt(15, 0, 0), gp_Pnt(15, 24, 0), gp_Pnt(0, 12, 0), gp_Pnt(30, 12, 0),
                          gp_Pnt(15, 0, 4), gp_Pnt(0, 10, 4), gp_Pnt(30, 10, 4), gp_Pnt(0, 0, 2),
                          gp_Pnt(30, 0, 2)}) {
    round.edges.push_back(edge_at(*body, m));
    CHECK(!round.edges.back().empty());
  }
  round.radius = 2;
  const ShapePtr rounded = mitcad::geometry::fillet("F2", *body, std::vector<FilletSet>{round});
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  CHECK(rounded->notes().empty() && rounded->infos().empty());
  for (int f = 0; f < rounded->face_count(); ++f) {
    CHECK(!rounded->face_names(f).empty());
  }
  CHECK_NEAR_TOL(volume_of(*rounded), (9560.0 + 478.0 * kPi) / 3.0, 1e-6);
  for (const double x : {0.0, 30.0}) {
    // x measured from this end, inward.
    const auto at = [x](double from_end, double y, double z) {
      return gp_Pnt(x == 0.0 ? from_end : 30.0 - from_end, y, z);
    };
    // The plate's corner at its free side: a ball.
    CHECK(!inside(*rounded, at(0.7, 0.7, 0.7)));
    // The wall's end flat above its bottom's rounding, up to its outer face.
    CHECK(inside(*rounded, at(0.1, 22, 8)));
    CHECK(inside(*rounded, at(0.05, 23.95, 2.5)));
    // The plate's top rounding along the end runs into the wall's inner
    // face: rounded just before it, the wall's end flat just past it.
    CHECK(!inside(*rounded, at(0.1, 19.5, 3.5)));
    CHECK(inside(*rounded, at(0.1, 20.5, 3.5)));
    // The foot's rounding runs straight to the end, meeting the bottom's in
    // a mitre: taken away by either one, kept within both (a ball about
    // the core's corner there would take that away too).
    CHECK(!inside(*rounded, at(1.0, 23.8, 0.5)));
    CHECK(!inside(*rounded, at(0.5, 23.0, 0.5)));
    CHECK(inside(*rounded, at(0.7, 23.3, 0.7)));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_cored_l_prism) {
  test::guarded("test_plate_with_wall_rounded_where_corners_meet", test::test_plate_with_wall_rounded_where_corners_meet);
  if (test::failures == 0) {
    std::puts("test_fillet_cored_l_prism: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
