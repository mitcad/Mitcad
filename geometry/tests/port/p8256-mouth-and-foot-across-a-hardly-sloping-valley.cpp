// SPDX-License-Identifier: MIT
// Port patch 8256 (W-256): a mouth or a foot across a valley or ridge of 0.001 to
// 0.0256 degrees, one side flat, its wall's seam where the flat side's analytic piece
// ends. The walk of the other side ended its contact on the wall beside the seam, by
// the chamfer's distance times the angle, and the point on the seam had no direction
// to tell whether the contact runs along it: not built.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kRadius = 8.0;
constexpr double kHalf   = 30.0;

enum class Kind { Mouth, Foot };

// A block whose top is flat at y < 0 and rises by `slope` degrees at y > 0, a valley
// along x, or a ridge for a slope below 0; with a hole down through it, or a post on
// it, on the valley's line. The round wall's seam lies in the valley, at x < 0.
TopoDS_Shape body_of(Kind kind, double slope) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kHalf, 0.0, 0.0));
  outline.Add(gp_Pnt(-kHalf, kHalf, kHalf * std::tan(slope * kPi / 180.0)));
  outline.Add(gp_Pnt(-kHalf, kHalf, -35.0));
  outline.Add(gp_Pnt(-kHalf, -kHalf, -35.0));
  outline.Add(gp_Pnt(-kHalf, -kHalf, 0.0));
  outline.Close();
  const TopoDS_Shape block =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kHalf, 0.0, 0.0)).Shape();
  const gp_Dir up(0.0, 0.0, 1.0), to_seam(-1.0, 0.0, 0.0);
  if (kind == Kind::Mouth) {
    const gp_Ax2 axis(gp_Pnt(0.0, 0.0, -40.0), up, to_seam);
    return BRepAlgoAPI_Cut(block, BRepPrimAPI_MakeCylinder(axis, kRadius, 80.0).Shape()).Shape();
  }
  const gp_Ax2 axis(gp_Pnt(0.0, 0.0, -10.0), up, to_seam);
  return BRepAlgoAPI_Fuse(block, BRepPrimAPI_MakeCylinder(axis, kRadius, 30.0).Shape()).Shape();
}

// The two arcs in which the round wall meets the top.
std::vector<TopoDS_Edge> arcs_of(const TopoDS_Shape& body) {
  const std::vector<TopoDS_Edge> arcs = port::edges_where(body, [](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X(), mid.Y()) - kRadius) < 1e-4 && std::abs(mid.Z()) < 1.0;
  });
  CHECK(arcs.size() == 2);
  return arcs;
}

TopoDS_Face top_beside(const TopoDS_Shape& body, const TopoDS_Edge& edge) {
  for (TopExp_Explorer face(body, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current())).GetType() != GeomAbs_Plane) {
      continue;
    }
    for (TopExp_Explorer side(face.Current(), TopAbs_EDGE); side.More(); side.Next()) {
      if (side.Current().IsSame(edge)) {
        return TopoDS::Face(face.Current());
      }
    }
  }
  return TopoDS_Face();
}

// Both arcs chamfered at once, by `across` on the top and `along` on the round wall,
// the edges selected as MitCad does.
TopoDS_Shape chamfered(const TopoDS_Shape& body, double across, double along) {
  const std::vector<TopoDS_Edge>                         arcs = arcs_of(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& arc : arcs) {
    given.Add(arc);
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& arc : arcs) {
    if (chamfer.Contour(arc) == 0) {
      chamfer.Add(across, along, arc, top_beside(body, arc));
    }
  }
  return port::built(chamfer, "chamfer");
}

// What the dressing takes away or adds; -1 where it gives no one valid solid.
double changed(const TopoDS_Shape& body, const TopoDS_Shape& result, double widest) {
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    return -1.0;
  }
  CHECK(port::max_tolerance(result) < widest);
  return std::abs(port::volume_of(body) - port::volume_of(result));
}

// Against a flat top's bevel: a section of across * along / 2 round the wall, its
// centroid across / 3 outside it.
void check_chamfered(Kind kind, double slope, double across, double along) {
  const TopoDS_Shape body   = body_of(kind, slope);
  const double       flat   = across * along * kPi * (kRadius + across / 3.0);
  const double       volume = changed(body, chamfered(body, across, along), 2.5e-4);
  std::printf("a %s across 0 and %g degrees chamfered by %g and %g: %.6f, a flat one %.6f\n",
              kind == Kind::Mouth ? "mouth" : "foot", slope, across, along, volume, flat);
  CHECK(std::abs(volume - flat) <= 2e-4 * across * along);
}

// Up to 0.0256 degrees, 0.9999999 as a cosine, the guide kept its own end.
void test_mouth_across_a_hardly_sloping_valley() {
  for (const double slope : {0.001, 0.0025, 0.01, 0.025, 0.026}) {
    check_chamfered(Kind::Mouth, slope, 1.0, 1.0);
  }
}

// On either side of 0.00001 rad, 0.00057 degrees, from which on the guide takes the
// tangent of the piece beside it. Below it the contact still ends beside the seam.
void test_on_either_side_of_the_least_angle() {
  check_chamfered(Kind::Mouth, 0.0005, 5.0, 5.0);
  check_chamfered(Kind::Mouth, 0.0006, 5.0, 5.0);
}

// A post's foot across a ridge, the chamfer longer up the post than on the block.
void test_foot_across_a_hardly_sloping_ridge() {
  check_chamfered(Kind::Foot, -0.001, 1.0, 2.0);
  check_chamfered(Kind::Foot, -0.02, 1.0, 1.0);
}

// Another caller: a rounding's guide keeps its end, and its contact is let through by
// the direction alone. Against the rounding of a flat top's mouth.
void test_mouth_across_a_hardly_sloping_valley_rounded() {
  const auto taken = [](double slope) {
    const TopoDS_Shape       body = body_of(Kind::Mouth, slope);
    BRepFilletAPI_MakeFillet fillet(body);
    for (const TopoDS_Edge& arc : arcs_of(body)) {
      if (fillet.Contour(arc) == 0) {
        fillet.Add(1.0, arc);
      }
    }
    return changed(body, port::built(fillet, "fillet"), 1e-3);
  };
  // The section between the corner and the ball's quarter circle, round the hole
  // (Pappus): its area is 1 - pi / 4 and its moment about the ball's centre, at 9 from
  // the axis, 1 / 2 - 1 / 3.
  const double area = 1.0 - kPi / 4.0;
  const double flat = 2.0 * kPi * (area * (kRadius + 1.0) - (0.5 - 1.0 / 3.0));
  for (const double slope : {0.001, 0.02}) {
    const double volume = taken(slope);
    std::printf("a mouth across 0 and %g degrees rounded by 1: %.6f, a flat one %.6f\n", slope, volume, flat);
    CHECK(std::abs(volume - flat) <= 0.005);
  }
}

} // namespace

MITCAD_PORT_TEST("8256", test_mouth_across_a_hardly_sloping_valley);
MITCAD_PORT_TEST("8256", test_on_either_side_of_the_least_angle);
MITCAD_PORT_TEST("8256", test_foot_across_a_hardly_sloping_ridge);
MITCAD_PORT_TEST("8256", test_mouth_across_a_hardly_sloping_valley_rounded);
