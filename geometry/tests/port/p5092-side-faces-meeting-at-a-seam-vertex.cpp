// SPDX-License-Identifier: MIT
// Port patch 5092: the face merge (ShapeUpgrade_UnifySameDomain) gives up a
// group whose merged face would be pinched to a point: its wire, running
// along a seam of the surface, reaches one vertex twice at one point of the
// 2D space, and a wire explorer does not follow it round.
//
// A pillar of radius 25 from z = 24 to 65 and a flange ring of radii 20 and
// 25 about the line x = 0, z = 36, along the y axis from 36 off the axis to
// it (the case of port patch 5052, MitCad Cloud report #1927): the two
// cylinders of one radius cross in two ellipses that meet on the pillar's
// silhouette at z = 36, and the flange reaches below the pillar's foot.
// With the pillar's seam on the silhouette the join leaves the pillar's
// side as two faces meeting at the seam's vertex at z = 36: the seam below
// the vertex is shared by the two (the corner piece under the flange's
// footprint and the rest of the side), the seam above it bounds the rest
// on both sides. The merge after the join (SimplifyResult) groups the two.
// Their merged face, with the seam from the foot to the top, is pinched at
// the vertex: its wire reaches the vertex twice at one point, coming up the
// seam out of the corner piece and coming down the upper footprint's edge.
// A wire explorer goes on there along the loop it came by and never reaches
// the other one, so the face is not closed. Without the patch, in six of the
// eight orientations (the pillar made upwards or downwards, its seam at +x
// or -x, the flange from +y or -y) the merge made that face: the join not
// valid (the wire not closed, the shell not orientable). In the other two
// it gave the group up (port patch 5052, whose test has those two; this one
// has the six). With the patch every orientation
// gives the group up: the join valid, of the unmerged join's volume, the
// pillar's side as two faces as the join left them; the pipe of the report
// (radii 10 and 14, from 28 off the axis) joined onto the flanged pillar
// valid too. The merge called on its own (as MitCad's same-surface join
// calls it) the same, its input left as it was.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_Circle.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cylinder.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 25.0; // the pillar's and the flange's outside
constexpr double kBore   = 20.0; // the flange's bore
constexpr double kFoot   = 24.0; // the pillar's foot
constexpr double kTop    = 65.0; // the pillar's top
constexpr double kCentre = 36.0; // the flange's axis above z = 0

// The pillar from z = 24 to 65, made upwards (`up`) or downwards from its
// top, its seam at `seam` degrees round +z.
TopoDS_Shape pillar(bool up, double seam) {
  const double a = seam * test::kPi / 180.0;
  const gp_Dir x(std::cos(a), std::sin(a), 0);
  const gp_Ax2 axes = up ? gp_Ax2(gp_Pnt(0, 0, kFoot), gp::DZ(), x) : gp_Ax2(gp_Pnt(0, 0, kTop), -gp::DZ(), x);
  return BRepPrimAPI_MakeCylinder(axes, kRadius, kTop - kFoot).Shape();
}

// A ring of radii `inner` and `outer` about the line x = 0, z = 36 from
// y = side * from to the axis (y = 0).
TopoDS_Shape ring(double side, double from, double outer, double inner) {
  const gp_Ax2 axes(gp_Pnt(0, side * from, kCentre), gp_Dir(0, -side, 0), gp::DX());
  const TopoDS_Shape out = BRepPrimAPI_MakeCylinder(axes, outer, from).Shape();
  const TopoDS_Shape in  = BRepPrimAPI_MakeCylinder(axes, inner, from).Shape();
  BRepAlgoAPI_Cut cut(out, in);
  return cut.IsDone() ? cut.Shape() : TopoDS_Shape();
}

