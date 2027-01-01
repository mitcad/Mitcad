// SPDX-License-Identifier: MIT
// Port patch 8631 (W-631): two bodies that nearly touch on a border between two faces
// are cut there as they are on a seam.
//
// Two bent tubes of radius 1 (tori bent to 38 mm), one across the other and bent the
// other way, up to 1.9e-7 mm apart, with exact tolerances. The side of one of them is
// two faces that meet where its seam was. A piece of the section 0.001 to 0.011 mm long,
// from the touching place on that border to the other tube's seam beside it, was
// missing, and Common was empty and valid.
//
// Closed tubes with a seam beside the place are in the test of the patch 8116.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// How many edges do not have two faces.
int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

// A tube of radius 1 bent to 38 mm in the plane y = 0 or x = 0, its seam on the
// outer side. In halves its side is two faces that meet in that plane.
TopoDS_Shape bent_tube(bool is_along_x, bool in_halves) {
  const gp_Ax2 place = is_along_x ? gp_Ax2(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX())
                                  : gp_Ax2(gp_Pnt(0.0, 0.0, 38.0), gp::DX(), gp::DZ());
  const TopoDS_Shape whole = BRepPrimAPI_MakeTorus(place, 38.0, 1.0).Shape();
  const double       x = is_along_x ? 5.0 : 2.0, y = is_along_x ? 2.0 : 4.0;
  if (!in_halves) {
    return BRepAlgoAPI_Common(whole, BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), 2.0 * x, 2.0 * y, 6.0).Shape()).Shape();
  }
  const double       wide = is_along_x ? 2.0 * x : x, deep = is_along_x ? y : 2.0 * y;
  const gp_Pnt       beyond = is_along_x ? gp_Pnt(-x, 0.0, -3.0) : gp_Pnt(0.0, -y, -3.0);
  const TopoDS_Shape one    = BRepAlgoAPI_Common(whole, BRepPrimAPI_MakeBox(gp_Pnt(-x, -y, -3.0), wide, deep, 6.0).Shape()).Shape();
  const TopoDS_Shape other  = BRepAlgoAPI_Common(whole, BRepPrimAPI_MakeBox(beyond, wide, deep, 6.0).Shape()).Shape();
  return BRepAlgoAPI_Fuse(one, other).Shape();
}

// Along x and bent downwards, its seam or border `aside` mm from the place on top.
TopoDS_Shape first_tube(double aside, bool in_halves) {
  gp_Trsf roll;
  roll.SetRotation(gp_Ax1(gp::Origin(), gp::DX()), aside);
  return BRepBuilderAPI_Transform(bent_tube(true, in_halves), roll, true).Shape();
}

// Along y and bent upwards, its seam or border `aside` mm from the place below, turned
// about the vertical and `higher` mm up.
TopoDS_Shape second_tube(double degrees, double higher, double aside, bool in_halves) {
  gp_Trsf roll, turn, up;
  roll.SetRotation(gp_Ax1(gp::Origin(), gp::DY()), aside);
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), degrees * std::acos(-1.0) / 180.0);
  up.SetTranslation(gp_Vec(0.0, 0.0, higher));
  return BRepBuilderAPI_Transform(bent_tube(false, in_halves), up * turn * roll, true).Shape();
}

double common_at(double degrees) { return degrees == 0.0 ? 5.3332 : 7.5354; }

// Common, Fuse and Cut in both orders: valid, every edge of two faces, and volumes
// that agree with each other and with the `in_common` mm3, to `within`.
void check_pair(const char* what, const TopoDS_Shape& one, const TopoDS_Shape& other, double in_common, double within) {
  const double volumes[2] = {port::volume_of(one), port::volume_of(other)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape&            first  = reversed ? other : one;
    const TopoDS_Shape&            second = reversed ? one : other;
    NCollection_List<TopoDS_Shape> both;
    both.Append(first);
    both.Append(second);
    BOPAlgo_PaveFiller filler;
    filler.SetArguments(both);
    filler.SetNonDestructive(true);
    filler.SetRunParallel(true);
    filler.Perform();
    const TopoDS_Shape shapes[3] = {BRepAlgoAPI_Common(first, second, filler).Shape(),
                                    BRepAlgoAPI_Fuse(first, second, filler).Shape(),
                                    BRepAlgoAPI_Cut(first, second, filler).Shape()};
    double             held[3]   = {0.0, 0.0, 0.0};
    bool               is_sound  = true;
    for (int i = 0; i < 3; ++i) {
      is_sound = is_sound && port::valid(shapes[i]) && badly_used_edges(shapes[i]) == 0;
      held[i]  = shapes[i].IsNull() ? 0.0 : port::volume_of(shapes[i]);
    }
    const bool agrees = std::abs(held[0] - in_common) <= within
                        && std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3
                        && std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3;
    if (!is_sound || !agrees) {
      std::printf("%s%s: common %.4f of %.4f, fuse %.4f, cut %.4f, %s\n", what, reversed ? ", reversed" : "", held[0],
                  in_common, held[1], held[2], is_sound ? "valid" : "NOT VALID");
    }
    CHECK(is_sound);
    CHECK(agrees);
  }
}

struct Row {
  bool   is_first_in_halves, is_second_in_halves;
  double degrees, higher;
  double on_top, below; // how far the seams and borders are from the places
};

