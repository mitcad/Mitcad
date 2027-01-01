// SPDX-License-Identifier: MIT
// Port patch 8319 of IntPatch_ImpPrmIntersection (W-319): the walk of a plane with a
// round surface does not start from a point beside their section.
//
// The underside of a bar (bars_on_a_thin_block.hpp) leans by 1e-4 against a plane and
// dips under it at its corner. The section cuts the corner off in one line. The search
// for start points inside the surface keeps 0.0067 and 0.0013 mm off the borders here,
// and with the section between them it stopped in the corner of its box, less than 1e-6
// mm off the plane and 0.004 mm beside the section. The walk made a second line of it.
//
// Beside the case: a corner so deep that this place is more than 1e-6 mm off the
// plane, which was never taken, and sections that pass inside the box, where the
// points found are on them. A second geometry: an underside of radius 5. Another
// caller: the bars joined with a block.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Geom_Curve.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Sequence.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bars_on_a_thin_block.hpp"
#include "port_test.hpp"

namespace {

namespace bars = port::bars;

// The section of the plane z = 0 with the underside of a bar whose corner is `depth`
// under it: one line, from the bar's end to its side, on the underside all along.
// `rising_from` and `depth` place its ends.
void check_section(double depth, double rising_from, double bend) {
  const TopoDS_Shape bar = bars::bar(depth, rising_from, bend);
  TopoDS_Face        underside;
  for (TopExp_Explorer face(bar, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current())).GetType() == GeomAbs_SurfaceOfExtrusion) {
      underside = TopoDS::Face(face.Current());
    }
  }
  CHECK(!underside.IsNull());
  if (underside.IsNull()) {
    return;
  }
  const double lean   = std::atan(rising_from / bars::kOutAlongEnd);
  const auto   height = [&](const gp_Pnt& p) {
    const double from_lowest = p.Y() + bend * std::sin(lean);
    return -depth + bend * std::cos(lean) - std::sqrt(bend * bend - from_lowest * from_lowest)
           - p.X() * rising_from / bars::kOutAlongSide;
  };
  const TopoDS_Face plane =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), -6.0, 6.0, -1.0, 2.0).Face();
  IntTools_FaceFace section;
  section.SetParameters(true, true, true, 1.0e-7);
  section.Perform(underside, plane);
  CHECK(section.IsDone());
  if (!section.IsDone()) {
    return;
  }
  const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
  std::printf("corner %.1e mm deep, rising from %.1e, radius %.0f: %d lines\n", depth, rising_from, bend,
              static_cast<int>(lines.Length()));
  CHECK(lines.Length() == 1);
  for (int i = 1; i <= lines.Length(); ++i) {
    const occ::handle<Geom_Curve>& curve = lines(i).Curve();
    const double                   first = curve->FirstParameter(), last = curve->LastParameter();
    double                         off = 0.0;
    for (int k = 0; k <= 8; ++k) {
      off = std::max(off, std::abs(height(curve->Value(first + (last - first) * k / 8))));
    }
    const gp_Pnt from = curve->Value(first), to = curve->Value(last);
    std::printf("  (%.6f, %.6f) to (%.6f, %.6f), %.1e mm off the underside\n", from.X(), from.Y(), to.X(), to.Y(), off);
    // What two surfaces are exact to at all, twice
    CHECK(off <= 2.0e-7);
    // One end on the bar's end, the other on its side
    CHECK(std::min(std::abs(from.X()), std::abs(to.X())) <= 2.0e-6);
    CHECK(std::min(std::abs(from.Y()), std::abs(to.Y())) <= 2.0e-6);
  }
}

void test_section_between_the_border_and_the_box_of_the_search() {
  check_section(1.0e-7, 1.0e-7, bars::kBend);
  check_section(2.0e-7, 2.0e-7, bars::kBend);
  check_section(2.0e-7, 2.0e-7, 5.0);
  check_section(2.8e-7, 2.8e-7, bars::kBend); // the box's corner is 9.4e-7 mm off the plane
}

void test_section_whose_start_points_were_right() {
  check_section(3.5e-7, 3.5e-7, bars::kBend); // the box's corner is 1.2e-6 mm off the plane
  check_section(1.0e-6, 1.0e-6, bars::kBend);
  check_section(1.0e-6, 1.0e-7, bars::kBend); // 0.015 and 0.02 mm from the corner
  check_section(1.0e-5, 1.0e-6, bars::kBend);
}

void test_bars_joined_with_a_block_flush_with_their_sides() {
  bars::check_corner(1.0e-7, 0.0, 2.0e-7); // rising from 1e-7 mm: not covered (W-366)
  bars::check_corner(2.0e-7, 0.0, 2.0e-7, 5.0);
}

} // namespace

MITCAD_PORT_TEST("8319", test_section_between_the_border_and_the_box_of_the_search);
MITCAD_PORT_TEST("8319", test_section_whose_start_points_were_right);
MITCAD_PORT_TEST("8319", test_bars_joined_with_a_block_flush_with_their_sides);
