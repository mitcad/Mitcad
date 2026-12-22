// SPDX-License-Identifier: MIT
// Port patch 5793 (mitcad#5793): two B-spline faces that lie on each other
// within their tolerances wherever both are, their walking lines all ending
// inside both faces, are tangent faces.
//
// The patch's failure was found and its change proved in the OCCT lab on the
// shapes of a reported design (two copies of a wrapped mat overlapping in a
// wedge 0.02 mm wide, where the halves of a pipe crossing their seam met at
// 4.7e-4 rad and their walking lines ended inside both faces at the pipe's
// top; the union had a loop of free edges on each such pipe, none with the
// patch): see the patch's section in
// third_party/vcpkg-ports/docs/opencascade-patch-tests.md and the reported
// design's ctest cli.combine_wrapped_ring_sections_reported.
//
// The failure itself (mitcad#5916), on a synthetic body that has it: two
// half pipes along x on the plane z = 0 (radius 2, the arch a cylinder
// converted to a B-spline face of 1.1e-4 mm tolerance, the bottom and the
// ends planes), the first over x 0..10.01, the second over 9.99..20 turned
// 4.7e-4 rad about the z axis through x = 10. In their overlap, a strip 0.02
// mm wide, the arches differ across their normal by
// 4.7e-4 * (x - 10) * sin(angle from the top), 4.7e-6 mm at most: their
// walking line runs from the foot of their section at x = 10 to near the
// top, where the surfaces turn tangent and the line ends inside both faces.
// Without the patch the section kept that line, the fuse split one arch
// along it and not the other, and the union had a free edge in each order
// (OCCT lab, case 5916-half-pipes-overlap-crossing-to-their-top); with it
// the arches are tangent faces and the fuse is one valid solid of both less
// the strip with no free edge.
//
// The second test guards the limit of the change: two solids whose B-spline
// tops (one parabolic cylinder, z = 10 - x^2/100, faces of 1.1e-4 mm
// tolerance) overlap in a strip 0.02 mm wide, the second turned 4.7e-4 rad
// about the line along y in the middle of the strip. The tops lie on each
// other within 5e-6 mm there too, but their walking line runs from the
// faces' boundary to their boundary and splits both, so it is kept, and the
// fuse is one valid solid of both less the strip, in both orders. Taken as
// tangent faces (the lab's try of the change without its limit), the tops'
// parts in the strip were not taken as one and the fuse lost a solid or
// both.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BOPAlgo_MakerVolume.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTurn = 4.7e-4;         // rad
constexpr double kFaceTolerance = 1.1e-4; // mm

// z = 10 - x^2/100 for x from 0 to 30 (u = x / 30) and y from 0 to 10 (v).
occ::handle<Geom_BSplineSurface> top_surface() {
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  const double x[3] = {0.0, 15.0, 30.0};
  const double z[3] = {10.0, 10.0, 1.0};
  for (int i = 1; i <= 3; ++i) {
    poles.SetValue(i, 1, gp_Pnt(x[i - 1], 0.0, z[i - 1]));
    poles.SetValue(i, 2, gp_Pnt(x[i - 1], 10.0, z[i - 1]));
  }
  const occ::handle<Geom_BezierSurface> bezier = new Geom_BezierSurface(poles);
  return GeomConvert::SurfaceToBSplineSurface(bezier);
}

// The top over x from x0 to x1, its face of kFaceTolerance, turned by
// `turn` about the line along y through the top at x = pivot.
TopoDS_Face top_face(const occ::handle<Geom_BSplineSurface>& surface, double x0, double x1, double pivot,
                     double turn) {
  TopoDS_Shape face = BRepBuilderAPI_MakeFace(surface, x0 / 30.0, x1 / 30.0, 0.0, 1.0, 1e-7).Face();
  ShapeFix_ShapeTolerance().SetTolerance(face, kFaceTolerance, TopAbs_FACE);
  if (turn != 0.0) {
    gp_Trsf rotation;
    rotation.SetRotation(gp_Ax1(gp_Pnt(pivot, 0.0, 10.0 - pivot * pivot / 100.0), gp::DY()), turn);
    face = BRepBuilderAPI_Transform(face, rotation, false).Shape();
  }
  return TopoDS::Face(face);
}

