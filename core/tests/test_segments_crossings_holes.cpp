// SPDX-License-Identifier: MIT
// Segment crossings of a plate with many holes whose edges' tolerances differ
// (`analysis_segments_crossings`, mitcad#5048).
//
// The import's region checks cross a body with thousands of lines through a
// sketch's regions. On a plate a boolean had cut (its edges' tolerances
// differ), every line through one of its holes made OCCT's face intersector
// set up a classifier of all the face's wires again, for the one point where
// the line meets the plate's top or bottom, and on a floor whose wires pass
// through a vertex twice it classified every point against every edge:
// 138 s for one body of a 1044-face design. analysis_segments_crossings now
// tells points away from a plane face's boundary inside or outside by the
// face's boundary pieces kept with the face (PlaneBoundary), and must still
// find what the intersector finds.
//
// Parts (one ctest each):
//   plate: a 300 x 300 x 10 mm plate with 15 x 15 holes of 8 mm, the rims of
//     one hole given a tolerance of 0.01 mm (the others 1e-7 mm). Lines
//     across the plate (along z, 5 mm beyond it): 25 through each hole, one
//     through the material beside each, 1 um inside and outside each rim of
//     the hole with the wide tolerance and of another, and oblique ones
//     across many holes. Each line's crossings as analysis_segment_crossings
//     finds them for that line alone (an intersector of OCCT's set up for
//     each face anew), checked on every line but the holes' (every seventh
//     of those); every line through a hole crosses nothing, every one
//     through the material twice; the lines through the holes within 3 s.
//   touching: a 300 x 300 x 10 mm plate a boolean cut with 12 x 12 pairs of
//     8 mm square holes, the two of a pair touching at a corner (as a cut of
//     a sketch's touching outlines leaves the floor around them; its wires
//     pass through a vertex twice, which OCCT's classifier of the wires
//     does not walk as one chain). 25 lines through each square and 25
//     through each of the two quarters of material beside the pair's
//     corner, lines 0.05 mm from that corner in each quarter, and oblique
//     ones: every line in a hole crosses nothing, every one through the
//     material twice, all 7 200 grid lines within 3 s, and the lines'
//     crossings as each line alone finds them (every 29th grid line, every
//     line at the corners and across).
//   splines: a 100 x 100 x 10 mm plate with 4 x 4 holes of 8 mm, every face
//     made a B-spline surface (no face is a plane, so every line is left to
//     its faces' own intersectors), the rims of one hole given a tolerance
//     of 0.01 mm. The faces are crossed on all cores, each by one thread
//     (mitcad#7336): 25 lines through each hole and one through the material
//     beside each, and oblique ones across many faces, each with the
//     crossings the line alone finds, and all the lines asked again give the
//     same numbers to the last bit.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRep_Builder.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bridge/analysis.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "rust/cxx.h"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_segments_crossings_holes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The plate (mm): its side, thickness, holes per row, their pitch, the
// first hole's centre and their radius.
constexpr double kSide = 300.0;
constexpr double kThickness = 10.0;
constexpr int kHoles = 15;
constexpr double kPitch = 20.0;
constexpr double kFirst = 10.0;
constexpr double kRadius = 4.0;
// The hole whose rims get the wide tolerance, and another (row, column).
constexpr int kWideRow = 7;
constexpr int kWideColumn = 7;
constexpr int kOtherRow = 2;
constexpr int kOtherColumn = 11;
constexpr double kWideTolerance = 0.01;
constexpr double kPi = 3.14159265358979323846;

gp_Pnt hole_centre(int row, int column) { return gp_Pnt(kFirst + kPitch * column, kFirst + kPitch * row, 0.0); }

