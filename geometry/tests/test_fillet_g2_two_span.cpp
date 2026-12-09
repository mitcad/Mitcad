// SPDX-License-Identifier: MIT
// The G2 cross-section of two quartic spans (mitcad#3878): the shape of the
// curvature continuous roundings stored in `.f3d` designs. The reported
// case: a block 60 x 40 x 20, its top front edge rounded 3 with curvature
// continuity at tangency weight 1 (stored body 47909.149 mm³) and 2
// (47977.676 mm³). MitCad's quintic, the default, removes 73.7 mm³ at
// weight 1 where the stored rounding removes 90.85.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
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

constexpr double kPi = 3.14159265358979323846;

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

// The area between a right angle corner and the two-span cross-section of
// contact distance d at weight w, written out: the B-spline of degree 4
// with the knots 0, 0.5, 1 whose inner poles lie w pi d / 16 and
// d / 4 + 5/3 of that from the contact points (the stored poles), its area
// by the shoelace sum over many points.
double removed_area(double d, double w) {
  const double a = w * kPi * d / 16.0;
  const double b = d / 4.0 + 5.0 / 3.0 * a;
  // Corner at the origin; the curve from (0, d) to (d, 0).
  const double px[6] = {0, 0, 0, d - b, d - a, d};
  const double py[6] = {d, d - a, d - b, 0, 0, 0};
  const double knots[11] = {0, 0, 0, 0, 0, 0.5, 1, 1, 1, 1, 1};
  const auto basis = [&](int i, double u) {
    // Cox-de Boor of degree 4, the last span closed at u = 1.
    double n[11] = {};
    for (int j = 0; j < 10; ++j) {
      n[j] = (knots[j] <= u && u < knots[j + 1]) || (u >= 1.0 && knots[j] < 1.0 && knots[j + 1] >= 1.0) ? 1.0 : 0.0;
    }
    for (int p = 1; p <= 4; ++p) {
      for (int j = 0; j + p < 10; ++j) {
        double left = 0.0;
        double right = 0.0;
        if (knots[j + p] > knots[j]) {
          left = (u - knots[j]) / (knots[j + p] - knots[j]) * n[j];
        }
        if (knots[j + p + 1] > knots[j + 1]) {
          right = (knots[j + p + 1] - u) / (knots[j + p + 1] - knots[j + 1]) * n[j + 1];
        }
        n[j] = left + right;
      }
    }
    return n[i];
  };
  const int steps = 20000;
  double twice = 0.0;
  double x0 = 0.0;
  double y0 = 0.0;
  for (int k = 0; k <= steps; ++k) {
    const double u = static_cast<double>(k) / steps;
    double x = 0.0;
    double y = 0.0;
    for (int i = 0; i < 6; ++i) {
      x += basis(i, u) * px[i];
      y += basis(i, u) * py[i];
    }
    if (k > 0) {
      twice += x0 * y - x * y0;
    }
    x0 = x;
    y0 = y;
  }
  // The polygon closes through the corner (0, 0): those two sides add
  // nothing.
  return std::abs(twice) / 2.0;
}

ShapePtr round_top_front(const Shape& block, double weight, bool two_span) {
  FilletSet set;
  set.edges = {edge_near(block, gp_Pnt(30, 0, 20))};
  set.size = FilletSize::Constant;
  set.radius = 3;
  set.curvature = true;
  set.weight = weight;
  set.two_span = two_span;
  set.tangent_chain = false;
  return mitcad::geometry::fillet("F2", block, std::vector<FilletSet>{set});
}

void test_two_span_matches_the_stored_roundings() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 20)).Shape(), "F1", 0);
  const std::pair<double, double> cases[] = {{1.0, 47909.149}, {2.0, 47977.676}};
  for (const auto& [weight, stored] : cases) {
    ShapePtr rounded;
    try {
      rounded = round_top_front(*block, weight, true);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the two-span G2 rounding at weight %g failed: %s\n", weight, error.what());
      CHECK(false);
      continue;
    }
    CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
    const double expected = 48000.0 - 60.0 * removed_area(3.0, weight);
    CHECK_NEAR_TOL(volume_of(*rounded), expected, 1e-6);
    // The stored body of the reported design (its volume to 1e-3 mm³).
    CHECK_NEAR_TOL(volume_of(*rounded), stored, 1e-7);
  }
  // MitCad's quintic (the default) differs: it removes 17 mm³ less.
  const ShapePtr quintic = round_top_front(*block, 1.0, false);
  CHECK(std::abs(volume_of(*quintic) - 47909.149) > 10.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_g2_two_span) {
  test::guarded("test_two_span_matches_the_stored_roundings", test::test_two_span_matches_the_stored_roundings);
  if (test::failures == 0) {
    std::puts("test_fillet_g2_two_span: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