// The join of `tool` onto `target` (non-destructive, as MitCad's boolean),
// with the face merge after it when `merge`; null when it fails or throws.
TopoDS_Shape joined(const TopoDS_Shape& target, const TopoDS_Shape& tool, bool merge) {
  try {
    OCC_CATCH_SIGNALS
    BRepAlgoAPI_Fuse fuse;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(target);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(tool);
    fuse.SetArguments(arguments);
    fuse.SetTools(tools);
    fuse.SetNonDestructive(true);
    fuse.Build();
    if (!fuse.IsDone() || fuse.HasErrors()) {
      return TopoDS_Shape();
    }
    if (merge) {
      fuse.SimplifyResult();
    }
    return fuse.Shape();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "join: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

// The faces of `shape` on the pillar's side: on a cylinder of radius 25
// about the z axis.
int side_faces(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()), false);
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    const gp_Ax1      axis     = cylinder.Axis();
    if (std::abs(cylinder.Radius() - kRadius) < 1e-7 && axis.Direction().IsParallel(gp::DZ(), 1e-9) &&
        std::hypot(axis.Location().X(), axis.Location().Y()) < 1e-7) {
      ++count;
    }
  }
  return count;
}

// Each face's edges and their curves on the face's surface (both of a
// seam's), by identity, in order: what a merge that gives a group up must
// leave as it was.
std::vector<const void*> curves_of(const TopoDS_Shape& shape) {
  std::vector<const void*> curves;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face&               face = TopoDS::Face(f.Current());
    TopLoc_Location                  located;
    const occ::handle<Geom_Surface>& surface = BRep_Tool::Surface(face, located);
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Shape& edge = e.Current();
      curves.push_back(edge.TShape().get());
      const TopLoc_Location on     = located.Predivided(edge.Location());
      const auto*           stored = static_cast<const BRep_TEdge*>(edge.TShape().get());
      for (const occ::handle<BRep_CurveRepresentation>& curve : stored->Curves()) {
        if (curve->IsCurveOnSurface(surface, on)) {
          curves.push_back(curve->PCurve().get());
          curves.push_back(curve->IsCurveOnClosedSurface() ? curve->PCurve2().get() : nullptr);
        }
      }
    }
  }
  return curves;
}

// The merged join of `tool` onto `target`: valid, of the unmerged join's
// volume, the pillar's side in as many faces as the unmerged join leaves
// (the group of its two faces given up), and `target` valid, with its curves
// as they were when `same_curves`.
bool merged_well(const char* what, const TopoDS_Shape& target, const TopoDS_Shape& tool, bool same_curves,
                 TopoDS_Shape& result) {
  const std::vector<const void*> before = curves_of(target);
  // (The unmerged join measured before the merged one runs: the two share
  // sub-shapes.)
  const TopoDS_Shape plain    = joined(target, tool, false);
  const double       expected = plain.IsNull() ? 0.0 : port::volume_of(plain);
  const int          side     = plain.IsNull() ? -1 : side_faces(plain);
  result                      = joined(target, tool, true);
  const bool   ok_result      = port::valid(result);
  const bool   kept           = (!same_curves || curves_of(target) == before) && port::valid(target);
  const double volume         = result.IsNull() ? 0.0 : port::volume_of(result);
  const int    on_side        = result.IsNull() ? 0 : side_faces(result);
  std::printf("%s: %s, %d faces (%d on the side; unmerged %d), volume %.3f (unmerged %.3f), the target %s\n",
              what, ok_result ? "valid" : "not valid", result.IsNull() ? 0 : port::count_of(result, TopAbs_FACE),
              on_side, side, volume, expected, kept ? "as it was" : "changed");
  return ok_result && !plain.IsNull() && test::near(volume, expected, 1e-7) && kept && on_side == side;
}

// The two orientations in which the merge gave the group up before this patch
// too: port patch 5052's test joins them, with the same checks.
bool in_5052(bool up, double seam, double side) {
  return up && (seam == 0.0 ? side > 0.0 : side < 0.0);
}

// The other six orientations of the pillar and the flange, joined with the
// merge; then the pipe in the bore joined onto the flanged pillar.
void test_six_orientations_joined() {
  for (const bool up : {true, false}) {
    for (const double seam : {0.0, 180.0}) {
      for (const double side : {1.0, -1.0}) {
        if (in_5052(up, seam, side)) {
          continue;
        }
        char what[96];
        std::snprintf(what, sizeof what, "pillar made %s, seam at %g, flange from %s", up ? "upwards" : "downwards",
                      seam, side > 0 ? "+y" : "-y");
        TopoDS_Shape flanged;
        CHECK(merged_well(what, pillar(up, seam), ring(side, kCentre, kRadius, kBore), true, flanged));
        if (flanged.IsNull()) {
          continue;
        }
        TopoDS_Shape piped;
        CHECK(merged_well("  and the pipe in its bore", flanged, ring(side, 28.0, 14.0, 10.0), false, piped));
      }
    }
  }
}

