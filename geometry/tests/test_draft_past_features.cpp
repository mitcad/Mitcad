// SPDX-License-Identifier: MIT
// Drafts that run into features standing on or cut into the drafted faces'
// body (mitcad#3080), on designs of the stress corpus rebuilt here from
// their dimensions. Each side is drafted 3 degrees about the bottom face, so
// that the body narrows toward the top.
//
// - A cone frustum (radius 25 at z = 0, 10 at z = 50) with a boss of radius
//   1.2, 2.4 high, on its top, its side 1e-5 past the top rim. The kernel's
//   draft crashed (no point where the rim's new circle meets the boss's
//   cylinder, both about vertical axes). Now the boss is taken away, the
//   side drafted (the absolute 3 degrees widen the cone's top to radius
//   22.38) and the boss joined again: it stands wholly on the top.
// - A cylinder of radius 20, 60 high, with a boss of radius 2.4, 4.8 high,
//   on its top 2e-5 inside the rim. The drafted side runs in under the boss,
//   which then hangs over it ("the draft produced an invalid shape" before).
// - A cylinder of radius 1.5, 4 high, with a notch of radius 0.18, 1.5 deep,
//   centred on the top rim beside the seam: it breaks out through the
//   drafted side (the kernel's draft could not place the notch's vertices on
//   the side).
// - A closed spline extruded 2 high with a blind hole of radius 0.145 near
//   its closing point, 0.0001 inside the rim where the outline runs out
//   furthest: the hole cuts the side, and breaks out through it once
//   drafted (port patch 3080 places the vertex at the drafted side's
//   section's closing point).
// - A cone frustum widened by the draft at a notch through its rim: the
//   draft would close the notch's mouth; refused in words.
//
// The volumes: the drafted frustum, plus the boss (it stands on the top),
// less the notch's part inside the drafted body (integrated).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Geom2dAPI_Interpolate.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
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

ShapePtr cut(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Cut, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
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

ShapePtr cone(const std::string& feature, double bottom, double top, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cone;
  spec.a = bottom;
  spec.b = top;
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

double frustum(double bottom, double top, double height) {
  return kPi * height / 3.0 * (bottom * bottom + bottom * top + top * top);
}

// The area of a circle of radius r at distance d from the centre of a
// circle of radius big that lies inside that circle.
double overlap(double big, double r, double d) {
  if (d + r <= big) {
    return kPi * r * r;
  }
  if (d >= big + r) {
    return 0.0;
  }
  const double a = r * r * std::acos((d * d + r * r - big * big) / (2.0 * d * r));
  const double b = big * big * std::acos((d * d + big * big - r * r) / (2.0 * d * big));
  const double c = 0.5 * std::sqrt((-d + r + big) * (d + r - big) * (d - r + big) * (d + r + big));
  return a + b - c;
}

// Simpson's rule over [a, b] in n (even) steps.
double integral(const std::function<double(double)>& f, double a, double b, int n) {
  const double h = (b - a) / n;
  double sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += f(a + i * h) * (i % 2 == 1 ? 4.0 : 2.0);
  }
  return sum * h / 3.0;
}

const double kSlope = std::tan(3.0 * kPi / 180.0);

void test_boss_over_a_cone_rim() {
  const ShapePtr body = joined(*cone("F1", 25, 10, 50), *cylinder("F2", 8.80001, 0, 50, 1.2, 2.4));
  const ShapePtr result = drafted(body, "F1:side0", "F1:bottom");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  const double top = 25.0 - 50.0 * kSlope;
  CHECK_NEAR_TOL(volume_of(*result), frustum(25.0, top, 50.0) + kPi * 1.2 * 1.2 * 2.4, 1e-6);
  // The top reaches out to 22.38 now; the boss stands on it.
  CHECK(inside(*result, gp_Pnt(22.0, 0, 49.9)));
  CHECK(inside(*result, gp_Pnt(9.9, 0, 51)));
  CHECK(!inside(*result, gp_Pnt(11.0, 0, 51)));
  CHECK(faces_from(*result, "F1:side0") == 1);
  CHECK(faces_from(*result, "F2:side0") == 1);
  CHECK(faces_from(*result, "F2:top") == 1);
}

void test_boss_hanging_over_a_drafted_side() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 20;
  spec.c = 60;
  const ShapePtr body = joined(*primitive(spec), *cylinder("F2", 17.59998, 0, 60, 2.4, 4.8));
  const ShapePtr result = drafted(body, "F1:side0", "F1:bottom");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  const double top = 20.0 - 60.0 * kSlope;
  CHECK_NEAR_TOL(volume_of(*result), frustum(20.0, top, 60.0) + kPi * 2.4 * 2.4 * 4.8, 1e-6);
  // The side runs in under the boss (16.91 from the axis at z = 59), which
  // keeps its foot out to 19.99998.
  CHECK(!inside(*result, gp_Pnt(19.5, 0, 59)));
  CHECK(inside(*result, gp_Pnt(16.5, 0, 59)));
  CHECK(inside(*result, gp_Pnt(19.5, 0, 61)));
  CHECK(faces_from(*result, "F2:side0") == 1);
  CHECK(faces_from(*result, "F2:top") == 1);
}

