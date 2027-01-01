// SPDX-License-Identifier: MIT
// Port patch 8303: a ball that touches two arcs of a rib's foot at once, short of the
// vertex between them (W-303).
//
// A plate and on it a rib whose end is two arcs of radius 6 that meet on its middle
// line, less than 1 inside the plate's rim. The rim is rounded with 1. Under the rib's
// end the ball rolls on the foot, on one arc and then on the other. At the turn it
// touches both and leaves the vertex between them outside: the blend has a piece of the
// ball there, and beside it a flat piece of the rib's underside is left, 0.0003 to 0.0011
// wide.
//
// Without the patch the rounding was refused with a narrow vertex, and with one wider
// than the ball's way to it (0.0250 and 0.0151) the plate's wall crossed itself.
//
// The volume: the ball's centre is 1 inside the wall. Under open plate it is 1 deep;
// under the rib, at the distance a from its foot, it is sqrt(1 - a^2) deep. What the balls
// leave above the plate's own rounding is integrated over the band between the wall and
// the centres' line. The plate rounded alone and joined with the rib from z = 2 is the
// other bound: it has less, as nothing holds the ball down there.
//
// The second geometry has a straight rim, an open contour. The mirrored body has all its
// faces and edges the other way round. Nearly straight ends bring the contact 0.005 and
// 0.0005 beside the vertex, nearer than the turn is made: refused or right, never wrong.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPlate = 36.0; // the round plate's radius
constexpr double kHigh  = 4.0;
constexpr double kEnd   = 6.0; // the radius of the rib's end's arcs
constexpr double kHalf  = 5.746354247443805; // half the reported rib's width

struct Case {
  bool   round    = true;  // the round plate, or a block with its rim along x = 0
  double half     = kHalf; // half the rib's width
  double back     = 0.0;   // how far the rib's end lies further in
  double wide     = 0.0;   // the tolerance of the vertex between its arcs
  bool   mirrored = false;
  bool   made     = true; // has to be made; otherwise it may be refused

  double across() const { return kEnd - half; }
  double tip() const { return (round ? -std::sqrt(kPlate * kPlate - half * half) : 0.4) + back; }
  double centre() const { return tip() + std::sqrt(kEnd * kEnd - across() * across()); }
};

TopoDS_Shape rib(const Case& c, double from) {
  const auto on_arc = [&](double side, double turn) {
    return gp_Pnt(c.centre() - kEnd * std::sin(turn), side * (kEnd * std::cos(turn) - c.across()), from);
  };
  const double end = std::acos(c.across() / kEnd);
  const double far = c.round ? -4.0 : 15.0;
  const gp_Pnt one(c.centre(), c.half, from), other(c.centre(), -c.half, from), middle(c.tip(), 0, from);
  const gp_Pnt back_one(far, c.half, from), back_other(far, -c.half, from);
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(back_one, one).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(one, on_arc(1, 0.5 * end), middle).Value()).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(middle, on_arc(-1, 0.5 * end), other).Value()).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(other, back_other).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(back_other, back_one).Edge());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, 17.0 - from)).Shape();
}

TopoDS_Shape plate(const Case& c) {
  return c.round ? BRepPrimAPI_MakeCylinder(kPlate, kHigh).Shape()
                 : BRepPrimAPI_MakeBox(gp_Pnt(0, -15, 0), gp_Pnt(20, 15, kHigh)).Shape();
}

std::vector<TopoDS_Edge> rim(const Case& c, const TopoDS_Shape& body) {
  return port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(p.Z() - kHigh) < 1e-6 &&
           (c.round ? std::abs(std::hypot(p.X(), p.Y()) - kPlate) < 1e-6 : std::abs(p.X()) < 1e-6);
  });
}

// How high the balls reach at the distance `in` from the wall, `along` it.
double reach(const Case& c, double in, double along) {
  const auto place = [&](double depth, double at) {
    return c.round ? gp_XY(-(kPlate - depth) * std::cos(at), (kPlate - depth) * std::sin(at)) : gp_XY(depth, at);
  };
  const gp_XY point = place(in, along);
  const auto  ball  = [&](double at) {
    const gp_XY  o    = place(1.0, at);
    const double foot = std::max(0.0, kEnd - std::max(std::hypot(o.X() - c.centre(), o.Y() + c.across()),
                                                      std::hypot(o.X() - c.centre(), o.Y() - c.across())));
    const double away = (point - o).SquareModulus();
    return away >= 1.0 || foot >= 1.0 ? 0.0 : kHigh - std::sqrt(1.0 - foot * foot) + std::sqrt(1.0 - away);
  };
  // The highest of the balls near, sought more finely round the best so far.
  double step = c.round ? 1.5e-3 : 0.054, best_at = along, best = ball(along);
  const double middle = along;
  for (int i = -20; i <= 20; ++i) {
    const double at = middle + i * step, high = ball(at);
    if (high > best) {
      best = high, best_at = at;
    }
  }
  for (int turn = 0; turn < 22; ++turn, step /= 1.8) {
    for (const double at : {best_at - step, best_at + step}) {
      const double high = ball(at);
      if (high > best) {
        best = high, best_at = at;
      }
    }
  }
  return std::min(best, kHigh);
}

// What the balls leave above the plate's own rounding.
double left_above(const Case& c) {
  constexpr int across = 120, along = 300;
  const double  widest = c.round ? 0.16 : 4.0;
  double        sum    = 0.0;
  for (int i = 0; i < across; ++i) {
    const double s = (i + 0.5) / across, in = s * s; // (steep at the wall)
    const double alone = kHigh - 1.0 + std::sqrt(1.0 - (1.0 - in) * (1.0 - in));
    for (int j = 0; j < along; ++j) {
      const double x = (j + 0.5) / along; // (and a kink at the turn; both halves are alike)
      const double high = reach(c, in, widest * x * x) - alone;
      sum += high * 2.0 * s * (c.round ? kPlate - in : 1.0) * 2.0 * widest * x;
    }
  }
  return 2.0 * sum / (double(across) * along);
}

