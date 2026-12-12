// SPDX-License-Identifier: MIT
// A plate 1 mm thick whose outline is a closed spline 1000 mm across, with
// a square notch on its +y edge and six holes 0.4 across and 0.4 deep in a
// circular pattern of radius 0.6 about its centre, shelled 0.24 mm inside
// with no face removed (a closed void) (mitcad#4394, follow-up of
// mitcad#4370: the stress item of a spline plate with close holes).
//
// The walls round neighbouring holes (radius 0.44) overlap, and the inward
// offset of the body comes apart; the cavity of the body as it is hollows
// nothing, so the cuts along cylinders are filled, the cavity built on the
// filled body, and the holes' cylinders grown by the wall taken out of it.
// Whether a hole fills exactly was judged by volumes from the geometry
// kernel's fixed-order integration, which on this body (faces bounded by
// the spline) is off by several mm3, and by a different amount after each
// boolean, against a tolerance of 1e-5 of the body (1.6 mm3): the five
// holes the pattern placed were taken for ones that do not fill exactly,
// the cavity of the body with them left hollowed nothing again, and the
// shell was refused. The adaptive integration (mitcad#4370) is far off on
// this body too, by a different amount where a boolean rebuilds a face the
// spline bounds: cutting a pattern's copy of the hole (its cylinder, turned,
// shares no edge with the hole as the first hole's does) rebuilds the top
// face, and the shell was refused as before ("several solids", the kernel's
// offset's failure standing). The check now measures the volumes where the
// shapes differ (mitcad#4394); this body adds the notch and the holes
// placed as a circular pattern places them (the first hole's tool turned).
//
// Wanted: one valid solid with one void (two shells), hollow 0.24 in from
// the top and the bottom, every hole open with the walls of neighbouring
// holes merged between them. The wall is measured in sections (the kernel's
// volume of this body is far off): at 0.3 up the rim between the outline
// and the kernel's offset of it 0.24 in, and the wall under the notch's
// floor (its sides and back 0.24 thick, sharp joins: 0.96 x 0.24); at 0.45
// up also the walls round the holes, six discs of radius 0.44 whose centres
// are 0.6 apart round a circle (six discs less six lenses).

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.24;
constexpr double kRing = 0.6;
constexpr double kHoleRadius = 0.2;
constexpr int kHoles = 6;

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The area of the solid's section at height z (the part of a plane face
// across it inside the solid), or -1 where it cannot be made.
double material_at(const TopoDS_Shape& solid, double z) {
  BRepBuilderAPI_MakeFace plane(gp_Pln(gp_Pnt(0.0, 0.0, z), gp_Dir(0.0, 0.0, 1.0)), -600.0, 600.0, -200.0, 200.0);
  if (!plane.IsDone()) {
    return -1.0;
  }
  BRepAlgoAPI_Common common(solid, plane.Face());
  if (!common.IsDone() || common.HasErrors()) {
    return -1.0;
  }
  return area_of(common.Shape());
}

// A point of the wall's: its classification at two tolerances, its distance
// to the wall and the kind of face that is to (for a check that fails).
void say_about(const TopoDS_Shape& wall, const gp_Pnt& point) {
  const char* states[] = {"in", "out", "on", "unknown"};
  BRepClass3d_SolidClassifier fine(wall, point, 1e-7);
  BRepClass3d_SolidClassifier coarse(wall, point, 1e-4);
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), wall);
  std::string to = "-";
  double gap = -1.0;
  if (distance.IsDone() && distance.NbSolution() > 0) {
    gap = distance.Value();
    const TopoDS_Shape& support = distance.SupportOnShape2(1);
    to = support.ShapeType() == TopAbs_FACE ? "face" : support.ShapeType() == TopAbs_EDGE ? "edge" : "vertex";
    if (support.ShapeType() == TopAbs_FACE) {
      const gp_Pnt at = distance.PointOnShape2(1);
      char where[128];
      std::snprintf(where, sizeof where, " (surface %d) at (%.4f, %.4f, %.4f)",
                    static_cast<int>(BRepAdaptor_Surface(TopoDS::Face(support)).GetType()), at.X(), at.Y(), at.Z());
      to += where;
    }
  }
  std::fprintf(stderr, "wall at (%.4f, %.4f, %.2f): %s (%s at 1e-4), %.6f from its %s\n", point.X(), point.Y(),
               point.Z(), states[static_cast<int>(fine.State())], states[static_cast<int>(coarse.State())], gap,
               to.c_str());
}