void test_notch_through_a_drafted_rim() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 1.5;
  spec.c = 4;
  // The notch's centre on the rim, 0.18002 along it from the seam (at +X).
  const double at = 0.18002 / 1.5;
  const ShapePtr body =
      cut(*primitive(spec), *cylinder("F2", 1.5 * std::cos(at), 1.5 * std::sin(at), 2.5, 0.18, 2.0));
  const ShapePtr result = drafted(body, "F1:side0", "F1:bottom");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  const auto radius = [](double z) { return 1.5 - z * kSlope; };
  const double notch = integral([&](double z) { return overlap(radius(z), 0.18, 1.5); }, 2.5, 4.0, 20000);
  CHECK_NEAR_TOL(volume_of(*result), frustum(1.5, radius(4.0), 4.0) - notch, 1e-6);
  // In the notch, within the drafted side (1.353 from the axis at z = 2.8):
  // open; below it, solid.
  CHECK(!inside(*result, gp_Pnt(1.33 * std::cos(at), 1.33 * std::sin(at), 2.8)));
  CHECK(inside(*result, gp_Pnt(1.33 * std::cos(at), 1.33 * std::sin(at), 2.3)));
  CHECK(faces_from(*result, "F2:side0") >= 1);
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

void test_hole_through_a_drafted_spline_side() {
  ExtrudeSpec spec;
  spec.feature = "F2";
  spec.regions = {outline({{2, 0},
                           {1.51, 1.14},
                           {0, 1.35},
                           {-1.51, 1.14},
                           {-2, 0},
                           {-1.31, -0.986},
                           {0, -1.65},
                           {1.31, -0.986}})};
  spec.start = 0;
  spec.end = 2;
  const ShapePtr extruded = extrude(spec);
  const ShapePtr plain = drafted(extruded, "F2:side(c9)", "F2:start(r{c9})");
  CHECK(BRepCheck_Analyzer(plain->occt()).IsValid());
  // The hole's side reaches out to 1.9999 on the x axis.
  const ShapePtr body = cut(*extruded, *cylinder("F3", 1.8549, 0, 1, 0.145, 1.5));
  const ShapePtr result = drafted(body, "F2:side(c9)", "F2:start(r{c9})");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  // The hole takes out less than its whole volume (it breaks out through
  // the side, 1.9 from the axis at the top), and something.
  const double taken = volume_of(*plain) - volume_of(*result);
  CHECK(taken > 0.01);
  CHECK(taken < kPi * 0.145 * 0.145 * 1.0);
  CHECK(!inside(*result, gp_Pnt(1.85, 0, 1.5)));
  CHECK(inside(*result, gp_Pnt(1.85, 0, 0.5)));
  CHECK(faces_from(*result, "F3:side0") >= 1);
  CHECK(faces_from(*result, "F2:side(c9)") >= 1);
}

void test_notch_closed_by_a_widening_draft() {
  // The draft's 3 degrees from the pull direction widen the cone's top (its
  // side leans 18.4 degrees inward): the side grows out over the notch's
  // mouth, which would close it.
  const double at = 0.12 / 1.0;
  const ShapePtr body = cut(*cone("F1", 2, 1, 3), *cylinder("F2", std::cos(at), std::sin(at), 2, 0.12, 1.5));
  bool refused = false;
  try {
    drafted(body, "F1:side0", "F1:bottom");
  } catch (const std::exception& error) {
    refused = std::string(error.what()).find("would close it") != std::string::npos;
    if (!refused) {
      std::printf("  refused otherwise: %s\n", error.what());
    }
  }
  CHECK(refused);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_past_features) {
  test::guarded("boss over a cone's rim", test::test_boss_over_a_cone_rim);
  test::guarded("boss hanging over a drafted side", test::test_boss_hanging_over_a_drafted_side);
  test::guarded("notch through a drafted rim", test::test_notch_through_a_drafted_rim);
  test::guarded("hole through a drafted spline side", test::test_hole_through_a_drafted_spline_side);
  test::guarded("notch closed by a widening draft", test::test_notch_closed_by_a_widening_draft);
  if (test::failures == 0) {
    std::puts("test_draft_past_features: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
