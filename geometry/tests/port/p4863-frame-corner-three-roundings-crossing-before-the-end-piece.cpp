// SPDX-License-Identifier: MIT
// Port patch 4863 (mitcad#4863, after port patch 4821): three roundings whose
// ends reach past one another, each pair's contacts crossing once on their
// common face, where each rounding's walk is split near the crossings.
//
// Port patch 4821's frame corner: three tubes (radius 19.5, bores of 17.5) on
// axes at 60 degrees to each other through one point, a ball at the point,
// the outside cut flat 5.83 behind the point across the axes' axis of
// symmetry and the bores 3.83 behind it, and a rod of 2.5 along that axis
// from the back wall to 0.39 past the tubes' tip. The edges between two tubes
// (three chains, from the back flat to the rod) are rounded with 2 together.
//
// Here the tubes' seams lie 0.0257 rad before the line of each tube that
// faces the axis of symmetry, as on the stored bodies of the design of
// mitcad#4821: each rounding's walk is split where its contacts cross the
// seams, near the crossings, its last piece lying wholly past them. Each
// pair's last pieces then lay beyond each other on their common tube, and
// the pairs were taken for blends overlapping all along the face between
// their edges (ChFi3d_Builder::OverlappingStripes), computed again across it,
// and failed. With the patch the contacts' one crossing tells the two apart,
// and port patch 4821's cut is made in the piece holding the crossings.
//
// The same body with the seams turned away from the crossings (port patch
// 4821's test) adds 170.8 mm3 when the three chains are rounded together.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTube  = 19.5;   // the tubes' radius
constexpr double kBore  = 17.5;   // their bores'
constexpr double kRod   = 2.5;    // the rod's along the axis of symmetry
constexpr double kRound = 2.0;    // the roundings'
constexpr double kSeam  = 0.0257; // the tubes' seams before the line facing the axis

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

// The frame corner, the tubes' seams at `seam` from the line facing the
// axis of symmetry.
TopoDS_Shape frame_corner(double seam) {
  const gp_Dir axes[3] = {gp_Dir(-0.5, 0.866025403784439, 0), gp_Dir(-1, 0, 0),
                          gp_Dir(-0.5, 0.288675134594813, 0.816496580927726)};
  const gp_Dir frames[3] = {gp_Dir(-0.866025403784438, -0.5, 0), gp_Dir(0, 1, 0),
                            gp_Dir(-0.5, -0.866025403784439, 0)};
  const gp_Vec sum = gp_Vec(axes[0]) + gp_Vec(axes[1]) + gp_Vec(axes[2]);
  const gp_Dir symmetry{sum};
  const gp_Pnt corner(0, 0, 0);
  TopoDS_Shape outer, bores;
  for (int i = 0; i < 3; ++i) {
    const double       toward = facing(axes[i], frames[i], symmetry);
    const TopoDS_Shape o      = cylinder(corner, axes[i], frames[i], toward + seam, kTube, 50);
    const TopoDS_Shape b      = cylinder(corner, axes[i], frames[i], toward - 0.124, kBore, 60);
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

// The edges between two of the tubes' outer faces (not a tube's own seam
// edge, whose one face is listed twice).
std::vector<TopoDS_Edge> tube_edges_of(const TopoDS_Shape& body) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<TopoDS_Edge> edges;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = faces_of(i);
    if (faces.Extent() == 2 && !faces.First().IsSame(faces.Last()) && is_cylinder_of(faces.First(), kTube) &&
        is_cylinder_of(faces.Last(), kTube)) {
      edges.push_back(TopoDS::Edge(faces_of.FindKey(i)));
    }
  }
  return edges;
}

void test_three_roundings_with_the_seams_at_the_crossings() {
  const TopoDS_Shape body = frame_corner(-kSeam);
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> edges  = tube_edges_of(body);
  std::printf("frame corner, seams %.4f rad before the facing line: %d faces, volume %.4f, %d edges between two tubes\n",
              kSeam, port::count_of(body, TopAbs_FACE), before, static_cast<int>(edges.size()));
  // (Nine: the seams split some of the edges between two tubes. The tubes'
  // three seam edges are not among them.)
  CHECK(edges.size() == 9);
  const TopoDS_Shape result = port::rounded(body, edges, kRound);
  const bool         ok     = port::valid(result);
  CHECK(ok);
  if (!ok) {
    std::printf("  the three chains: no valid result\n");
    return;
  }
  const double added = port::volume_of(result) - before;
  std::printf("  the three chains: %d faces, %.4f mm3 added\n", port::count_of(result, TopAbs_FACE), added);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // (The tip's face gone; each rounding two faces: its long piece, and the
  // pieces near the tip walked again as one surface across the seam, with
  // the piece past the crossings, on that surface too.)
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 5);
  CHECK(added > 170.0 && added < 171.6);
}

} // namespace

MITCAD_PORT_TEST("4863", test_three_roundings_with_the_seams_at_the_crossings);
