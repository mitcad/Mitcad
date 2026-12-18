// SPDX-License-Identifier: MIT
// Port patch 3936: an analytic rounding whose contact leaves its wall where
// the wall closes to zero height is cut to its end by the face beyond, also
// where that face meets the cap's corner rounding at the end vertex instead
// of the cap (mitcad#3936).
//
// With OCCT alone, the cap of a reported body: a block 20 x 24 x 20 (x, y,
// z), its bottom corners along y rounded with 1. Beyond y = 13 two tongues
// (x 0 to 9 and 12 to 20) with a slot between them, each tongue's bottom
// corner at the slot rounded with 7, so that the wall y = 13 under them is
// a sliver closing tangentially at x = 2 and x = 19. At x = 19 the rounding
// of 7 comes down onto the cap along the corner rounding's own tangent line
// and meets the corner rounding there, not the cap; at x = 2 the cap goes on
// to x = 1. Built from three prisms of their sections, joined, the faces of
// one surface merged (ShapeUpgrade_UnifySameDomain); also mirrored in the
// plane x = 10 (its geometry copied), so that the walk meets the corner
// rounding at the other end of the contour.
// The cap's edge along the wall (y = 13, x 2 to 19) rounded with 2, as
// MitCad rounds it (contours stopped at turns, carried across notches) and
// plainly: the rounding leaves the wall where the wall is lower than 2, the
// roundings of 7 cut it, and it ends in a point on the cap at each end.
// - valid, one solid, the volume the stored result of the reported design
//   takes on such a cap (10.806 mm3), the corner rounding's edge with the
//   cap ending at that point (y = 11) and the rounding of 7 going on along
//   the corner rounding from there; at the open end the rounding of 7's
//   edge with the cap one edge from the tongue's end to that point (port
//   patch 5107's whole edge). Before the patch the end at the corner
//   rounding was walked onto the vertex: faces with self-intersecting wires
//   and a solid larger than the body.
// (The OCCT lab's case 3936-cap-rounding-past-a-wall-closing-at-a-corner-rounding:
// the same.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 20.0; // the block's
constexpr double kWall = 13.0;   // the wall's plane y
constexpr double kDepth = 11.0;  // the tongues' along y
constexpr double kRadius = 2.0;  // the cap edge's rounding
// What the rounding takes away: as the reported design's stored result
// takes on such a cap.
constexpr double kRemoved = 10.806;

// An edge of a section in the plane y: a line, or an arc through a middle
// point.
struct Section {
  double y;
  BRepBuilderAPI_MakeWire wire;

  explicit Section(double plane) : y(plane) {}

  gp_Pnt at(double x, double z) const { return gp_Pnt(x, y, z); }

  void line(double x1, double z1, double x2, double z2) {
    wire.Add(BRepBuilderAPI_MakeEdge(at(x1, z1), at(x2, z2)).Edge());
  }

  void arc(double x1, double z1, double xm, double zm, double x2, double z2) {
    const occ::handle<Geom_TrimmedCurve> curve = GC_MakeArcOfCircle(at(x1, z1), at(xm, zm), at(x2, z2)).Value();
    wire.Add(BRepBuilderAPI_MakeEdge(curve).Edge());
  }

  // The section pulled kDepth (or `depth`) along +y.
  TopoDS_Shape prism(double depth) {
    CHECK(wire.IsDone());
    if (!wire.IsDone()) {
      return TopoDS_Shape();
    }
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
    return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, depth, 0.0)).Shape();
  }
};

