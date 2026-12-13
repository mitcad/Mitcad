// SPDX-License-Identifier: MIT
// Port patch 4424 (mitcad#4424, follow-up of mitcad#4393 and mitcad#4257):
// the offset inside of a solid with no face removed (the cavity of a closed
// shell) of a prism whose side is a surface of linear extrusion of a flat
// closed outline, with a square notch centred on the outer edge of its top.
// The plane of the top's offset meets the side's offset all round, the
// section closed where the outline closes, and the notch's walls' offsets
// cut it. TrimEdge keeps the arcs of that section over the edges it is the
// image of, by the foot of the perpendicular from each arc's middle on the
// edge's curve (IsOverOrigins). A point inside a flat closed outline has a
// further foot on the far side of it, a nearest point of its own, and the
// arc running over the notch had one inside the range of the edge beyond
// the notch: every arc was kept, the section was not trimmed, the side's
// offset got no loop, and the offset was not done.
//
// The bodies (the offset: BRepOffset_MakeOffset, Skin, tolerance 1e-6,
// sharp joins, no complete intersection, as MitCad's Shell builds its
// cavity):
// - the plate of the stress items: a closed periodic spline through
//   (500, 0), (379, 75.7), (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7),
//   (0, -110), (329, -65.7) extruded 1 up, a 0.48 square notch 0.5 deep
//   centred on the top's outer edge at +Y (x -0.24..0.24, y 89.76..90.24),
//   offset 0.24 inside: done, one closed shell, valid as a solid, 7 faces
//   (the bottom, the top, the side and the notch's four); the side's
//   offset 0.48 smaller than the plain plate's (the notch's grown width
//   0.96 by its height 0.5 between the floor's offset and the top's), the
//   back wall's offset 0.96 x 0.5, the floor's 0.96 x 0.24; the middle of
//   the plate, under the top beside the notch's back wall, beside the notch
//   and both ends in the cavity, the notch grown by the wall outside it;
// - the same with a hole 0.4 across and 0.4 deep at the top's centre: done,
//   valid, 9 faces, the same points;
// - an ellipse 2400 x 432 (semi-axes 1200 and 216) extruded 1000 up, a 150
//   notch 500 deep centred on the top's edge at +Y, offset 10 inside: done,
//   valid, 7 faces; the ellipse 2400 x 1440 of mitcad#4257 (done before the
//   patch too) kept as a guard.
// Before the patch none of the three notched flat bodies was done.
//
// Second round: the plate as MitCad's sketch makes its outline, the closed
// spline through the same eight points clamped at (500, 0) and symmetric
// about x = 0, so that the notch floor's edge on the side is a straight
// segment parallel to x. The floor's offset plane cuts the side's offset all
// round the plate; the middle of that section's arc on the plate's far side,
// (0, -109.76), has its nearest foot on the straight floor edge inside its
// range, 199.76 away, and that arc was kept as well as the one over the floor
// (0.34 from it): the floor's image ran round the far side and the offset was
// not done, for the notched plate alone and with each cut of the stress
// items (a hole at the top's centre, a ring groove round it, a cross bore
// along y under the top). TrimOverOrigins now drops an arc whose middle lies
// more than twenty times as far from the edges as both its ends do. Each of
// them: done, valid, the faces of the body, the cavity where it should be.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The stress items' plate outline in the plane z = 0.
TopoDS_Edge plate_outline() {
  const double xy[8][2] = {{500.0, 0.0},   {379.0, 75.7},   {0.0, 90.0},  {-379.0, 75.7},
                           {-500.0, 0.0},  {-329.0, -65.7}, {0.0, -110.0}, {329.0, -65.7}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-5);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  return BRepBuilderAPI_MakeEdge(interpolate.Curve());
}

TopoDS_Edge ellipse(double minor) {
  return BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1200.0, minor));
}

TopoDS_Shape prism(const TopoDS_Edge& outline, double height) {
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
  return BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, height)).Shape();
}

