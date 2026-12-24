// SPDX-License-Identifier: MIT
// Port patch 6113 (mitcad#6113): a walked section line that ends in a side
// of a face collapsed into a point keeps no crowd of points there.
//
// A reported tube was split and one half turned about the outer edge its two
// split faces share; the hollow loft between the faces was cut by planes
// through that edge. Turned 40 degrees, the planes at 30 and 35 degrees gave
// an empty section. The loft's side walls at the ends of the shared edge are
// B-spline faces whose side there is one point. The walk of the wall's
// section left its last points, within 2e-5 mm of that corner, with a V up to
// 1e-7 off (nothing in space); the thinning of the line took that for a turn
// and kept them, the approximation's system was singular and threw, and the
// boolean went on without the wall's section edge. The test rebuilds the
// loft with OCCT alone (its walls, caps and cut as MitCad's loft makes them)
// and takes the common of the plane's face and the solid, as MitCad's
// section query does. Expected: one face with one hole, of the ring's area
// times cos(turn / 2) / cos(plane - turn / 2).

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 3.14159265358979323846 / 180.0;
constexpr double kWidth = 79.0059;
constexpr double kHeight = 81.7668;
constexpr double kSplit = 65.0; // the height of the shared edge

using Outline = std::vector<std::array<double, 2>>;

// The split faces' outer boundary, its first side the shared edge, and their
// opening.
const Outline kOuter{{0.0, 0.0}, {kWidth, 0.0}, {kWidth, kHeight}, {0.0, kHeight}};
const Outline kOpening{{16.5657, 15.9286}, {64.7763, 15.9286}, {64.7763, 68.3868}, {16.5657, 68.3868}};
constexpr double kRing = kWidth * kHeight - (64.7763 - 16.5657) * (68.3868 - 15.9286);

// A point of the split face turned by `angle` about the shared edge.
gp_Pnt turned(const std::array<double, 2>& p, double angle) {
  return gp_Pnt(p[0], p[1] * std::cos(angle), kSplit + p[1] * std::sin(angle));
}

// The straight loft of the outline from where it is to where it is turned:
// a side wall along each of its sides but the shared edge, and the two caps.
TopoDS_Shape loft_of(const Outline& outline, double turn) {
  BRepBuilderAPI_Sewing sewing(1.0e-6);
  const std::size_t n = outline.size();
  for (std::size_t i = 0; i < n; ++i) {
    const std::array<double, 2>& a = outline[i];
    const std::array<double, 2>& b = outline[(i + 1) % n];
    if (a[1] == 0.0 && b[1] == 0.0) {
      continue;
    }
    NCollection_Array2<gp_Pnt> poles(1, 2, 1, 2);
    poles(1, 1) = turned(a, 0.0);
    poles(2, 1) = turned(b, 0.0);
    poles(1, 2) = turned(a, turn);
    poles(2, 2) = turned(b, turn);
    NCollection_Array1<double> u(1, 2);
    u(1) = 0.0;
    u(2) = std::hypot(b[0] - a[0], b[1] - a[1]);
    NCollection_Array1<double> v(1, 2);
    v(1) = 0.0;
    v(2) = 1.0;
    NCollection_Array1<int> mults(1, 2);
    mults.Init(2);
    const occ::handle<Geom_BSplineSurface> wall = new Geom_BSplineSurface(poles, u, v, mults, mults, 1, 1);
    sewing.Add(BRepBuilderAPI_MakeFace(wall, 1.0e-7).Face());
  }
  for (const double angle : {0.0, turn}) {
    BRepBuilderAPI_MakePolygon polygon;
    for (const std::array<double, 2>& p : outline) {
      polygon.Add(turned(p, angle));
    }
    polygon.Close();
    sewing.Add(BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face());
  }
  sewing.Perform();
  TopExp_Explorer shell(sewing.SewedShape(), TopAbs_SHELL);
  if (!shell.More()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell.Current())).Solid();
  return port::volume_of(solid) < 0.0 ? solid.Reversed() : solid;
}

void check_sections(double turn_degrees, const std::vector<double>& planes) {
  const double turn = turn_degrees * kDegree;
  const TopoDS_Shape outer = loft_of(kOuter, turn);
  const TopoDS_Shape opening = loft_of(kOpening, turn);
  CHECK(!outer.IsNull() && !opening.IsNull());
  if (outer.IsNull() || opening.IsNull()) {
    return;
  }
  const TopoDS_Shape loft = BRepAlgoAPI_Cut(outer, opening).Shape();
  CHECK(port::valid(loft));
  CHECK(port::count_of(loft, TopAbs_SOLID) == 1);
  CHECK(port::count_of(loft, TopAbs_FACE) == 9);

  // A square in the plane, round the box's centre and wider than the box.
  const double top = kHeight * std::sin(turn);
  const gp_Pnt centre(0.5 * kWidth, 0.5 * kHeight, kSplit + 0.5 * top);
  const double size = std::sqrt(kWidth * kWidth + kHeight * kHeight + top * top) + 1.0;
  for (const double degrees : planes) {
    const double angle = degrees * kDegree;
    // As the midplane of the turned face and the bisector: facing down.
    const gp_Dir normal(0.0, std::sin(angle), -std::cos(angle));
    const double off = gp_Vec(gp_Pnt(0.0, 0.0, kSplit), centre).Dot(gp_Vec(normal));
    const gp_Pln plane(centre.Translated(gp_Vec(normal) * -off), normal);
    const TopoDS_Face disk = BRepBuilderAPI_MakeFace(plane, -size, size, -size, size).Face();

    BRepAlgoAPI_Common common;
    NCollection_List<TopoDS_Shape> objects;
    NCollection_List<TopoDS_Shape> tools;
    objects.Append(disk);
    tools.Append(loft);
    common.SetArguments(objects);
    common.SetTools(tools);
    common.SetNonDestructive(true);
    common.Build();
    CHECK(common.IsDone() && !common.HasErrors());
    if (!common.IsDone()) {
      continue;
    }
    const TopoDS_Shape& section = common.Shape();
    const int faces = port::count_of(section, TopAbs_FACE);
    const int wires = port::count_of(section, TopAbs_WIRE);
    const double area = port::area_of(section);
    const double expected = kRing * std::cos(0.5 * turn) / std::cos(angle - 0.5 * turn);
    std::printf("turned %g, plane at %g: %d faces, %d wires, area %.6f (expected %.6f)\n", turn_degrees, degrees,
                faces, wires, area, expected);
    CHECK(faces == 1);
    CHECK(wires == 2);
    CHECK(std::abs(area - expected) <= 1.0e-5 * expected);
  }
}

// The reported turn and planes, and the other plane that failed.
void test_loft_turned_40_degrees() { check_sections(40.0, {20.0, 30.0, 35.0}); }
// The turn the design was reported with, where every plane was right.
void test_loft_turned_28_degrees() { check_sections(28.0, {14.0, 21.0}); }

} // namespace

MITCAD_PORT_TEST("6113", test_loft_turned_40_degrees);
MITCAD_PORT_TEST("6113", test_loft_turned_28_degrees);
