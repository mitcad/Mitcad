// SPDX-License-Identifier: MIT
// A rounding wider than the narrow strip beside its edge, whose ball rolls
// on the strip's far edge where a knuckle or a wall rises from it
// (mitcad#4196: a reported cover's Fillet13, rebuilt from its numbers).
//
// A tab x -4 to 0, y 0 to L (L = 19.6222), z 0 to 42.15, its two front
// vertical edges (x 0, y 0 and y L) rounded with 1 first. Along its top a
// knuckle, a rod of radius 1.8 about the line x -2, z 42.15, runs from
// y -0.2 to L + 0.2 (or a wall, x -4 to -0.2, rises 3 above it): the tab's top
// is left a strip 0.2 wide (x -0.2 to 0), bounded by the front top edge
// (x 0, y 1 to L - 1), the two arcs where the strip's plane cuts the
// earlier roundings (each 0.6 along y), and its far edge (x -0.2, y 0.4 to
// L - 0.4), where the knuckle rises square to the strip. The front top edge
// and the two arcs, a tangent chain, are rounded with 26.5. The ball cannot
// touch the strip (it would reach 26.5 along it) nor the knuckle (its plane
// at the far edge runs parallel to the front), so it rolls on the front
// and on the strip's far edge: in the section across the edge, its centre
// lies at x -26.5, z 42.15 - h, h = sqrt(26.5^2 - 26.3^2), the rounding the
// arc from its contact (0, 42.15 - h) to the far edge (-0.2, 42.15). The
// strip is taken away whole, the rounding runs on over the earlier
// roundings as far as the strip reaches. The volume taken away: the
// section between the front, the strip and the arc along the front top
// edge, and at each end the part of it in front of the earlier rounding
// (integrated along y).
//
// Before, the rounding failed: the kernel stopped where the ball rolls on
// the far edge, and the strip's plane continued past it ran into the
// knuckle (the import fell back after about a minute of tries).
//
// Each: one valid closed solid without a note, the rounding's face named
// after the front top edge, a cylinder of radius 26.5 about the exact
// centre line, no face left on the strip's plane in front of the knuckle,
// and the volume the exact one within 1e-7.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Cylinder.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 19.6222; // the tab along y
constexpr double kTop = 42.15;      // the tab's top
constexpr double kDepth = 4.0;      // the tab along x, behind the front
constexpr double kCorner = 1.0;     // the earlier roundings of its front corners
constexpr double kRod = 1.8;        // the knuckle's radius
constexpr double kWidth = 0.2;      // the strip left in front of it
constexpr double kRadius = 26.5;    // the rounding

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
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

gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// The edge whose middle is at (x, y, z), its name; empty if none.
std::string edge_at(const Shape& body, double x, double y, double z) {
  for (int e = 0; e < body.edge_count(); ++e) {
    if (middle_of(body.edge(e)).Distance(gp_Pnt(x, y, z)) < 1e-6) {
      return body.edge_name(e);
    }
  }
  return {};
}

// The tab with its front corners rounded and the knuckle (or the wall)
// joined along its top.
ShapePtr tab(bool knuckle) {
  ExtrudeSpec block;
  block.feature = "F1";
  block.regions = {rectangle_region(-kDepth, 0, kDepth, kLength)};
  block.direction = gp_Dir(0, 0, 1);
  block.start = 0.0;
  block.end = kTop;
  const ShapePtr base = extrude(block);
  const std::string left = edge_at(*base, 0, 0, 0.5 * kTop);
  const std::string right = edge_at(*base, 0, kLength, 0.5 * kTop);
  CHECK(!left.empty() && !right.empty());
  const ShapePtr rounded = fillet("F2", *base, {left, right}, kCorner);
  ExtrudeFeatureSpec rise;
  rise.feature = "F3";
  // In the plane y = -0.2: x along the frame's y, z along its x.
  rise.frame.origin = gp_Pnt(0, knuckle ? -0.2 : 0.0, 0);
  rise.frame.x_axis = gp_Dir(0, 0, 1);
  rise.frame.y_axis = gp_Dir(1, 0, 0);
  rise.direction = gp_Dir(0, 1, 0);
  if (knuckle) {
    rise.regions = {circle_region(kTop, -kWidth - kRod, kRod)};
    rise.side1.distance = kLength + 0.4;
  } else {
    rise.regions = {rectangle_region(kTop - 1.0, -kDepth, 4.0, kDepth - kWidth)};
    rise.side1.distance = kLength;
  }
  const ShapePtr added = extrude_feature(rise);
  return boolean(BooleanOp::Join, {rounded.get()}, *added).pieces.at(0).shape;
}