// `body` less `tool`; null where the cut fails.
TopoDS_Shape cut(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut op(body, tool);
  CHECK(op.IsDone() && !op.HasErrors());
  if (!op.IsDone() || op.HasErrors()) {
    return TopoDS_Shape();
  }
  return op.Shape();
}

// The plate, 1 tall, its 0.48 notch 0.5 deep centred on the top's edge at +Y.
TopoDS_Shape notched_plate() {
  return cut(prism(plate_outline(), 1.0), BRepPrimAPI_MakeBox(gp_Pnt(-0.24, 89.76, 0.5), 0.48, 0.48, 0.5).Shape());
}

// The ellipse 1200 x `minor`, 1000 tall, a 150 notch 500 deep centred on
// the top's edge at +Y.
TopoDS_Shape notched_ellipse(double minor) {
  return cut(prism(ellipse(minor), 1000.0),
             BRepPrimAPI_MakeBox(gp_Pnt(-75.0, minor - 75.0, 500.0), 150.0, 150.0, 500.0).Shape());
}

// The offset `wall` inside with no face removed, as a solid; null where it
// is not done.
TopoDS_Shape cavity(const TopoDS_Shape& body, double wall) {
  if (body.IsNull()) {
    return TopoDS_Shape();
  }
  TopoDS_Shape shape;
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(body, -wall, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape();
    if (!maker.IsDone()) {
      std::printf("the offset is not done (error %d)\n", static_cast<int>(maker.Error()));
      return TopoDS_Shape();
    }
    shape = maker.Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("the offset raised: %s\n", failure.what());
    return TopoDS_Shape();
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  int shells = 0;
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    builder.Add(solid, it.Current());
    ++shells;
  }
  CHECK(shells == 1);
  return shells == 1 ? TopoDS_Shape(solid) : TopoDS_Shape();
}

TopAbs_State state_at(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

double face_area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props, 1e-7);
  return props.Mass();
}

// The area of the shape's one face that is not planar (the side's offset).
double side_area(const TopoDS_Shape& shape) {
  double area = -1.0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() != GeomAbs_Plane) {
      CHECK(area < 0.0);
      area = face_area(it.Current());
    }
  }
  return area;
}

// The area of the shape's planar face whose points all lie at `value` in
// coordinate `axis` (0 x, 1 y, 2 z) within 1e-6; -1 where there is none.
double plane_area_at(const TopoDS_Shape& shape, int axis, double value) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pnt at = surface.Plane().Location();
    const gp_Dir normal = surface.Plane().Axis().Direction();
    const double along = axis == 0 ? normal.X() : axis == 1 ? normal.Y() : normal.Z();
    const double coordinate = axis == 0 ? at.X() : axis == 1 ? at.Y() : at.Z();
    if (std::abs(std::abs(along) - 1.0) < 1e-9 && std::abs(coordinate - value) < 1e-6) {
      return face_area(it.Current());
    }
  }
  return -1.0;
}

// The plate's cavity: the middle, under the top beside the notch's back
// wall, beside the notch and both ends inside it; under the notch (the
// notch grown by the wall) outside.
void check_plate_points(const TopoDS_Shape& solid) {
  CHECK(state_at(solid, 0, 0.5, 0.5) == TopAbs_IN);
  CHECK(state_at(solid, 0, 89.4, 0.7) == TopAbs_IN);
  CHECK(state_at(solid, 0, 89.7, 0.7) == TopAbs_OUT);
  CHECK(state_at(solid, 0.6, 89.6, 0.5) == TopAbs_IN);
  CHECK(state_at(solid, -400, 0, 0.5) == TopAbs_IN);
  CHECK(state_at(solid, 400, -20, 0.5) == TopAbs_IN);
}