// The plate with its holes, cut by one boolean, and the rims of the hole
// (kWideRow, kWideColumn) given kWideTolerance (their vertices too).
TopoDS_Shape plate() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), kSide, kSide, kThickness).Shape();
  BRep_Builder builder;
  TopoDS_Compound holes;
  builder.MakeCompound(holes);
  for (int row = 0; row < kHoles; ++row) {
    for (int column = 0; column < kHoles; ++column) {
      const gp_Pnt c = hole_centre(row, column);
      const gp_Pnt below(c.X(), c.Y(), -5.0);
      builder.Add(holes,
                  BRepPrimAPI_MakeCylinder(gp_Ax2(below, gp_Dir(0.0, 0.0, 1.0)), kRadius, kThickness + 10.0).Shape());
    }
  }
  BRepAlgoAPI_Cut cut(box, holes);
  CHECK(cut.IsDone());
  const TopoDS_Shape shape = cut.Shape();
  // The plate is this test's own: its wide rims are set in place.
  const gp_Pnt wide = hole_centre(kWideRow, kWideColumn);
  int widened = 0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle) {
      continue;
    }
    const gp_Pnt centre = curve.Circle().Location();
    if (std::abs(centre.X() - wide.X()) > 1e-6 || std::abs(centre.Y() - wide.Y()) > 1e-6) {
      continue;
    }
    builder.UpdateEdge(edge, kWideTolerance);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (!first.IsNull()) {
      builder.UpdateVertex(first, kWideTolerance);
    }
    if (!last.IsNull()) {
      builder.UpdateVertex(last, kWideTolerance);
    }
    ++widened;
  }
  CHECK(widened >= 2);
  return shape;
}

struct Line {
  gp_Pnt from;
  gp_Pnt to;
};

// A line along z through (x, y), 5 mm beyond the plate either way.
Line vertical(double x, double y) { return {gp_Pnt(x, y, -5.0), gp_Pnt(x, y, kThickness + 5.0)}; }

std::vector<double> flat(const std::vector<Line>& lines) {
  std::vector<double> out;
  out.reserve(6 * lines.size());
  for (const Line& l : lines) {
    for (const gp_Pnt& p : {l.from, l.to}) {
      out.push_back(p.X());
      out.push_back(p.Y());
      out.push_back(p.Z());
    }
  }
  return out;
}

// The crossings of each line, (fraction, side) pairs, from the batch call.
std::vector<std::vector<double>> crossings(const mitcad::geometry::Shape& shape, const std::vector<Line>& lines) {
  const std::vector<double> values = flat(lines);
  const rust::Vec<double> out =
      mitcad::bridge::analysis_segments_crossings(shape, rust::Slice<const double>(values.data(), values.size()));
  std::vector<std::vector<double>> each;
  std::size_t at = 0;
  for (std::size_t k = 0; k < lines.size() && at < out.size(); ++k) {
    const std::size_t n = static_cast<std::size_t>(out[at]);
    ++at;
    std::vector<double> pairs;
    for (std::size_t i = 0; i < 2 * n && at < out.size(); ++i, ++at) {
      pairs.push_back(out[at]);
    }
    each.push_back(std::move(pairs));
  }
  CHECK(each.size() == lines.size());
  CHECK(at == out.size());
  return each;
}

// The crossings of one line alone (an intersector set up for each face).
std::vector<double> alone(const mitcad::geometry::Shape& shape, const Line& line) {
  const std::vector<double> values = flat({line});
  const rust::Vec<double> out =
      mitcad::bridge::analysis_segment_crossings(shape, rust::Slice<const double>(values.data(), values.size()));
  return std::vector<double>(out.begin(), out.end());
}

bool same(const std::vector<double>& a, const std::vector<double>& b) {
  if (a.size() != b.size()) {
    return false;
  }
  for (std::size_t i = 0; i < a.size(); i += 2) {
    if (std::abs(a[i] - b[i]) > 1e-9 || a[i + 1] != b[i + 1]) {
      return false;
    }
  }
  return true;
}

// Each line's crossings in `found` against the line's alone, for the lines
// `step` apart; prints the first few that differ.
void compare(const mitcad::geometry::Shape& shape, const std::vector<Line>& lines,
             const std::vector<std::vector<double>>& found, std::size_t step, const char* what) {
  std::size_t differ = 0;
  std::size_t compared = 0;
  for (std::size_t k = 0; k < lines.size() && k < found.size(); k += step) {
    const std::vector<double> wanted = alone(shape, lines[k]);
    ++compared;
    if (!same(found[k], wanted)) {
      if (differ < 5) {
        std::fprintf(stderr, "segments_crossings_holes: %s: line %zu from (%.4f, %.4f, %.4f): %zu crossings, alone %zu\n",
                     what, k, lines[k].from.X(), lines[k].from.Y(), lines[k].from.Z(), found[k].size() / 2,
                     wanted.size() / 2);
      }
      ++differ;
    }
  }
  std::printf("segments_crossings_holes: %s: %zu lines compared with their crossings alone, %zu differ\n", what,
              compared, differ);
  CHECK(differ == 0);
}

