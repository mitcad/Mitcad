// SPDX-License-Identifier: MIT
// Port patch 4527: the face merge after booleans (OCCT's
// ShapeUpgrade_UnifySameDomain, as BRepAlgoAPI's SimplifyResult runs it)
// moves the faces of one cone whose surfaces have their origins at
// different places on the axis onto the reference face's parameters along
// the cone's slant line, not along its axis (mitcad#4527, GitHub
// mitcad/Mitcad#1578).
//
// The triangle (2, 9), (6, 9), (6, 5) in the XY plane, its slanted side
// from (6, 5) to (2, 9) one edge or two (split at (4, 7), as a reference
// line crossing it splits a sketch's profile), revolved a full turn about
// the x axis: a ring with a 45 degree inner face, one cone face or two
// faces of one cone, each with its origin at its own piece. Also mirrored
// (x negated), the cone opening the other way along the axis.
//
// - The split revolution merged: one cone face, the volume of the unsplit
//   revolution, the edges' tolerances as small as before.
// - A cylinder of radius 8 (the ring's slanted face crosses it at x = 3)
//   from x = 0 to 5 cut by the split revolution and its result merged
//   (SimplifyResult): valid, one cone face, the volume of the same cut by
//   the unsplit revolution, small tolerances. The case of a gear's end
//   chamfered by a full Revolve Cut whose reference line split the
//   chamfer's side.
//
// Before the patch the merge moved the second piece's pcurves by the
// distance between the two cones' origins along the axis (2 mm), which is
// 2 sqrt(2) mm along the slant line: they lay 0.83 mm along the cone from
// their edges, the merged face's boundary was elsewhere than its edges, the
// edges got tolerances to cover it and the volume came out wrong (the
// reported gear lacked 3 % of its volume, its shaded chamfers open at the
// tooth tips).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTolerance = 1e-5;

// The triangle, x times `side` (1 or -1), its slanted side split or not.
TopoDS_Face profile(double side, bool split) {
  const auto at = [side](double x, double y) { return gp_Pnt(side * x, y, 0.0); };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(at(2, 9), at(6, 9)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(at(6, 9), at(6, 5)).Edge());
  if (split) {
    wire.Add(BRepBuilderAPI_MakeEdge(at(6, 5), at(4, 7)).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(at(4, 7), at(2, 9)).Edge());
  } else {
    wire.Add(BRepBuilderAPI_MakeEdge(at(6, 5), at(2, 9)).Edge());
  }
  return BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
}

TopoDS_Shape revolution(double side, bool split) {
  BRepPrimAPI_MakeRevol revol(profile(side, split), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 2.0 * test::kPi);
  revol.Build();
  CHECK(revol.IsDone());
  // (The mirrored triangle's outline turns the other way; a revolution
  // whose material came out outside it, a negative volume, is turned over.)
  TopoDS_Shape solid = revol.Shape();
  if (port::volume_of(solid) < 0.0) {
    solid.Reverse();
  }
  return solid;
}

// The conical surfaces of a shape's cone faces.
std::vector<occ::handle<Geom_ConicalSurface>> cones(const TopoDS_Shape& shape) {
  std::vector<occ::handle<Geom_ConicalSurface>> found;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(f.Current()));
    if (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface); !trimmed.IsNull()) {
      surface = trimmed->BasisSurface();
    }
    if (const auto cone = occ::down_cast<Geom_ConicalSurface>(surface); !cone.IsNull()) {
      found.push_back(cone);
    }
  }
  return found;
}

// The merge as BRepAlgoAPI_BuilderAlgo::SimplifyResult runs it after a
// boolean.
TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, true);
  unify.SetLinearTolerance(Precision::Confusion());
  unify.SetAngularTolerance(Precision::Angular());
  unify.SetSafeInputMode(true);
  unify.AllowInternalEdges(false);
  unify.Build();
  return unify.Shape();
}

// A cylinder of radius 8 from x = 0 to 5 (to -5 for side -1) cut by the
// revolution, the result merged as a boolean's caller asks.
TopoDS_Shape cut(double side, bool split) {
  const TopoDS_Shape body =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(side, 0, 0)), 8.0, 5.0).Shape();
  BRepAlgoAPI_Cut operation(body, revolution(side, split));
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  operation.SimplifyResult();
  return operation.Shape();
}

void test_revolution_merged() {
  for (const double side : {1.0, -1.0}) {
    const TopoDS_Shape whole = revolution(side, false);
    const TopoDS_Shape split = revolution(side, true);
    // The case: two faces of one cone, their origins 2 apart on the axis.
    const auto pieces = cones(split);
    CHECK(pieces.size() == 2);
    if (pieces.size() == 2) {
      CHECK(pieces[0]->Location().Distance(pieces[1]->Location()) > 1.0);
    }
    CHECK_NEAR_TOL(port::volume_of(split), port::volume_of(whole), 1e-9);
    const TopoDS_Shape result = merged(split);
    std::printf("side %g: the merged revolution %d cone faces, volume %.9g (whole %.9g), tolerance %g\n", side,
                static_cast<int>(cones(result).size()), port::volume_of(result), port::volume_of(whole),
                port::max_tolerance(result));
    CHECK(port::valid(result));
    CHECK(cones(result).size() == 1);
    CHECK_NEAR_TOL(port::volume_of(result), port::volume_of(whole), 1e-9);
    CHECK(port::max_tolerance(result) < kTolerance);
  }
}

void test_cut_merged() {
  for (const double side : {1.0, -1.0}) {
    const TopoDS_Shape whole = cut(side, false);
    const TopoDS_Shape result = cut(side, true);
    std::printf("side %g: the merged cut %d cone faces, volume %.9g (whole side %.9g), tolerance %g\n", side,
                static_cast<int>(cones(result).size()), port::volume_of(result), port::volume_of(whole),
                port::max_tolerance(result));
    CHECK(port::valid(whole));
    CHECK(cones(whole).size() == 1);
    CHECK(port::valid(result));
    CHECK(cones(result).size() == 1);
    CHECK_NEAR_TOL(port::volume_of(result), port::volume_of(whole), 1e-9);
    CHECK(port::max_tolerance(result) < kTolerance);
  }
}

MITCAD_PORT_TEST("4527", test_revolution_merged);
MITCAD_PORT_TEST("4527", test_cut_merged);

} // namespace
