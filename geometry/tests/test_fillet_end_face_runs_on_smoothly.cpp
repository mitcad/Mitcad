// SPDX-License-Identifier: MIT
// A rounding that ends at a slant on an end face narrower than its section,
// where that face runs on without a crease into the next (mitcad#5977).
//
// Such an end face is a part of a smooth side, not a wall: the rounding
// rolls on over the side as the geometry kernel builds it. The fillet took
// it for a rounding run on past its chain's end into the material beyond
// (GitHub #722's block, geometry.fillet_end_beside_block) and built it again
// ended on the face's plane, at three reaches. On a design's core with
// three such edges that took 16 to 28 s and gave nothing, so that the
// rounding gave way at its share of the item's time.
//
// The body, 10 high, on this outline in (x, y): the front from (20, -20) to
// the origin, the end face on x = 0 from there up to y = w = 1, a hollow
// quarter round of radius R = 10 about (-10, 1) tangent to it, from (0, 1)
// to (-10, 11), then (-20, 11), (-20, 30), (10, 30), (40, 0) and back (the
// side at (20, -20) at right angles to the front). The front's top edge is
// rounded with r = 2. Its contact on the top lies r from the front, so it
// crosses x = 0 at y = r sqrt 2 = 2.83, past the end face's 1: the rounding
// ends partly on the end face and partly on the hollow.
//
// The body loses the integral over the distance s from the front (0 to r)
// of h(s) L(s): h(s) = r - sqrt(r^2 - (r - s)^2) the depth of the rounding
// there, L(s) the top's length along the front at s, from the side at
// (20, -20) to the end face or the hollow: 24.667781, where a rounding
// ended on x = 0 would take 24.662908. Checks: one valid closed solid
// without a note, that volume within 1e-5, and the rounding's face named
// after the edge. The ctest runs it with MITCAD_TRACE_END_PLANES set and
// fails on a build ended on an end plane ("end planes: try").

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHeight = 10.0;
constexpr double kWidth = 1.0;   // the end face's width w
constexpr double kHollow = 10.0; // the hollow's radius R
constexpr double kRounding = 2.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool one_closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

ShapePtr body_with_hollow() {
  const gp_Pnt2d origin(0.0, 0.0);
  const gp_Pnt2d strip_end(0.0, kWidth);
  const gp_Pnt2d hollow_end(-kHollow, kWidth + kHollow);
  const gp_Pnt2d left(-20.0, kWidth + kHollow);
  const gp_Pnt2d back_left(-20.0, 30.0);
  const gp_Pnt2d back_right(10.0, 30.0);
  const gp_Pnt2d right(40.0, 0.0);
  const gp_Pnt2d front_right(20.0, -20.0);
  Segment hollow;
  hollow.name = "c3[c2,c4]";
  hollow.kind = SegmentKind::Arc;
  hollow.center = gp_Pnt2d(-kHollow, kWidth);
  hollow.radius = kHollow;
  hollow.start_angle = 0.0;
  hollow.end_angle = 0.5 * kPi;
  hollow.start = strip_end;
  hollow.end = hollow_end;
  Region region;
  region.name = "r{c1[c8,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c7],c7[c6,c8],c8[c7,c1]}";
  Loop loop;
  loop.segments = {line("c1[c8,c2]", front_right, origin),    line("c2[c1,c3]", origin, strip_end),
                   hollow,                                    line("c4[c3,c5]", hollow_end, left),
                   line("c5[c4,c6]", left, back_left),        line("c6[c5,c7]", back_left, back_right),
                   line("c7[c6,c8]", back_right, right),      line("c8[c7,c1]", right, front_right)};
  region.loops.push_back(loop);
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = kHeight;
  return extrude(spec);
}

// The name of the front's top edge, from (20, -20, 10) to (0, 0, 10); empty
// where there is none.
std::string front_top_edge(const Shape& body) {
  const gp_Pnt a(20.0, -20.0, kHeight);
  const gp_Pnt b(0.0, 0.0, kHeight);
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(body.edge(e)));
    const gp_Pnt p = curve.Value(curve.FirstParameter());
    const gp_Pnt q = curve.Value(curve.LastParameter());
    if ((p.Distance(a) < 1e-7 && q.Distance(b) < 1e-7) || (p.Distance(b) < 1e-7 && q.Distance(a) < 1e-7)) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The top's length along the front at the distance s from it; `flat`: ended
// on the plane x = 0, the hollow left out.
double length_at(double s, bool flat) {
  const double sum = s * std::sqrt(2.0); // x + y there
  double y = sum;                        // on x = 0
  if (!flat && y > kWidth) {
    // The nearer point on the hollow's circle.
    const double c = sum + kHollow;
    const double half = 0.5 * (c + kWidth);
    y = half - std::sqrt(half * half - 0.5 * (c * c + kWidth * kWidth - kHollow * kHollow));
  }
  const double x = sum - y;
  return (y - x) / std::sqrt(2.0) + 20.0 * std::sqrt(2.0);
}

// The volume the rounding takes: with r - s = r sin t the depth is
// r (1 - cos t) and ds = r cos t dt; Simpson's rule on each side of the
// place where the end face ends.
double removed(bool flat) {
  const double r = kRounding;
  const double at_strip_end = std::asin((r - kWidth / std::sqrt(2.0)) / r);
  const auto value = [&](double t) {
    return r * (1.0 - std::cos(t)) * length_at(r - r * std::sin(t), flat) * r * std::cos(t);
  };
  const auto simpson = [&](double from, double to) {
    constexpr int kSteps = 2000;
    const double step = (to - from) / kSteps;
    double sum = value(from) + value(to);
    for (int i = 1; i < kSteps; ++i) {
      sum += (i % 2 == 1 ? 4.0 : 2.0) * value(from + step * i);
    }
    return sum * step / 3.0;
  };
  return simpson(0.0, at_strip_end) + simpson(at_strip_end, 0.5 * kPi);
}

void test_rounding_rolls_on_over_the_hollow() {
  const ShapePtr body = body_with_hollow();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string edge = front_top_edge(*body);
  CHECK(!edge.empty());
  if (edge.empty()) {
    return;
  }
  FilletSet set;
  set.edges = {edge};
  set.radius = kRounding;
  ShapePtr result;
  try {
    result = fillet("F2", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounding failed: %s\n", error.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(one_closed_solid(result->occt()));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  CHECK(result->notes().empty());
  const double lost = volume_of(body->occt()) - volume_of(result->occt());
  const double exact = removed(false);
  const double flat = removed(true);
  std::printf("the front's top edge rounded with %g: lost %.9f, exact %.9f (%.9f ended on x = 0)\n", kRounding, lost,
              exact, flat);
  // (The two ends told apart.)
  CHECK(std::abs(exact - flat) > 1e-4);
  CHECK_NEAR_TOL(lost, exact, 1e-5);
  bool named = false;
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      named = named || name.rfind("F2:fillet(", 0) == 0;
    }
  }
  CHECK(named);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_end_face_runs_on_smoothly) {
  test::guarded("test_rounding_rolls_on_over_the_hollow", test::test_rounding_rolls_on_over_the_hollow);
  if (test::failures == 0) {
    std::puts("test_fillet_end_face_runs_on_smoothly: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