TopoDS_Shape fused(const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.Build();
  CHECK(fuse.IsDone());
  return fuse.IsDone() ? fuse.Shape() : TopoDS_Shape();
}

constexpr double kPi = 3.14159265358979323846;
constexpr double kPipeRadius = 2.0; // mm

// A face of the plane through `origin` with the normal `normal`, 200 mm
// square about the origin.
TopoDS_Face plane_face(const gp_Pnt& origin, const gp_Dir& normal) {
  return BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(origin, normal)), -100.0, 100.0, -100.0, 100.0).Face();
}

// The half pipe along x over x0..x1 on the plane z = 0, made as the lab's
// mkvolume makes it: its arch (the cylinder about the x axis, its top at
// +z, trimmed to the half above the plane and 1 mm past both ends,
// converted to a B-spline face of kFaceTolerance), the plane z = 0 and the
// planes x = x0 and x = x1.
TopoDS_Shape half_pipe(double x0, double x1) {
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp::DX(), gp::DZ()), kPipeRadius);
  const occ::handle<Geom_RectangularTrimmedSurface> half =
      new Geom_RectangularTrimmedSurface(cylinder, -0.5 * kPi, 0.5 * kPi, x0 - 1.0, x1 + 1.0);
  TopoDS_Shape arch =
      BRepBuilderAPI_MakeFace(GeomConvert::SurfaceToBSplineSurface(half), Precision::Confusion()).Face();
  ShapeFix_ShapeTolerance().SetTolerance(arch, kFaceTolerance, TopAbs_FACE);
  NCollection_List<TopoDS_Shape> faces;
  faces.Append(arch);
  faces.Append(plane_face(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()));
  faces.Append(plane_face(gp_Pnt(x0, 0.0, 0.0), gp::DX()));
  faces.Append(plane_face(gp_Pnt(x1, 0.0, 0.0), gp::DX()));
  BOPAlgo_MakerVolume maker;
  maker.SetArguments(faces);
  maker.SetIntersect(true);
  maker.Perform();
  CHECK(!maker.HasErrors());
  const TopExp_Explorer solid(maker.Shape(), TopAbs_SOLID);
  CHECK(solid.More());
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

// The shape's face on a B-spline surface (the half pipe's arch).
TopoDS_Face arch_of(const TopoDS_Shape& shape) {
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(face.Current())).GetType() == GeomAbs_BSplineSurface) {
      return TopoDS::Face(face.Current());
    }
  }
  return TopoDS_Face();
}

// The edges of the shape that its faces use once (free) and more than
// twice (non-manifold), each use in a face's wires counted.
void edge_uses(const TopoDS_Shape& shape, int& free_edges, int& non_manifold_edges) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      const int index = edges.FindIndex(edge.Current());
      if (index > 0) {
        ++uses[static_cast<std::size_t>(index)];
      }
    }
  }
  free_edges = 0;
  non_manifold_edges = 0;
  for (std::size_t i = 1; i < uses.size(); ++i) {
    free_edges += uses[i] == 1 ? 1 : 0;
    non_manifold_edges += uses[i] > 2 ? 1 : 0;
  }
}

