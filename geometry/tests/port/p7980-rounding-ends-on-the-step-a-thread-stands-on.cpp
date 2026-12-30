// SPDX-License-Identifier: MIT
// Port patch 7980: a rounding along a thread's crest ends on the flat step the
// thread stands on.
//
// A groove cut round a bar down to a step: the thread between its turns stands
// on the step's plane, on the bar's own cylinder. The flank and the plane meet
// in a concave crease that spirals from the crest in to the root, at a few
// degrees to the crest's edge. The plane, prolonged, cuts a rounding of that
// edge. Port patch 7150 took the crease for a slight valley across a hole's
// mouth and closed the rounding with a face upright on it: a sliver of 0.06
// mm2 and a fin between it and the bar's side, and later roundings did not find
// their edges.
//
// The rule's bounds, on a hole down through a straight valley beside its axis
// (the valley leaves the hole's edge at an angle that the distance sets): just
// above 30 degrees the face stands on the valley, just below it the slope
// beyond ends the rounding, and where that slope would reach the wall only past
// the edge's other end, the face on the valley stays.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../thread_on_a_step.hpp"
#include "port_test.hpp"

namespace {

using thread_on_a_step::kDegree;

constexpr double kHole = 8.0;

double least_face(const TopoDS_Shape& shape) {
  double least = 1e100;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    least = std::min(least, port::area_of(f.Current()));
  }
  return least;
}

// The edges dressed, the contours selected as MitCad does.
TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, bool round, double size) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  TopoDS_Shape result;
  if (round) {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(size, edge);
      }
    }
    result = port::built(fillet, "fillet");
  } else {
    BRepFilletAPI_MakeChamfer chamfer(body);
    chamfer.SetTangentEdges(true);
    chamfer.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (chamfer.Contour(edge) == 0) {
        chamfer.Add(size, edge);
      }
    }
    result = port::built(chamfer, "chamfer");
  }
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  return ok ? result : TopoDS_Shape();
}

// Each of the crest's two edges, rounded and chamfered: only one of them leaves
// the step beside the crease, and both have as many faces, none of them small.
void test_crest_edge_ends_on_the_step() {
  const TopoDS_Shape body = thread_on_a_step::threaded_bar(30.0);
  CHECK(port::valid(body) && port::count_of(body, TopAbs_SOLID) == 1);
  const std::vector<TopoDS_Edge> crest = thread_on_a_step::crest_edges(body);
  CHECK(crest.size() == 2);
  if (crest.size() != 2) {
    return;
  }
  for (const bool round : {true, false}) {
    int faces[2] = {0, 0};
    for (int i = 0; i < 2; ++i) {
      const TopoDS_Shape result = dressed(body, {crest[i]}, round, 0.4);
      if (result.IsNull()) {
        continue;
      }
      faces[i]           = port::count_of(result, TopAbs_FACE);
      const double least = least_face(result);
      std::printf("a thread on a step, edge %d %s: %d faces, the least %.4f mm2\n", i + 1,
                  round ? "rounded" : "chamfered", faces[i], least);
      CHECK(least > 1.0);
    }
    CHECK(faces[0] > 0 && faces[0] == faces[1]);
  }
}

// A block with a valley along x at z = 20, flat at y > 0 and rising by 16
// degrees at y < 0, and a hole down through it, its axis `beside` it at y > 0.
TopoDS_Shape hole_beside_a_valley(double beside) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-44.0, -44.0, -30.0));
  outline.Add(gp_Pnt(-44.0, 44.0, -30.0));
  outline.Add(gp_Pnt(-44.0, 44.0, 20.0));
  outline.Add(gp_Pnt(-44.0, 0.0, 20.0));
  outline.Add(gp_Pnt(-44.0, -44.0, 20.0 - 44.0 * std::tan(16.0 * kDegree)));
  outline.Close();
  const TopoDS_Shape print =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(88.0, 0.0, 0.0)).Shape();
  const TopoDS_Shape valley =
    BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, 0.0), 80.0, 80.0, 25.0).Shape(), print).Shape();
  const gp_Ax2 axis(gp_Pnt(0.0, beside, -5.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, 1.0, 0.0));
  return BRepAlgoAPI_Cut(valley, BRepPrimAPI_MakeCylinder(axis, kHole, 60.0).Shape()).Shape();
}

// The short edge on the slope: the valley leaves it at 31.8, 28.2 and 20.4
// degrees. A face on the valley at each end, or none.
void test_valley_beside_the_hole_s_axis() {
  struct {
    double beside;
    int    ends;
  } const cases[] = {{6.8, 2}, {7.05, 0}, {7.5, 2}};
  for (const auto& [beside, ends] : cases) {
    const TopoDS_Shape             body  = hole_beside_a_valley(beside);
    const double                   axis  = beside;
    const std::vector<TopoDS_Edge> edges = port::edges_where(body, [axis](const gp_Pnt& mid) {
      return std::abs(std::hypot(mid.X(), mid.Y() - axis) - kHole) < 1e-4 && mid.Y() < 0.0 && mid.Z() > 1.0
             && mid.Z() < 24.0;
    });
    CHECK(edges.size() == 1);
    if (edges.size() != 1) {
      continue;
    }
    const TopoDS_Shape result = dressed(body, edges, true, 0.2);
    if (result.IsNull()) {
      continue;
    }
    const int more = port::count_of(result, TopAbs_FACE) - port::count_of(body, TopAbs_FACE);
    std::printf("a hole %.2f beside a valley: %d faces more\n", beside, more);
    CHECK(more == 1 + ends);
  }
}

} // namespace

MITCAD_PORT_TEST("7980", test_crest_edge_ends_on_the_step);
MITCAD_PORT_TEST("7980", test_valley_beside_the_hole_s_axis);
