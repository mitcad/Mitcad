// SPDX-License-Identifier: MIT
// Port patch 8332 (W-332), OCCT alone: walls round a block's straight front edge
// that turns between concave and convex, a ruled part leaning out over it (patch
// 6761's block), the arc join, the block's top and bottom open, or its top alone.
// They were not made or not valid, by five first wrong steps; the patch's header
// names them, and each wall below says which one it had.
//
// Expected of each: one valid solid, no new face nearer to a kept one than the wall
// (the nodes of its triangles, within 0.002), and the calculated volume: the points
// outside the block (inside it for a wall inside) nearer than the wall to its
// sides, those run on past the open top and bottom, integrated numerically from the
// front's formula. The kernel's walls are within 0.3 mm3 of it.

#include "port_test.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Poly_Triangulation.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>

namespace {

struct Wall {
  double front[3]; // the top's front: a Bezier curve's three points, behind the block's
  double length;
  double height; // of the ruled part
  double wall;   // below 0: outside
  double volume;
};

// 24 deep, a box 15 high under the ruled part.
TopoDS_Shape block(const Wall& w) {
  const double            l = w.length;
  const double            h = w.height;
  const gp_Pnt            low[4] = {gp_Pnt(0, 0, 0), gp_Pnt(l, 0, 0), gp_Pnt(l, 24, 0), gp_Pnt(0, 24, 0)};
  BRepBuilderAPI_MakeWire foot;
  for (int i = 0; i < 4; ++i) {
    foot.Add(BRepBuilderAPI_MakeEdge(low[i], low[(i + 1) % 4]).Edge());
  }
  NCollection_Array1<gp_Pnt> poles(1, 3);
  for (int i = 0; i < 3; ++i) {
    poles(i + 1) = gp_Pnt(l * i / 2.0, w.front[i], h);
  }
  const occ::handle<Geom_BezierCurve> front = new Geom_BezierCurve(poles);
  BRepBuilderAPI_MakeWire             head;
  head.Add(BRepBuilderAPI_MakeEdge(front).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(poles(3), gp_Pnt(l, 24, h)).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(l, 24, h), gp_Pnt(0, 24, h)).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 24, h), poles(1)).Edge());
  BRepOffsetAPI_ThruSections side(true, true);
  side.AddWire(foot.Wire());
  side.AddWire(head.Wire());
  side.Build();
  BRepAlgoAPI_Fuse             fuse(side.Shape(), BRepPrimAPI_MakeBox(gp_Pnt(0, 0, -15), gp_Pnt(l, 24, 0)).Shape());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// Flat, and at the body's top; or at its bottom, where that is open too.
bool opened(const TopoDS_Shape& face, bool bottom_too) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return z2 - z1 < 1e-6 && (bottom_too || z1 > 0.0);
}

// The nodes of the faces that the kept faces and their edges generated.
double nearest_new_face(BRepOffsetAPI_MakeThickSolid& maker, const TopoDS_Shape& kept) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> from;
  TopExp::MapShapes(kept, TopAbs_FACE, from);
  TopExp::MapShapes(kept, TopAbs_EDGE, from);
  const BRepMesh_IncrementalMesh mesh(maker.Shape(), 0.05, false, 0.2);
  BRep_Builder                   builder;
  TopoDS_Compound                nodes;
  builder.MakeCompound(nodes);
  for (int i = 1; i <= from.Extent(); ++i) {
    for (NCollection_List<TopoDS_Shape>::Iterator it(maker.Generated(from(i))); it.More(); it.Next()) {
      if (it.Value().ShapeType() != TopAbs_FACE) {
        continue;
      }
      TopLoc_Location location;
      const auto      triangles = BRep_Tool::Triangulation(TopoDS::Face(it.Value()), location);
      CHECK(!triangles.IsNull());
      for (int n = 1; !triangles.IsNull() && n <= triangles->NbNodes(); ++n) {
        const gp_Pnt node = triangles->Node(n).Transformed(location.Transformation());
        builder.Add(nodes, BRepBuilderAPI_MakeVertex(node).Vertex());
      }
    }
  }
  const BRepExtrema_DistShapeShape distance(nodes, kept);
  return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : 0.0;
}

