// SPDX-License-Identifier: MIT
// Points inside a solid by rays (`analysis_points_inside`, mitcad#4853).
//
// The import's region tests ask whether thousands of points are inside the
// replay's and the stored bodies; OCCT's solid classifier took milliseconds
// a point on a body with B-spline edges (where two holes meet), and a cut's
// regions on a 17-face part took 51 s. analysis_points_inside now casts rays
// from each point (an odd number of crossings is inside, two clean rays
// agreeing) and leaves to OCCT's classifier only the points the rays do not
// settle. Its answers must be the classifier's.
//
// Parts (one ctest each):
//   holes: an 80 x 64 x 45 mm block with a 30.1 mm bore along x and a 5 mm
//     hole along z through it (their meeting edges B-splines), and the same
//     block turned inside out (its faces reversed: every point that is not
//     on a face is the other way). A grid over the block and 2 mm around
//     it, its planes through the block's faces; the plane through the small
//     hole's axis across the bore, the axis and the hole's wall with points
//     1 um either side of it; points 1 um either side of the block's faces:
//     each point inside exactly where OCCT's classifier finds it inside
//     (within the solid's box: a point outside it is outside).

#include <chrono>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopAbs_State.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bridge/analysis.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_points_inside_rays.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The block with its two holes meeting inside it.
TopoDS_Shape block_with_holes() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 80.0, 64.0, 45.0).Shape();
  // A bore of 30.1 mm along x, through the block at mid-height.
  const TopoDS_Shape bore =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-5.0, 32.0, 22.5), gp_Dir(1.0, 0.0, 0.0)), 15.05, 90.0).Shape();
  // A hole of 5 mm along z, through the block and the bore's side.
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0, 22.5, -5.0), gp_Dir(0.0, 0.0, 1.0)), 2.5, 55.0).Shape();
  BRepAlgoAPI_Cut first(block, bore);
  CHECK(first.IsDone());
  BRepAlgoAPI_Cut second(first.Shape(), hole);
  CHECK(second.IsDone());
  return second.Shape();
}

std::vector<gp_Pnt> probe_points() {
  std::vector<gp_Pnt> out;
  // The grid: its planes through the block's faces (0 and the far side),
  // 2 mm outside them, and steps of 8, 4 and 3 mm between.
  const auto steps = [](double end, double step) {
    std::vector<double> at{-2.0};
    for (double v = 0.0; v <= end + 1e-9; v += step) {
      at.push_back(v);
    }
    at.push_back(end + 2.0);
    return at;
  };
  for (const double x : steps(80.0, 8.0)) {
    for (const double y : steps(64.0, 4.0)) {
      for (const double z : steps(45.0, 3.0)) {
        out.emplace_back(x, y, z);
      }
    }
  }
  // The plane through the small hole's axis across the bore, its axis and
  // its wall, and 1 um either side of the wall.
  for (double z = -2.0; z <= 47.0; z += 1.0) {
    for (double y = 18.0; y <= 48.0; y += 1.5) {
      out.emplace_back(20.0, y, z);
    }
    out.emplace_back(20.0, 22.5, z);
    out.emplace_back(20.0 + 2.5, 22.5, z);
    out.emplace_back(20.0 + 2.5 + 0.001, 22.5, z);
    out.emplace_back(20.0 + 2.5 - 0.001, 22.5, z);
  }
  // 1 um either side of the block's faces.
  for (double t = 1.0; t < 44.0; t += 3.0) {
    for (const double d : {0.001, -0.001}) {
      out.emplace_back(d, t, t);
      out.emplace_back(80.0 + d, t, t);
      out.emplace_back(t, d, t);
      out.emplace_back(t, 64.0 + d, t);
      out.emplace_back(t, t, d);
      out.emplace_back(t, t, 45.0 + d);
    }
  }
  return out;
}

// analysis_points_inside against OCCT's classifier on every probe point.
void compare(const TopoDS_Shape& shape, const char* what) {
  const std::vector<gp_Pnt> points = probe_points();
  std::vector<double> flat;
  flat.reserve(3 * points.size());
  for (const gp_Pnt& p : points) {
    flat.push_back(p.X());
    flat.push_back(p.Y());
    flat.push_back(p.Z());
  }
  const mitcad::geometry::Shape wrapped(shape);
  const auto started = std::chrono::steady_clock::now();
  const rust::Vec<bool> inside =
      mitcad::bridge::analysis_points_inside(wrapped, rust::Slice<const double>(flat.data(), flat.size()));
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
  CHECK(inside.size() == points.size());
  if (inside.size() != points.size()) {
    return;
  }
  BRepClass3d_SolidClassifier classifier(shape);
  // (A point outside the solid's box is outside, as analysis_points_inside
  // has always taken it, also for the solid turned inside out.)
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  std::size_t differ = 0;
  std::size_t in = 0;
  for (std::size_t k = 0; k < points.size(); ++k) {
    classifier.Perform(points[k], 1e-7);
    const bool wanted = !box.IsOut(points[k]) && classifier.State() == TopAbs_IN;
    in += wanted ? 1 : 0;
    if (inside[k] != wanted) {
      if (differ < 10) {
        std::fprintf(stderr, "points_inside_rays: %s: point (%.4f, %.4f, %.4f): %s, the classifier: %s\n", what,
                     points[k].X(), points[k].Y(), points[k].Z(), inside[k] ? "inside" : "not inside",
                     wanted ? "inside" : "not inside");
      }
      ++differ;
    }
  }
  std::printf("points_inside_rays: %s: %zu points, %zu inside, %zu differ from the classifier, %.2f s\n", what,
              points.size(), in, differ, seconds);
  CHECK(differ == 0);
  // Both ways round: some points inside, some not.
  CHECK(in > 0);
  CHECK(in < points.size());
}

void test_holes() {
  const TopoDS_Shape shape = block_with_holes();
  compare(shape, "block with holes");
  compare(shape.Reversed(), "the block turned inside out");
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(points_inside_rays) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "holes") {
    test_holes();
  } else {
    std::fprintf(stderr, "usage: points_inside_rays holes\n");
    return 2;
  }
  if (failures == 0) {
    std::printf("points_inside_rays: %s: all checks passed\n", part.c_str());
  }
  return failures == 0 ? 0 : 1;
}