void test_notched_plate() {
  const TopoDS_Shape plain = cavity(prism(plate_outline(), 1.0), 0.24);
  const TopoDS_Shape result = cavity(notched_plate(), 0.24);
  CHECK(!plain.IsNull());
  CHECK(!result.IsNull());
  if (result.IsNull() || plain.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  const double side = side_area(result);
  const double plain_side = side_area(plain);
  const double back = plane_area_at(result, 1, 89.52);
  const double floor = plane_area_at(result, 2, 0.26);
  std::printf("the notched plate's cavity: the side %.4f (the plain plate's %.4f), the notch's back wall %.5f, "
              "its floor %.5f\n",
              side, plain_side, back, floor);
  CHECK(std::abs(plain_side - side - 0.48) < 5e-3);
  CHECK(std::abs(back - 0.48) < 1e-4);
  CHECK(std::abs(floor - 0.96 * 0.24) < 2e-3);
  check_plate_points(result);
}

void test_notched_plate_with_a_hole() {
  const TopoDS_Shape body = cut(notched_plate(), BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0.6), gp_Dir(0, 0, 1)),
                                                                          0.2, 0.4)
                                                     .Shape());
  const TopoDS_Shape result = cavity(body, 0.24);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 9);
  check_plate_points(result);
}

void check_ellipse(double minor) {
  const TopoDS_Shape result = cavity(notched_ellipse(minor), 10.0);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  CHECK(state_at(result, 0, 0, 500) == TopAbs_IN);
  CHECK(state_at(result, 0, minor - 100.0, 900) == TopAbs_IN);
  CHECK(state_at(result, 0, minor - 20.0, 900) == TopAbs_OUT);
  CHECK(state_at(result, -100, minor - 20.0, 600) == TopAbs_IN);
}

void test_notched_flat_ellipse() {
  check_ellipse(216.0);
}

// The same outline as MitCad's sketch makes it (second round): the closed
// spline through the eight points, clamped at (500, 0) and symmetric about
// x = 0 (its tangent at the notch's centre (0, 90) along x).
TopoDS_Edge sketch_outline() {
  const double knots[9] = {0.0,
                           0.06880783975396905,
                           0.2516492871986325,
                           0.43449073464329596,
                           0.503298574397265,
                           0.59161088756643943,
                           0.75164928719863255,
                           0.91168768683082557,
                           1.0};
  const double xy[11][2] = {{500.0, 0.0},
                            {497.57717286550189, 24.408742026855318},
                            {271.28641300038203, 141.15679919328019},
                            {0.0, 52.830877387892812},
                            {-271.28641300038191, 141.15679919328022},
                            {-576.99031436478583, -16.562130973217403},
                            {-236.44921176585279, -84.621695498091256},
                            {0.0, -126.35390207682782},
                            {236.44921176585305, -84.621695498091242},
                            {503.1096088675597, -31.327716109804115},
                            {500.0, 0.0}};
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int> m(1, 9);
  for (int i = 1; i <= 9; ++i) {
    k(i) = knots[i - 1];
    m(i) = (i == 1 || i == 9) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 1; i <= 11; ++i) {
    poles(i) = gp_Pnt(xy[i - 1][0], xy[i - 1][1], 0.0);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, k, m, 3);
  return BRepBuilderAPI_MakeEdge(curve);
}

TopoDS_Shape notched_sketch_plate() {
  return cut(prism(sketch_outline(), 1.0), BRepPrimAPI_MakeBox(gp_Pnt(-0.24, 89.76, 0.5), 0.48, 0.48, 0.5).Shape());
}

// The cavity of the sketch plate's body: done, valid, `faces` faces, the
// plate's points, and the point (x, y, z) outside (inside a cut's offset).
void check_sketch_plate(const TopoDS_Shape& body, int faces, const char* what, double x, double y, double z) {
  const TopoDS_Shape result = cavity(body, 0.24);
  std::printf("%s: %s\n", what, result.IsNull() ? "not done" : "done");
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(state_at(result, 0, 3, 0.5) == TopAbs_IN);
  CHECK(state_at(result, 0, 89.4, 0.7) == TopAbs_IN);
  CHECK(state_at(result, 0, 89.7, 0.7) == TopAbs_OUT);
  CHECK(state_at(result, 0.6, 89.6, 0.5) == TopAbs_IN);
  CHECK(state_at(result, -400, 0, 0.5) == TopAbs_IN);
  CHECK(state_at(result, 400, -20, 0.5) == TopAbs_IN);
  CHECK(state_at(result, x, y, z) == TopAbs_OUT);
}

