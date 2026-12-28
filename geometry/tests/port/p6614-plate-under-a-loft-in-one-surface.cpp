// SPDX-License-Identifier: MIT
// Port patch 6614 (mitcad#6614, follow-up of mitcad#6531): the sharp inward
// offset of a plate with rounded corners under a ruled loft up to a circle,
// the loft one surface joined from the outline's eight edges.
//
// The loft's only seam starts at a corner's end of the plate's outline. What
// goes wrong there, and where a rounded corner or a whole side of the plate
// vanishes, is told cause by cause in opencascade-patch-tests.md, section
// 6614.
//
// Without the patch the first three offsets are not done, and the fourth needs
// port patch 7431 too. The last body, a
// frustum with a wedge on it, is none of a loft's: an offset the patch must
// not give as a body.
//
// Expected for those: done, one valid closed shell of the number of faces
// left, its edges as far inside the body as the offset is deep, and the
// volume of the OCCT lab's run. The loft's parallel has no volume in closed
// form; the distance is what the dimensions give.
// All with sharp joins (BRepOffset_MakeOffset, Skin, tolerance 1e-6), as
// MitCad's Shell builds its cavity.
//
// Every offset has a body of its own: the offset writes into its input.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgo.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Offset.hxx>
#include <BRepOffset_Tool.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

struct Body {
  double length;    // half of the plate, along X
  double width;     // half of the plate, along Y
  double corner;    // the radius of its corners
  double thickness; // of the plate, from Z = 0
  double radius;    // of the circle the loft ends in
  double height;    // of the circle's centre
  double tilt;      // of the circle about Y, in degrees
  int start;        // the outline's point the loft's seam starts at, 0 to 7
};

// The outline's point `i` of its eight, at this height.
gp_Pnt point_of(const Body& b, int i, double z) {
  const double x = b.length - b.corner;
  const double y = b.width - b.corner;
  const gp_Pnt points[8] = {{x, -b.width, z},  {b.length, -y, z},  {b.length, y, z},  {x, b.width, z},
                            {-x, b.width, z}, {-b.length, y, z}, {-b.length, -y, z}, {-x, -b.width, z}};
  return points[i % 8];
}

// The plate's outline at this height, from its point `start` on: four quarter
// circles and four lines.
TopoDS_Wire outline_of(const Body& b, double z) {
  const double x = b.length - b.corner;
  const double y = b.width - b.corner;
  BRepBuilderAPI_MakeWire wire;
  for (int i = 0; i < 8; ++i) {
    const int at = (i + b.start) % 8;
    if (at % 2 == 1) {
      wire.Add(BRepBuilderAPI_MakeEdge(point_of(b, at, z), point_of(b, at + 1, z)).Edge());
    } else {
      // from -90, 0, 90 and 180 degrees
      const double from = 0.5 * kPi * (at / 2 - 1);
      const gp_Pnt centre(at == 0 || at == 2 ? x : -x, at == 2 || at == 4 ? y : -y, z);
      const gp_Circ circle(gp_Ax2(centre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), b.corner);
      wire.Add(BRepBuilderAPI_MakeEdge(circle, from, from + 0.5 * kPi).Edge());
    }
  }
  return wire.IsDone() ? wire.Wire() : TopoDS_Wire();
}

// The plate and the loft on it, one solid of 11 faces.
TopoDS_Shape body_of(const Body& b) {
  const TopoDS_Wire bottom = outline_of(b, 0.0);
  const TopoDS_Wire top = outline_of(b, b.thickness);
  CHECK(!bottom.IsNull() && !top.IsNull());
  if (bottom.IsNull() || top.IsNull()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape plate =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(bottom, true).Face(), gp_Vec(0, 0, b.thickness)).Shape();
  // the circle starts over the outline's first point
  const gp_Pnt first = point_of(b, b.start, 0.0);
  const double a = b.tilt * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, b.height), gp_Dir(-std::sin(a), 0, std::cos(a)),
                    gp_Dir(first.X() * std::cos(a), first.Y(), first.X() * std::sin(a)));
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(BRepAlgo::ConcatenateWire(top, GeomAbs_C1));
  loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(axes, b.radius)).Edge()).Wire());
  loft.Build();
  CHECK(loft.IsDone());
  if (!loft.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse fuse(plate, loft.Shape());
  const bool fused = fuse.IsDone() && !fuse.HasErrors();
  CHECK(fused);
  const TopExp_Explorer solids(fused ? fuse.Shape() : TopoDS_Shape(), TopAbs_SOLID);
  return fused && solids.More() ? solids.Current() : TopoDS_Shape();
}

TopoDS_Shape shell_of(const TopoDS_Shape& body) {
  const TopExp_Explorer shells(body, TopAbs_SHELL);
  return shells.More() ? shells.Current() : TopoDS_Shape();
}