// The merge called on its own on the unmerged join, in the same six
// orientations: valid, of the join's volume, the side's faces as they were,
// its input as it was.
void test_merge_on_its_own() {
  for (const bool up : {true, false}) {
    for (const double seam : {0.0, 180.0}) {
      for (const double side : {1.0, -1.0}) {
        if (in_5052(up, seam, side)) {
          continue;
        }
        const TopoDS_Shape             plain  = joined(pillar(up, seam), ring(side, kCentre, kRadius, kBore), false);
        const std::vector<const void*> before = curves_of(plain);
        CHECK(port::valid(plain));
        ShapeUpgrade_UnifySameDomain unify(plain, true, true, false);
        unify.Build();
        const TopoDS_Shape merged = unify.Shape();
        const bool         kept   = curves_of(plain) == before && port::valid(plain);
        std::printf("the merge alone, pillar made %s, seam at %g, flange from %s: %s, %d on the side (unmerged %d), "
                    "its input %s\n",
                    up ? "upwards" : "downwards", seam, side > 0 ? "+y" : "-y",
                    port::valid(merged) ? "valid" : "not valid", side_faces(merged), side_faces(plain),
                    kept ? "as it was" : "changed");
        CHECK(port::valid(merged));
        CHECK(side_faces(merged) == side_faces(plain));
        CHECK(test::near(port::volume_of(merged), port::volume_of(plain), 1e-7));
        CHECK(kept);
      }
    }
  }
}

// The boundary (mitcad#3897): a boss of radius 1.425 standing 1.5 below a
// block, notched by a plane whose ellipse on the boss meets its rim at one
// point, tangent to it. The merge makes the boss's side one face whose wire
// runs through that point twice and up and down its seam: pinched, but a
// wire explorer follows it round, so the face is made as before: valid,
// the boss's side one face.
void test_pinched_wire_followed_round_kept() {
  const gp_Ax2 axes(gp_Pnt(12, -7.5, 0), gp::DY(), -gp::DZ());
  const occ::handle<Geom_Circle> circle = new Geom_Circle(axes, 1.425);
  const TopoDS_Edge              rim    = BRepBuilderAPI_MakeEdge(circle).Edge();
  const TopoDS_Face disc = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(rim).Wire()).Face();
  const TopoDS_Shape boss  = BRepPrimAPI_MakePrism(disc, gp_Vec(0, -1.5, 0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(5, -7.5, -3), 11, 7.5, 6).Shape();
  BRepAlgoAPI_Fuse   fuse(block, boss);
  CHECK(fuse.IsDone());
  const gp_Pln       notch(gp_Pnt(13.425, -7.5, 0), gp_Dir(0.53803545292186494, -0.84292220957758834, 0));
  const TopoDS_Face  plane = BRepBuilderAPI_MakeFace(notch, -100, 100, -100, 100).Face();
  const TopoDS_Shape away  = BRepPrimAPI_MakeHalfSpace(plane, gp_Pnt(16.1, -11.7, 0)).Solid();
  BRepAlgoAPI_Cut    cut(fuse.Shape(), away);
  CHECK(cut.IsDone());
  ShapeUpgrade_UnifySameDomain unify(cut.Shape(), true, true, false);
  unify.Build();
  const TopoDS_Shape merged = unify.Shape();
  int                boss_faces = 0;
  for (TopExp_Explorer f(merged, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()), false);
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - 1.425) < 1e-7) {
      ++boss_faces;
    }
  }
  std::printf("the notched boss merged: %s, %d faces, the boss's side in %d\n",
              port::valid(merged) ? "valid" : "not valid", port::count_of(merged, TopAbs_FACE), boss_faces);
  CHECK(port::valid(merged));
  CHECK(boss_faces == 1);
}

} // namespace

MITCAD_PORT_TEST("5092", test_six_orientations_joined);
MITCAD_PORT_TEST("5092", test_merge_on_its_own);
MITCAD_PORT_TEST("5092", test_pinched_wire_followed_round_kept);