// The point `inset` inside the outline nearest to `beyond` (a point far
// outside it), on the geometry kernel's own offset of the outline, raised
// to `z`; false where the offset cannot be made.
bool inside_outline(const TopoDS_Face& outline, double inset, const gp_Pnt& beyond, double z, gp_Pnt& point) {
  BRepOffsetAPI_MakeOffset inner(outline, GeomAbs_Arc);
  inner.Perform(-inset);
  if (!inner.IsDone()) {
    return false;
  }
  BRepExtrema_DistShapeShape nearest(BRepBuilderAPI_MakeVertex(beyond).Vertex(), inner.Shape());
  if (!nearest.IsDone() || nearest.NbSolution() < 1) {
    return false;
  }
  const gp_Pnt at = nearest.PointOnShape2(1);
  point = gp_Pnt(at.X(), at.Y(), z);
  return true;
}

// The area of the part common to two discs of radius r whose centres are d
// apart (d < 2 r).
double lens(double r, double d) {
  return 2.0 * r * r * std::acos(d / (2.0 * r)) - 0.5 * d * std::sqrt(4.0 * r * r - d * d);
}

// The closed periodic cubic spline through the stress item's eight points;
// a null face where the geometry kernel cannot make it.
TopoDS_Face outline_face() {
  const double xy[8][2] = {{500.0, 0.0},  {379.0, 75.7},   {0.0, 90.0},  {-379.0, 75.7},
                           {-500.0, 0.0}, {-329.0, -65.7}, {0.0, -110.0}, {329.0, -65.7}};
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-9);
  interpolate.Perform();
  if (!interpolate.IsDone()) {
    std::fprintf(stderr, "the outline's spline could not be made\n");
    return TopoDS_Face();
  }
  BRepBuilderAPI_MakeEdge edge(interpolate.Curve());
  if (!edge.IsDone()) {
    return TopoDS_Face();
  }
  BRepBuilderAPI_MakeWire wire(edge.Edge());
  if (!wire.IsDone()) {
    return TopoDS_Face();
  }
  BRepBuilderAPI_MakeFace face(wire.Wire(), true);
  return face.IsDone() ? face.Face() : TopoDS_Face();
}

// The area inside the outline moved `inset` inside it, or -1.
double inner_area(const TopoDS_Face& outline, double inset) {
  BRepOffsetAPI_MakeOffset inner(outline, GeomAbs_Arc);
  inner.Perform(-inset);
  if (!inner.IsDone()) {
    return -1.0;
  }
  TopExp_Explorer wires(inner.Shape(), TopAbs_WIRE);
  if (!wires.More()) {
    return -1.0;
  }
  BRepBuilderAPI_MakeFace face(TopoDS::Wire(wires.Current()), true);
  return face.IsDone() ? area_of(face.Face()) : -1.0;
}