void test_plate() {
  const mitcad::geometry::Shape shape(plate());

  // 25 lines through each hole, within 2.5 mm of its centre.
  std::vector<Line> in_holes;
  for (int row = 0; row < kHoles; ++row) {
    for (int column = 0; column < kHoles; ++column) {
      const gp_Pnt c = hole_centre(row, column);
      for (int i = -2; i <= 2; ++i) {
        for (int j = -2; j <= 2; ++j) {
          in_holes.push_back(vertical(c.X() + 1.25 * i, c.Y() + 1.25 * j));
        }
      }
    }
  }
  const auto started = std::chrono::steady_clock::now();
  const std::vector<std::vector<double>> through_holes = crossings(shape, in_holes);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
  std::printf("segments_crossings_holes: %zu lines through the holes crossed in %.2f s\n", in_holes.size(), seconds);
  CHECK(mitcad::test_time::within(seconds, 3.0, "the lines through the holes"));
  std::size_t crossing = 0;
  for (const std::vector<double>& c : through_holes) {
    crossing += c.empty() ? 0 : 1;
  }
  CHECK(crossing == 0);
  compare(shape, in_holes, through_holes, 7, "through the holes");

  // One line through the material beside each hole: in at the bottom, out
  // at the top.
  std::vector<Line> in_material;
  for (int row = 0; row < kHoles; ++row) {
    for (int column = 0; column < kHoles; ++column) {
      const gp_Pnt c = hole_centre(row, column);
      in_material.push_back(vertical(c.X() + 2.0 * kRadius, c.Y() + 1.0));
    }
  }
  const std::vector<std::vector<double>> through_material = crossings(shape, in_material);
  std::size_t twice = 0;
  for (const std::vector<double>& c : through_material) {
    twice += c.size() == 4 ? 1 : 0;
  }
  CHECK(twice == in_material.size());
  compare(shape, in_material, through_material, 1, "through the material");

  // 1 um inside and outside the rims of the wide hole and of another, all
  // round, and lines across many holes.
  std::vector<Line> special;
  for (const gp_Pnt& c : {hole_centre(kWideRow, kWideColumn), hole_centre(kOtherRow, kOtherColumn)}) {
    for (int k = 0; k < 24; ++k) {
      const double a = 2.0 * kPi * k / 24.0;
      for (const double r : {kRadius - 0.001, kRadius + 0.001, kRadius - 0.02, kRadius + 0.02}) {
        special.push_back(vertical(c.X() + r * std::cos(a), c.Y() + r * std::sin(a)));
      }
    }
  }
  for (int k = 0; k < 12; ++k) {
    const double y = 3.0 + 24.0 * k;
    special.push_back({gp_Pnt(-10.0, y, -20.0), gp_Pnt(kSide + 10.0, y + 7.0, kThickness + 20.0)});
    special.push_back({gp_Pnt(y, -10.0, kThickness + 3.0), gp_Pnt(y + 11.0, kSide + 10.0, -3.0)});
  }
  const std::vector<std::vector<double>> found = crossings(shape, special);
  compare(shape, special, found, 1, "at the rims and across");
}

// The touching plate (mm): pairs per row, their pitch, the first pair's
// corner and the squares' side.
constexpr int kPairs = 12;
constexpr double kPairPitch = 24.0;
constexpr double kFirstCorner = 12.0;
constexpr double kSquare = 8.0;

gp_Pnt pair_corner(int row, int column) {
  return gp_Pnt(kFirstCorner + kPairPitch * column, kFirstCorner + kPairPitch * row, 0.0);
}

