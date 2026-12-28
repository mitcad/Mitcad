// SPDX-License-Identifier: MIT
// Port patch 4512 (mitcad#4512, its synthetic test from mitcad#4570): a
// rounding whose two contacts reach the face at its end in one section, the
// last one the walk makes, is cut by that face past the section.
//
// A frame's corner: three tubes (radius 19.5, bores of 17.5) on axes at 60
// degrees to each other through one point, a ball at the point, the outside
// cut flat 5.83 behind the point across the axes' axis of symmetry and the
// bores 3.83 behind it (a back wall of 2), and a rod of 2.5 along that axis
// from the back wall to 0.39 past the tubes' tip. The edge between two
// bores runs from the back wall to the rod; rounded with 0.5, its contacts
// reach the back wall together (the two bores are symmetric about the
// edge's plane), where the blend's surface ends. The bores' seams lie 0.124
// rad before the line of each bore that faces the axis of symmetry, as on
// the stored body of mitcad#4512's design: so placed, the blend's cut by
// the back wall lay past its last section and was not found ("OneCorner :
// echec calcul intersection", every edge between two bores); with the seams
// elsewhere (the line facing the axis, or 0.1 rad before it) the same
// rounding was built before the patch too (OCCT lab, mitcad#4570, case
// 4570-frame-corner-seams-and-rod-tip). With the patch the blend's surface
// is grown past that section and cut there.
//
// Each of the six edges between two bores (three chains of two edges, each
// split where it crosses a seam) is rounded alone with 0.5: valid, one
// solid, 3.0305 mm3 taken away within 0.003 (the lab: 3.1 for each; on the
// design the file's own rounding of the three takes away 9.0).
//
// (Port patch 4570, the same corner's outer edges rounded with 2 whose far
// end runs past the rod's tip with the opposite contact ending on the third
// tube's edge, has no synthetic body yet: built from these primitives that
// end is found without it. Its case is the lab's
// 4570-frame-corner-seams-and-rod-tip on the design's stored body.)

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTube  = 19.5; // the tubes' radius
constexpr double kBore  = 17.5; // their bores'
constexpr double kRod   = 2.5;  // the rod's along the axis of symmetry
constexpr double kRound = 0.5;  // the rounding's

// The angle from x (towards axis ^ x) of the line of a cylinder about axis
// whose direction away from the axis is that of `towards` (its component
// across the axis).
double facing(const gp_Dir& axis, const gp_Dir& x, const gp_Dir& towards) {
  const gp_Vec a(axis), t(towards);
  const gp_Vec across = t - a * t.Dot(a);
  const gp_Vec y      = a.Crossed(gp_Vec(x));
  return std::atan2(across.Dot(y), across.Dot(gp_Vec(x)));
}

// A cylinder from `origin` along `axis`, its seam (its parameter 0) at angle
// `seam` from x towards axis ^ x.
TopoDS_Shape cylinder(const gp_Pnt& origin, const gp_Dir& axis, const gp_Dir& x, double seam, double radius,
                      double length) {
  const gp_Vec y = gp_Vec(axis).Crossed(gp_Vec(x));
  const gp_Vec s = gp_Vec(x) * std::cos(seam) + y * std::sin(seam);
  return BRepPrimAPI_MakeCylinder(gp_Ax2(origin, axis, gp_Dir(s)), radius, length).Shape();
}

TopoDS_Shape fused(const TopoDS_Shape& a, const TopoDS_Shape& b) { return BRepAlgoAPI_Fuse(a, b).Shape(); }

// The part of `shape` on the side of the plane through `point` (normal
// `normal`) that holds `inside`.
TopoDS_Shape kept(const TopoDS_Shape& shape, const gp_Pnt& point, const gp_Dir& normal, const gp_Pnt& inside) {
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(gp_Pln(point, normal), -200, 200, -200, 200).Face();
  return BRepAlgoAPI_Common(shape, BRepPrimAPI_MakeHalfSpace(face, inside).Solid()).Shape();
}