void check(const Case& c) {
  std::printf("%s, half %.4f, back %g, vertex within %g%s: ", c.round ? "round" : "straight", c.half, c.back, c.wide,
              c.mirrored ? ", mirrored" : "");
  TopoDS_Shape body = BRepAlgoAPI_Fuse(plate(c), rib(c, kHigh)).Shape();
  const gp_Pnt tip(c.tip(), 0, kHigh);
  if (c.wide > 0.0) {
    for (TopExp_Explorer v(body, TopAbs_VERTEX); v.More(); v.Next()) {
      if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(tip) < 1e-6) {
        BRep_Builder().UpdateVertex(TopoDS::Vertex(v.Current()), c.wide);
      }
    }
  }
  if (c.mirrored) {
    gp_Trsf mirror;
    mirror.SetMirror(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)));
    body = BRepBuilderAPI_Transform(body, mirror, true).Shape();
  }
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = rim(c, body);
  CHECK(edges.size() == 1);
  const double       before = port::volume_of(body);
  const TopoDS_Shape result = port::rounded(body, edges, 1.0);
  if (result.IsNull()) {
    std::printf("refused\n");
    CHECK(!c.made);
    return;
  }

  // One plate for the body and its edges: another call makes another one, whose edges the first does not have.
  const TopoDS_Shape plain = plate(c);
  const TopoDS_Shape alone = port::rounded(plain, rim(c, plain), 1.0);
  CHECK(!alone.IsNull());
  if (alone.IsNull()) {
    return;
  }
  const double joined = port::volume_of(BRepAlgoAPI_Fuse(alone, rib(c, 2.0)).Shape());
  const double wanted = before - port::volume_of(plain) + port::volume_of(alone) + left_above(c);
  const double volume = port::volume_of(result);

  // Tolerances, but for the vertex given wide: the prism that is the rib has it at the
  // upright edge's top too, one and the same vertex moved.
  const auto given_wide = [&](const gp_Pnt& p) {
    return c.wide > 0.0 && std::hypot(p.X() - tip.X(), p.Y() - tip.Y()) < 1e-6 && p.Z() > kHigh - 1e-6;
  };
  double widest = 0.0;
  for (TopExp_Explorer e(result, TopAbs_EDGE); e.More(); e.Next()) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  for (TopExp_Explorer v(result, TopAbs_VERTEX); v.More(); v.Next()) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(v.Current());
    if (!given_wide(BRep_Tool::Pnt(vertex))) {
      widest = std::max(widest, BRep_Tool::Tolerance(vertex));
    }
  }

  BRepMesh_IncrementalMesh(result, 0.1);
  int bare = 0, undersides = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face&                    face = TopoDS::Face(f.Current());
    TopLoc_Location                       at;
    const occ::handle<Poly_Triangulation> triangles = BRep_Tool::Triangulation(face, at);
    bare += triangles.IsNull() || triangles->NbTriangles() == 0 ? 1 : 0;
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      const double up    = plane.Axis().Direction().Z() * (plane.Direct() ? 1.0 : -1.0) *
                        (face.Orientation() == TopAbs_REVERSED ? -1.0 : 1.0);
      undersides += up < -0.5 && std::abs(plane.Location().Z() - kHigh) < 1e-6 ? 1 : 0;
    }
  }
  std::printf("%s, %d faces after %d, volume %.6f of %.6f (joined %.6f), tolerance %.3g, %d without triangles, "
              "%d undersides\n",
              port::valid(result) ? "valid" : "not valid", port::count_of(result, TopAbs_FACE),
              port::count_of(body, TopAbs_FACE), volume, wanted, joined, widest, bare, undersides);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - wanted) < 2e-3);
  CHECK(volume > joined && volume < joined + 0.5);
  CHECK(widest < 1e-3);
  CHECK(bare == 0);
  if (c.made) {
    CHECK(undersides == 1);
  }
}

Case with(double back, double wide) {
  Case c;
  c.back = back;
  c.wide = wide;
  return c;
}

void test_narrow_vertex() {
  check(with(0.0, 0.0));
  check(with(0.2, 0.0));
}

// 0.02 is narrower than the ball's way to the vertex at 0 and wider at 0.2.
void test_wide_vertex() {
  for (const double back : {0.0, 0.2}) {
    for (const double wide : {0.02, 0.03, 0.4}) {
      check(with(back, wide));
    }
  }
}

void test_straight_rim_and_mirrored() {
  for (const double wide : {0.0, 0.1}) {
    Case c     = with(0.0, wide);
    c.mirrored = true;
    check(c);
    c.mirrored = false;
    c.round    = false;
    c.half     = 5.6;
    check(c);
  }
}

// The contact 0.005 and 0.0005 beside the vertex.
void test_contact_close_beside_the_vertex() {
  for (const double across : {0.05, 0.005}) {
    for (const double wide : {0.0, 0.03}) {
      Case c = with(0.0, wide);
      c.half = kEnd - across;
      c.made = false;
      check(c);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8303", test_narrow_vertex);
MITCAD_PORT_TEST("8303", test_wide_vertex);
MITCAD_PORT_TEST("8303", test_straight_rim_and_mirrored);
MITCAD_PORT_TEST("8303", test_contact_close_beside_the_vertex);
