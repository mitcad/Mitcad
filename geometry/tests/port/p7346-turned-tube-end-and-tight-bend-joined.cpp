// SPDX-License-Identifier: MIT
// Port patch 7346 (mitcad#7346): a turned tube end joined to a bend of small
// radius whose seam lies elsewhere on their common circle.
//
// The reported fittings: a tube end, its profile revolved a full turn, and a
// quarter bend of the same diameter that starts on its end face. The two round
// sides are tangent along the circle where both end; the tube end's seam meets
// it on the bend's outer side, the bend's own seam on its inner side. Expected
// for the four reported sizes, whichever body comes first, and with the bend's
// seam 37 degrees round: one valid solid with the volume of the two bodies.
//
// The sides meet in a second line too, an arch over the bend that comes down
// on the circle; its end there got a point a quarter of the circle away
// (35 mm, bend 21.3) or about 1e-5 mm away (35 with 30, 22 with 20). Expected:
// every section curve of the two sides within 1e-6 mm. With the bend of 21.3 as
// a B-spline surface, its seam 37 degrees round, the curves were 0.2 mm wide;
// expected: within 1e-5 mm (they are fitted to 2e-6).

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Sequence.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kEndLength = 9.56; // mm, the straight end's

struct Size {
  const char* name;
  double radius;      // the tube's outer radius, mm
  double bend_radius; // of the bend's center line, mm
};

const Size kSizes[] = {
    {"35 mm, bend 21.3", 17.5, 21.3},
    {"35 mm, bend 30", 17.5, 30.0},
    {"22 mm, bend 20", 11.0, 20.0},
    {"15 mm, bend 9.7", 7.5, 9.7},
};

// The tube end: from z = -bend radius down, its seam at x = -radius.
TopoDS_Shape turned_end(const Size& size) {
  const double top = -size.bend_radius;
  const double bottom = top - kEndLength;
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 0.0, top));
  outline.Add(gp_Pnt(-size.radius, 0.0, top));
  outline.Add(gp_Pnt(-size.radius, 0.0, bottom));
  outline.Add(gp_Pnt(0.0, 0.0, bottom));
  outline.Close();
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire()).Face();
  return BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(0.0, 0.0, top), gp_Dir(0.0, 0.0, -1.0)), 2.0 * kPi).Shape();
}

// A quarter bend up from the tube end's end face, its seam `seam` degrees
// round from the side nearest the bend's axis.
TopoDS_Shape bend(const Size& size, double seam) {
  const double angle = seam * kPi / 180.0;
  const gp_Ax2 position(gp_Pnt(0.0, 0.0, -size.bend_radius), gp_Dir(0.0, 0.0, 1.0),
                        gp_Dir(std::cos(angle), std::sin(angle), 0.0));
  const TopoDS_Wire outline =
      BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(position, size.radius)).Edge()).Wire();
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline).Face();
  const gp_Ax1 axis(gp_Pnt(size.bend_radius, 0.0, -size.bend_radius), gp_Dir(0.0, 1.0, 0.0));
  return BRepPrimAPI_MakeRevol(profile, axis, kPi / 2.0).Shape();
}

// The side of a body: its face that is not planar.
TopoDS_Face side_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The section curves of the two sides keep to the surfaces.
void check_section(const Size& size, double seam, bool spline) {
  const TopoDS_Shape elbow = bend(size, seam);
  const TopoDS_Face end_side = side_of(turned_end(size));
  const TopoDS_Face bend_side = side_of(spline ? BRepBuilderAPI_NurbsConvert(elbow, true).Shape() : elbow);
  CHECK(!end_side.IsNull() && !bend_side.IsNull());
  if (end_side.IsNull() || bend_side.IsNull()) {
    return;
  }
  IntTools_FaceFace section;
  section.SetParameters(true, true, true, 1e-7);
  section.Perform(end_side, bend_side);
  section.PrepareLines3D(false);
  CHECK(section.IsDone());
  const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
  CHECK(lines.Length() > 0);
  double widest = 0.0;
  for (int i = 1; i <= lines.Length(); ++i) {
    widest = std::max(widest, lines(i).Tolerance());
  }
  std::printf("%s, seam at %g, %s: %d section curves, largest reached tolerance %.3g\n", size.name, seam,
              spline ? "spline" : "torus", lines.Length(), widest);
  CHECK(widest <= (spline ? 1e-5 : 1e-6));
}

// The exact join as MitCad's Join runs it, against the volume of the bodies.
void check_join(const Size& size, double seam, bool end_first) {
  const TopoDS_Shape end = turned_end(size);
  const TopoDS_Shape elbow = bend(size, seam);
  NCollection_List<TopoDS_Shape> objects;
  NCollection_List<TopoDS_Shape> tools;
  objects.Append(end_first ? end : elbow);
  tools.Append(end_first ? elbow : end);
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.SetCheckInverted(false);
  fuse.Build();
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  if (!fuse.IsDone() || fuse.HasErrors()) {
    std::fprintf(stderr, "%s, seam at %g: no join\n", size.name, seam);
    return;
  }
  fuse.SimplifyResult();
  const TopoDS_Shape joined = fuse.Shape();
  const double exact = kPi * size.radius * size.radius * (kEndLength + size.bend_radius * kPi / 2.0);
  const double volume = port::volume_of(joined);
  std::printf("%s, seam at %g, %s first: %d solids, %d faces, %.4f mm3 of %.4f, largest tolerance %.3g\n",
              size.name, seam, end_first ? "end" : "bend", port::count_of(joined, TopAbs_SOLID),
              port::count_of(joined, TopAbs_FACE), volume, exact, port::max_tolerance(joined));
  CHECK(port::valid(joined));
  CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
  CHECK(port::count_of(joined, TopAbs_FACE) == 4);
  CHECK(std::abs(volume - exact) < 1e-6 * exact);
}

void test_turned_tube_end_and_bend_with_seams_apart() {
  for (const Size& size : kSizes) {
    check_join(size, 0.0, true);
    check_join(size, 0.0, false);
    check_join(size, 37.0, true);
  }
}

void test_section_of_the_sides_keeps_to_them() {
  for (const Size& size : kSizes) {
    check_section(size, 0.0, false);
  }
  check_section(kSizes[0], 37.0, true);
}

} // namespace

MITCAD_PORT_TEST("7346", test_turned_tube_end_and_bend_with_seams_apart);
MITCAD_PORT_TEST("7346", test_section_of_the_sides_keeps_to_them);
