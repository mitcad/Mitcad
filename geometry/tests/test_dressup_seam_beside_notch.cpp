// SPDX-License-Identifier: MIT
// The top of a notched disc bevelled and rounded all round with the seam of
// its round wall close beside a corner of the notch (W-536): a disc of radius
// 8, a notch 3 x 3 in its rim, 0.6 along all the top's outline. The corner of
// the rim's bevel and the notch's lies beyond the seam then, and the geometry
// kernel, which looks for it on the short piece of the rim up to the seam,
// built nothing or a solid turned inside out. Each case takes what the same
// body takes with its seam far from the notch.
//
// - The notch cut through the disc, the wall left in two faces that meet
//   along the old seam (as a body from a file may have it; MitCad's own cuts
//   join them): built with the two faces joined (dress).
// - The notch 5 deep, the wall one face with its seam: built with the seam
//   moved away (over_near_seams).
// - The same disc on a plate: healing the kernel's result makes it valid
//   here, but 1549 mm3 too small, less than a quarter of the body, so that it
//   passed for a repair.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::FilletSet;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kRadius = 8.0;
constexpr double kTop = 10.0;
constexpr double kHalf = 1.5; // half the notch's width
constexpr double kSize = 0.6;
constexpr double kFar = -60.0; // degrees from the notch's corner: a seam no bevel reaches

enum class Notch { Through, Deep, DeepOnPlate };

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// The disc, its notch at 0 degrees, the seam `past` degrees past the notch's
// corner on +y; its faces named.
Shape notched_disc(Notch notch, double past) {
  const double seam = std::asin(kHalf / kRadius) + past * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp::DZ(), gp_Dir(std::cos(seam), std::sin(seam), 0));
  TopoDS_Shape shape = BRepPrimAPI_MakeCylinder(axes, kRadius, kTop).Shape();
  if (notch == Notch::DeepOnPlate) {
    shape = BRepAlgoAPI_Fuse(BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, -20), gp_Pnt(30, 30, 0)).Shape(), shape).Shape();
  }
  const double bottom = notch == Notch::Through ? -1.0 : 5.0;
  shape = BRepAlgoAPI_Cut(shape, BRepPrimAPI_MakeBox(gp_Pnt(kRadius - 3.0, -kHalf, bottom),
                                                     gp_Pnt(kRadius + 5.0, kHalf, kTop + 1.0))
                                     .Shape())
              .Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> named;
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"F1:f" + std::to_string(i)}});
  }
  return Shape(shape, named);
}

// The names of the edges round the disc's top.
std::vector<std::string> outline(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const gp_Pnt p = BRep_Tool::Pnt(TopExp::FirstVertex(body.edge(e)));
    const gp_Pnt q = BRep_Tool::Pnt(TopExp::LastVertex(body.edge(e)));
    if (std::abs(p.Z() - kTop) < 1e-7 && std::abs(q.Z() - kTop) < 1e-7) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

// What the outline bevelled, or rounded, takes away; 0 where it fails.
double taken(Notch notch, double past, bool round) {
  const Shape body = notched_disc(notch, past);
  const std::vector<std::string> edges = outline(body);
  CHECK(edges.size() == 5u);
  ShapePtr made;
  try {
    if (round) {
      FilletSet set;
      set.radius = kSize;
      set.edges = edges;
      made = mitcad::geometry::fillet("F2", body, {set});
    } else {
      ChamferSet set;
      set.spec.distance = kSize;
      set.edges = edges;
      made = mitcad::geometry::chamfer("F2", body, {set});
    }
  } catch (const std::exception& error) {
    std::printf("  seam %g past: %s\n", past, error.what());
  }
  CHECK(made != nullptr);
  if (!made) {
    return 0.0;
  }
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK(made->notes().empty());
  // The new faces are named after this feature, every other keeps its name.
  int dressed = 0;
  for (int f = 0; f < made->face_count(); ++f) {
    const auto& names = made->face_names(f);
    CHECK(!names.empty());
    dressed += !names.empty() && names.front().rfind("F2:", 0) == 0 ? 1 : 0;
  }
  CHECK(dressed >= 4);
  return volume_of(body.occt()) - volume_of(made->occt());
}

void check_seams(const char* what, Notch notch, const std::vector<double>& seams) {
  for (const bool round : {false, true}) {
    const double expected = taken(notch, kFar, round);
    CHECK(expected > 0.0);
    for (const double past : seams) {
      const double here = taken(notch, past, round);
      std::printf("%s, %s, seam %g degrees past the corner: %.6f mm3 taken, %.6f expected\n", what,
                  round ? "rounded" : "bevelled", past, here, expected);
      CHECK_NEAR_TOL(here, expected, 1e-3);
    }
  }
}

// (-22 and -24: past the notch's other corner, 21.6 degrees from this one.)
void test_wall_in_two_faces() { check_seams("cut through", Notch::Through, {0.02, 0.5, 4.3, 5.0, -24.0}); }

// (At 2 degrees the kernel finds the corner itself.)
void test_wall_with_its_seam() { check_seams("5 deep", Notch::Deep, {0.02, 0.88, 2.0, -22.0}); }

void test_healing_is_no_repair() { check_seams("on a plate", Notch::DeepOnPlate, {0.5}); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_seam_beside_notch) {
  test::guarded("test_wall_in_two_faces", test::test_wall_in_two_faces);
  test::guarded("test_wall_with_its_seam", test::test_wall_with_its_seam);
  test::guarded("test_healing_is_no_repair", test::test_healing_is_no_repair);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("all tests passed\n");
  return 0;
}