TopoDS_Shape body() {
  const double s = std::sqrt(0.5);
  // y 0 to 13: the block's section, its bottom corners rounded with 1.
  Section lower(0.0);
  lower.line(0, kHeight, 0, 1);
  lower.arc(0, 1, 1 - s, 1 - s, 1, 0);
  lower.line(1, 0, 19, 0);
  lower.arc(19, 0, 19 + s, 1 - s, 20, 1);
  lower.line(20, 1, 20, kHeight);
  lower.line(20, kHeight, 0, kHeight);
  // The tongue x 0 to 9, its corner at the slot rounded with 7 (centre x 2,
  // z 7).
  Section left(kWall);
  left.line(0, kHeight, 0, 1);
  left.arc(0, 1, 1 - s, 1 - s, 1, 0);
  left.line(1, 0, 2, 0);
  left.arc(2, 0, 2 + 7 * s, 7 - 7 * s, 9, 7);
  left.line(9, 7, 9, kHeight);
  left.line(9, kHeight, 0, kHeight);
  // The tongue x 12 to 20, its corner at the slot rounded with 7 (centre
  // x 19, z 7) down to x 19, where the corner rounding of 1 begins.
  Section right(kWall);
  right.line(12, kHeight, 12, 7);
  right.arc(12, 7, 19 - 7 * s, 7 - 7 * s, 19, 0);
  right.arc(19, 0, 19 + s, 1 - s, 20, 1);
  right.line(20, 1, 20, kHeight);
  right.line(20, kHeight, 12, kHeight);
  const TopoDS_Shape a = lower.prism(kWall);
  const TopoDS_Shape b = left.prism(kDepth);
  const TopoDS_Shape c = right.prism(kDepth);
  if (a.IsNull() || b.IsNull() || c.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape ab = BRepAlgoAPI_Fuse(a, b).Shape();
  const TopoDS_Shape abc = BRepAlgoAPI_Fuse(ab, c).Shape();
  ShapeUpgrade_UnifySameDomain unify(abc, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The body mirrored in the plane x = 10, its geometry copied.
TopoDS_Shape mirrored(const TopoDS_Shape& shape) {
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(10.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)));
  return BRepBuilderAPI_Transform(shape, mirror, true).Shape();
}

// The edges rounded with radius r as MitCad rounds them: contours stopped
// at turns, the edges passed through, carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet maker(shape);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    maker.Add(r, edge);
  }
  maker.CarryChainsAcrossNotches();
  return port::built(maker, "fillet");
}

void test_cap_edge_rounded_past_a_wall_closing_at_a_corner_rounding() {
  const TopoDS_Shape built = body();
  CHECK(port::valid(built));
  if (!port::valid(built)) {
    return;
  }
  for (const bool mirror : {false, true}) {
    const TopoDS_Shape shape = mirror ? mirrored(built) : built;
    CHECK(port::valid(shape));
    // x from 2 to 19 (mirrored: 1 to 18): the corner rounding's tangent
    // line with the cap at x = 19 (mirrored: 1).
    const double x_corner = mirror ? 1.0 : 19.0;
    const double x_open = mirror ? 18.0 : 2.0;
    const std::vector<TopoDS_Edge> cap_edge = port::edges_where(shape, [](const gp_Pnt& p) {
      return std::abs(p.Y() - kWall) < 1e-6 && std::abs(p.Z()) < 1e-6;
    });
    CHECK(!cap_edge.empty());
    if (cap_edge.empty()) {
      continue;
    }
    for (const bool as_mitcad : {true, false}) {
      const TopoDS_Shape made =
          as_mitcad ? rounded_as_mitcad(shape, cap_edge, kRadius) : port::rounded(shape, cap_edge, kRadius);
      const bool ok = port::valid(made);
      const double removed = made.IsNull() ? 0.0 : port::volume_of(shape) - port::volume_of(made);
      std::printf("%s, %s: %s, %.4f taken away\n", mirror ? "mirrored" : "as built",
                  as_mitcad ? "as MitCad rounds" : "plain fillet", ok ? "valid" : "not valid", removed);
      CHECK(ok);
      if (!ok) {
        continue;
      }
      CHECK(port::count_of(made, TopAbs_SOLID) == 1);
      CHECK(test::near(removed, kRemoved, 2e-3));
      // The corner rounding's edge with the cap ends where the rounding's
      // contact meets it (y = 11), and an edge from there along the same
      // line (y 11 to 13) bounds the rounding of 7 grown down to the
      // rounding's point (the vertex at y = 13 has four edges there, so the
      // edge stays in two).
      const std::vector<TopoDS_Edge> run_on = port::edges_where(made, [x_corner](const gp_Pnt& p) {
        return std::abs(p.X() - x_corner) < 1e-6 && std::abs(p.Y() - 12.0) < 1e-6 && std::abs(p.Z()) < 1e-6;
      });
      CHECK(run_on.size() == 1);
      // At the open end the rounding of 7's edge with the cap runs on to
      // that point the same way, and since port patch 5107 it is one edge
      // from the tongue's end (y = 24) to the point (y = 11): the line goes
      // on through the prolongation on the cap and the rounding of 7, and
      // the old vertex at y = 13 had three edges (mitcad#5129's send-back).
      const std::vector<TopoDS_Edge> whole = port::edges_where(made, [x_open](const gp_Pnt& p) {
        return std::abs(p.X() - x_open) < 1e-6 && p.Y() > 11.0 - 1e-6 && std::abs(p.Z()) < 1e-6;
      });
      CHECK(whole.size() == 1);
      if (whole.size() == 1) {
        const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(whole[0]));
        const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(whole[0]));
        CHECK(std::abs(std::min(a.Y(), b.Y()) - 11.0) < 1e-6);
        CHECK(std::abs(std::max(a.Y(), b.Y()) - (kWall + kDepth)) < 1e-6);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("3936", test_cap_edge_rounded_past_a_wall_closing_at_a_corner_rounding);
