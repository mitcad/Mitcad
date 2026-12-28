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
//     (within the solid's box: a point outside it is outside). Asked again,
//     each point twice in a row, the answers are the same (the kept ones,
//     mitcad#7239). Rays are cast on each block, so that the classifier is
//     not compared with itself (mitcad#7499). The same on the block with
//     edges of 0.01 mm tolerance, at points within that of an edge (on the
//     solid to the classifier, however the rays cross it) and just past it.
//   free_form: both blocks with every surface made a B-spline, on a coarse
//     grid off the faces: again the classifier's answers, most points told
//     by short segments to the points before them and not by endless rays,
//     which are dear on free-form faces (mitcad#7456), nor all of them by
//     OCCT's classifier.

#include <chrono>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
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

// A coarse grid through the block and past it, none of its points on a face.
std::vector<gp_Pnt> coarse_points() {
  std::vector<gp_Pnt> out;
  for (double x = -1.3; x < 82.0; x += 8.1) {
    for (double y = -1.2; y < 66.0; y += 7.1) {
      for (double z = -1.1; z < 47.0; z += 5.3) {
        out.emplace_back(x, y, z);
      }
    }
  }
  return out;
}

// analysis_points_inside against OCCT's classifier on every one of `points`.
void compare(const TopoDS_Shape& shape, const std::vector<gp_Pnt>& points, const char* what) {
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
  std::vector<double> twice;
  twice.reserve(2 * flat.size());
  for (const gp_Pnt& p : points) {
    for (int k = 0; k < 2; ++k) {
      twice.push_back(p.X());
      twice.push_back(p.Y());
      twice.push_back(p.Z());
    }
  }
  const rust::Vec<bool> again =
      mitcad::bridge::analysis_points_inside(wrapped, rust::Slice<const double>(twice.data(), twice.size()));
  CHECK(again.size() == twice.size() / 3);
  std::size_t changed = 0;
  for (std::size_t k = 0; k < again.size(); ++k) {
    changed += again[k] != inside[k / 2] ? 1 : 0;
  }
  CHECK(changed == 0);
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
  const auto compare_by_rays = [](const TopoDS_Shape& shape, const std::vector<gp_Pnt>& points, const char* what) {
    const std::size_t before = mitcad::bridge::analysis_endless_rays();
    compare(shape, points, what);
    const std::size_t rays = mitcad::bridge::analysis_endless_rays() - before;
    std::printf("points_inside_rays: %s: %zu endless rays\n", what, rays);
    // (None: the classifier told every point.)
    CHECK(rays > 0);
  };
  const TopoDS_Shape shape = block_with_holes();
  compare_by_rays(shape, probe_points(), "block with holes");
  compare_by_rays(shape.Reversed(), probe_points(), "the block turned inside out");

  const TopoDS_Shape tolerant = block_with_holes();
  BRep_Builder builder;
  for (TopExp_Explorer it(tolerant, TopAbs_EDGE); it.More(); it.Next()) {
    builder.UpdateEdge(TopoDS::Edge(it.Current()), 0.01);
  }
  for (TopExp_Explorer it(tolerant, TopAbs_VERTEX); it.More(); it.Next()) {
    builder.UpdateVertex(TopoDS::Vertex(it.Current()), 0.01);
  }
  std::vector<gp_Pnt> points = coarse_points();
  // Off the block's edge along x, into the material.
  for (double x = 30.5; x < 80.0; x += 7.0) {
    for (const double off : {0.004, 0.02}) {
      points.emplace_back(x, off, off);
    }
  }
  compare_by_rays(tolerant, points, "the block with tolerant edges");
}

void test_free_form() {
  const TopoDS_Shape shape = BRepBuilderAPI_NurbsConvert(block_with_holes(), true).Shape();
  const std::vector<gp_Pnt> points = coarse_points();
  const std::size_t before = mitcad::bridge::analysis_endless_rays();
  compare(shape, points, "free-form block");
  compare(shape.Reversed(), points, "the free-form block turned inside out");
  const std::size_t rays = mitcad::bridge::analysis_endless_rays() - before;
  std::printf("points_inside_rays: free-form blocks: %zu endless rays for %zu points\n", rays, 2 * points.size());
  // (None: OCCT's classifier told every point, as when no solid was taken as
  // closed. Two or more a point: no segment told one.)
  CHECK(rays > 0);
  CHECK(rays < points.size());
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(points_inside_rays) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "holes") {
    test_holes();
  } else if (part == "free_form") {
    test_free_form();
  } else {
    std::fprintf(stderr, "usage: points_inside_rays holes|free_form\n");
    return 2;
  }
  if (failures == 0) {
    std::printf("points_inside_rays: %s: all checks passed\n", part.c_str());
  }
  return failures == 0 ? 0 : 1;
}