ShapePtr named(const TopoDS_Shape& solid, const std::string& feature) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {feature + ":f" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(solid, faces);
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// A cylinder standing on `base` along z.
ShapePtr cylinder(const std::string& feature, const gp_Pnt& base, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = base;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

gp_Pnt hole_centre(int k, double z) {
  const double a = 2.0 * kPi * k / kHoles;
  return gp_Pnt(kRing * std::cos(a), kRing * std::sin(a), z);
}

// The stress item's body: the outline extruded 1 up, the notch 0.48 square
// and 0.5 deep centred on the outline's point (0, 90), and the hole (0.4
// across, from 0.6 up through the top, its tool reaching 0.1 past it, 0.6
// out along x) with its five copies turned about the z axis as a circular
// pattern places them (the hole's tool copied by the turn).
ShapePtr spline_plate(const TopoDS_Face& outline) {
  if (outline.IsNull()) {
    return nullptr;
  }
  BRepPrimAPI_MakePrism extrusion(outline, gp_Vec(0.0, 0.0, 1.0));
  if (!extrusion.IsDone()) {
    std::fprintf(stderr, "the outline could not be extruded\n");
    return nullptr;
  }
  const TopoDS_Shape prism = extrusion.Shape();
  ShapePtr body = named(prism, "F2");
  body = one_piece(BooleanOp::Cut, body, box("F3", gp_Pnt(-0.24, 89.76, 0.5), 0.48, 0.48, 0.5));
  const ShapePtr hole = cylinder("F4", hole_centre(0, 0.6), kHoleRadius, 0.5);
  body = one_piece(BooleanOp::Cut, body, hole);
  for (int k = 1; k < kHoles && body && hole; ++k) {
    const double a = 2.0 * kPi * k / kHoles;
    Affine turn;
    turn.linear = {{{std::cos(a), -std::sin(a), 0.0}, {std::sin(a), std::cos(a), 0.0}, {0.0, 0.0, 1.0}}};
    const ShapePtr copy = transform_shape(*hole, turn, "F5:inst" + std::to_string(k));
    body = one_piece(BooleanOp::Cut, body, copy);
  }
  return body;
}

void test_spline_plate_with_close_holes() {
  const TopoDS_Face outline = outline_face();
  CHECK(!outline.IsNull());
  const ShapePtr body = spline_plate(outline);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F6", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall: one void.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow 0.24 in from the top and the bottom, away from the holes.
  CHECK(!in_solid(wall, gp_Pnt(100.0, 0.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(100.0, 0.0, 0.26)));
  CHECK(!in_solid(wall, gp_Pnt(100.0, 0.0, 0.74)));
  CHECK(in_solid(wall, gp_Pnt(100.0, 0.0, 0.12)));
  CHECK(in_solid(wall, gp_Pnt(100.0, 0.0, 0.88)));
  // The outline's side wall at the end of the plate (where the spline
  // starts, at (500, 0), joined only tangentially) and at its point
  // (0, -110): 0.12 in from the outline in the wall, 0.36 in in the void,
  // the points taken from the kernel's own offsets of the outline. (The
  // spline's shape at its end is the kernel's interpolation, only tangent
  // continuous there; the point 0.3 in from (500, 0) along x, which a
  // smooth spline through the points would put in the void, came out in
  // the wall.)
  for (const gp_Pnt& beyond : {gp_Pnt(600.0, 0.0, 0.0), gp_Pnt(0.0, -600.0, 0.0)}) {
    gp_Pnt in_wall;
    gp_Pnt in_void;
    const bool made = inside_outline(outline, 0.5 * kWall, beyond, 0.5, in_wall) &&
                      inside_outline(outline, 1.5 * kWall, beyond, 0.5, in_void);
    CHECK(made);
    if (!made) {
      continue;
    }
    CHECK(in_solid(wall, in_wall));
    CHECK(!in_solid(wall, in_void));
    if (!in_solid(wall, in_wall) || in_solid(wall, in_void)) {
      say_about(wall, in_wall);
      say_about(wall, in_void);
    }
  }
  // Every hole open, its floor's wall under it (0.6 down to 0.36) and the
  // void under that; the walls of neighbouring holes merged between them
  // (0.3 from each centre); the void inside the ring (0.6 from every
  // centre) and outside it.
  for (int k = 0; k < kHoles; ++k) {
    CHECK(!in_solid(wall, hole_centre(k, 0.8)));
    CHECK(in_solid(wall, hole_centre(k, 0.45)));
    CHECK(!in_solid(wall, hole_centre(k, 0.3)));
    const double a = 2.0 * kPi * (k + 0.5) / kHoles;
    const double between = kRing * std::cos(kPi / kHoles);
    CHECK(in_solid(wall, gp_Pnt(between * std::cos(a), between * std::sin(a), 0.5)));
  }
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 0.5)));
  CHECK(in_solid(wall, gp_Pnt(1.0, 0.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(1.1, 0.0, 0.5)));
  // The notch open, its floor's wall under it, the void before it.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 89.9, 0.8)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 89.9, 0.4)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 89.0, 0.5)));
  // The wall in sections, not by its volume (the kernel's volume of a body
  // with this spline side is far off): at 0.3 up the rim, 0.24 in from the
  // outline, and the wall under the notch's floor (0.96 x 0.24); at 0.45
  // up also the walls round the holes.
  const double outline_area = area_of(outline);
  const double inner = inner_area(outline, kWall);
  const double notch = (0.48 + 2.0 * kWall) * kWall;
  const double discs = kHoles * kPi * 0.44 * 0.44 - kHoles * lens(0.44, kRing);
  const double plate_at = material_at(body->occt(), 0.3);
  const double low = material_at(wall, 0.3);
  const double middle = material_at(wall, 0.45);
  const double rim = outline_area - inner;
  std::printf("spline plate with close holes: outline %.6f mm2, 0.24 in %.6f; the plate %.6f at 0.3, the wall "
              "%.6f at 0.3 (expected %.6f) and %.6f at 0.45 (expected %.6f)\n",
              outline_area, inner, plate_at, low, rim + notch, middle, rim + notch + discs);
  CHECK(inner > 0.0);
  CHECK(std::abs(plate_at - outline_area) < 0.01);
  CHECK(std::abs(low - rim - notch) < 0.05);
  CHECK(std::abs(middle - rim - notch - discs) < 0.05);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_spline_plate_holes) {
  // OCCT's handlers, which turn a crash inside the kernel's offset into its
  // failure, as the application installs them at its start.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_spline_plate_with_close_holes", test::test_spline_plate_with_close_holes);
  if (test::failures == 0) {
    std::puts("test_shell_spline_plate_holes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
