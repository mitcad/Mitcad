// SPDX-License-Identifier: MIT
// A ridge rounded with a ball wider than both of its slopes (mitcad#4033).
//
// A bar 100 wide (x from -50 to 50) and 30 high (y from -30 to 0), its
// ends slanted: z from y / 2 to 8 + y / 2 (8 long at its top, y = 0), its
// two top edges rounded with 15 first: a flat top 70 wide is left between
// the two roundings. On that top a roof stands, the whole flat top its
// foot, its ends the planes z = 0 and z = 8: the section (-35, 0),
// (35, 0), (0, 10), its two slopes 36.4 long meeting at the ridge at 148
// degrees, each going on concavely into an earlier rounding at its far
// edge. The ridge is then rounded with 129: the ball touches each slope
// 129 tan(theta) = 36.86 from the ridge (theta = atan(10 / 35), half the
// turn between them), past the slope's far edge. As the bodies stored in
// the files hold it, the rounding is tangent to the two slopes continued
// past their far edges, both slopes are taken away whole, and the earlier
// roundings, which stand above the slopes' planes there, are kept and cut
// the rounding (within a micrometre of the far edges). The rounding ends on
// the roof's end planes. The material taken away is the section between
// the two slopes and the rounding's arc, R^2 (tan theta - theta), along
// the 8 of the ridge.
//
// Past the far edges the slopes continued run on between the bar's slanted
// ends, not between the roof's end planes; built so, the geometry kernel
// ended the rounding on the bar's slanted ends and sheared the roof's ends
// (the volume the same). The roof's end planes are carried over the
// continuation (carry_end_planes) for the rounding.
//
// Built with the slopes continued past their far edges, the earlier
// roundings' material above the slopes' planes taken off as walls and put
// back afterwards (over_narrow_faces, put_walls_back). Before, each wall,
// lying wholly on the open side of the rounding's surface (which curves
// away under it past its contact), was taken for one the rounding comes
// out of again and cut away whole: nothing was put back, that way gave no
// body, and a later way built a rounding of another shape (on the design
// this case comes from, 767 mm³ taken away where the file takes 987).
//
// Checked: one valid closed solid, every face named, the rounding's face a
// cylinder of radius 129, the volume the exact one within 1e-6, nothing of
// the slopes left above the arc, the earlier roundings kept past the far
// edges, the roof's ends on z = 0 and z = 8 at the rounding's top.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The regions on the XY plane extruded along +Z from z = start to z = end
// (this program does not link the old suite's helpers).
ShapePtr prism_z(const std::string& feature, std::vector<Region> regions, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return mitcad::geometry::extrude(spec);
}

constexpr double kHalfWidth = 50.0; // the block's half width
constexpr double kDepth = 30.0;     // the block's height under its top
constexpr double kLength = 8.0;     // along z
constexpr double kFirst = 15.0;     // the top edges rounded first
constexpr double kRidge = 10.0;     // the ridge's height over the top
constexpr double kRadius = 129.0;   // the ridge rounded

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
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

// The name of the edge whose middle is at p (empty when none is).
std::string edge_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(shape.edge(i)))) {
      continue;
    }
    const BRepAdaptor_Curve curve(TopoDS::Edge(shape.edge(i)));
    if (curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p) < 1e-6) {
      return shape.edge_name(i);
    }
  }
  return {};
}

// A region of straight lines c<first>.. through the points (closed).
Region polygon(int first, const std::vector<gp_Pnt2d>& points) {
  Region region;
  Loop loop;
  std::string name = "r{";
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(first + static_cast<int>(i));
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
    name += (i == 0 ? "" : ",") + segment.name;
  }
  region.loops.push_back(loop);
  region.name = name + "}";
  return region;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

bool all_faces_named(const Shape& shape) {
  bool all = true;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (shape.face_names(f).empty()) {
      std::fprintf(stderr, "face %d has no name\n", f);
      all = false;
    }
  }
  return all;
}

int face_holding(const Shape& shape, const std::string& name) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& held : shape.face_names(f)) {
      if (held == name || held.compare(0, name.size() + 1, name + "#") == 0) {
        return f;
      }
    }
  }
  return -1;
}

