// SPDX-License-Identifier: MIT
// The points spread over a face's triangles where the view's pick places
// try a whole body when no middle of its faces picks it
// (view/PickSpread.hpp, mitcad#3507): four points well inside each
// triangle of a box's side, also away from the side's middle; the
// triangles turned away from the eye left out; a placed face's points
// moved with it.
#include "UnitTests.hpp"
#include "view/PickSpread.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_spread.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The side x = 10 of a 10 mm box from the origin, meshed as the view
// meshes it.
TopoDS_Face sideOfBox(const TopoDS_Shape& box) {
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull()) {
      continue;
    }
    bool side = true;
    for (int n = 1; n <= mesh->NbNodes(); ++n) {
      side = side && std::abs(mesh->Node(n).Transformed(location.Transformation()).X() - 10.0) < 1e-9;
    }
    if (side) {
      return face;
    }
  }
  return TopoDS_Face();
}

int triangleCount(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
  return mesh.IsNull() ? 0 : mesh->NbTriangles();
}

// Whether the point lies on the side x = 10, inside its square, at least
// `margin` from its edges.
bool insideSide(const gp_Pnt& point, double margin) {
  return std::abs(point.X() - 10.0) < 1e-9 && point.Y() >= margin && point.Y() <= 10.0 - margin &&
         point.Z() >= margin && point.Z() <= 10.0 - margin;
}

} // namespace

int pickSpreadTests() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  BRepMesh_IncrementalMesh(box, 0.1, false, 0.5);
  const TopoDS_Face side = sideOfBox(box);
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return failures;
  }
  const int triangles = triangleCount(side);
  CHECK(triangles >= 2);
  if (triangles < 2) {
    return failures;
  }
  {
    // Four points for each triangle, all well inside the side: none on
    // its edges, where another body's outline beside it takes a click.
    const std::vector<gp_Pnt> points = mitcad::pickSpread(side, 24, nullptr);
    CHECK(points.size() == 4 * static_cast<std::size_t>(std::min(triangles, 24)));
    bool inside = true;
    for (const gp_Pnt& point : points) {
      inside = inside && insideSide(point, 0.5);
    }
    CHECK(inside);
    // Not only about the side's middle: some lie in each half of it, so
    // that a side half covered by another body still has points.
    int low = 0;
    int high = 0;
    for (const gp_Pnt& point : points) {
      low += point.Y() < 4.0 ? 1 : 0;
      high += point.Y() > 6.0 ? 1 : 0;
    }
    CHECK(low > 0);
    CHECK(high > 0);
  }
  {
    // The triangles turned away from the eye are left out; a face of
    // none of them has no points.
    std::vector<bool> front(static_cast<std::size_t>(triangles), true);
    front[0] = false;
    const std::vector<gp_Pnt> some = mitcad::pickSpread(side, triangles, &front);
    CHECK(some.size() == 4 * static_cast<std::size_t>(triangles - 1));
    const std::vector<bool> none(static_cast<std::size_t>(triangles), false);
    CHECK(mitcad::pickSpread(side, triangles, &none).empty());
    CHECK(mitcad::pickSpread(side, 0, nullptr).empty());
    CHECK(mitcad::pickSpread(TopoDS_Face(), 24, nullptr).empty());
  }
  {
    // A located face (an occurrence's copy): its points moved with it.
    gp_Trsf shift;
    shift.SetTranslation(gp_Vec(0.0, -40.0, 0.0));
    const TopoDS_Face moved = TopoDS::Face(side.Moved(TopLoc_Location(shift)));
    const std::vector<gp_Pnt> here = mitcad::pickSpread(side, 24, nullptr);
    const std::vector<gp_Pnt> there = mitcad::pickSpread(moved, 24, nullptr);
    CHECK(here.size() == there.size());
    bool shifted = !here.empty();
    for (std::size_t i = 0; i < here.size() && i < there.size(); ++i) {
      shifted = shifted && there[i].Distance(here[i].Translated(gp_Vec(0.0, -40.0, 0.0))) < 1e-9;
    }
    CHECK(shifted);
  }
  return failures;
}
MITCAD_UNIT_TEST(pickSpreadTests);
