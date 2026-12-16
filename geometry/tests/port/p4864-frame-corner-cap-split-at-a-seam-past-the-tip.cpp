// SPDX-License-Identifier: MIT
// Port patch 4864 (mitcad#4864): a rounding's OnSame end past a consumed tip
// whose opposite contact ends on the edge running on past the far vertex of
// the prolonged edge (that edge split there where a seam ends) is cut there:
// the prolonged edge goes, the edge past it is cut where the contact ends.
//
// A frame's corner: three tubes (radius 19.5, bores of 17.5) on axes at 60
// degrees to each other through one point, a ball of each radius at the
// point, the outside and the bores cut flat behind the point, and a rod of
// 2.5 to 0.39 past the tubes' tip (as port patches 4512 and 4821 test), here
// as mitcad#4570's synthetic corner: the rod and the flats 4e-4 rad off the
// axes' axis of symmetry, the tubes' seams 0.0257 rad and the bores' 0.124
// rad before the line that faces the rod's axis. One tube's seam then ends
// on its edge with the third tube 0.0108 from the rod's tip. The edge
// between the other two tubes (one chain, from the back flat to the tip),
// rounded alone with 2, walks on past the tip, which it consumes; its cap on
// the third tube crosses that tube's seam (the cap in two pieces), and its
// opposite contact ends on the edge past the seam's end, not on the 0.0108
// piece the corner prolongs. Without the patch the curve from the tip to the
// contact's end ran back over that piece and on along the next edge, and
// the cap's two pieces were put on the third tube a second time and on the
// opposite tube (the flag of the cap's split at the seam left set): 16
// faces, two of them with wires crossing themselves, not valid, -304.4 mm3
// (OCCT lab, case 4864-frame-corner-cap-split-at-a-seam-past-the-tip, also
// with OCCT's own contours as here). With it each of the three chains alone
// is valid, one solid, one face more, 57.4 mm3 added. (The same body placed
// at the stored body's corner behaves the same; the booleans' split of the
// edges, and with it the case, depends on the seams' angles.)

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

constexpr double kTube  = 19.5; // the tubes' radius
constexpr double kBore  = 17.5; // their bores'
constexpr double kRod   = 2.5;  // the rod's
constexpr double kRound = 2.0;  // the roundings'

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

// The angle from x (towards axis ^ x) of the line of a cylinder about axis
// whose direction away from the axis is that of `towards` (its component
// across the axis).
double facing(const gp_Dir& axis, const gp_Dir& x, const gp_Dir& towards) {
  const gp_Vec a(axis), t(towards);
  const gp_Vec across = t - a * t.Dot(a);
  const gp_Vec y      = a.Crossed(gp_Vec(x));
  return std::atan2(across.Dot(y), across.Dot(gp_Vec(x)));
}

TopoDS_Shape frame_corner() {
  const gp_Pnt corner(0, 0, 0);
  // The first tube starts 0.01 along its axis.
  const gp_Pnt starts[3] = {gp_Pnt(-0.005, 0.008660254038, 0), corner, corner};
  const gp_Dir axes[3]   = {gp_Dir(-0.5, 0.866025403784439, 0), gp_Dir(-1, 0, 0),
                            gp_Dir(-0.5, 0.288675134594813, 0.816496580927726)};
  const gp_Dir frames[3] = {gp_Dir(-0.866025403784438, -0.5, 0), gp_Dir(0, 1, 0),
                            gp_Dir(-0.5, -0.866025403784439, -1.11022302462516e-16)};
  // The rod's axis, 4e-4 rad off the axes' axis of symmetry; the flats
  // across it.
  const gp_Dir axis(-0.816687016379911, 0.471074621338131, 0.333333194278062);
  TopoDS_Shape outer, bores;
  for (int i = 0; i < 3; ++i) {
    // The seams 0.0257 rad (the tubes) and 0.124 rad (the bores) before the
    // line that faces the rod's axis.
    const double       toward = facing(axes[i], frames[i], axis);
    const TopoDS_Shape o      = cylinder(starts[i], axes[i], frames[i], toward - 0.0257, kTube, 50);
    outer                     = i == 0 ? o : fused(outer, o);
  }
  outer = fused(outer, BRepPrimAPI_MakeSphere(kTube).Shape());
  for (int i = 0; i < 3; ++i) {
    const double       toward = facing(axes[i], frames[i], axis);
    const TopoDS_Shape b      = cylinder(starts[i], axes[i], frames[i], toward - 0.124, kBore, 60);
    bores                     = i == 0 ? b : fused(bores, b);
  }
  bores = fused(bores, BRepPrimAPI_MakeSphere(kBore).Shape());
  const gp_Pnt       back(4.544338063034, -3.48376823294, -1.42642375285739);
  const gp_Pnt       wall(3.291897558917, -1.895931943614, -0.738947297791662);
  const TopoDS_Shape hollow =
    BRepAlgoAPI_Cut(kept(outer, back, axis, corner), kept(bores, wall, axis, corner)).Shape();
  const TopoDS_Shape rod = cylinder(gp_Pnt(3.132618900602, -1.792078836334, -1.27595764807246), axis,
                                    gp_Dir(-0.499650062735007, -0.866227345913822, -1.38777878078145e-16),
                                    0.523317051359099, kRod, 38.0);
  ShapeUpgrade_UnifySameDomain unify(fused(hollow, rod), true, true, false);
  unify.Build();
  return unify.Shape();
}

bool is_cylinder_of(const TopoDS_Shape& face, double radius) {
  const BRepAdaptor_Surface surface(TopoDS::Face(face));
  return surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6;
}

double length_of(const TopoDS_Shape& edge) {
  GProp_GProps props;
  BRepGProp::LinearProperties(edge, props);
  return props.Mass();
}

// The long edges between two of the tubes' outer faces: one in each chain
// (from the back flat; the chains run on to the tip in shorter pieces).
std::vector<TopoDS_Edge> long_tube_edges_of(const TopoDS_Shape& body) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<TopoDS_Edge> edges;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = faces_of(i);
    // Two different faces: a tube's seam has its own face twice.
    if (faces.Extent() == 2 && !faces.First().IsSame(faces.Last()) && is_cylinder_of(faces.First(), kTube)
        && is_cylinder_of(faces.Last(), kTube) && length_of(faces_of.FindKey(i)) > 20.0) {
      edges.push_back(TopoDS::Edge(faces_of.FindKey(i)));
    }
  }
  return edges;
}

void test_each_chain_alone_past_the_tip() {
  const TopoDS_Shape body = frame_corner();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> edges  = long_tube_edges_of(body);
  std::printf("frame corner: %d faces, volume %.4f, %d chains between two tubes\n",
              port::count_of(body, TopAbs_FACE), before, static_cast<int>(edges.size()));
  CHECK(edges.size() == 3);
  int chain = 0;
  for (const TopoDS_Edge& edge : edges) {
    ++chain;
    const TopoDS_Shape result = port::rounded(body, {edge}, kRound);
    const bool         ok     = port::valid(result);
    CHECK(ok);
    if (!ok) {
      std::printf("  chain %d: no valid result%s\n", chain,
                  result.IsNull() ? "" : " (built, not valid)");
      continue;
    }
    const double added = port::volume_of(result) - before;
    std::printf("  chain %d: %d faces, %.4f mm3 added\n", chain, port::count_of(result, TopAbs_FACE), added);
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
    CHECK(added > 57.0 && added < 57.8);
  }
}

} // namespace

MITCAD_PORT_TEST("4864", test_each_chain_alone_past_the_tip);
