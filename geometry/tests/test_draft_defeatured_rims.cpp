// SPDX-License-Identifier: MIT
// A draft past a feature whose removal leaves the drafted side's rim in
// pieces (mitcad#3227), on a design of the stress corpus rebuilt here from
// its dimensions. The side is drafted 3 degrees about the bottom face, so
// that the body narrows toward the top.
//
// - A closed spline through eight points extruded 1 high (a plate 1000 long)
//   with a boss of radius 0.24, 0.48 high, on its top, its side tangent to
//   the outline at the spline's closing point (500, 0); the boss's foot
//   overhangs the rim by a few micrometres beside it. The kernel's draft of
//   the body is invalid, so the draft takes the boss away and joins it again
//   to the drafted plate. Taking it away left the rim in two pieces (one of
//   0.048 beside the closing point); the kernel's draft placed the vertex
//   between them 0.49 below the top, the rim's tolerance grown to cover it,
//   and the boss joined again gave an invalid shape. Now the pieces are
//   joined before the draft: the boss stands on the drafted top, hanging
//   over its rim by 0.05.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const Shape& shape) { return mass_properties(shape).volume; }

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The largest tolerance of the shape's vertices and edges.
double largest_tolerance(const Shape& shape) {
  double largest = 0.0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE); it.More(); it.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  return largest;
}

// The faces whose names begin with `prefix`.
int faces_from(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    if (std::any_of(names.begin(), names.end(),
                    [&](const std::string& name) { return name.rfind(prefix, 0) == 0; })) {
      ++count;
    }
  }
  return count;
}

ShapePtr joined(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Join, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

ShapePtr cylinder(const std::string& feature, double x, double y, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The side `side` of the body drafted 3 degrees about the face `bottom`.
ShapePtr drafted(const ShapePtr& body, const std::string& side, const std::string& bottom) {
  DraftSpec spec;
  spec.faces = {side};
  spec.plane = Tool::of_face(body, bottom);
  spec.angle = 3.0 * kPi / 180.0;
  return draft("F9", *body, spec);
}

// A closed cubic spline through the points, parameterised by chord length.
Region outline(const std::vector<gp_Pnt2d>& points) {
  const int n = static_cast<int>(points.size());
  occ::handle<NCollection_HArray1<gp_Pnt2d>> through = new NCollection_HArray1<gp_Pnt2d>(1, n);
  // A periodic interpolation takes one parameter more than points.
  occ::handle<NCollection_HArray1<double>> at = new NCollection_HArray1<double>(1, n + 1);
  double length = 0.0;
  for (int i = 0; i < n; ++i) {
    through->SetValue(i + 1, points[static_cast<std::size_t>(i)]);
    if (i > 0) {
      length += points[static_cast<std::size_t>(i)].Distance(points[static_cast<std::size_t>(i - 1)]);
    }
    at->SetValue(i + 1, length);
  }
  at->SetValue(n + 1, length + points.back().Distance(points.front()));
  Geom2dAPI_Interpolate interpolate(through, at, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const occ::handle<Geom2d_BSplineCurve> curve = interpolate.Curve();
  Segment spline;
  spline.name = "c9";
  spline.kind = SegmentKind::BSpline;
  spline.degree = curve->Degree();
  spline.periodic = curve->IsPeriodic();
  for (int i = 1; i <= curve->NbPoles(); ++i) {
    spline.poles.push_back(curve->Pole(i));
  }
  for (int i = 1; i <= curve->NbKnots(); ++i) {
    spline.knots.push_back(curve->Knot(i));
    spline.multiplicities.push_back(curve->Multiplicity(i));
  }
  spline.start = spline.end = curve->Value(curve->FirstParameter());
  Region region;
  region.name = "r{c9}";
  region.loops.push_back(Loop{{spline}});
  return region;
}

void test_boss_tangent_at_a_spline_plates_closing_point() {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {outline({{500, 0},
                           {379, 75.7},
                           {0, 90},
                           {-379, 75.7},
                           {-500, 0},
                           {-329, -65.7},
                           {0, -110},
                           {329, -65.7}})};
  spec.start = 0;
  spec.end = 1;
  const ShapePtr plate = extrude(spec);
  const ShapePtr plain = drafted(plate, "F2:side(c9)", "F2:start(r{c9})");
  CHECK(BRepCheck_Analyzer(plain->occt()).IsValid());
  const ShapePtr body = joined(*plate, *cylinder("F3", 499.76, 0, 1, 0.24, 0.48));
  const ShapePtr result = drafted(body, "F2:side(c9)", "F2:start(r{c9})");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  // The rim stays on its section: no tolerance grown to hide a vertex off it
  // (0.49 before).
  CHECK(largest_tolerance(*result) < 0.01);
  // The drafted plate and the whole boss (its volume, 0.087, lies within
  // the plate's integration noise; the points below tell where it is).
  CHECK_NEAR_TOL(volume_of(*result), volume_of(*plain) + kPi * 0.24 * 0.24 * 0.48, 1e-4);
  // The boss stands on the top; the drafted side runs in under its overhang
  // (the rim 499.95 from the axis at z = 0.99).
  CHECK(inside(*result, gp_Pnt(499.76, 0, 1.24)));
  CHECK(inside(*result, gp_Pnt(499.97, 0, 1.24)));
  CHECK(inside(*result, gp_Pnt(499.9, 0, 0.5)));
  CHECK(!inside(*result, gp_Pnt(499.97, 0, 0.99)));
  CHECK(faces_from(*result, "F3:top") == 1);
  CHECK(faces_from(*result, "F2:side(c9)") >= 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_defeatured_rims) {
  test::guarded("boss tangent at a spline plate's closing point",
                test::test_boss_tangent_at_a_spline_plates_closing_point);
  if (test::failures == 0) {
    std::puts("test_draft_defeatured_rims: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
