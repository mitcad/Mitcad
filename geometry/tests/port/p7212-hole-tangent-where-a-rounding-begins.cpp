// SPDX-License-Identifier: MIT
// Port patch 7212 (mitcad#7212, its fourth part mended with mitcad#7843): a
// vertex on a border is kept off a section line only when it lies on another
// one by its own tolerance, not by the width it got on the way.
//
// A bar has a V-groove along its flat side, the groove's edges and its bottom
// rounded, and a round hole goes across it whose wall touches the flat side.
// So the hole touches and crosses each rounding in the point where that one
// begins, on the border of the two faces. The roundings' circles are 1.3e-11 mm
// too small, as a solved sketch has them. The section lines stop 1e-5 mm short
// of the point then, with a crumb of 3e-7 mm beside them. The vertex there,
// widened to reach the first line, was taken to lie on the crumb and kept off
// the second one: the walls of the groove stayed inside the hole, and Common
// was 1.1 and 6.4 mm3 too large. A connector's hole in a profile bar took 2 mm3
// too much of it that way.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_Circle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHole = 4.5; // mm, the hole's radius and the flat side's height

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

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

struct Groove {
  double rounding; // mm
  double deep;     // mm
  double common;   // mm3, from the section
};

// The bar along x from -8.5 to 8.5, the groove's middle at z = 0; its walls
// lean 60 degrees from the flat side. `half` is half its width in z.
TopoDS_Shape grooved_bar(const Groove& groove, double& half) {
  const double lean   = std::acos(-1.0) / 6.0;
  const double r      = groove.rounding;
  const double bottom = kHole - groove.deep;
  const double y1     = bottom + r * (1.0 - std::cos(lean));
  const double z1     = r * std::sin(lean);
  const double y2     = kHole - r * (1.0 - std::cos(lean));
  const double z2     = z1 + (y2 - y1) * std::cos(lean) / std::sin(lean);
  const double z3     = z2 + r * std::sin(lean);
  half                = z3 + 3.0;
  const auto   at     = [](double y, double z) { return gp_Pnt(-8.5, y, z); };
  const auto   edging = [&](double z) {
    return occ::handle<Geom_Curve>(new Geom_Circle(gp_Ax2(at(kHole - r, z), gp::DX()), r - 1.3e-11));
  };
  const gp_Pnt corners[10] = {at(0.0, -half), at(kHole, -half), at(kHole, -z3), at(y2, -z2), at(y1, -z1),
                              at(y1, z1),     at(y2, z2),       at(kHole, z3),  at(kHole, half), at(0.0, half)};
  std::vector<TopoDS_Vertex> vertices;
  for (const gp_Pnt& corner : corners) {
    vertices.push_back(BRepBuilderAPI_MakeVertex(corner).Vertex());
  }
  const occ::handle<Geom_Curve> lowest(GC_MakeArcOfCircle(corners[4], at(bottom, 0.0), corners[5]).Value());
  BRepBuilderAPI_MakeWire wire;
  for (std::size_t i = 0; i < vertices.size(); ++i) {
    const TopoDS_Vertex& from = vertices[i];
    const TopoDS_Vertex& to   = vertices[(i + 1) % vertices.size()];
    if (i == 2) {
      wire.Add(BRepBuilderAPI_MakeEdge(edging(-z3), from, to).Edge());
    } else if (i == 4) {
      wire.Add(BRepBuilderAPI_MakeEdge(lowest, from, to).Edge());
    } else if (i == 6) {
      wire.Add(BRepBuilderAPI_MakeEdge(edging(z3), from, to).Edge());
    } else {
      wire.Add(BRepBuilderAPI_MakeEdge(from, to).Edge());
    }
  }
  CHECK(wire.IsDone());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire()).Face(), gp_Vec(17.0, 0.0, 0.0)).Shape();
}

void test_hole_that_touches_where_a_rounding_begins() {
  for (const Groove& groove : {Groove{0.2, 0.489, 250.4940}, Groove{0.5, 1.0, 311.6578}}) {
    double             half = 0.0;
    const TopoDS_Shape bar  = grooved_bar(groove, half);
    const TopoDS_Shape hole =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -half - 1.0), gp::DZ(), gp::DX()), kHole, 2.0 * half + 2.0)
            .Shape();
    CHECK(port::valid(bar));
    const double volumes[2] = {port::volume_of(bar), port::volume_of(hole)};
    for (const bool reversed : {false, true}) {
      const TopoDS_Shape& first  = reversed ? hole : bar;
      const TopoDS_Shape& second = reversed ? bar : hole;
      BRepAlgoAPI_Common  common;
      BRepAlgoAPI_Fuse    fuse;
      BRepAlgoAPI_Cut     cut;
      const TopoDS_Shape  shapes[3] = {result_of(common, first, second), result_of(fuse, first, second),
                                       result_of(cut, first, second)};
      double              held[3]   = {0.0, 0.0, 0.0};
      for (int i = 0; i < 3; ++i) {
        if (shapes[i].IsNull()) {
          return;
        }
        held[i] = port::volume_of(shapes[i]);
        CHECK(port::valid(shapes[i]));
      }
      // (What is left of the bar is two pieces that meet in the lines where the
      // hole touches the flat side, so Cut has edges of four faces.)
      CHECK(badly_used_edges(shapes[0]) == 0);
      CHECK(badly_used_edges(shapes[1]) == 0);
      std::printf("rounded by %.1f mm%s: common %.4f of %.4f, fuse %.4f, cut %.4f\n", groove.rounding,
                  reversed ? ", reversed" : "", held[0], groove.common, held[1], held[2]);
      CHECK(std::abs(held[0] - groove.common) <= 5.0e-3);
      CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 5.0e-3);
      CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 5.0e-3);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7212", test_hole_that_touches_where_a_rounding_begins);
