// SPDX-License-Identifier: MIT
// Port patch 7656 (mitcad#7656): two tubes that touch along their sides are
// both in their union, and the one cut by the other is left whole.
//
// Where one tube has an edge round it whose vertex is wide and lies close
// beside the touching line, that vertex splits the other tube's rim into a
// piece of half a millimetre and one of 37 mm, both between the same two
// vertices. The long piece was taken for the short one: the face that ends on
// the rim could not be closed, and its tube was missing from the result.
//
// The reported bodies are two pieces of a bar of 12 mm bent in two layers
// 12 mm apart. Over the first 43 mm of the first one the second leans into it
// by less than 0.01 mm. The wide vertex is a mitre's corner, 0.0775 mm, where
// the second one's line meets its arc at 0.12 degrees.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_TransitionMode.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi          = 3.14159265358979323846;
constexpr double kRadius      = 6.0;    // mm, the bar's
constexpr double kStraight    = 43.0;   // mm, the line before the bend
constexpr double kVertexWidth = 0.0775; // mm, the mitre's corner

TopoDS_Edge line(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

TopoDS_Edge arc(const gp_Pnt& a, const gp_Pnt& on, const gp_Pnt& b) {
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, on, b).Value()).Edge();
}

TopoDS_Wire wire_of(const std::vector<TopoDS_Edge>& edges) {
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : edges) {
    wire.Add(edge);
  }
  return wire.Wire();
}

// The circle about the spine's start, as `pieces` arcs of equal length, the
// first from `turn` past +y on.
TopoDS_Wire round_profile(const gp_Pnt& center, const gp_Dir& along, int pieces, double turn) {
  const gp_Circ circle(gp_Ax2(center, along, gp_Dir(0.0, 1.0, 0.0)), kRadius);
  if (pieces == 1) {
    return wire_of({BRepBuilderAPI_MakeEdge(circle).Edge()});
  }
  std::vector<TopoDS_Edge> arcs;
  const double             step = 2.0 * kPi / pieces;
  for (int i = 0; i < pieces; ++i) {
    arcs.push_back(BRepBuilderAPI_MakeEdge(circle, turn + i * step, turn + (i + 1) * step).Edge());
  }
  return wire_of(arcs);
}

// Swept as a pipe is: mitred from a turn of 1e-4 rad on.
TopoDS_Shape swept(const TopoDS_Wire& spine, const TopoDS_Wire& profile) {
  BRepOffsetAPI_MakePipeShell pipe(spine);
  pipe.SetTolerance(1.0e-4, 1.0e-4, 1.0e-2);
  pipe.SetMode(false);
  pipe.SetTransitionMode(BRepBuilderAPI_RightCorner, 1.0e-4);
  pipe.Add(profile, false, false);
  pipe.Build();
  return pipe.IsDone() && pipe.MakeSolid() ? pipe.Shape() : TopoDS_Shape();
}

TopoDS_Shape first_layer() {
  const gp_Pnt start(-69.0, 0.0, -122.0), up(-69.0, 0.0, -79.0), left(-21.0000000000001, 0.0, -31.0),
      right(21.0, 0.0, -31.0), down(69.0, 0.0, -78.9999999999999);
  return swept(wire_of({line(start, up), arc(up, gp_Pnt(-54.9411254969544, 0.0, -45.0588745030457), left),
                        line(left, right), arc(right, gp_Pnt(54.9411254969543, 0.0, -45.0588745030456), down),
                        line(down, gp_Pnt(69.0, 0.0, -175.797486724958))}),
               round_profile(start, gp_Dir(0.0, 0.0, 1.0), 1, 0.0));
}

TopoDS_Shape second_layer() {
  const gp_Pnt start(-68.4812011710042, 11.9548870583485, -320.999999999999), up(-69.0, 12.0, -79.0),
      left(-21.0000000000001, 12.0, -31.0);
  return swept(wire_of({line(start, up), arc(up, gp_Pnt(-54.9411254969544, 12.0, -45.0588745030457), left),
                        line(left, gp_Pnt(-7.0, 12.0, -31.0))}),
               round_profile(start, gp_Dir(gp_Vec(start, up)), 2, 0.5 * kPi));
}

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation&& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