TopoDS_Shape frame_corner() {
  const gp_Dir axes[3] = {gp_Dir(-0.5, 0.866025403784439, 0), gp_Dir(-1, 0, 0),
                          gp_Dir(-0.5, 0.288675134594813, 0.816496580927726)};
  // The stored faces' frames.
  const gp_Dir frames[3] = {gp_Dir(-0.866025403784438, -0.5, 0), gp_Dir(0, 1, 0),
                            gp_Dir(-0.5, -0.866025403784439, 0)};
  const gp_Vec sum = gp_Vec(axes[0]) + gp_Vec(axes[1]) + gp_Vec(axes[2]);
  const gp_Dir symmetry{sum};
  const gp_Pnt corner(0, 0, 0);
  TopoDS_Shape outer, bores;
  for (int i = 0; i < 3; ++i) {
    const double  toward = facing(axes[i], frames[i], symmetry);
    const TopoDS_Shape o = cylinder(corner, axes[i], frames[i], toward - 0.0257, kTube, 50);
    const TopoDS_Shape b = cylinder(corner, axes[i], frames[i], toward - 0.124, kBore, 60);
    outer = i == 0 ? o : fused(outer, o);
    bores = i == 0 ? b : fused(bores, b);
  }
  outer = fused(outer, BRepPrimAPI_MakeSphere(kTube).Shape());
  bores = fused(bores, BRepPrimAPI_MakeSphere(kBore).Shape());
  const gp_Vec s(symmetry);
  const gp_Pnt back = corner.Translated(s * -5.83);
  const gp_Pnt wall = corner.Translated(s * -3.83);
  const TopoDS_Shape hollow =
    BRepAlgoAPI_Cut(kept(outer, back, symmetry, corner), kept(bores, wall, symmetry, corner)).Shape();
  const TopoDS_Shape rod = cylinder(wall, symmetry, gp_Dir(-0.5, -0.866025403784439, 0), 0.5233, kRod, 38.0);
  ShapeUpgrade_UnifySameDomain unify(fused(hollow, rod), true, true, false);
  unify.Build();
  return unify.Shape();
}

bool is_cylinder_of(const TopoDS_Shape& face, double radius) {
  const BRepAdaptor_Surface surface(TopoDS::Face(face));
  return surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6;
}

// The edges between two faces of the bores, longer than 5 (not a bore's seam,
// whose one face is listed twice).
std::vector<TopoDS_Edge> ridges_of(const TopoDS_Shape& body) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<TopoDS_Edge> edges;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = faces_of(i);
    if (faces.Extent() != 2 || faces.First().IsSame(faces.Last()) || !is_cylinder_of(faces.First(), kBore)
        || !is_cylinder_of(faces.Last(), kBore)) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::LinearProperties(faces_of.FindKey(i), props);
    if (props.Mass() > 5.0) {
      edges.push_back(TopoDS::Edge(faces_of.FindKey(i)));
    }
  }
  return edges;
}

void test_bore_ridge_capped_at_the_back_wall() {
  const TopoDS_Shape body = frame_corner();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  const double before = port::volume_of(body);
  const std::vector<TopoDS_Edge> ridges = ridges_of(body);
  std::printf("frame corner: %d faces, volume %.4f, %d edges between two bores\n",
              port::count_of(body, TopAbs_FACE), before, static_cast<int>(ridges.size()));
  CHECK(ridges.size() == 6);
  for (const TopoDS_Edge& edge : ridges) {
    const TopoDS_Shape result = port::rounded(body, {edge}, kRound);
    const bool         ok     = port::valid(result);
    CHECK(ok);
    if (!ok) {
      std::printf("  an edge between two bores: no valid result\n");
      continue;
    }
    const double taken = before - port::volume_of(result);
    std::printf("  an edge between two bores: %.4f mm3 taken away\n", taken);
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(taken - 3.0305) < 0.003); // mm3
  }
}

} // namespace

MITCAD_PORT_TEST("4512", test_bore_ridge_capped_at_the_back_wall);
