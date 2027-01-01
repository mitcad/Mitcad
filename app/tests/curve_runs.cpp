// SPDX-License-Identifier: MIT
// A construction curve behind faces (mitcad#8053, view/HiddenEdgeLines.hpp):
// its polygon's short edges are one line for the dashes, which else start
// anew at each and draw it solid; two separate runs stay two, also where one
// starts at the other's end; all of it where the curve is placed.
#include "view/HiddenEdgeLines.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRep_Builder.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "view/AnchoredDashes.hpp"

namespace {

int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "curve_runs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

// Along X from `start`, in `count` edges 1 mm long.
TopoDS_Shape polygon(double start, int count) {
  BRepBuilderAPI_MakePolygon made;
  for (int i = 0; i <= count; ++i) {
    made.Add(gp_Pnt(start + i, 0.0, 0.0));
  }
  return made.Wire();
}

} // namespace

MITCAD_BUNDLED_TEST(curve_runs) {
  TopoDS_Compound curve;
  BRep_Builder builder;
  builder.MakeCompound(curve);
  builder.Add(curve, polygon(0.0, 20));
  builder.Add(curve, polygon(20.0, 10)); // from the first one's end
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, 5.0));
  const std::vector<std::vector<gp_Pnt>> runs = mitcad::connectedPolylines(curve.Moved(TopLoc_Location(up)));
  CHECK(runs.size() == 2);
  if (runs.size() == 2) {
    CHECK(runs[0].size() == 21 && runs[1].size() == 11);
    CHECK(runs[0].back().Distance(gp_Pnt(20.0, 0.0, 5.0)) < 1e-9);
    CHECK(runs[1].front().Distance(gp_Pnt(20.0, 0.0, 5.0)) < 1e-9);
    // 5 of every 8 mm drawn: 0 to 5, 8 to 13 and 16 to 20.
    std::vector<gp_Pnt> dashes;
    mitcad::appendAnchoredDashes(runs[0], 8.0, 5.0 / 8.0, dashes);
    double drawn = 0.0;
    for (std::size_t i = 1; i < dashes.size(); i += 2) {
      drawn += dashes[i - 1].Distance(dashes[i]);
    }
    CHECK(std::abs(drawn - 14.0) < 1e-9);
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("curve runs: ok\n");
  return 0;
}
