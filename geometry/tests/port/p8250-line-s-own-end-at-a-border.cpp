// SPDX-License-Identifier: MIT
// Port patch 8250 (W-250): a walked line that ends on a border keeps its end's
// own parameters.
//
// IntPatch_RstInt::PutVertexOnLine puts a vertex where a line crosses a face's
// border. It took the vertex's parameters on the other surface from the
// polygon through the line's points, known to 1e-7 of a chord, and wrote them
// into the line: a line that the walk had ended on both surfaces within 1e-12 mm
// ended up to the tolerance off one. The section's curve then started beside a
// surface's seam, and port patch 4657's huge wall lost a face (its own test,
// geometry.port.4657).
//
// Here the sides of two like bent tubes, 10 and 100 in radius, the second one beside
// the first along the bend's axis. They cross in two lines from end to end, of
// 252 points each. In the OCCT of K44 their ends lay 4e-8 to 6e-7 mm off the surfaces,
// with the patch at most 1e-12.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <Adaptor3d_Surface.hxx>
#include <Adaptor3d_TopolTool.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <IntPatch_Intersection.hxx>
#include <IntPatch_WLine.hxx>
#include <IntSurf_PntOn2S.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTolerance = 1.0e-6; // mm, of the intersection
constexpr double kOff       = 1.0e-9; // mm, the ends off a surface

// The side of a tube bent by 25 degrees to 38 times its radius, one spline surface.
occ::handle<Geom_Surface> bent_side(double radius) {
  const gp_Circ circle(gp_Ax2(gp_Pnt(38.0 * radius, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), radius);
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(circle).Edge());
  BRepPrimAPI_MakeRevol   tube(wire.Wire(), gp_Ax1(gp::Origin(), gp::DZ()), 25.0 * test::kPi / 180.0);
  const TopoDS_Shape splines = BRepBuilderAPI_NurbsConvert(tube.Shape()).Shape();
  return BRep_Tool::Surface(TopoDS::Face(TopExp_Explorer(splines, TopAbs_FACE).Current()));
}

// How far apart the two surfaces are at a point of the line, by its parameters.
double apart_at(const IntSurf_PntOn2S& point, const Adaptor3d_Surface& first, const Adaptor3d_Surface& second) {
  double u1 = 0.0, v1 = 0.0, u2 = 0.0, v2 = 0.0;
  point.Parameters(u1, v1, u2, v2);
  return first.Value(u1, v1).Distance(second.Value(u2, v2));
}

void test_lines_end_on_both_surfaces() {
  struct Row {
    double radius; // mm
    double beside; // in radii, the second tube along the bend's axis
    double turned; // rad, how much further round it starts and ends
  };
  // (10 mm turned by 1e-9 rad is 3.8e-7 mm, within the tolerance and beside the borders.)
  constexpr Row kRows[] = {{10.0, 1.6, 0.0}, {100.0, 1.87, 0.0}, {100.0, 1.87, 1.0e-9}, {100.0, 1.6, 0.0}, {100.0, 1.6, 1.0e-9}};
  for (const Row& row : kRows) {
    const occ::handle<Geom_Surface> side = bent_side(row.radius);
    gp_Trsf                         turn, lift;
    turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), row.turned);
    lift.SetTranslation(gp_Vec(0.0, 0.0, row.beside * row.radius));
    const occ::handle<Geom_Surface>      moved = occ::down_cast<Geom_Surface>(side->Transformed(lift * turn));
    const occ::handle<Adaptor3d_Surface> tubes[2] = {new GeomAdaptor_Surface(side), new GeomAdaptor_Surface(moved)};
    for (const int first : {0, 1}) {
      const occ::handle<Adaptor3d_Surface>&  one   = tubes[first];
      const occ::handle<Adaptor3d_Surface>&  other = tubes[1 - first];
      const occ::handle<Adaptor3d_TopolTool> one_domain(new Adaptor3d_TopolTool(one));
      const occ::handle<Adaptor3d_TopolTool> other_domain(new Adaptor3d_TopolTool(other));
      IntPatch_Intersection                  section;
      section.SetTolerances(kTolerance, kTolerance, 0.01, 0.01);
      section.Perform(one, one_domain, other, other_domain, kTolerance, kTolerance);
      CHECK(section.IsDone());
      if (!section.IsDone()) {
        continue;
      }
      double off   = 0.0;
      int    lines = 0;
      for (int i = 1; i <= section.NbLines(); ++i) {
        const occ::handle<IntPatch_WLine> line = occ::down_cast<IntPatch_WLine>(section.Line(i));
        if (line.IsNull()) {
          continue;
        }
        ++lines;
        off = std::max({off, apart_at(line->Point(1), *one, *other), apart_at(line->Point(line->NbPnts()), *one, *other)});
      }
      std::printf("radius %.0f, beside %.2f, turned %.0e%s: %d lines, their ends %.1e mm off\n", row.radius, row.beside,
                  row.turned, first == 1 ? ", reversed" : "", lines, off);
      CHECK(lines == 2);
      CHECK(off <= kOff);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8250", test_lines_end_on_both_surfaces);