// The section's area between the arc and the plane x = m (m from -0.2 at
// the far edge to 0 at the front), as the earlier rounding leaves it at
// one place along y: the arc x(t) = -R + sqrt(R^2 - t^2), t up from the
// ball's centre, from t_m (where x = m) to h (the top).
double area_in_front_of(double m) {
  const double r = kRadius;
  const double h = std::sqrt(r * r - (r - kWidth) * (r - kWidth));
  const double tm = std::sqrt(std::max(0.0, r * r - (r + m) * (r + m)));
  const auto f = [r](double t) { return 0.5 * t * std::sqrt(r * r - t * t) + 0.5 * r * r * std::asin(t / r); };
  return (m + r) * (h - tm) - (f(h) - f(tm));
}

// The volume the rounding takes away: the whole section along the front top
// edge, and at each end the part in front of the earlier rounding
// (Simpson's rule along y over the 0.6 where the strip runs round it).
double removed() {
  const double reach = std::sqrt(kCorner * kCorner - (kCorner - kWidth) * (kCorner - kWidth));
  const int steps = 20000;
  const double step = reach / steps;
  double end = 0.0;
  for (int i = 0; i <= steps; ++i) {
    const double d = kCorner - reach + i * step; // from the end face, along y
    const double m = -kCorner + std::sqrt(std::max(0.0, kCorner * kCorner - (kCorner - d) * (kCorner - d)));
    const double weight = (i == 0 || i == steps) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    end += weight * area_in_front_of(std::min(0.0, m));
  }
  end *= step / 3.0;
  return area_in_front_of(0.0) * (kLength - 2.0 * kCorner) + 2.0 * end;
}

void rounded(bool knuckle) {
  const ShapePtr body = tab(knuckle);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::string front = edge_at(*body, 0, 0.5 * kLength, kTop);
  CHECK(!front.empty());
  // The strip's other edges: the two arcs from the front top edge's ends.
  std::vector<std::string> edges{front};
  for (int e = 0; e < body->edge_count(); ++e) {
    const TopoDS_Edge& edge = body->edge(e);
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_Circle && std::abs(a.Z() - kTop) < 1e-9 &&
        std::abs(b.Z() - kTop) < 1e-9 && std::min(a.X(), b.X()) > -kWidth - 1e-9) {
      edges.push_back(body->edge_name(e));
    }
  }
  CHECK(edges.size() == 3);
  ShapePtr made;
  try {
    made = fillet("F4", *body, edges, kRadius);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: fails: %s\n", knuckle ? "knuckle" : "wall", error.what());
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
  for (const std::string& note : made->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", knuckle ? "knuckle" : "wall", note.c_str());
  }
  CHECK(made->notes().empty());
  // The rounding: named after the front top edge, a cylinder of 26.5 about
  // the ball's centre line.
  const double h = std::sqrt(kRadius * kRadius - (kRadius - kWidth) * (kRadius - kWidth));
  bool named = false;
  bool strip_left = false;
  for (int f = 0; f < made->face_count(); ++f) {
    const BRepAdaptor_Surface surface(made->face(f));
    for (const std::string& name : made->face_names(f)) {
      if (name.rfind("F4:fillet(" + front + ")", 0) != 0) {
        continue;
      }
      named = true;
      CHECK(surface.GetType() == GeomAbs_Cylinder);
      if (surface.GetType() == GeomAbs_Cylinder) {
        const gp_Cylinder cylinder = surface.Cylinder();
        const gp_Lin axis(cylinder.Axis());
        std::printf("%s: rounding radius %.9f, axis at distance %.3g from the exact one\n",
                    knuckle ? "knuckle" : "wall", cylinder.Radius(),
                    axis.Distance(gp_Pnt(-kRadius, 0.0, kTop - h)));
        CHECK_NEAR(cylinder.Radius(), kRadius);
        CHECK(std::abs(std::abs(axis.Direction().Y()) - 1.0) < 1e-9);
        CHECK(axis.Distance(gp_Pnt(-kRadius, 0.0, kTop - h)) < 1e-7);
      }
    }
    // (No face of the strip left: on the top's plane, in front of the far
    // edge.)
    if (surface.GetType() == GeomAbs_Plane && std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) < 1e-9) {
      Bnd_Box box;
      BRepBndLib::Add(made->face(f), box);
      double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
      box.Get(x0, y0, z0, x1, y1, z1);
      strip_left = strip_left || (std::abs(z1 - kTop) < 1e-6 && x1 > -kWidth + 1e-6);
    }
  }
  CHECK(named);
  CHECK(!strip_left);
  const double before = volume_of(body->occt());
  const double after = volume_of(shape);
  const double exact = before - removed();
  std::printf("%s: volume %.9f -> %.9f, exact %.9f\n", knuckle ? "knuckle" : "wall", before, after, exact);
  CHECK_NEAR_TOL(after, exact, 1e-7);
}

void knuckle() { rounded(true); }
void wall() { rounded(false); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_rolled_on_far_edge) {
  test::guarded("strip before a knuckle rounded with 26.5", test::knuckle);
  test::guarded("strip before a wall rounded with 26.5", test::wall);
  if (test::failures == 0) {
    std::puts("test_fillet_rolled_on_far_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