void test_symmetric_notched_plate() {
  const TopoDS_Shape body = notched_sketch_plate();
  const TopoDS_Shape result = cavity(body, 0.24);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  CHECK(std::abs(plane_area_at(result, 2, 0.26) - 0.96 * 0.24) < 2e-3);
  CHECK(std::abs(plane_area_at(result, 1, 89.52) - 0.48) < 1e-4);
  CHECK(state_at(result, 0, 0, 0.5) == TopAbs_IN);
  // Under the notch: between the bottom's wall (0.24) and the floor's (0.26).
  CHECK(state_at(result, 0, 89.6, 0.25) == TopAbs_IN);
  CHECK(state_at(result, 0, 89.6, 0.3) == TopAbs_OUT);
  check_sketch_plate(body, 7, "the symmetric notched plate", 0, 89.9, 0.5);
}

void test_symmetric_notched_plate_with_a_hole() {
  const TopoDS_Shape body = cut(notched_sketch_plate(),
                                BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0.6), gp_Dir(0, 0, 1)), 0.2, 0.4).Shape());
  check_sketch_plate(body, 9, "with a hole", 0, 0, 0.5);
}

void test_symmetric_notched_plate_with_a_ring_groove() {
  const gp_Ax2 at(gp_Pnt(0, 0, 0.84), gp_Dir(0, 0, 1));
  const TopoDS_Shape ring =
      cut(BRepPrimAPI_MakeCylinder(at, 0.68, 0.16).Shape(), BRepPrimAPI_MakeCylinder(at, 0.52, 0.16).Shape());
  const TopoDS_Shape body = ring.IsNull() ? TopoDS_Shape() : cut(notched_sketch_plate(), ring);
  check_sketch_plate(body, 11, "with a ring groove", 0, 0.6, 0.7);
}

void test_symmetric_notched_plate_with_a_cross_bore() {
  // The bore in MitCad's frame: along y, its seam along +z (above the top).
  const TopoDS_Shape bore =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -1.6, 0.8), gp_Dir(0, 1, 0), gp_Dir(0, 0, 1)), 0.4, 3.2).Shape();
  const TopoDS_Shape body = cut(notched_sketch_plate(), bore);
  check_sketch_plate(body, 10, "with a cross bore", 0, 0, 0.5);
  if (!body.IsNull()) {
    const TopoDS_Shape result = cavity(body, 0.24);
    if (!result.IsNull()) {
      // The bore's offset (radius 0.64, out to y 1.84) and the wall under it.
      CHECK(state_at(result, 0, 1.7, 0.5) == TopAbs_OUT);
      CHECK(state_at(result, 0, 0, 0.2) == TopAbs_OUT);
      CHECK(state_at(result, 0, 2.0, 0.5) == TopAbs_IN);
    }
  }
}

void test_notched_ellipse_of_4257() {
  check_ellipse(720.158);
}

} // namespace

MITCAD_PORT_TEST("4424", test_notched_plate);
MITCAD_PORT_TEST("4424", test_notched_plate_with_a_hole);
MITCAD_PORT_TEST("4424", test_notched_flat_ellipse);
MITCAD_PORT_TEST("4424", test_notched_ellipse_of_4257);
MITCAD_PORT_TEST("4424", test_symmetric_notched_plate);
MITCAD_PORT_TEST("4424", test_symmetric_notched_plate_with_a_hole);
MITCAD_PORT_TEST("4424", test_symmetric_notched_plate_with_a_ring_groove);
MITCAD_PORT_TEST("4424", test_symmetric_notched_plate_with_a_cross_bore);
