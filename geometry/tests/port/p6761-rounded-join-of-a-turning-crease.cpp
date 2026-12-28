// SPDX-License-Identifier: MIT
// Port patch 6761 (mitcad#6761; the body reported is GitHub
// mitcad/Mitcad#641's three-way pipe): the Rounded shell (the thick solid,
// arc join) of a body whose creases turn from concave to convex inside their
// edges.
//
// The body: a ruled side from a circle of radius 20 at z = 0 (on the z axis)
// to one of 10 at z = -40 centred at x = 25 (an oblique cone), a cylinder of
// 20 from z = 0 to 15 on it and one of 10 under it down to z = -55, joined.
// Along the top rim, at the angle t round it, the side leans out from the
// axis by (25 cos t - 10) / 40 going down: the rim is concave where
// cos t > 10 / 25 and convex past it, the faces tangent at 66.4 degrees; the
// lower rim the other way round. Shelled 2 inside with both ends open: before,
// the kernel took the kind at an edge's middle for the whole edge and rolled
// a tube along all of it, the offsets of the faces ran on past their section
// where the rim is convex, and the inside of the wall crossed itself, in a
// solid the checker calls valid.
//
// Shelled 1 inside, the sections of the offsets along the convex parts are
// flat slivers over the rims, and the intersection of the offsets missed
// them.
//
// The three-way pipe itself (the body of the port test 2418, built there the
// same way: MitCad's loft, a cylinder on each end, mirrored and joined, the
// crotch rounded 20), shelled 5 inside with its three ends open: besides its
// rims, the crotch's rounding vanishes to a point where the top cylinder
// touches it, and the offsets of the two meet there in a short edge (0.118
// long), which the arc join did not look for: no closed wall.
//
// A block 60 x 24 x 15 with a ruled part 20 high on it, whose front runs from
// the block's straight front edge to a curve that leans out in the middle and
// in at both sides: that edge turns twice, and the tube on its middle piece
// closes in a point at both ends. The kernel measured the angle of a tube at
// points chosen by the bend of its curves, on straight ones at the ends alone:
// 0 there, a section of one pole, and GeomFill_CircularBlendFunc::GetTolerance
// wrote beside an array (the process ended with a double free).
//
// Expected: one valid solid, and no point of the wall's inside nearer than
// the wall to a face kept (the nodes of the inside's triangles, which lie on
// its faces, within 0.002).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <string>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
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
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "port_test.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kTop = 20.0;
constexpr double kBottom = 10.0;
constexpr double kShift = 25.0;
constexpr double kHeight = 40.0;
constexpr double kEnds = 15.0;

TopoDS_Wire circle(double x, double z, double radius) {
  const gp_Circ circ(gp_Ax2(gp_Pnt(x, 0, z), gp_Dir(0, 0, 1)), radius);
  return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circ).Edge()).Wire();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse fuse(a, b);
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

TopoDS_Shape elbow() {
  BRepOffsetAPI_ThruSections side(true, true);
  side.AddWire(circle(0, 0, kTop));
  side.AddWire(circle(kShift, -kHeight, kBottom));
  side.Build();
  if (!side.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape up =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), kTop, kEnds).Shape();
  const TopoDS_Shape down =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kShift, 0, -kHeight - kEnds), gp_Dir(0, 0, 1)), kBottom, kEnds)
          .Shape();
  const TopoDS_Shape half = fused(side.Shape(), up);
  return half.IsNull() ? half : fused(half, down);
}

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape whole = fused(a, b);
  if (whole.IsNull()) {
    return whole;
  }
  ShapeUpgrade_UnifySameDomain unify(whole, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The three-way pipe with its crotch rounded 20 (the port test 2418's).
TopoDS_Shape pipe() {
  const auto section = [](double cx, double z, double radius, const char* name) {
    g::LoftSection s;
    s.frame.origin = gp_Pnt(0, 0, z);
    s.region = g::circle_region(cx, 0, radius);
    s.region.loops[0].segments[0].name = name;
    s.region.name = std::string("r{") + name + "}";
    return s;
  };
  g::LoftSpec spec;
  spec.feature = "F4";
  spec.sections = {section(0.0, 315.0, 170.0, "c2"), section(225.0, 0.0, 85.0, "c1")};
  spec.merge_tangent = true;
  const TopoDS_Shape up =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 315.0), gp_Dir(0, 0, 1)), 170.0, 60.0).Shape();
  const TopoDS_Shape down =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(225.0, 0, -15.0), gp_Dir(0, 0, 1)), 85.0, 15.0).Shape();
  const TopoDS_Shape right = joined(joined(g::loft(spec)->occt(), up), down);
  if (right.IsNull()) {
    return right;
  }
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)));
  const TopoDS_Shape body = joined(right, BRepBuilderAPI_Transform(right, mirror, true).Shape());
  if (body.IsNull()) {
    return body;
  }
  // The crease between the two cones, in the plane x = 0 below the top.
  return port::rounded(body, port::edges_where(body, [](const gp_Pnt& p) {
                         return std::abs(p.X()) < 1e-3 && p.Z() < 314.0;
                       }),
                       20.0);
}

