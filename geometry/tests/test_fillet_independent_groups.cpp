// SPDX-License-Identifier: MIT
// What tells the groups of a fillet's edges apart that the geometry kernel
// rounds each on its own (mitcad#2161, mitcad#7266): the distance between two
// contours on one face is measured only where their boxes lie within the
// roundings' reach of each other. On a gear with both side faces' outlines
// rounded, the distance between the two ends of every flank was measured.
//
// The body: a plate with three ribs along y on its top, 20 long and 4
// high: two 3 wide and one 2 wide between them, the top edges of the wide
// ones rounded with 1 in one fillet, and those of the narrow one. The check:
// one valid closed solid, and the material each 3 wide rib loses exactly two
// rounding sections along its length.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "../src/dressup_words.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 20.0; // the ribs' length (y)
constexpr double kTop = 9.0;     // the ribs' top (the plate 5 thick, the ribs 4 high)
constexpr double kRadius = 1.0;

struct Rib {
  double x0;
  double x1;
};
const std::vector<Rib> kRibs = {{-40.0, -37.0}, {-1.0, 1.0}, {37.0, 40.0}};

// The body with its faces named N1, N2, ... in TopExp order.
ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

double volume_of(const TopoDS_Shape& shape) { return mitcad::analysis::physical_properties(shape).volume; }

bool closed_valid_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1 && BRepCheck_Analyzer(shape).IsValid();
}

// The plate with the ribs.
ShapePtr ribbed() {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-60, 0, 0), gp_Pnt(60, kLength, 5)).Shape();
  for (const Rib& rib : kRibs) {
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeBox(gp_Pnt(rib.x0, 0, 5), gp_Pnt(rib.x1, kLength, kTop)).Shape())
               .Shape();
  }
  return named(body);
}

// The names of the top edges of the ribs `which` (indices into kRibs).
std::vector<std::string> top_edges(const Shape& body, const std::vector<int>& which) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(body.edge(e), first, last);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt m = curve->Value(0.5 * (first + last));
    if (std::abs(m.Z() - kTop) > 1e-6 || std::abs(m.Y() - 0.5 * kLength) > 1e-6) {
      continue;
    }
    for (const int r : which) {
      const Rib& rib = kRibs[static_cast<std::size_t>(r)];
      if (std::abs(m.X() - rib.x0) < 1e-6 || std::abs(m.X() - rib.x1) < 1e-6) {
        names.push_back(body.edge_name(e));
      }
    }
  }
  return names;
}

// The ribs `which` rounded in one fillet; null when it fails.
ShapePtr rounded(const Shape& body, const std::vector<int>& which) {
  FilletSet set;
  set.edges = top_edges(body, which);
  set.radius = kRadius;
  CHECK(set.edges.size() == 2 * which.size());
  try {
    return fillet("R", body, {set}, true);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "fillet of ribs %zu: %s\n", which.size(), error.what());
    return nullptr;
  }
}

// The two 3 wide ribs: each top's edges lie 3 apart, their roundings reach 2
// together, so no distance is measured, and every edge is rounded. The
// 2 wide rib's edges lie just within that reach: theirs is measured.
void test_no_distance_between_contours_out_of_reach() {
  const ShapePtr body = ribbed();
  const double before = volume_of(body->occt());
  const int none = detail::contour_distances();
  const ShapePtr wide = rounded(*body, {0, 2});
  CHECK(detail::contour_distances() == none);
  CHECK(wide != nullptr);
  if (wide) {
    CHECK(closed_valid_solid(wide->occt()));
    CHECK_NEAR_TOL(before - volume_of(wide->occt()), 4.0 * fillet_loss(kRadius) * kLength, 1e-6);
  }
  CHECK(rounded(*body, {1}) != nullptr);
  CHECK(detail::contour_distances() > none);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_independent_groups) {
  test::guarded("test_no_distance_between_contours_out_of_reach",
                test::test_no_distance_between_contours_out_of_reach);
  if (test::failures == 0) {
    std::printf("test_fillet_independent_groups: all tests passed\n");
  }
  return test::failures == 0 ? 0 : 1;
}
