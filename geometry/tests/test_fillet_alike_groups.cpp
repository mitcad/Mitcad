// SPDX-License-Identifier: MIT
// A fillet whose edges lie in groups the geometry kernel rounds apart, most
// of them alike (the copies of a pattern's rounding at its elements), the
// alike ones failing at their exact size (mitcad#3375). One group of each
// kind is tried alone first; where one fails, the groups are not tried all
// together (that try costs the kernel every group's failure) and are built
// one by one with the ways round a failure, the failed group first, as
// they were after the together try failed (mitcad#2161).
//
// The body: a plate 20 long (y) with eight ribs along y on its top, 4
// high: six 2 wide and 20 long, two 3 wide and 12 long (another kind).
// Both top edges of every rib rounded with 1 in one fillet: a 2 wide rib's
// top is taken away exactly (a full round, which the kernel does not build
// at its exact size), the 3 wide ribs' tops stay 1 wide. The check: one
// valid closed solid; the material each 3 wide rib loses exactly two
// rounding sections along its length; the whole fillet's loss that of the
// ribs rounded each on its own (within 1e-6).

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
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 20.0; // the plate's and the narrow ribs' length (y)
constexpr double kShort = 12.0;  // the wide ribs' length, about the plate's middle
constexpr double kTop = 9.0;     // the ribs' top (the plate 5 thick, the ribs 4 high)
constexpr double kRadius = 1.0;

struct Rib {
  double x0;
  double x1;
};
// Two 3 wide ribs among six 2 wide ones, all far apart.
const std::vector<Rib> kRibs = {{-70.0, -68.0}, {-55.0, -52.0}, {-40.0, -38.0}, {-25.0, -23.0},
                                {23.0, 25.0},   {38.0, 40.0},   {52.0, 55.0},   {68.0, 70.0}};

bool wide(const Rib& rib) { return rib.x1 - rib.x0 > 2.5; }

// The wide ribs are shorter, so that their edges are of another kind than
// the narrow ribs'.
double length_of(const Rib& rib) { return wide(rib) ? kShort : kLength; }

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
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-80, 0, 0), gp_Pnt(80, kLength, 5)).Shape();
  for (const Rib& rib : kRibs) {
    const double y0 = 0.5 * (kLength - length_of(rib));
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeBox(gp_Pnt(rib.x0, y0, 5),
                                                      gp_Pnt(rib.x1, y0 + length_of(rib), kTop))
                                      .Shape())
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

void test_alike_ribs_rounded_together_as_each_alone() {
  const ShapePtr body = ribbed();
  const double before = volume_of(body->occt());
  std::vector<int> every;
  for (int r = 0; r < static_cast<int>(kRibs.size()); ++r) {
    every.push_back(r);
  }
  const ShapePtr all = rounded(*body, every);
  CHECK(all != nullptr);
  if (!all) {
    return;
  }
  CHECK(closed_valid_solid(all->occt()));
  double alone = 0.0;
  for (const int r : every) {
    const ShapePtr one = rounded(*body, {r});
    CHECK(one != nullptr);
    if (!one) {
      return;
    }
    const double lost = before - volume_of(one->occt());
    // (The 3 wide ribs: two rounding sections, the square less the
    // quarter disc, along the length.)
    if (wide(kRibs[static_cast<std::size_t>(r)])) {
      CHECK_NEAR_TOL(lost, 2.0 * fillet_loss(kRadius) * kShort, 1e-6);
    }
    alone += lost;
  }
  CHECK_NEAR_TOL(before - volume_of(all->occt()), alone, 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_alike_groups) {
  test::guarded("test_alike_ribs_rounded_together_as_each_alone", test::test_alike_ribs_rounded_together_as_each_alone);
  if (test::failures == 0) {
    std::printf("test_fillet_alike_groups: all tests passed\n");
  }
  return test::failures == 0 ? 0 : 1;
}