// The plate with its pairs of square holes, cut by one boolean: one square
// below and left of each pair's corner, one above and right of it.
TopoDS_Shape touching_plate() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), kSide, kSide, kThickness).Shape();
  BRep_Builder builder;
  TopoDS_Compound holes;
  builder.MakeCompound(holes);
  for (int row = 0; row < kPairs; ++row) {
    for (int column = 0; column < kPairs; ++column) {
      const gp_Pnt c = pair_corner(row, column);
      builder.Add(holes, BRepPrimAPI_MakeBox(gp_Pnt(c.X() - kSquare, c.Y() - kSquare, -5.0), kSquare, kSquare,
                                             kThickness + 10.0)
                             .Shape());
      builder.Add(holes,
                  BRepPrimAPI_MakeBox(gp_Pnt(c.X(), c.Y(), -5.0), kSquare, kSquare, kThickness + 10.0).Shape());
    }
  }
  BRepAlgoAPI_Cut cut(box, holes);
  CHECK(cut.IsDone());
  return cut.Shape();
}

void test_touching() {
  const mitcad::geometry::Shape shape(touching_plate());

  // 25 lines through each square (hole) and 25 through each quarter of
  // material beside the pair's corner, 1 to 7 mm from the corner.
  std::vector<Line> grid;
  std::vector<bool> in_material;
  for (int row = 0; row < kPairs; ++row) {
    for (int column = 0; column < kPairs; ++column) {
      const gp_Pnt c = pair_corner(row, column);
      // (Signs of x and y from the corner: the holes' quarters first.)
      for (const auto& [sx, sy, material] : {std::make_tuple(-1.0, -1.0, false), std::make_tuple(1.0, 1.0, false),
                                             std::make_tuple(-1.0, 1.0, true), std::make_tuple(1.0, -1.0, true)}) {
        for (int i = 0; i < 5; ++i) {
          for (int j = 0; j < 5; ++j) {
            grid.push_back(vertical(c.X() + sx * (1.0 + 1.5 * i), c.Y() + sy * (1.0 + 1.5 * j)));
            in_material.push_back(material);
          }
        }
      }
    }
  }
  const auto started = std::chrono::steady_clock::now();
  const std::vector<std::vector<double>> found = crossings(shape, grid);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
  std::printf("segments_crossings_holes: touching: %zu lines crossed in %.2f s\n", grid.size(), seconds);
  CHECK(mitcad::test_time::within(seconds, 3.0, "the lines across the touching holes"));
  std::size_t wrong = 0;
  for (std::size_t k = 0; k < grid.size() && k < found.size(); ++k) {
    const std::size_t wanted = in_material[k] ? 4 : 0;
    if (found[k].size() != wanted) {
      if (wrong < 5) {
        std::fprintf(stderr, "segments_crossings_holes: touching: line %zu at (%.3f, %.3f): %zu crossings, wanted %zu\n",
                     k, grid[k].from.X(), grid[k].from.Y(), found[k].size() / 2, wanted / 2);
      }
      ++wrong;
    }
  }
  CHECK(wrong == 0);
  compare(shape, grid, found, 29, "touching holes");

  // 0.05 mm from each pair's corner in each quarter (in the holes, nothing;
  // in the material, twice), and lines across many pairs.
  std::vector<Line> special;
  for (int row = 0; row < kPairs; row += 3) {
    for (int column = 0; column < kPairs; column += 2) {
      const gp_Pnt c = pair_corner(row, column);
      for (const double sx : {-0.05, 0.05}) {
        for (const double sy : {-0.05, 0.05}) {
          special.push_back(vertical(c.X() + sx, c.Y() + sy));
        }
      }
    }
  }
  for (int k = 0; k < 12; ++k) {
    const double y = 5.0 + 24.0 * k;
    special.push_back({gp_Pnt(-10.0, y, -20.0), gp_Pnt(kSide + 10.0, y + 9.0, kThickness + 20.0)});
    special.push_back({gp_Pnt(y, -10.0, kThickness + 3.0), gp_Pnt(y + 13.0, kSide + 10.0, -3.0)});
  }
  const std::vector<std::vector<double>> near = crossings(shape, special);
  compare(shape, special, near, 1, "touching holes' corners and across");
}

// The spline plate (mm): its side, holes per row, their pitch and the first
// hole's centre.
constexpr double kSplineSide = 100.0;
constexpr int kSplineHoles = 4;
constexpr double kSplinePitch = 24.0;
constexpr double kSplineFirst = 14.0;