void check_rows(const std::vector<Row>& rows, bool as_spline) {
  for (const Row& row : rows) {
    const TopoDS_Shape tube  = second_tube(row.degrees, row.higher, row.below, row.is_second_in_halves);
    const TopoDS_Shape other = as_spline ? BRepBuilderAPI_NurbsConvert(tube, true).Shape() : tube;
    char               name[160];
    std::snprintf(name, sizeof name, "%sfirst %s, second %s, %.0f degrees, %.1e mm apart, %.0e aside on top, %.0e below",
                  as_spline ? "B-spline, " : "", row.is_first_in_halves ? "in halves" : "closed",
                  row.is_second_in_halves ? "in halves" : "closed", row.degrees, row.higher, row.on_top, row.below);
    // A tube rolled by half a millimetre is cut off otherwise.
    const double within = std::max(std::abs(row.on_top), std::abs(row.below)) > 0.1 ? 6.0e-3 : 1.0e-3;
    check_pair(name, first_tube(row.on_top, row.is_first_in_halves), other, common_at(row.degrees), within);
  }
}

// The border of the tube in halves goes through the place, the other's seam passes
// beside its own. The first row is the reported one.
void test_border_through_the_place() {
  check_rows({{true, false, 45.0, 1.0e-7, 0.0, 1.0e-2},
              {true, false, 45.0, 1.0e-9, 0.0, 1.0e-2},
              {true, false, 45.0, 1.9e-7, 0.0, 1.0e-3},
              {true, false, 0.0, 5.0e-9, 0.0, -1.0e-3},
              {false, true, 45.0, 1.0e-7, 1.0e-2, 0.0},
              {false, true, 45.0, 0.0, 1.0e-3, 0.0},
              {false, true, 45.0, 1.0e-9, -1.0e-3, 0.0},
              {false, true, 0.0, 1.0e-9, 1.0e-3, 0.0}},
             false);
}

// Four faces about each place; and a border beside its own place, whose line runs on
// beyond the border without a vertex on it.
void test_border_beside_the_place() {
  check_rows({{true, true, 45.0, 1.0e-9, 0.0, 1.0e-3},
              {true, true, 45.0, 1.0e-7, 1.0e-2, 0.0},
              {true, true, 0.0, 1.0e-7, 0.0, 1.0e-2},
              {true, false, 0.0, 5.0e-9, 1.0e-3, 0.0}},
             false);
}

// Closed tubes: a line walked again stopped where it began (0.01 mm aside), and a line's
// last step to the seam went to the other branch, so the crossing was not looked at.
void test_closed_tubes() {
  check_rows({{false, false, 45.0, 0.0, 0.0, 1.0e-2},
              {false, false, 45.0, 1.0e-9, 1.0e-2, 0.0},
              {false, false, 45.0, 1.0e-7, -1.0e-3, 0.5},
              {false, false, 0.0, 1.9e-7, 1.0e-3, 0.5}},
             false);
}

// Another geometry: the closed tube as a B-spline.
void test_border_and_a_spline() {
  check_rows({{true, false, 45.0, 5.0e-9, 0.0, 1.0e-3}, {true, false, 45.0, 1.0e-7, 0.0, 1.0e-3}}, true);
}

std::vector<TopoDS_Face> sides_of(const TopoDS_Shape& tube) {
  std::vector<TopoDS_Face> sides;
  for (TopExp_Explorer face(tube, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current())).GetType() == GeomAbs_Torus) {
      sides.push_back(TopoDS::Face(face.Current()));
    }
  }
  return sides;
}

// Another caller, the section of two sides alone: in one of the halves a line leads from
// the place below to the other tube's seam, 0.0108 mm away.
void test_section_has_the_short_piece() {
  const std::vector<TopoDS_Face> halves = sides_of(first_tube(0.0, true));
  const std::vector<TopoDS_Face> closed = sides_of(second_tube(45.0, 1.0e-7, 1.0e-2, false));
  CHECK(halves.size() == 2);
  CHECK(closed.size() == 1);
  if (closed.empty()) {
    return;
  }
  int pieces = 0;
  for (const TopoDS_Face& half : halves) {
    IntTools_FaceFace pair;
    pair.SetParameters(true, true, true, 1.0e-7);
    pair.SetFuzzyValue(1.0e-7);
    pair.Perform(half, closed[0], false);
    CHECK(pair.IsDone());
    for (int i = 1; pair.IsDone() && i <= pair.Lines().Length(); ++i) {
      const occ::handle<Geom_Curve>& curve = pair.Lines()(i).Curve();
      const gp_Pnt                   from = curve->Value(curve->FirstParameter()), to = curve->Value(curve->LastParameter());
      if (from.Z() < 0.0 && to.Z() < 0.0 && from.Y() < 1.0e-6 && to.Y() < 1.0e-6 && std::abs(from.Distance(to) - 0.0108) < 5.0e-4) {
        ++pieces;
      }
    }
  }
  CHECK(pieces == 1);
}

} // namespace

MITCAD_PORT_TEST("8631", test_border_through_the_place);
MITCAD_PORT_TEST("8631", test_border_beside_the_place);
MITCAD_PORT_TEST("8631", test_closed_tubes);
MITCAD_PORT_TEST("8631", test_border_and_a_spline);
MITCAD_PORT_TEST("8631", test_section_has_the_short_piece);
