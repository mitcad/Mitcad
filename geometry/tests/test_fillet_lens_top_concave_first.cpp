// SPDX-License-Identifier: MIT
// Both edges of a lens-shaped top narrower than their rounding (mitcad#3375):
// a fin on a nut, its top 0.538 wide between the nut's cylinder (a concave
// edge) and the fin's own side (a convex one), the two edges meeting at the
// lens's tips. Rounded with 2 in one fillet, the concave edge goes first,
// its ball rolling on the top's far edge, then the edge it leaves along the
// fin's side, from tip to tip: an S-shaped section. The geometry kernel does
// not build the two in one operation; each step it builds (port patches
// 3375, geometry.port.3375, whose body this is).
//
// 1. One fin, its top's two edges in one set: one valid closed solid, and
//    the convex edge's rounding takes away 0.11556 mm3 of the body with the
//    concave one alone.
// 2. One fin with its top's two edges and its foot's two (a lens too, whose
//    concave edge the kernel does not build alone and whose two edges it
//    does), and two such fins far apart: the copies of a pattern. One valid
//    closed solid each, and every fin with the same faces, by their areas:
//    the top's convex rounding is the S-shaped one of the concave edge
//    first, 4.17 and 3.48 mm2 in the body the test is made after. (All
//    four edges of one fin in the kernel's single build give the top the
//    foot's two joined roundings instead, 4.85 and 3.92 mm2, and leave
//    1.33 mm2 of another face; two fins got the S-shape, so that a fin's
//    top depended on what else the fillet rounded.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Geom_Curve.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/geometry/dressup.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kDegree = 3.14159265358979323846 / 180.0;
constexpr double kNutRadius = 25.0;
constexpr double kFinRadius = 5.18535;
constexpr double kFinAxis = 25.538 - kFinRadius; // from the nut's axis
constexpr double kTop = 41.432;
constexpr double kFoot = kTop - 20.0;
constexpr double kRadius = 2.0;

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

// The middle of an edge's parameter range; false for one without a curve.
bool middle_of(const TopoDS_Edge& edge, gp_Pnt& middle) {
  double first = 0.0, last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull()) {
    return false;
  }
  middle = curve->Value(0.5 * (first + last));
  return true;
}

// The nut (a cylinder, its top edge rounded with 5) with a fin on its side
// at each of the angles (degrees), the faces named N1, N2, ...
ShapePtr nut_with_fins(const std::vector<double>& angles) {
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 18.432), gp::DZ()), kNutRadius, 28.929).Shape();
  BRepFilletAPI_MakeFillet rim(cylinder);
  for (TopExp_Explorer e(cylinder, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    gp_Pnt middle;
    if (!BRep_Tool::Degenerated(edge) && middle_of(edge, middle) && middle.Z() > 47.0 && rim.Contour(edge) == 0) {
      rim.Add(5.0, edge);
    }
  }
  TopoDS_Shape body = rim.Shape();
  for (const double degrees : angles) {
    const double a = degrees * kDegree;
    const gp_Pnt foot(kFinAxis * std::cos(a), kFinAxis * std::sin(a), kFoot);
    // (Its seam inside the nut.)
    const gp_Dir inward(-std::cos(a), -std::sin(a), 0.0);
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakeCylinder(gp_Ax2(foot, gp::DZ(), inward), kFinRadius, 20.0).Shape())
               .Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body, true, true, false);
  unify.Build();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(unify.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(unify.Shape(), faces);
}

// The names of the edges at height z of the fins at `angles`: those on the
// nut's cylinder (`concave`) and those on the fins' sides (`convex`).
std::vector<std::string> lens_edges(const Shape& body, const std::vector<double>& angles, double z, bool concave,
                                    bool convex) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    gp_Pnt m;
    if (BRep_Tool::Degenerated(body.edge(e)) || !middle_of(body.edge(e), m) || std::abs(m.Z() - z) > 1e-6) {
      continue;
    }
    for (const double degrees : angles) {
      const double a = degrees * kDegree;
      const double from_axis = std::hypot(m.X() - kFinAxis * std::cos(a), m.Y() - kFinAxis * std::sin(a));
      const bool on_side = std::abs(from_axis - kFinRadius) < 1e-6;
      // (The nut's cylinder within the fin only: its arc on past the fin is
      // no edge at these heights.)
      const bool on_nut = std::abs(std::hypot(m.X(), m.Y()) - kNutRadius) < 1e-6 && from_axis < kFinRadius;
      if ((concave && on_nut && !on_side) || (convex && on_side && !on_nut)) {
        names.push_back(body.edge_name(e));
      }
    }
  }
  return names;
}

