// SPDX-License-Identifier: MIT
// A tangent fillet set's tangency weight (mitcad#4862): a weight other than
// 1 makes the cross-section the conic through the rolling ball's contact
// points, tangent to both faces, whose middle weight is the weight times
// the circular arc's (sin(phi / 2), phi the angle at the corner the faces'
// tangents meet in): the weighted roundings stored in `.f3d` designs. A
// block 60 x 40 x 20, its top front edge rounded 3: at weight 1 OCCT's
// rolling ball; at 2 and 0.5 the conic, built on the bevels of a chamfer.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// The name of the body's edge whose middle (by parameter) lies nearest to p.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  return best;
}

// The middle weight of the conic at a right angle edge: the weight times
// sin(45 degrees).
double middle_weight(double weight) { return weight * std::sin(kPi / 4.0); }

// The area between a right angle corner and the conic of contact distance
// d and middle weight w (corner at the origin, from (0, d) to (d, 0)), by
// the shoelace sum over many points of the rational quadratic Bezier.
double removed_area(double d, double w) {
  const int steps = 20000;
  double twice = 0.0;
  double x0 = 0.0;
  double y0 = d;
  for (int k = 1; k <= steps; ++k) {
    const double t = static_cast<double>(k) / steps;
    const double b0 = (1 - t) * (1 - t);
    const double b1 = 2 * t * (1 - t) * w;
    const double b2 = t * t;
    const double sum = b0 + b1 + b2;
    // Poles (0, d), (0, 0) and (d, 0).
    const double x = b2 * d / sum;
    const double y = b0 * d / sum;
    twice += x0 * y - x * y0;
    x0 = x;
    y0 = y;
  }
  // The polygon closes through the corner (0, 0): those sides add nothing.
  return std::abs(twice) / 2.0;
}

ShapePtr round_top_front(const Shape& block, double weight) {
  FilletSet set;
  set.edges = {edge_near(block, gp_Pnt(30, 0, 20))};
  set.size = FilletSize::Constant;
  set.radius = 3;
  set.weight = weight;
  set.tangent_chain = false;
  return mitcad::geometry::fillet("F2", block, std::vector<FilletSet>{set});
}

// Where the point at `s` from the edge's corner along the bisector of its
// faces lies: the conic crosses it at 3 sqrt(2) / (2 + 2 w).
TopAbs_State along_bisector(const Shape& body, double s) {
  const double step = s / std::sqrt(2.0);
  BRepClass3d_SolidClassifier classifier(body.occt(), gp_Pnt(30, step, 20 - step), 1e-7);
  return classifier.State();
}

void test_weighted_tangent_rounding_is_the_conic() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 20)).Shape(), "F1", 0);
  for (const double weight : {1.0, 2.0, 0.5}) {
    ShapePtr rounded;
    try {
      rounded = round_top_front(*block, weight);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the tangent rounding at weight %g failed: %s\n", weight, error.what());
      CHECK(false);
      continue;
    }
    CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
    const double w = middle_weight(weight);
    // At weight 1 the conic is the circular arc: 9 (1 - pi / 4) removed.
    if (weight == 1.0) {
      CHECK_NEAR_TOL(removed_area(3.0, w), 9.0 * (1.0 - kPi / 4.0), 1e-7);
    }
    CHECK_NEAR_TOL(volume_of(*rounded), 48000.0 - 60.0 * removed_area(3.0, w), 1e-6);
    // The cross-section's middle point, between the contact lines at 3.
    const double crossing = 3.0 * std::sqrt(2.0) / (2.0 + 2.0 * w);
    CHECK(along_bisector(*rounded, crossing - 0.01) == TopAbs_OUT);
    CHECK(along_bisector(*rounded, crossing + 0.01) == TopAbs_IN);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_weighted_tangent) {
  test::guarded("test_weighted_tangent_rounding_is_the_conic", test::test_weighted_tangent_rounding_is_the_conic);
  if (test::failures == 0) {
    std::puts("test_fillet_weighted_tangent: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