void check_wall(const Wall& w, bool bottom_open = true) {
  std::printf("front %g, %g, %g, %g long, %g high, wall %g\n", w.front[0], w.front[1], w.front[2], w.length, w.height,
              w.wall);
  const TopoDS_Shape body = block(w);
  CHECK(port::valid(body));
  NCollection_List<TopoDS_Shape> open;
  BRep_Builder                   builder;
  TopoDS_Compound                kept;
  builder.MakeCompound(kept);
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (opened(it.Current(), bottom_open)) {
      open.Append(it.Current());
    } else {
      builder.Add(kept, it.Current());
    }
  }
  CHECK(open.Extent() == (bottom_open ? 2 : 1));
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -w.wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc, false);
  } catch (const Standard_Failure& failure) {
    std::printf("raised: %s\n", failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("not done: error %d\n", static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const double volume = port::volume_of(maker.Shape());
  const double least = nearest_new_face(maker, kept);
  std::printf("volume %.3f for %.3f, nearest new face %.5f, tolerance %.2e\n", volume, w.volume, least,
              port::max_tolerance(maker.Shape()));
  CHECK(port::valid(maker.Shape()));
  CHECK(port::count_of(maker.Shape(), TopAbs_SOLID) == 1);
  CHECK(std::abs(least - std::abs(w.wall)) <= 0.002);
  CHECK(std::abs(volume - w.volume) <= 0.5);
}

void test_walls_outside_a_corner_where_tubes_touch() {
  for (const Wall& w : {
           // a touch of the crease's tube with the lower front's offset, traced on as a section
           Wall{{6, -3, -3}, 60, 20, -0.9, 5369.579},
           Wall{{6, -3, -3}, 60, 20, -1.0, 5977.269},
           // that, and the tubes' section extended from beside the corner back to it
           Wall{{6, -3, -3}, 60, 20, -1.1, 6587.174},
           // sections of one face that touch, crossed beside the third section
           Wall{{-2, 7, -5}, 60, 20, -0.8, 4841.459},
           Wall{{-2, 7, -5}, 60, 20, -0.9, 5456.605},
           // two sections of the same two tubes on one line
           Wall{{-6, 3, 3}, 60, 20, -0.5, 2991.023},
           // the same where one comes upon the other at an angle
           Wall{{-2, 7, -5}, 60, 13, -0.9, 4358.142},
           // other fronts and sizes
           Wall{{-4, 6, -1}, 47.3, 13, -0.5, 2039.381},
           Wall{{5, 2, -6}, 60, 20, -2.0, 12269.557},
       }) {
    check_wall(w);
  }
}

// The top border of the front's offset swings off its surface between x = 46.35 and
// 46.85, and the side's offset meets it there: at 0.45 and 0.5 further off than the
// tolerances reach, at 0.55 hardly within them (right before the patch).
void test_walls_inside_beside_a_border_that_swings() {
  for (const Wall& w : {Wall{{8, -10, 6}, 47.3, 20, 0.45, 2170.969}, Wall{{8, -10, 6}, 47.3, 20, 0.5, 2408.791},
                        Wall{{8, -10, 6}, 47.3, 20, 0.55, 2645.928}}) {
    check_wall(w);
  }
}

// The bottom closed: the wall's floor besides, and outside its rounded rim, a quarter
// of a cylinder along each edge and an eighth of a ball at each corner.
void test_walls_with_the_top_alone_open() {
  constexpr double kPi = 3.14159265358979323846;
  const double     floor = 60 * 24 * 0.9 + kPi / 4 * 0.9 * 0.9 * 2 * (60 + 24) + kPi * 2 / 3 * 0.9 * 0.9 * 0.9;
  check_wall({{6, -3, -3}, 60, 20, -0.9, 5369.579 + floor}, false);
  check_wall({{8, -10, 6}, 47.3, 20, 0.5, 2408.791 + (47.3 - 1) * (24 - 1) * 0.5}, false);
}

} // namespace

MITCAD_PORT_TEST("8332", test_walls_outside_a_corner_where_tubes_touch);
MITCAD_PORT_TEST("8332", test_walls_inside_beside_a_border_that_swings);
MITCAD_PORT_TEST("8332", test_walls_with_the_top_alone_open);