// The body's offset by this distance, inside where negative; null where it is
// not done or raises.
TopoDS_Shape offset_by(double distance, const TopoDS_Shape& body) {
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, distance, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (maker.IsDone()) {
      return maker.Shape();
    }
    std::printf("  not done (error %d)\n", static_cast<int>(maker.Error()));
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised: %s\n", failure.what());
  }
  return TopoDS_Shape();
}

// The offset 2 inside is one valid closed shell of this many faces and this
// volume, and every sampled point of its edges lies 2 from the body's faces.
void check_two_inside(const char* what, const Body& dimensions, int faces, double expected) {
  std::printf("%s\n", what);
  const TopoDS_Shape body = body_of(dimensions);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 11);
  const TopoDS_Shape side = shell_of(body);
  const TopoDS_Shape result = offset_by(-2.0, body);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(result, TopAbs_SHELL); it.More(); it.Next()) {
    CHECK(it.Current().Closed());
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  CHECK(port::valid(solid));
  std::printf("  %d faces, expected %d\n", port::count_of(solid, TopAbs_FACE), faces);
  CHECK(port::count_of(solid, TopAbs_FACE) == faces);
  GProp_GProps props;
  BRepGProp::VolumeProperties(solid, props, true);
  const double volume = std::abs(props.Mass());
  std::printf("  the volume %.3f, expected %.3f\n", volume, expected);
  CHECK(std::abs(volume - expected) < 2.0e-3 * expected);
  double nearest = 1.0e9;
  double farthest = 0.0;
  for (TopExp_Explorer e(solid, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (const double part : {0.0, 0.13, 0.5, 0.71}) {
      const double at = curve.FirstParameter() + part * (curve.LastParameter() - curve.FirstParameter());
      const BRepExtrema_DistShapeShape apart(BRepBuilderAPI_MakeVertex(curve.Value(at)).Vertex(), side);
      nearest = std::min(nearest, apart.Value());
      farthest = std::max(farthest, apart.Value());
    }
  }
  std::printf("  its edges %.5f to %.5f from the body's faces\n", nearest, farthest);
  CHECK(nearest > 1.99);
  CHECK(farthest < 2.01);
}

// The plate is as thin as the offset is deep. Of its sides only the two long
// ones stay, in part, and of two of its corners a last piece 0.02 high.
void test_plate_as_thin_as_the_offset() {
  check_two_inside("a plate 64 x 26 x 2, the circle tilted by 25 degrees", {32, 13, 4, 2, 19, 42, 25, 1}, 7, 41699.0);
}

// The loft's seam starts at the corner's other end. All four corners go here,
// and the sides between them: the loft, the bottom and the two long sides are
// left, and each long side's crease lies between two joints.
void test_plate_whose_corners_all_vanish() {
  check_two_inside("the same plate, the loft's seam at a corner's other end", {32, 13, 4, 2, 19, 42, 25, 0}, 5, 42336.0);
}

// Every face stays; the loft's seam crosses a corner's crease in the offset.
void test_thicker_plate() {
  check_two_inside("a plate 60 x 30 x 4, the circle tilted by 15 degrees", {30, 15, 5, 4, 12, 30, 15, 1}, 11, 23254.0);
}

// The loft bends with a radius of 1.68 at the narrowest, so that its offset 2
// inside folds over itself at two places of the crease with the long sides. The
// folds are cut away, and the loft's offset is parted at the tip of each (port
// patch 7431): 11 faces and two more. Without that patch it is not done, and
// without either it came back as done with 10 faces, the top missing.
void test_loft_bent_tighter_than_the_offset() {
  check_two_inside("a plate 56 x 24 x 3 with corners of 3", {28, 12, 3, 3, 10, 25, 20, 3}, 13, 12397.0);
}

// 1 outside, three faces get no loop (mitcad#6733). Two of the others closed
// up without them, a valid shell smaller than the body: that is not done. Once
// it is built, it has every face.
void test_outside_is_whole_or_not_done() {
  std::printf("the plate 64 x 26 x 2, 1 outside\n");
  const TopoDS_Shape body = body_of({32, 13, 4, 2, 19, 42, 25, 1});
  CHECK(!body.IsNull());
  if (!body.IsNull()) {
    const TopoDS_Shape result = offset_by(1.0, body);
    CHECK(result.IsNull() || port::count_of(result, TopAbs_FACE) == 11);
  }
}

// The offset, 2 deep, of a face closed on itself with a crease at its seam: 20
// high, on a surface that runs on to 60. The crease is `within` all along the
// face and grows to `past` at the surface's end. Enlarged to its surface, how
// many edges it has, and the tolerance of its seam: three edges where the two
// sides of the seam stay one, four where they are two.
int edges_enlarged(double within, double past, double* tolerance) {
  // Along the outline one span from (20, 0) round to it, up the surface one of
  // which the height is linear; the outline starts and ends at the angle that
  // leaves the crease between the two.
  NCollection_Array2<gp_Pnt> poles(1, 7, 1, 4);
  for (int j = 1; j <= 4; ++j) {
    const double z = 20.0 * (j - 1);
    const double out = 22.0 * std::tan(0.5 * (j == 4 ? past : within));
    const double outline[7][2] = {{20, 0}, {20 + out, 22}, {5, 45}, {-45, 0}, {5, -45}, {20 + out, -22}, {20, 0}};
    for (int i = 1; i <= 7; ++i) {
      poles.SetValue(i, j, gp_Pnt(outline[i - 1][0], outline[i - 1][1], z));
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> along(1, 2);
  along.Init(7);
  NCollection_Array1<int> up(1, 2);
  up.Init(4);
  const occ::handle<Geom_Surface> surface(new Geom_BSplineSurface(poles, knots, knots, along, up, 6, 3));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, 0.0, 1.0, 0.0, 1.0 / 3.0, 1.0e-6).Face();
  CHECK(port::count_of(face, TopAbs_EDGE) == 3);
  const BRepOffset_Offset offset(face, -2.0);
  TopoDS_Face enlarged;
  BRepOffset_Tool::EnLargeFace(offset.Face(), enlarged, false);
  *tolerance = 0.0;
  for (TopExp_Explorer e(enlarged, TopAbs_EDGE); e.More(); e.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(e.Current()), enlarged)) {
      *tolerance = BRep_Tool::Tolerance(TopoDS::Edge(e.Current()));
    }
  }
  const int edges = port::count_of(enlarged, TopAbs_EDGE);
  std::printf("  a crease of %.3f, %.3f past the face: %d edges, the seam's tolerance %.4f\n", within, past, edges,
              *tolerance);
  return edges;
}