gp_Pnt spline_hole_centre(int row, int column) {
  return gp_Pnt(kSplineFirst + kSplinePitch * column, kSplineFirst + kSplinePitch * row, 0.0);
}

// The plate with its holes, every face's surface a B-spline, and the rims
// of the hole (1, 2) given kWideTolerance (their vertices too).
TopoDS_Shape spline_plate() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), kSplineSide, kSplineSide, kThickness).Shape();
  BRep_Builder builder;
  TopoDS_Compound holes;
  builder.MakeCompound(holes);
  for (int row = 0; row < kSplineHoles; ++row) {
    for (int column = 0; column < kSplineHoles; ++column) {
      const gp_Pnt c = spline_hole_centre(row, column);
      const gp_Ax2 below(gp_Pnt(c.X(), c.Y(), -5.0), gp_Dir(0.0, 0.0, 1.0));
      builder.Add(holes, BRepPrimAPI_MakeCylinder(below, kRadius, kThickness + 10.0).Shape());
    }
  }
  BRepAlgoAPI_Cut cut(box, holes);
  CHECK(cut.IsDone());
  BRepBuilderAPI_NurbsConvert convert(cut.Shape(), true);
  CHECK(convert.IsDone());
  const TopoDS_Shape shape = convert.Shape();
  // The plate is this test's own: its wide rims are set in place.
  const gp_Pnt wide = spline_hole_centre(1, 2);
  int widened = 0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::hypot(middle.X() - wide.X(), middle.Y() - wide.Y()) > kRadius + 1e-3) {
      continue;
    }
    builder.UpdateEdge(edge, kWideTolerance);
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (!first.IsNull()) {
      builder.UpdateVertex(first, kWideTolerance);
    }
    if (!last.IsNull()) {
      builder.UpdateVertex(last, kWideTolerance);
    }
    ++widened;
  }
  CHECK(widened >= 2);
  return shape;
}

void test_splines() {
  const mitcad::geometry::Shape shape(spline_plate());
  // For each hole 25 lines within 2.5 mm of its centre and one 8.5 mm beside
  // it, then the oblique ones.
  std::vector<Line> lines;
  std::vector<std::size_t> wanted;
  for (int row = 0; row < kSplineHoles; ++row) {
    for (int column = 0; column < kSplineHoles; ++column) {
      const gp_Pnt c = spline_hole_centre(row, column);
      for (int i = -2; i <= 2; ++i) {
        for (int j = -2; j <= 2; ++j) {
          lines.push_back(vertical(c.X() + 1.25 * i, c.Y() + 1.25 * j));
          wanted.push_back(0);
        }
      }
      lines.push_back(vertical(c.X() + 8.3, c.Y() + 1.7));
      wanted.push_back(4);
    }
  }
  const std::size_t upright = lines.size();
  for (int k = 0; k < 8; ++k) {
    const double y = 3.0 + 12.0 * k;
    lines.push_back({gp_Pnt(-10.0, y, -7.0), gp_Pnt(kSplineSide + 10.0, y + 5.0, kThickness + 6.0)});
    lines.push_back({gp_Pnt(y, -10.0, kThickness + 3.0), gp_Pnt(y + 7.0, kSplineSide + 10.0, -3.0)});
  }
  const std::vector<std::vector<double>> found = crossings(shape, lines);
  std::size_t wrong = 0;
  for (std::size_t k = 0; k < upright && k < found.size(); ++k) {
    wrong += found[k].size() == wanted[k] ? 0 : 1;
  }
  CHECK(wrong == 0);
  compare(shape, lines, found, 1, "spline faces");
  // (The faces are set up now, and each may get another thread.)
  CHECK(crossings(shape, lines) == found);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(segments_crossings_holes) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "plate") {
    test_plate();
  } else if (part == "touching") {
    test_touching();
  } else if (part == "splines") {
    test_splines();
  } else {
    std::fprintf(stderr, "usage: segments_crossings_holes plate|touching|splines\n");
    return 2;
  }
  if (failures == 0) {
    std::printf("segments_crossings_holes: %s: all checks passed\n", part.c_str());
  }
  return failures == 0 ? 0 : 1;
}
