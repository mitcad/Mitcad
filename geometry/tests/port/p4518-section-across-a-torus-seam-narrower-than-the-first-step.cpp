// SPDX-License-Identifier: MIT
// Port patch 4518 (mitcad#4518, follow-up of mitcad#4487): the walk of a
// quadric's section with a parametric surface from the points where the
// section crosses the surface's seam, the section narrower across the seam
// than the walk's first step.
//
// A torus (centre circle 1000 across, tube 1) whose seam meridian lies on
// the +x axis, and the side of a hole 0.12 across (a cylinder of radius 0.06
// from z = 0 up 0.25) with its axis at x = 500.4, on the seam meridian. The
// section is two closed curves, each crossing the seam twice within
// 1.2e-4 rad of it. Before the patch the walk from the crossing points
// dropped every line (its first step, a thousandth of the 2 pi range, is
// 3.1 mm on the ring, the whole section 0.12 mm across) and no interior
// point was found: the section was empty, and the cut of the half torus
// (the part above z = 0) by the hole left the torus face whole and part of
// the hole's floor outside it (5 faces, an edge of three faces).
// Expected, the same as with the torus turned 30 degrees about its axis
// (its seam away from the hole): the section's curves, of the same length;
// the cut half torus of 4 faces (the torus, the flat face, the hole's side
// and its floor), valid, of the same volume.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRing = 500.0;
constexpr double kTube = 0.5;
constexpr double kHole = 0.06;
constexpr double kDepth = 0.25;

// The torus, turned by `degrees` about its axis (0: its seam on +x).
TopoDS_Shape torus(double degrees) {
  const TopoDS_Shape made = BRepPrimAPI_MakeTorus(kRing, kTube).Shape();
  if (degrees == 0.0) {
    return made;
  }
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), degrees * std::acos(-1.0) / 180.0);
  return BRepBuilderAPI_Transform(made, turn, true).Shape();
}

TopoDS_Shape hole(double x) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0, 0), gp_Dir(0, 0, 1)), kHole, kDepth).Shape();
}

TopoDS_Face first_face(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRepAdaptor_Surface(face, false).GetType() == type) {
      return face;
    }
  }
  return TopoDS_Face();
}

double length_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  return props.Mass();
}

TopoDS_Shape solid_of(const TopoDS_Shape& shape) {
  TopExp_Explorer solids(shape, TopAbs_SOLID);
  return solids.More() ? solids.Current() : TopoDS_Shape();
}

// The section of the torus face with the hole's side: its length.
double section_length(double degrees, double x) {
  const TopoDS_Face ring = first_face(torus(degrees), GeomAbs_Torus);
  const TopoDS_Face side = first_face(hole(x), GeomAbs_Cylinder);
  BRepAlgoAPI_Section section(ring, side, false);
  section.Approximation(true);
  section.ComputePCurveOn1(true);
  section.ComputePCurveOn2(true);
  section.Build();
  CHECK(section.IsDone());
  return section.IsDone() ? length_of(section.Shape()) : 0.0;
}

// The half torus above z = 0 less the hole.
TopoDS_Shape cut_half(double degrees, double x) {
  const TopoDS_Shape below =
      BRepPrimAPI_MakeBox(gp_Pnt(-kRing - 2.0, -kRing - 2.0, -1.5), 2.0 * kRing + 4.0, 2.0 * kRing + 4.0, 1.5)
          .Shape();
  const TopoDS_Shape half = BRepAlgoAPI_Cut(torus(degrees), below).Shape();
  return solid_of(BRepAlgoAPI_Cut(half, hole(x)).Shape());
}

void check_hole_on_the_seam(double x) {
  // The section: two closed curves on the side's height 0.25, each half on
  // either side of the seam; with the torus turned the same curves.
  const double on_seam = section_length(0.0, x);
  const double turned = section_length(30.0, x);
  std::printf("hole at x %.5f: the section %.6g long on the seam, %.6g turned\n", x, on_seam, turned);
  CHECK(turned > 0.1);
  // (walked lines, approximated: their lengths agree to their points)
  CHECK(std::abs(on_seam - turned) <= 1e-3 * turned);
  // The cut half torus.
  const TopoDS_Shape body = cut_half(0.0, x);
  const TopoDS_Shape reference = cut_half(30.0, x);
  CHECK(!body.IsNull() && !reference.IsNull());
  if (body.IsNull() || reference.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 4);
  CHECK(port::count_of(reference, TopAbs_FACE) == 4);
  // Every edge between two faces (the seams once per face).
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_EDGE, TopAbs_FACE, faces_of);
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    CHECK(faces_of(i).Extent() <= 2);
  }
  const double volume = port::volume_of(body);
  const double expected = port::volume_of(reference);
  std::printf("hole at x %.5f: the cut half torus %.9g (turned %.9g)\n", x, volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-9 * expected);
  // In the hole, in the wall beside it, and over the hole's far side
  // (outside the torus there) outside.
  CHECK(BRepClass3d_SolidClassifier(body, gp_Pnt(x, 0.0, 0.1), 1e-7).State() == TopAbs_OUT);
  CHECK(BRepClass3d_SolidClassifier(body, gp_Pnt(x - 0.1, 0.0, 0.1), 1e-7).State() == TopAbs_IN);
  CHECK(BRepClass3d_SolidClassifier(body, gp_Pnt(500.47, 0.0, 0.24), 1e-7).State() == TopAbs_OUT);
}

void test_section_across_a_torus_seam() {
  // The hole 40 micrometres inside the torus's outer rim at its foot, and
  // 0.02 micrometres inside it (the stress items of mitcad#4487).
  check_hole_on_the_seam(500.40);
  check_hole_on_the_seam(500.43998);
}

} // namespace

MITCAD_PORT_TEST("4518", test_section_across_a_torus_seam);
