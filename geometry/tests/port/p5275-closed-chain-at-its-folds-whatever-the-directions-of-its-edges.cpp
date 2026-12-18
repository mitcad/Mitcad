// SPDX-License-Identifier: MIT
// Port patch 5275: a rounding round a closed chain whose contact line folds
// at the chain's tight bends gives the same body whatever the directions of
// the chain's edges (mitcad#5275, GitHub #1716). A 20 x 35 rectangle with its
// corners rounded 1 (four lines and four quarter circles), extruded 10, its
// walls leaning in by 4 degrees (OCCT's draft, the neutral plane at the
// bottom), the top face's rim (a closed chain of eight tangent edges)
// rounded with 1; and the same extruded 5, rounded with 2. The top corners'
// radius is 1 - 10 tan 4 degrees = 0.30 (1 - 5 tan 4 = 0.65), under the
// ball's reach on the top, so the contact line there folds at each corner.
// Built with the four lines in all 16 combinations of their directions.
//
// With port patch 4995 alone, the four combinations where the right line
// runs down and the top line from right to left failed with "Geom2dConvert
// Concatenation Error": at the top right corner 4995's trimming of the
// neighbours at the fold took, joining the neighbours' contacts on the walls
// and the corner's own into one side of the filled piece although they lie
// on three faces (two drafted planes and the corner's cone); whether those
// curves joined depended on the faces' parameters, so on the edges'
// directions. The other twelve built the rounding as before 4995. Now that
// trimming is made only where the three contacts lie on one face, and every
// combination builds the same valid body, the one OCCT built before 4995
// (6599.221 and 3325.940 mm3, as the reporter's 0.90.0 did).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_Circle.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// A line from (x0, y0) to (x1, y1), or the other way round.
TopoDS_Edge line(double x0, double y0, double x1, double y1, bool flip) {
  if (flip) {
    std::swap(x0, x1);
    std::swap(y0, y1);
  }
  return BRepBuilderAPI_MakeEdge(gp_Pnt(x0, y0, 0.0), gp_Pnt(x1, y1, 0.0)).Edge();
}

// A quarter circle of radius 1 about (cx, cy) from the angle a0 (degrees)
// on counterclockwise.
TopoDS_Edge corner(double cx, double cy, double a0) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(cx, cy, 0.0), gp_Dir(0.0, 0.0, 1.0)), 1.0);
  return BRepBuilderAPI_MakeEdge(circle, a0 * kPi / 180.0, (a0 + 90.0) * kPi / 180.0).Edge();
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box b;
  BRepBndLib::AddOptimal(shape, b, false, false);
  return b;
}

// The tapered block of height h, the rim's lines drawn as the bits of k say
// (bit 0 the right line down, bit 1 the top line from right to left, bit 2
// the left line down, bit 3 the bottom line from right to left); null when
// the draft fails.
TopoDS_Shape block(int k, double h) {
  BRepBuilderAPI_MakeWire wire;
  wire.Add(line(50.0, -16.5, 50.0, 16.5, (k & 1) != 0));
  wire.Add(corner(49.0, 16.5, 0.0));
  wire.Add(line(31.0, 17.5, 49.0, 17.5, (k & 2) != 0));
  wire.Add(corner(31.0, 16.5, 90.0));
  wire.Add(line(30.0, -16.5, 30.0, 16.5, (k & 4) != 0));
  wire.Add(corner(31.0, -16.5, 180.0));
  wire.Add(line(31.0, -17.5, 49.0, -17.5, (k & 8) != 0));
  wire.Add(corner(49.0, -16.5, 270.0));
  if (!wire.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape prism =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0.0, 0.0, h)).Shape();
  // The walls (each from the bottom to the top) lean in by 4 degrees about
  // the bottom.
  BRepOffsetAPI_DraftAngle draft(prism);
  for (TopExp_Explorer f(prism, TopAbs_FACE); f.More(); f.Next()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box_of(f.Current()).Get(x0, y0, z0, x1, y1, z1);
    if (z0 < 1e-6 && z1 > h - 1e-6) {
      draft.Add(TopoDS::Face(f.Current()), gp_Dir(0.0, 0.0, 1.0), 4.0 * kPi / 180.0,
                gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
      if (!draft.AddDone()) {
        return TopoDS_Shape();
      }
    }
  }
  try {
    OCC_CATCH_SIGNALS
    draft.Build();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "draft: %s\n", failure.what());
    return TopoDS_Shape();
  }
  return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
}

// The faces' areas, sorted.
std::vector<double> areas_of(const TopoDS_Shape& shape) {
  std::vector<double> areas;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    areas.push_back(port::area_of(f.Current()));
  }
  std::sort(areas.begin(), areas.end());
  return areas;
}

// The block of height h rounded with r round its top in all 16 direction
// combinations: each the same valid body of 18 faces and the volume given
// (the OCCT lab's, as built before port patch 4995).
void rim_in_all_directions(double h, double r, double volume) {
  std::vector<double> first;
  for (int k = 0; k < 16; ++k) {
    const TopoDS_Shape body = block(k, h);
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    const std::vector<TopoDS_Edge> rim = port::edges_where(body, [h](const gp_Pnt& q) {
      return std::abs(q.Z() - h) < 1e-6;
    });
    CHECK(rim.size() == 8);
    const TopoDS_Shape rounded = port::rounded(body, rim, r);
    const bool         ok      = port::valid(rounded);
    const double       v       = rounded.IsNull() ? 0.0 : port::volume_of(rounded);
    std::printf("height %g, rim rounded %g, lines %d%d%d%d: valid %d, %d faces, volume %.4f\n", h, r, k & 1,
                (k >> 1) & 1, (k >> 2) & 1, (k >> 3) & 1, ok ? 1 : 0,
                rounded.IsNull() ? 0 : port::count_of(rounded, TopAbs_FACE), v);
    // (Without the patch k = 3, 7, 11 and 15 throw: the right line down and
    // the top line from right to left.)
    CHECK(ok);
    if (!ok) {
      continue;
    }
    CHECK(port::count_of(rounded, TopAbs_FACE) == 18);
    CHECK(std::abs(v - volume) < 2e-3);
    const std::vector<double> areas = areas_of(rounded);
    if (first.empty()) {
      first = areas;
      continue;
    }
    CHECK(areas.size() == first.size());
    for (std::size_t i = 0; i < std::min(areas.size(), first.size()); ++i) {
      CHECK(std::abs(areas[i] - first[i]) < 1e-3);
    }
  }
}

void test_tapered_rim_rounded_1_whatever_the_directions() {
  rim_in_all_directions(10.0, 1.0, 6599.221);
}

void test_tapered_rim_rounded_2_whatever_the_directions() {
  rim_in_all_directions(5.0, 2.0, 3325.940);
}

} // namespace

MITCAD_PORT_TEST("5275", test_tapered_rim_rounded_1_whatever_the_directions);
MITCAD_PORT_TEST("5275", test_tapered_rim_rounded_2_whatever_the_directions);
