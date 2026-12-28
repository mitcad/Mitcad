// SPDX-License-Identifier: MIT
// Port patch 7245 (mitcad#7245): a crossing put on a long intersection line
// takes time by the line's length, not by its square.
//
// Where an intersection line crosses a face's edge, IntPatch_RstInt puts a
// vertex on it and needs the line's direction there. Where the two points
// beside the crossing lie closer together than the edge's tolerance it goes
// along the line for a point farther off (VerifyTgline), comparing each with
// the one at the crossing. The line's points are an NCollection_Sequence,
// which looks for an element from the one asked for last: the point at the
// crossing, asked for again at each step, was looked for over all the points
// between the two.
//
// The line: 60 000 points 1e-6 apart along x, where the plane y = 0 meets the
// square |x|, |y| <= 1 of the plane z = 0, crossing the square's side x = 1
// between two points near its middle. The whole line is 0.06 long. With a
// tolerance of 0.05 no point lies that far from the crossing, and all of them
// are compared; with 1e-7 the two beside it do, and none is. The first takes
// no more than ten times as long as the second (by calculation 1.3e9 steps
// along the sequence without the patch, 6e4 with it), and both put one vertex on
// the side, at (1, 0, 0). OCCT then gives the line a vertex at each of its ends
// too, on no side, and makes the crossing a point of the line: a new one, or, with
// the wide tolerance, in place of the three points beside it.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>

#include <Adaptor3d_TopolTool.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Plane.hxx>
#include <IntPatch_Point.hxx>
#include <IntPatch_RstInt.hxx>
#include <IntPatch_WLine.hxx>
#include <IntSurf_LineOn2S.hxx>
#include <IntSurf_PntOn2S.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr int kPoints = 60000;
constexpr double kStep = 1.0e-6;
// The points before the crossing, which lies 0.4 of a step after the last.
constexpr int kBefore = 29000;

occ::handle<IntPatch_WLine> line_across_the_side() {
  const occ::handle<IntSurf_LineOn2S> points = new IntSurf_LineOn2S();
  for (int i = 1; i <= kPoints; ++i) {
    const double x = 1.0 + (i - kBefore - 0.4) * kStep;
    IntSurf_PntOn2S point;
    point.SetValue(gp_Pnt(x, 0.0, 0.0), x, 0.0, x, 0.0);
    points->Add(point);
  }
  return new IntPatch_WLine(points, false);
}

// The best time of three, in seconds, of putting the crossing on the line;
// checks the vertex each time.
double seconds_to_put_the_crossing(double tolerance) {
  const occ::handle<GeomAdaptor_Surface> square = new GeomAdaptor_Surface(
      new Geom_Plane(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0))), -1.0, 1.0, -1.0, 1.0);
  const occ::handle<GeomAdaptor_Surface> across = new GeomAdaptor_Surface(
      new Geom_Plane(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0))), -10.0, 10.0, -10.0,
      10.0);
  const occ::handle<Adaptor3d_TopolTool> domain = new Adaptor3d_TopolTool(square);
  double best = 1.0e9;
  for (int run = 0; run < 3; ++run) {
    const occ::handle<IntPatch_WLine> line = line_across_the_side();
    const auto start = std::chrono::steady_clock::now();
    IntPatch_RstInt::PutVertexOnLine(line, square, domain, across, true, tolerance);
    best = std::min(best, std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count());
    int on_the_side = 0;
    for (int i = 1; i <= line->NbVertex(); ++i) {
      const IntPatch_Point& vertex = line->Vertex(i);
      if (!vertex.IsOnDomS1()) {
        continue;
      }
      ++on_the_side;
      const double parameter = vertex.ParameterOnLine();
      std::printf("tolerance %g: vertex %d of %d on the side, at x = %.9f, parameter %.3f of %d points\n", tolerance, i,
                  line->NbVertex(), vertex.Value().X(), parameter, line->NbPnts());
      CHECK(vertex.Value().Distance(gp_Pnt(1.0, 0.0, 0.0)) < 1.0e-8);
      CHECK(std::abs(parameter - kBefore) < 1.5);
      CHECK(line->Point(static_cast<int>(parameter)).Value().Distance(vertex.Value()) < 1.0e-8);
    }
    CHECK(on_the_side == 1);
  }
  return best;
}

void test_crossing_on_a_line_of_close_points() {
  const double beside = seconds_to_put_the_crossing(1.0e-7);
  const double along = seconds_to_put_the_crossing(0.05);
  std::printf("a crossing on %d points: %.4f s with its direction from the points beside it, %.4f s looked for along "
              "the whole line\n",
              kPoints, beside, along);
  CHECK(along < 10.0 * beside);
}

MITCAD_PORT_TEST("7245", test_crossing_on_a_line_of_close_points);

} // namespace