void test_ridge_rounded_past_both_slopes() {
  const double foot = kHalfWidth - kFirst;
  // The bar: its section in the plane x = 0 (sketch x along z, sketch y
  // along y), swept along x.
  ExtrudeSpec bar;
  bar.feature = "F1";
  bar.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  bar.frame.x_axis = gp_Dir(0.0, 0.0, 1.0);
  bar.frame.y_axis = gp_Dir(0.0, 1.0, 0.0);
  bar.direction = gp_Dir(1.0, 0.0, 0.0);
  bar.start = -kHalfWidth;
  bar.end = kHalfWidth;
  bar.regions = {polygon(1, {gp_Pnt2d(-0.5 * kDepth, -kDepth), gp_Pnt2d(kLength - 0.5 * kDepth, -kDepth),
                             gp_Pnt2d(kLength, 0.0), gp_Pnt2d(0.0, 0.0)})};
  const ShapePtr block = mitcad::geometry::extrude(bar);
  const std::string left = edge_at(*block, gp_Pnt(-kHalfWidth, 0.0, 0.5 * kLength));
  const std::string right = edge_at(*block, gp_Pnt(kHalfWidth, 0.0, 0.5 * kLength));
  CHECK(!left.empty() && !right.empty());
  if (left.empty() || right.empty()) {
    return;
  }
  const ShapePtr rounded = fillet("F2", *block, {left, right}, kFirst);
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  const ShapePtr roof =
      prism_z("F3", {polygon(5, {gp_Pnt2d(-foot, 0.0), gp_Pnt2d(foot, 0.0), gp_Pnt2d(0.0, kRidge)})}, 0.0, kLength);
  const BooleanResult joined = boolean(BooleanOp::Join, {rounded.get()}, *roof);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = joined.pieces.front().shape;
  const std::string ridge = edge_at(*body, gp_Pnt(0.0, kRidge, 0.5 * kLength));
  CHECK(!ridge.empty());
  if (ridge.empty()) {
    return;
  }
  ShapePtr made;
  try {
    made = fillet("F4", *body, {ridge}, kRadius);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the ridge: fails: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& shape = made->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  CHECK(all_faces_named(*made));

  // The rounding: a cylinder of the radius about the line through the
  // ball's centre, (0, kRidge - kRadius / cos(theta)).
  const double theta = std::atan2(kRidge, foot);
  const double centre = kRidge - kRadius / std::cos(theta);
  const int rounding = face_holding(*made, "F4:fillet(" + ridge + ")");
  CHECK(rounding >= 0);
  if (rounding >= 0) {
    const BRepAdaptor_Surface surface(TopoDS::Face(made->face(rounding)));
    double worst = 0.0;
    for (int i = 0; i <= 10; ++i) {
      for (int j = 0; j <= 10; ++j) {
        const double u = surface.FirstUParameter() + (surface.LastUParameter() - surface.FirstUParameter()) * i / 10.0;
        const double v = surface.FirstVParameter() + (surface.LastVParameter() - surface.FirstVParameter()) * j / 10.0;
        const gp_Pnt p = surface.Value(u, v);
        worst = std::max(worst, std::abs(std::hypot(p.X(), p.Y() - centre) - kRadius));
      }
    }
    std::printf("the ridge: its rounding up to %.3g off the ball\n", worst);
    CHECK(worst < 1e-6);
  }

  // The section between the two slopes and the arc, along the ridge.
  const double before = volume_of(body->occt());
  const double after = volume_of(shape);
  const double exact = before - kLength * kRadius * kRadius * (std::tan(theta) - theta);
  std::printf("the ridge: volume %.6f -> %.6f, exact %.6f\n", before, after, exact);
  CHECK_NEAR_TOL(after, exact, 1e-6);

  // Nothing of the slopes left above the arc (at the middle of a slope:
  // the arc 1.36 below it), the material under the arc kept, and the
  // earlier roundings kept past the slopes' far edges, above their planes.
  const double half = 0.5 * kLength;
  const double arc_at_middle = centre + std::sqrt(kRadius * kRadius - 0.25 * foot * foot);
  CHECK(!inside(*made, gp_Pnt(0.5 * foot, arc_at_middle + 0.05, half)));
  CHECK(!inside(*made, gp_Pnt(-0.5 * foot, arc_at_middle + 0.05, half)));
  CHECK(inside(*made, gp_Pnt(0.5 * foot, arc_at_middle - 0.05, half)));
  CHECK(!inside(*made, gp_Pnt(0.0, centre + kRadius + 0.01, half)));
  CHECK(inside(*made, gp_Pnt(0.0, centre + kRadius - 0.01, half)));
  CHECK(inside(*made, gp_Pnt(foot + 1.0, -0.1, half)));
  CHECK(inside(*made, gp_Pnt(-foot - 1.0, -0.1, half)));
  // The roof's ends on its end planes at the rounding's top (sheared by the
  // bar's slanted ends, they would lie 2.4 from them there).
  const double top = centre + kRadius - 0.05;
  CHECK(inside(*made, gp_Pnt(0.0, top, 0.01)));
  CHECK(!inside(*made, gp_Pnt(0.0, top, -0.01)));
  CHECK(inside(*made, gp_Pnt(0.0, top, kLength - 0.01)));
  CHECK(!inside(*made, gp_Pnt(0.0, top, kLength + 0.01)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_ridge_past_slopes) {
  test::guarded("ridge rounded past both slopes", test::test_ridge_rounded_past_both_slopes);
  if (test::failures == 0) {
    std::puts("test_fillet_ridge_past_slopes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