void test_half_pipes_overlapping_with_lines_to_their_top_are_one_solid() {
  const TopoDS_Shape first = half_pipe(0.0, 10.01);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(10.0, 0.0, 0.0), gp::DZ()), kTurn);
  const TopoDS_Shape second = BRepBuilderAPI_Transform(half_pipe(9.99, 20.0), turn, false).Shape();
  if (first.IsNull() || second.IsNull()) {
    return;
  }

  // The arches' only walking line ends inside both faces near the top:
  // without the patch it was kept (1 line), with it they are tangent faces.
  const TopoDS_Face first_arch = arch_of(first);
  const TopoDS_Face second_arch = arch_of(second);
  CHECK(!first_arch.IsNull() && !second_arch.IsNull());
  if (first_arch.IsNull() || second_arch.IsNull()) {
    return;
  }
  IntTools_FaceFace section;
  section.SetParameters(true, false, false, 1e-7);
  section.Perform(first_arch, second_arch);
  CHECK(section.IsDone());
  std::printf("arches: %d section lines, tangent faces %d\n", section.Lines().Length(),
              section.TangentFaces() ? 1 : 0);
  CHECK(section.TangentFaces());
  CHECK(section.Lines().Length() == 0);

  // Both less the strip: half a disc of radius 2 over 0.02 mm (0.1257 mm3).
  const double both = port::volume_of(first) + port::volume_of(second);
  const double strip = 0.5 * kPi * kPipeRadius * kPipeRadius * 0.02;
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape joined = reversed ? fused(second, first) : fused(first, second);
    if (joined.IsNull()) {
      continue;
    }
    int free_edges = 0, non_manifold_edges = 0;
    edge_uses(joined, free_edges, non_manifold_edges);
    const double volume = port::volume_of(joined);
    std::printf("half pipes fused%s: %d solids, %d free and %d non-manifold edges, volume %.4f of %.4f "
                "(both less the strip)\n",
                reversed ? " (reversed)" : "", port::count_of(joined, TopAbs_SOLID), free_edges,
                non_manifold_edges, volume, both - strip);
    CHECK(port::valid(joined));
    CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
    CHECK(free_edges == 0);
    CHECK(non_manifold_edges == 0);
    CHECK(std::abs(volume - (both - strip)) <= 0.01);
  }
}

void test_tops_crossing_across_a_narrow_overlap_keep_their_line() {
  const occ::handle<Geom_BSplineSurface> surface = top_surface();
  const TopoDS_Face first_top = top_face(surface, 5.0, 15.0, 0.0, 0.0);
  const TopoDS_Face second_top = top_face(surface, 14.98, 25.0, 14.99, kTurn);
  const TopoDS_Shape first = BRepPrimAPI_MakePrism(first_top, gp_Vec(0.0, 0.0, -20.0)).Shape();
  const TopoDS_Shape second = BRepPrimAPI_MakePrism(second_top, gp_Vec(0.0, 0.0, -20.0)).Shape();

  IntTools_FaceFace section;
  section.SetParameters(true, false, false, 1e-7);
  section.Perform(first_top, second_top);
  CHECK(section.IsDone());
  std::printf("tops: %d section lines, tangent faces %d\n", section.Lines().Length(),
              section.TangentFaces() ? 1 : 0);
  CHECK(!section.TangentFaces());
  CHECK(section.Lines().Length() > 0);

  const double both = port::volume_of(first) + port::volume_of(second);
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape joined = reversed ? fused(second, first) : fused(first, second);
    if (joined.IsNull()) {
      continue;
    }
    const double volume = port::volume_of(joined);
    std::printf("fuse%s: %d solids, volume %.4f of %.4f (both)\n", reversed ? " (reversed)" : "",
                port::count_of(joined, TopAbs_SOLID), volume, both);
    CHECK(port::valid(joined));
    CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
    // Both less the strip, about 0.02 mm wide, 10 mm long and 20 mm deep
    // (the turn moves the second's far end by 0.002 mm; a lost solid
    // leaves 2000 mm3 or less).
    CHECK(std::abs(volume - (both - 4.0)) <= 1.0);
  }
}

} // namespace

MITCAD_PORT_TEST("5793", test_half_pipes_overlapping_with_lines_to_their_top_are_one_solid);
MITCAD_PORT_TEST("5793", test_tops_crossing_across_a_narrow_overlap_keep_their_line);