// Up to a crease of 0.02 on the face and of 0.1 past it the offset's seam is one
// edge, open by the offset times the crease. Its tolerance is that gap on the
// face and as far past it as the neighbours' offsets reach, twice the offset,
// not the gap at the end of the surface (0.18).
void test_seam_with_a_crease() {
  std::printf("the offset of a face with a crease at its seam\n");
  double tolerance = 0.0;
  CHECK(edges_enlarged(0.019, 0.019, &tolerance) == 3);
  CHECK(tolerance > 0.037 && tolerance < 0.041);
  CHECK(edges_enlarged(0.021, 0.021, &tolerance) == 4);
  CHECK(edges_enlarged(0.010, 0.090, &tolerance) == 3);
  CHECK(tolerance > 0.020 && tolerance < 0.035);
  CHECK(edges_enlarged(0.010, 0.110, &tolerance) == 4);
}

// A frustum 50 across, 19.28 at its top (Z = 51.2), with a corner of a square
// pad standing out of its flank below the top as a wedge, at the cone's seam
// (the body MitCad's shell_after_offset_face_past_edge gives the kernel). 1.2
// inside, the wedge's sides lie past the cone's offset, and the top's boundary
// turns back on itself. The top, without a loop, was dropped, and the cone's
// offset, open there, and the bottom's came back as a valid body of two faces.
void test_frustum_with_a_wedge_is_no_open_cone() {
  std::printf("a frustum with a wedge at its seam, 1.2 inside\n");
  const double size = 2.4;
  const double part = std::sqrt(0.5);
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(25.0, 9.64, 51.2).Shape();
  const gp_Ax2 turned(gp_Pnt(8.302923725152286, -part * size, 50.0), gp_Dir(0, 0, 1), gp_Dir(part, part, 0));
  const TopoDS_Shape pad = BRepPrimAPI_MakeBox(turned, size, size, 1.2).Shape();
  BRepAlgoAPI_Fuse fuse(cone, pad);
  const bool fused = fuse.IsDone() && !fuse.HasErrors();
  CHECK(fused);
  if (!fused) {
    return;
  }
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  const TopExp_Explorer solids(unify.Shape(), TopAbs_SOLID);
  CHECK(solids.More());
  if (!solids.More()) {
    return;
  }
  const TopoDS_Shape body = solids.Current();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 5);
  const TopoDS_Shape result = offset_by(-1.2, body);
  if (result.IsNull() || !port::valid(result)) {
    return;
  }
  // The only offset there is: the frustum's own, without the wedge.
  GProp_GProps props;
  BRepGProp::VolumeProperties(result, props);
  const double volume = std::abs(props.Mass());
  std::printf("  %d faces, the volume %.3f, expected 42315.711\n", port::count_of(result, TopAbs_FACE), volume);
  CHECK(std::abs(volume - 42315.711) < 0.05);
}

} // namespace

MITCAD_PORT_TEST("6614", test_plate_as_thin_as_the_offset);
MITCAD_PORT_TEST("6614", test_plate_whose_corners_all_vanish);
MITCAD_PORT_TEST("6614", test_thicker_plate);
MITCAD_PORT_TEST("6614", test_loft_bent_tighter_than_the_offset);
MITCAD_PORT_TEST("6614", test_outside_is_whole_or_not_done);
MITCAD_PORT_TEST("6614", test_seam_with_a_crease);
MITCAD_PORT_TEST("6614", test_frustum_with_a_wedge_is_no_open_cone);