// The areas of the faces of 0.5 mm2 or more that lie wholly beside the fin
// at `degrees` (its roundings and what is left of its own faces; the nut's
// wall and rim reach round it), the largest first.
std::vector<double> areas_at(const Shape& body, double degrees) {
  const double a = degrees * kDegree;
  const double x = kFinAxis * std::cos(a), y = kFinAxis * std::sin(a);
  const double reach = kFinRadius + 3.0 * kRadius;
  std::vector<double> areas;
  for (TopExp_Explorer f(body.occt(), TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x0 < x - reach || x1 > x + reach || y0 < y - reach || y1 > y + reach) {
      continue;
    }
    const double area = mitcad::analysis::physical_properties(f.Current()).area;
    if (area >= 0.5) {
      areas.push_back(area);
    }
  }
  std::sort(areas.begin(), areas.end(), std::greater<double>());
  return areas;
}

ShapePtr rounded(const Shape& body, const std::vector<std::string>& edges, const char* what) {
  FilletSet set;
  set.edges = edges;
  set.radius = kRadius;
  try {
    return fillet("R", body, {set}, true);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
    return nullptr;
  }
}

std::vector<std::string> together(std::vector<std::string> a, const std::vector<std::string>& b) {
  a.insert(a.end(), b.begin(), b.end());
  return a;
}

void test_a_lens_top_is_rounded_concave_edge_first() {
  const std::vector<double> at = {18.0};
  const ShapePtr body = nut_with_fins(at);
  const std::vector<std::string> inner = lens_edges(*body, at, kTop, true, false);
  const std::vector<std::string> outer = lens_edges(*body, at, kTop, false, true);
  CHECK(inner.size() == 1);
  CHECK(outer.size() == 1);
  const ShapePtr concave = rounded(*body, inner, "the concave edge alone");
  CHECK(concave != nullptr);
  const ShapePtr both = rounded(*body, together(outer, inner), "both edges");
  CHECK(both != nullptr);
  if (!concave || !both) {
    return;
  }
  CHECK(closed_valid_solid(both->occt()));
  const double taken = volume_of(concave->occt()) - volume_of(both->occt());
  std::printf("one fin: %.5f mm3 taken away after the concave edge, %d faces\n", taken, both->face_count());
  CHECK_NEAR_TOL(taken, 0.11556, 5e-4);
}

void test_the_tops_and_feet_of_fins_far_apart() {
  const std::vector<double> at = {18.0, 162.0};
  const ShapePtr body = nut_with_fins(at);
  const auto edges_of = [](const Shape& shape, const std::vector<double>& angles) {
    return together(lens_edges(shape, angles, kTop, true, true), lens_edges(shape, angles, kFoot, true, true));
  };
  const std::vector<std::string> all = edges_of(*body, at);
  CHECK(all.size() == 8);
  const ShapePtr both = rounded(*body, all, "two fins");
  CHECK(both != nullptr);
  const ShapePtr first = rounded(*body, edges_of(*body, {at[0]}), "the first fin");
  CHECK(first != nullptr);
  if (!both || !first) {
    return;
  }
  CHECK(closed_valid_solid(both->occt()));
  CHECK(closed_valid_solid(first->occt()));
  // (The fins are alike and far apart: each has the first one's faces.)
  const std::vector<double> alone = areas_at(*first, at[0]);
  std::printf("the first fin alone, its faces' areas:");
  for (const double area : alone) {
    std::printf(" %.5f", area);
  }
  std::printf("\n");
  // The top rounded concave edge first: its two faces' areas.
  for (const double area : {4.17, 3.48}) {
    CHECK(std::any_of(alone.begin(), alone.end(), [&](double a) { return std::abs(a - area) < 0.03; }));
  }
  // (The side, the top's two roundings and the foot's two at least.)
  CHECK(alone.size() >= 5);
  for (const double degrees : at) {
    const std::vector<double> areas = areas_at(*both, degrees);
    std::printf("the fin at %.0f degrees, its faces' areas beside the first fin's alone:", degrees);
    for (std::size_t k = 0; k < std::max(areas.size(), alone.size()); ++k) {
      std::printf(" %.5f/%.5f", k < areas.size() ? areas[k] : 0.0, k < alone.size() ? alone[k] : 0.0);
    }
    std::printf("\n");
    CHECK(areas.size() == alone.size());
    for (std::size_t k = 0; k < std::min(areas.size(), alone.size()); ++k) {
      CHECK_NEAR_TOL(areas[k], alone[k], 0.02);
    }
  }
}

} // namespace

} // namespace test

MITCAD_BUNDLED_TEST(fillet_lens_top_concave_first) {
  test::guarded("test_a_lens_top_is_rounded_concave_edge_first", test::test_a_lens_top_is_rounded_concave_edge_first);
  test::guarded("test_the_tops_and_feet_of_fins_far_apart", test::test_the_tops_and_feet_of_fins_far_apart);
  if (test::failures == 0) {
    std::printf("test_fillet_lens_top_concave_first: all tests passed\n");
  }
  return test::failures == 0 ? 0 : 1;
}