// The block whose straight front edge turns twice.
TopoDS_Shape block() {
  const gp_Pnt low[4] = {gp_Pnt(0, 0, 0), gp_Pnt(60, 0, 0), gp_Pnt(60, 24, 0), gp_Pnt(0, 24, 0)};
  BRepBuilderAPI_MakeWire foot;
  for (int i = 0; i < 4; ++i) {
    foot.Add(BRepBuilderAPI_MakeEdge(low[i], low[(i + 1) % 4]).Edge());
  }
  NCollection_Array1<gp_Pnt> poles(1, 5);
  poles(1) = gp_Pnt(0, 3, 20);
  poles(2) = gp_Pnt(15, -5, 20);
  poles(3) = gp_Pnt(30, -5, 20);
  poles(4) = gp_Pnt(45, -5, 20);
  poles(5) = gp_Pnt(60, 3, 20);
  const occ::handle<Geom_BezierCurve> front = new Geom_BezierCurve(poles);
  const gp_Pnt right(60, 24, 20);
  const gp_Pnt left(0, 24, 20);
  BRepBuilderAPI_MakeWire head;
  head.Add(BRepBuilderAPI_MakeEdge(front).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(poles(5), right).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(right, left).Edge());
  head.Add(BRepBuilderAPI_MakeEdge(left, poles(1)).Edge());
  if (!foot.IsDone() || !head.IsDone()) {
    return TopoDS_Shape();
  }
  BRepOffsetAPI_ThruSections side(true, true);
  side.AddWire(foot.Wire());
  side.AddWire(head.Wire());
  side.Build();
  if (!side.IsDone()) {
    return TopoDS_Shape();
  }
  return joined(side.Shape(), BRepPrimAPI_MakeBox(gp_Pnt(0, 0, -15), gp_Pnt(60, 24, 0)).Shape());
}

bool flat_at(const TopoDS_Shape& face, double z) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  return std::abs(z1 - z) < 1e-6 && std::abs(z2 - z) < 1e-6;
}

// The body shelled `wall` inside, Rounded, with its flat faces at the heights
// `ends` (`openings` of them) open; `deflection` of the triangles whose nodes
// are measured; `least_tubes` roundings at least along its creases.
void check_wall(const TopoDS_Shape& body, std::initializer_list<double> ends, int openings, double wall,
                double deflection, int least_tubes = 2) {
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> open;
  TopoDS_Compound kept;
  BRep_Builder builder;
  builder.MakeCompound(kept);
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Shape face = it.Current();
    if (std::any_of(ends.begin(), ends.end(), [&](double z) { return flat_at(face, z); })) {
      open.Append(it.Current());
    } else {
      builder.Add(kept, it.Current());
    }
  }
  CHECK(open.Extent() == openings);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, open, -wall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc, false);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "wall %g: the thick solid raised '%s'\n", wall, failure.what());
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::fprintf(stderr, "wall %g: not done: error %d\n", wall, static_cast<int>(maker.MakeOffset().Error()));
    return;
  }
  const TopoDS_Shape result = maker.Shape();
  if (!port::valid(result)) {
    std::fprintf(stderr, "check failed: wall %g, %d openings: %d solids, not valid, tolerance %.9g mm\n", wall, openings,
                 port::count_of(result, TopAbs_SOLID), port::max_tolerance(result));
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The inside: what the kept faces, their edges and corners generated.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> from;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> inside;
  TopExp::MapShapes(kept, TopAbs_FACE, from);
  const int faces = from.Extent();
  TopExp::MapShapes(kept, TopAbs_EDGE, from);
  int tubes = 0;
  for (int i = 1; i <= from.Extent(); ++i) {
    for (NCollection_List<TopoDS_Shape>::Iterator it(maker.Generated(from(i))); it.More(); it.Next()) {
      if (it.Value().ShapeType() == TopAbs_FACE && inside.FindIndex(it.Value()) == 0) {
        inside.Add(it.Value());
        tubes += i > faces ? 1 : 0;
      }
    }
  }
  // (An edge split at its turns inside the kernel gives its tubes all the
  // same: one at least on the concave part of each rim.)
  CHECK(tubes >= least_tubes);
  CHECK(inside.Extent() >= faces + least_tubes);
  BRepMesh_IncrementalMesh mesh(result, deflection, false, 0.2);
  double least = 1e9;
  gp_Pnt at;
  for (int i = 1; i <= inside.Extent(); ++i) {
    TopLoc_Location location;
    const auto triangles = BRep_Tool::Triangulation(TopoDS::Face(inside(i)), location);
    CHECK(!triangles.IsNull());
    if (triangles.IsNull()) {
      continue;
    }
    for (int n = 1; n <= triangles->NbNodes(); ++n) {
      const gp_Pnt p = triangles->Node(n).Transformed(location.Transformation());
      const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), kept);
      if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() < least) {
        least = distance.Value();
        at = p;
      }
    }
  }
  std::printf("wall %g: volume %.3f, %d faces inside (%d tubes), nearest the kept faces %.5f at (%.3f %.3f %.3f)\n",
              wall, port::volume_of(result), inside.Extent(), tubes, least, at.X(), at.Y(), at.Z());
  CHECK(std::abs(least - wall) <= 0.002);
}

void test_wall_2() { check_wall(elbow(), {kEnds, -kHeight - kEnds}, 2, 2.0, 0.05); }

void test_wall_1() { check_wall(elbow(), {kEnds, -kHeight - kEnds}, 2, 1.0, 0.05); }

void test_pipe_crotch_rounded_5() { check_wall(pipe(), {375.0, -15.0}, 3, 5.0, 1.0); }

void test_straight_edge_turning_twice() { check_wall(block(), {20.0, -15.0}, 2, 1.0, 0.05, 1); }

} // namespace

MITCAD_PORT_TEST("6761", test_wall_2);
MITCAD_PORT_TEST("6761", test_wall_1);
MITCAD_PORT_TEST("6761", test_pipe_crotch_rounded_5);
MITCAD_PORT_TEST("6761", test_straight_edge_turning_twice);
