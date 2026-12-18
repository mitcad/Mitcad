// SPDX-License-Identifier: MIT
// A fin whose end is a chord of a circle, joined within an importer's
// tolerance beside a fin whose end lies on that circle (mitcad#4868). A
// ring design's fins are each made of two extrusions of one sketch: the
// outer part from a circle of radius 44.5 outwards, its end on that circle,
// and the inner part from the ring up to a line between the circle's points
// at x = ±0.75, a chord 6.3 µm inside the circle at its middle. The two
// parts touch only along the chord's ends and leave a groove between them,
// 1.5 mm wide and 6.3 µm deep, that the file keeps (the chord's flat face
// of 90 mm² and the groove's end). The plane of the chord crosses the
// cylinder within the tolerance, which the join took for a contact along a
// line (mitcad#4392) and joined again with a fuzzy value of the gap: the
// groove was filled, 0.38 mm³ of material that neither part has, and the
// file's flat face lay 0.625 mm from the result's faces. Within the
// tolerance the join is the exact one: the groove stays.
//
// The bodies as in the design, rebuilt here: the target the outer part (x
// -0.75 to 0.75, from the circle of radius 44.5 about the z axis to y =
// 88.5, z 10 to 70) on a plate (x -5 to 5, y 30 to 95, z 0 to 10); the tool
// the inner part (x -0.75 to 0.75, y 39.5 to the chord, z 5 to 70) standing
// in the plate.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

using namespace mitcad::geometry;

namespace {

// The import's geometric tolerance (mitcad#224).
constexpr double kWithin = 0.01;

// The circle the outer part's end lies on.
constexpr double kRadius = 44.5;

// Half the fins' width.
constexpr double kHalf = 0.75;

// Where the chord between the circle's points at x = ±kHalf lies.
double chord() { return std::sqrt(kRadius * kRadius - kHalf * kHalf); }

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The faces of `shape` on the chord's plane (y = chord()).
int chord_faces(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Y()) - 1.0) > 1.0e-9 ||
        plane.Distance(gp_Pnt(0.0, chord(), 40.0)) > 1.0e-6) {
      continue;
    }
    ++count;
  }
  return count;
}

// `shape` with each face named `prefix`:f<k>.
ShapePtr named(const TopoDS_Shape& shape, const char* prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {std::string(prefix) + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The plate with the outer part on it, its end the concave face on the
// circle.
ShapePtr target() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, 30.0, 0.0), gp_Pnt(5.0, 95.0, 10.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, 40.0, 0.0), gp_Pnt(kHalf, 88.5, 70.0)).Shape();
  const TopoDS_Shape circle =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -5.0), gp_Dir(0.0, 0.0, 1.0)), kRadius, 80.0).Shape();
  BRepAlgoAPI_Cut fin(block, circle);
  CHECK(fin.IsDone());
  BRepAlgoAPI_Fuse on_plate(plate, fin.Shape());
  CHECK(on_plate.IsDone());
  ShapeUpgrade_UnifySameDomain unify(on_plate.Shape());
  unify.Build();
  return named(unify.Shape(), "T");
}

// The inner part, up to the chord.
ShapePtr tool() {
  return named(BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, 39.5, 5.0), gp_Pnt(kHalf, chord(), 70.0)).Shape(), "S");
}

// The one piece of the join of `tool` with `target` within `within`, or
// none.
ShapePtr joined(const ShapePtr& body, const ShapePtr& added, double within) {
  const BooleanResult result = boolean(BooleanOp::Join, {body.get()}, *added, within);
  std::printf("chord groove join: within %g mm: %zu pieces\n", within, result.pieces.size());
  CHECK(result.pieces.size() == 1);
  CHECK(!result.touched.empty() && result.touched.front());
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

void test_groove_beside_a_chord_stays_in_the_join() {
  const ShapePtr body = target();
  const ShapePtr added = tool();
  const ShapePtr exact = joined(body, added, 0.0);
  const ShapePtr within = joined(body, added, kWithin);
  if (!exact || !within) {
    return;
  }
  // The tool stands 5 mm deep in the plate.
  const double parts = volume(body->occt()) + volume(added->occt()) - 2.0 * kHalf * (chord() - 39.5) * 5.0;
  std::printf("chord groove join: exact %d faces (%d on the chord, volume %.6f), within %g mm %d faces (%d on the "
              "chord, volume %.6f), the parts' volume %.6f\n",
              exact->face_count(), chord_faces(exact->occt()), volume(exact->occt()), kWithin,
              within->face_count(), chord_faces(within->occt()), volume(within->occt()), parts);
  // The chord's face stays, the groove beside it: the join holds the
  // parts' material and no more (the groove's 0.38 mm³ not filled).
  CHECK(chord_faces(exact->occt()) == 1);
  CHECK(chord_faces(within->occt()) == 1);
  CHECK(within->face_count() == exact->face_count());
  CHECK_NEAR_TOL(volume(within->occt()), volume(exact->occt()), 1.0e-6);
  CHECK_NEAR_TOL(volume(within->occt()), parts, 1.0e-4);
}

} // namespace

MITCAD_BUNDLED_TEST(chord_groove_join) {
  test::guarded("test_groove_beside_a_chord_stays_in_the_join", test_groove_beside_a_chord_stays_in_the_join);
  return test::failures == 0 ? 0 : 1;
}
