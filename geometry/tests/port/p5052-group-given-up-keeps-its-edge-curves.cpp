// SPDX-License-Identifier: MIT
// Port patch 5052: the face merge (ShapeUpgrade_UnifySameDomain) puts back
// the curves of the edges of a group of faces whose merge it gives up.
//
// A pillar of radius 25 from z = 24 to 65, made upwards, and a flange ring
// of radii 20 and 25 about (0, y, 36) along the y axis, running from 36 off
// the axis to it (MitCad Cloud report #1927, mitcad#4925, as the reported
// design has it): the two cylinders of one radius cross in two ellipses
// that meet on the pillar's silhouette at z = 36, and the flange reaches
// below the pillar's foot. With the pillar's seam on the silhouette (at +x
// with the flange coming from +y, or at -x with it coming from -y), the
// join leaves the pillar's side as two faces that meet at the seam's
// vertex at z = 36, one holding the seam above it, one below. The merge
// after the join (SimplifyResult) groups the two, swaps the upper seam's
// two p-curves in place while building the merged face's wire
// (ReconstructMissedSeam, from the far side of the period), finds no edge
// on from the top of that seam and gives the group up: the faces stay as
// they were, but with the seam's curves swapped the face holding it no
// longer closes on its surface. Without the patch the merged result is not
// valid (its volume computed as a fifth of the body's), and the pillar the
// non-destructive join was given is broken too. With it the result is
// valid, of the unmerged result's volume, and the pillar's faces keep
// their curves.
//
// The pipe of the report (radii 10 and 14, from 28 off the axis) joined
// onto the flanged pillar meets the same group: valid with the patch. The
// merge called on its own (ShapeUpgrade_UnifySameDomain on the join made
// without SimplifyResult, as MitCad's same-surface join calls it) gives
// the group up the same way: its result valid, its input left as it was.
//
// The boundary: the pillar standing on z = 0, the flange's footprint
// inside its side, not reaching the seam's ends: the merge joins what it
// joins, valid with and without the patch. (In the other orientations of
// the pillar and the flange the merge built one face pinched at the
// vertex, which this patch does not change; port patch 5092 gives that
// group up too, and its test covers all eight orientations.)

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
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

#include "port_test.hpp"

namespace {

constexpr double kRadius = 25.0; // the pillar's and the flange's outside
constexpr double kBore   = 20.0; // the flange's bore
constexpr double kTop    = 65.0; // the pillar's top
constexpr double kCentre = 36.0; // the flange's axis above z = 0

// The pillar from z = `foot` up to 65, its seam at `seam` degrees round +z.
TopoDS_Shape pillar(double foot, double seam) {
  const double a = seam * test::kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, foot), gp::DZ(), gp_Dir(std::cos(a), std::sin(a), 0));
  return BRepPrimAPI_MakeCylinder(axes, kRadius, kTop - foot).Shape();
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

// Each face's edges and their curves on the face's surface (both of a
// seam's), by identity, in order: what the merge must leave as it was.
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
// volume, and `target` valid as it was, with its curves as they were when
// `same_curves` (where the merge joins no face of it: a group it merges
// gives the edges curves on the merged face, also where the target shares
// them).
bool merged_well(const char* what, const TopoDS_Shape& target, const TopoDS_Shape& tool, bool same_curves,
                 TopoDS_Shape& result) {
  const std::vector<const void*> before = curves_of(target);
  // (The unmerged join measured before the merged one runs: the two share
  // sub-shapes, which the merge without the patch left broken.)
  const TopoDS_Shape plain    = joined(target, tool, false);
  const double       expected = plain.IsNull() ? 0.0 : port::volume_of(plain);
  result                      = joined(target, tool, true);
  const bool   kept       = (!same_curves || curves_of(target) == before) && port::valid(target);
  const double volume     = result.IsNull() ? 0.0 : port::volume_of(result);
  const bool   ok         = port::valid(result) && !plain.IsNull() && test::near(volume, expected, 1e-7) && kept;
  std::printf("%s: %s, %d faces, volume %.3f (unmerged %.3f), the target %s\n", what,
              port::valid(result) ? "valid" : "not valid", result.IsNull() ? 0 : port::count_of(result, TopAbs_FACE),
              volume, expected, kept ? "as it was" : "changed");
  return ok;
}

// The flange and the pipe joined onto the pillar with its seam at `seam`
// degrees, the flange from the side `side` (+1: +y, -1: -y).
// `given_up`: the merge gives the side's faces up (no face of the pillar
// joined, its curves as they were).
void flange_and_pipe(double foot, double seam, double side, bool given_up) {
  char what[96];
  std::snprintf(what, sizeof what, "pillar from %g, seam at %g, flange from %s", foot, seam, side > 0 ? "+y" : "-y");
  TopoDS_Shape flanged;
  CHECK(merged_well(what, pillar(foot, seam), ring(side, kCentre, kRadius, kBore), given_up, flanged));
  if (flanged.IsNull()) {
    return;
  }
  std::snprintf(what, sizeof what, "  and the pipe in its bore");
  TopoDS_Shape piped;
  CHECK(merged_well(what, flanged, ring(side, 28.0, 14.0, 10.0), false, piped));
}

// The two orientations in which the merge gives the side's faces up.
void test_group_given_up_keeps_its_curves() {
  flange_and_pipe(24.0, 0.0, 1.0, true);
  flange_and_pipe(24.0, 180.0, -1.0, true);
}

// The merge called on its own on the unmerged join: the group given up,
// its input as it was.
void test_merge_on_its_own_keeps_its_input() {
  for (const double seam : {0.0, 180.0}) {
    const double                   side  = seam == 0.0 ? 1.0 : -1.0;
    const TopoDS_Shape             plain = joined(pillar(24.0, seam), ring(side, kCentre, kRadius, kBore), false);
    const std::vector<const void*> before = curves_of(plain);
    CHECK(port::valid(plain));
    ShapeUpgrade_UnifySameDomain unify(plain, true, true, false);
    unify.Build();
    const TopoDS_Shape merged = unify.Shape();
    const bool         kept   = curves_of(plain) == before && port::valid(plain);
    std::printf("the merge alone, seam at %g: %s, %d faces, its input %s\n", seam,
                port::valid(merged) ? "valid" : "not valid", port::count_of(merged, TopAbs_FACE),
                kept ? "as it was" : "changed");
    CHECK(port::valid(merged));
    CHECK(test::near(port::volume_of(merged), port::volume_of(plain), 1e-7));
    CHECK(kept);
  }
}

// The boundary: the pillar standing on z = 0, the seam's ends not reached.
void test_footprint_inside_the_side() {
  flange_and_pipe(0.0, 0.0, 1.0, false);
  flange_and_pipe(0.0, 180.0, -1.0, false);
}

} // namespace

MITCAD_PORT_TEST("5052", test_group_given_up_keeps_its_curves);
MITCAD_PORT_TEST("5052", test_merge_on_its_own_keeps_its_input);
MITCAD_PORT_TEST("5052", test_footprint_inside_the_side);
