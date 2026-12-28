// SPDX-License-Identifier: MIT
// Port patch 7031, the second (mitcad#7031, mitcad#6826): two bent tubes on a
// common stem, the crotch where their tori cross rounded, and the body
// hollowed, open at its three ends.
//
// The two bends' tori touch along the tube circle at the stem's top, and the
// rounding's two pieces meet at the crotch's top. The guide's joint there lies
// a few 1e-7 beside the vertex the walk starts at, and the rounding's surface
// was cut at it: it ended in a span of 3.9e-7 or 5.7e-7, over which the
// surface the wall's thickness inside ran backwards, and the hollowing failed.
//
// The hollowed volumes expected are the rounded fork's less that of a fork of
// the thinner tube, rounded with a ball larger by the wall's thickness: the
// inner wall is the same surface made without an offset.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kQuarterTurn = 1.57079632679489661923;

struct Fork {
  double tube;     // the tubes' radius
  double stem;     // the stem's length
  double bend;     // the bends' radius
  double rounding; // the crotch's
};

TopoDS_Shape merged(const TopoDS_Shape& first, const TopoDS_Shape& second) {
  BRepAlgoAPI_Fuse fuse(first, second);
  CHECK(fuse.IsDone());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  return unify.Shape();
}

double distance(const TopoDS_Shape& shape, const gp_Pnt& point) {
  const BRepExtrema_DistShapeShape measured(shape, BRepBuilderAPI_MakeVertex(point).Vertex());
  return measured.IsDone() ? measured.Value() : 1.0e300;
}

// The edges rounded with radius r as MitCad's Fillet builds them: the contours
// stop where their edges turn and are carried across notches.
TopoDS_Shape rounded_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r) {
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  fillet.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (fillet.Contour(edge) == 0) {
      fillet.Add(r, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  return port::built(fillet, "fillet");
}

// The fork with both halves of its crotch rounded; a null shape when it fails.
TopoDS_Shape rounded_fork(const Fork& fork) {
  const TopoDS_Shape stem = BRepPrimAPI_MakeCylinder(fork.tube, fork.stem).Shape();
  const gp_Ax2 centre(gp_Pnt(-fork.bend, 0.0, fork.stem), gp_Dir(0.0, -1.0, 0.0), gp::DX());
  const TopoDS_Shape bend = BRepPrimAPI_MakeTorus(centre, fork.bend, fork.tube, kQuarterTurn).Shape();
  const TopoDS_Shape left = merged(stem, bend);
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp::Origin(), gp::DX()));
  const TopoDS_Shape body = merged(left, BRepBuilderAPI_Transform(left, mirror, true).Shape());

  // A point on each half, where the tube's normal is halfway up its side
  const double side = fork.tube * std::sqrt(0.5);
  const double height = fork.stem + std::sqrt(std::pow(fork.bend + side, 2) - fork.bend * fork.bend);
  std::vector<TopoDS_Edge> crotch;
  for (const double y : {-side, side}) {
    for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt&) { return true; })) {
      if (distance(edge, gp_Pnt(0.0, y, height)) < 1.0e-4) {
        crotch.push_back(edge);
      }
    }
  }
  CHECK(crotch.size() == 2);
  return crotch.size() == 2 ? rounded_as_mitcad(body, crotch, fork.rounding) : TopoDS_Shape();
}

// The shortest span of the body's spline surfaces along V.
double shortest_span(const TopoDS_Shape& shape) {
  double shortest = 1.0e300;
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    const occ::handle<Geom_BSplineSurface> spline =
        occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(face.Current())));
    for (int i = 2; !spline.IsNull() && i <= spline->NbVKnots(); ++i) {
      shortest = std::min(shortest, spline->VKnot(i) - spline->VKnot(i - 1));
    }
  }
  return shortest;
}

void check_hollowed(const Fork& fork, double wall, double expected) {
  const TopoDS_Shape body = rounded_fork(fork);
  const bool ok = !body.IsNull() && port::valid(body);
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double span = shortest_span(body);
  NCollection_List<TopoDS_Shape> open;
  const double up = fork.stem + fork.bend;
  for (const gp_Pnt& end : {gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(-fork.bend, 0.0, up), gp_Pnt(fork.bend, 0.0, up)}) {
    for (TopExp_Explorer face(body, TopAbs_FACE); face.More(); face.Next()) {
      if (distance(face.Current(), end) < 1.0e-6) {
        open.Append(face.Current());
      }
    }
  }
  CHECK(open.Extent() == 3);
  BRepOffsetAPI_MakeThickSolid hollow;
  hollow.MakeThickSolidByJoin(body, open, -wall, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  const TopoDS_Shape result = port::built(hollow, "hollowed");
  const bool hollowed = !result.IsNull() && port::valid(result);
  const double volume = hollowed ? port::volume_of(result) : 0.0;
  std::printf("tube %g, bend %g, rounded with %g: shortest span %.3g; hollowed by %g: %s, %.4f mm3 (%.4f)\n",
              fork.tube, fork.bend, fork.rounding, span, wall, hollowed ? "valid" : "failed", volume, expected);
  CHECK(span > 1.0e-3);
  CHECK(hollowed);
  CHECK(std::abs(volume - expected) < 0.05);
}

void test_forked_tube_hollowed() { check_hollowed({10.0, 25.0, 30.0, 10.0}, 2.0, 11186.7208); }

void test_forked_tubes_of_other_sizes_hollowed() {
  check_hollowed({8.0, 20.0, 26.0, 6.0}, 1.5, 5792.8474);
  check_hollowed({12.0, 30.0, 40.0, 7.0}, 1.0, 9339.9068);
}

} // namespace

MITCAD_PORT_TEST("7031", test_forked_tube_hollowed);
MITCAD_PORT_TEST("7031", test_forked_tubes_of_other_sizes_hollowed);