void check_holds(const char* what, const TopoDS_Shape& result, int expected, double volume, double off) {
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const int    solids = port::count_of(result, TopAbs_SOLID);
  const double held   = solids == 0 ? 0.0 : port::volume_of(result);
  std::printf("  %s: %d solids, volume %.4f of %.4f\n", what, solids, held, volume);
  CHECK(port::valid(result));
  CHECK(solids == expected);
  CHECK(std::abs(held - volume) <= off);
}

// The two joined in both orders and each cut by the other. `joined`: the
// union's solids; `common`: what the two share, at most; `off`: how far a
// volume may be from the bodies' own.
void check_joined_and_cut(const TopoDS_Shape& first, const TopoDS_Shape& second, int joined, double common,
                          double off) {
  const double a = port::volume_of(first), b = port::volume_of(second);
  check_holds("first with second", result_of(BRepAlgoAPI_Fuse(), first, second), joined, a + b, common + off);
  check_holds("second with first", result_of(BRepAlgoAPI_Fuse(), second, first), joined, a + b, common + off);
  check_holds("first less second", result_of(BRepAlgoAPI_Cut(), first, second), 1, a, common + off);
  check_holds("second less first", result_of(BRepAlgoAPI_Cut(), second, first), 1, b, common + off);
}

void test_layers_of_a_bent_bar_joined_and_cut() {
  const TopoDS_Shape first = first_layer(), second = second_layer();
  CHECK(port::valid(first) && port::valid(second));
  if (first.IsNull() || second.IsNull()) {
    return;
  }
  // The mitre's wide corner makes the case
  const double widest = port::max_tolerance(second);
  std::printf("bent bar, widest vertex %.4f\n", widest);
  CHECK(widest > 0.07 && widest < 0.09);
  check_joined_and_cut(first, second, 1, 0.04, 0.5);
}

// Two cylinders that touch along a line, the second going on past the first
// with an edge round it where the first one ends; that edge's vertex, as wide
// as the mitre's, lies `beside` mm from the touching line. The second one is in
// spline form, as a mitre's edge is: of two circles' pieces the kernel looks
// along the long one first, and mostly finds that it leaves the short one.
void test_wide_vertex_beside_the_touching_line() {
  const gp_Dir       z(0.0, 0.0, 1.0);
  const TopoDS_Shape first =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), z, gp_Dir(0.0, 1.0, 0.0)), kRadius, kStraight).Shape();
  // 1.5 mm beside, the vertex does not reach the first one's rim and splits
  // nothing: right without the patch too.
  for (const double beside : {0.2, 0.3, 0.48, 0.6, 0.65, 1.5}) {
    const double turn = std::asin(beside / kRadius);
    const gp_Dir seam(-std::sin(turn), -std::cos(turn), 0.0);
    const gp_Pnt foot(0.0, 2.0 * kRadius, 0.0), middle(0.0, 2.0 * kRadius, kStraight);
    const TopoDS_Shape whole =
        result_of(BRepAlgoAPI_Fuse(), BRepPrimAPI_MakeCylinder(gp_Ax2(foot, z, seam), kRadius, kStraight).Shape(),
                  BRepPrimAPI_MakeCylinder(gp_Ax2(middle, z, seam), kRadius, 20.0).Shape());
    CHECK(!whole.IsNull());
    if (whole.IsNull()) {
      continue;
    }
    const TopoDS_Shape second  = BRepBuilderAPI_NurbsConvert(whole, true).Shape();
    int                widened = 0;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
    TopExp::MapShapes(second, TopAbs_VERTEX, vertices);
    for (int i = 1; i <= vertices.Extent(); ++i) {
      const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
      if (std::abs(BRep_Tool::Pnt(vertex).Z() - kStraight) < 1.0e-6) {
        BRep_Builder().UpdateVertex(vertex, kVertexWidth);
        ++widened;
      }
    }
    std::printf("cylinders, the vertex %.2f beside\n", beside);
    CHECK(widened == 1);
    CHECK(port::valid(second));
    check_joined_and_cut(first, second, 2, 0.0, 0.2);
  }
}

} // namespace

MITCAD_PORT_TEST("7656", test_layers_of_a_bent_bar_joined_and_cut);
MITCAD_PORT_TEST("7656", test_wide_vertex_beside_the_touching_line);
