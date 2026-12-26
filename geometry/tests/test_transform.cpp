// SPDX-License-Identifier: MIT
// Moved, mirrored and scaled copies and the geometry of their faces,
// unions, the tools of faces and primitives.

#include <cmath>
#include <cstdio>
#include <exception>
#include <map>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/build.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/contact.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/smooth_seams.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// Sketch1's 60 x 40 rectangle (c1..c4) extruded 20 mm by F2.
ShapePtr block() { return extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20); }

Affine translation(double x, double y, double z) {
  Affine map;
  map.translation = {x, y, z};
  return map;
}

Affine rotation_z(double angle) {
  Affine map;
  map.linear = {{{std::cos(angle), -std::sin(angle), 0.0},
                 {std::sin(angle), std::cos(angle), 0.0},
                 {0.0, 0.0, 1.0}}};
  return map;
}

bool box_is(const Shape& shape, double x0, double y0, double z0, double x1, double y1, double z1) {
  const BoundingBox box = bounding_box(shape);
  const bool ok = !box.empty && near(box.min.X(), x0, 1e-7) && near(box.min.Y(), y0, 1e-7) &&
                  near(box.min.Z(), z0, 1e-7) && near(box.max.X(), x1, 1e-7) &&
                  near(box.max.Y(), y1, 1e-7) && near(box.max.Z(), z1, 1e-7);
  if (!ok) {
    std::fprintf(stderr, "box %g %g %g .. %g %g %g\n", box.min.X(), box.min.Y(), box.min.Z(),
                 box.max.X(), box.max.Y(), box.max.Z());
  }
  return ok;
}

BooleanResult run(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  return boolean(op, {target.get()}, *tool);
}

void test_moves_keep_or_rename_faces() {
  const ShapePtr original = block();
  const ShapePtr moved = transform_shape(*original, translation(10, 5, 0));
  CHECK(near(volume(*moved), 48000.0));
  CHECK(box_is(*moved, 10, 5, 0, 70, 45, 20));
  CHECK(faces_named(*moved, end_cap("F2", 1)) == 1);
  CHECK(moved->find_edges(edge(side("F2", 1, 0), side("F2", 1, 1))).size() == 1);
  // The original is untouched.
  CHECK(box_is(*original, 0, 0, 0, 60, 40, 20));

  const ShapePtr turned = transform_shape(*original, rotation_z(kPi / 4), "F9:inst1");
  CHECK(near(volume(*turned), 48000.0));
  const double s = std::sqrt(0.5);
  CHECK(box_is(*turned, -40 * s, 0, 0, 60 * s, 100 * s, 20));
  CHECK(faces_named(*turned, "F9:inst1(" + end_cap("F2", 1) + ")") == 1);
  CHECK(faces_named(*turned, end_cap("F2", 1)) == 0);
  CHECK(edge_names_unique(*turned));
}

// A rigid copy has its source's volume, area and centre, whichever is
// measured first (mitcad#6594): what it answers is what measuring its own
// faces gives, by a location, by a copy and along a chain of moves; a
// mirrored or scaled copy is measured for itself.
void test_rigid_copies_share_measures() {
  const auto same = [](const Shape& shape) {
    CHECK(shape.measured().has_value());
    const MassProperties told = mass_properties(shape);
    // (Another Shape of the same B-rep, which remembers nothing.)
    const MassProperties own = mass_properties(Shape(shape.occt()));
    CHECK(near(told.volume, own.volume));
    CHECK(near(told.area, own.area));
    CHECK(told.center.Distance(own.center) <= 1e-6);
  };
  Affine turn = rotation_z(0.7);
  turn.translation = {120.0, -30.0, 5.0};
  // The source (a Shape nothing has measured) measured after its copies
  // were made.
  const auto original =
      std::make_shared<Shape>(extrude("F2", {rectangle(1, 5, 0, 60, 40), circle(5, 90, 20, 8)}, 0, 20)->occt());
  const ShapePtr located = move_shape(*original, turn, "F9:inst1");
  const ShapePtr copied = transform_shape(*original, turn);
  const ShapePtr chained = move_shape(*located, translation(0.0, 0.0, 12.5));
  const ShapePtr renamed = transform_shape(*chained, Affine(), "F10:inst1");
  Affine mirror;
  mirror.linear = {{{-1.0, 0.0, 0.0}, {0.0, 1.0, 0.0}, {0.0, 0.0, 1.0}}};
  const ShapePtr mirrored = transform_shape(*original, mirror);
  Affine twice;
  twice.linear = {{{2.0, 0.0, 0.0}, {0.0, 2.0, 0.0}, {0.0, 0.0, 2.0}}};
  const ShapePtr scaled = transform_shape(*original, twice);
  CHECK(!original->measured() && !located->measured() && !chained->measured());
  const double volume_of_one = mass_properties(*original).volume;
  for (const ShapePtr& shape : {original, located, copied, chained, renamed}) {
    same(*shape);
  }
  CHECK(!mirrored->measured() && !scaled->measured());
  CHECK(near(mass_properties(*scaled).volume, 8.0 * volume_of_one));
  // A copy measured first tells its source and the other copies.
  const ShapePtr source = extrude("F3", {rectangle(1, 0, 0, 10, 30)}, 0, 4);
  const ShapePtr first = move_shape(*source, turn);
  const ShapePtr second = move_shape(*source, rotation_z(-1.1));
  mass_properties(*first);
  for (const ShapePtr& shape : {first, source, second}) {
    same(*shape);
  }
}

// A copied feature's result (mitcad#6081): every carried name replaced, the
// B-rep and what was measured of it shared, the original left as it is.
void test_carried_names_of_a_copy() {
  const ShapePtr original = block();
  const double measured = volume(*original);
  const NameList names = carried_names(*original);
  CHECK(names.size() == 6);
  std::map<std::string, std::string> renames;
  for (const std::string& name : names) {
    CHECK(name.rfind("F2:", 0) == 0);
    renames[name] = "F12:" + name.substr(3);
  }
  const ShapePtr copy = with_carried_names(*original, renames);
  CHECK(copy->occt().IsEqual(original->occt()));
  CHECK(copy->measured().has_value());
  CHECK(near(volume(*copy), measured));
  CHECK(faces_named(*copy, end_cap("F12", 1)) == 1);
  CHECK(faces_named(*copy, end_cap("F2", 1)) == 0);
  CHECK(copy->find_edges(edge(side("F12", 1, 0), side("F12", 1, 1))).size() == 1);
  CHECK(edge_names_unique(*copy));
  CHECK(carried_names(*original) == names);
  // A name without a new one is refused.
  renames.erase(names.front());
  bool refused = false;
  try {
    with_carried_names(*original, renames);
  } catch (const std::exception&) {
    refused = true;
  }
  CHECK(refused);
}

void test_mirrors_and_scales() {
  Affine mirror;
  mirror.linear = {{{-1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr mirrored = transform_shape(*block(), mirror, "F9:inst1");
  CHECK(near(volume(*mirrored), 48000.0));
  CHECK(box_is(*mirrored, -60, 0, 0, 0, 40, 20));
  CHECK(mirrored->face_count() == 6);
  // The mirrored top still faces up, the mirrored side at x = -60 faces -X
  // (the planes' positions are left-handed after a mirror).
  const SurfaceDescription top =
      face_geometry(*mirrored, "F9:inst1(" + end_cap("F2", 1) + ")");
  CHECK(top.type == "plane");
  CHECK(top.axis.IsEqual(gp_Dir(0, 0, 1), 1e-9));
  const SurfaceDescription far = face_geometry(*mirrored, "F9:inst1(" + side("F2", 1, 1) + ")");
  CHECK(far.axis.IsEqual(gp_Dir(-1, 0, 0), 1e-9));
  CHECK(far.origin.Distance(gp_Pnt(-60, 0, 0)) < 1e-9);

  const ShapePtr cube = extrude("F2", {rectangle(1, 0, 0, 10, 10)}, 0, 10);
  Affine twice;
  twice.linear = {{{2, 0, 0}, {0, 2, 0}, {0, 0, 2}}};
  const ShapePtr doubled = transform_shape(*cube, twice);
  CHECK(near(volume(*doubled), 8000.0));
  CHECK(face_infos(*doubled).front().surface == "plane");

  Affine uneven;
  uneven.linear = {{{2, 0, 0}, {0, 1, 0}, {0, 0, 0.5}}};
  const ShapePtr flattened = transform_shape(*cube, uneven);
  CHECK(near(volume(*flattened), 1000.0, 1e-6));
  CHECK(box_is(*flattened, 0, 0, 0, 20, 10, 5));
  CHECK(faces_named(*flattened, end_cap("F2", 1)) == 1);
  // A non-uniform scale keeps planes planes (mitcad#2963; they were
  // B-splines before).
  CHECK(face_infos(*flattened).front().surface == "plane");
  const ShapePtr peg = extrude("F2", {circle(1, 0, 0, 5)}, 0, 10);
  const ShapePtr oval = transform_shape(*peg, uneven);
  // The geometry is exact. OCCT's default volume integration of curved
  // B-spline faces is not (0.9 % here); the volumes Mitcad reports are.
  GProp_GProps props;
  BRepGProp::VolumeProperties(oval->occt(), props);
  CHECK(!near(props.Mass(), kPi * 25 * 10 * 2 * 0.5, 1e-3));
  CHECK_NEAR(volume(*oval), kPi * 25 * 10 * 2 * 0.5);
  // The body's area is the sum of its faces' areas.
  double faces = 0.0;
  for (const FaceInfo& face : face_infos(*oval)) {
    faces += face.area;
  }
  CHECK_NEAR_TOL(mass_properties(*oval).area, faces, 1e-9);
  CHECK(faces_named(*oval, mitcad::geometry::face_name("F2", "side", "c1")) == 1);

  Affine flat;
  flat.linear = {{{1, 0, 0}, {0, 1, 0}, {0, 0, 0}}};
  CHECK(throws_with([&] { transform_shape(*cube, flat); }, "flattens"));
}

// A closed outline of lines c1..cn through `points`, as a letter's.
Region outline_region(const std::vector<gp_Pnt2d>& points) {
  Region region;
  region.name = "r1";
  Loop loop;
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "c" + std::to_string(i + 1);
    segment.kind = SegmentKind::Line;
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  return region;
}

double outline_area(const std::vector<gp_Pnt2d>& points) {
  double twice = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const gp_Pnt2d& a = points[i];
    const gp_Pnt2d& b = points[(i + 1) % points.size()];
    twice += a.X() * b.Y() - b.X() * a.Y();
  }
  return std::abs(twice) / 2.0;
}

// True when every face of the shape is a plane and every edge a line.
bool planes_and_lines(const Shape& shape) {
  for (const FaceInfo& face : face_infos(shape)) {
    if (face.surface != "plane") {
      std::fprintf(stderr, "a face is a %s\n", face.surface.c_str());
      return false;
    }
  }
  for (TopExp_Explorer it(shape.occt(), TopAbs_EDGE); it.More(); it.Next()) {
    if (BRepAdaptor_Curve(TopoDS::Edge(it.Current())).GetType() != GeomAbs_Line) {
      std::fprintf(stderr, "an edge is not a line\n");
      return false;
    }
  }
  return true;
}

// Extruded lettering scaled unevenly (mitcad#2963, GitHub #925: a Scale of
// 0.9, 1 and 1 failed on the letters of an extruded text): a concave letter
// of straight lines, slanted ones among them and two in line as glyph
// outlines have them, stays valid, its planes planes and its lines lines,
// its faces named as before, its volume and box scaled; also turned first,
// so that its planes' frames lie across the axes the scale stretches.
void test_lettering_scales_keep_planes() {
  const std::vector<gp_Pnt2d> outline{{0, 0},  {5, 0},  {10, 0}, {20, 30},
                                      {30, 0}, {40, 0}, {25, 45}, {15, 45}};
  const double area = outline_area(outline);
  const ShapePtr letter = extrude("F2", {outline_region(outline)}, 0, 60);
  CHECK_NEAR(volume(*letter), area * 60);
  const std::string slanted = mitcad::geometry::face_name("F2", "side", "c3");

  Affine narrower;
  narrower.linear = {{{0.9, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr narrow = transform_shape(*letter, narrower);
  CHECK(BRepCheck_Analyzer(narrow->occt()).IsValid());
  CHECK(planes_and_lines(*narrow));
  CHECK(narrow->face_count() == letter->face_count());
  CHECK(faces_named(*narrow, slanted) == 1);
  CHECK_NEAR(volume(*narrow), 0.9 * area * 60);
  CHECK(box_is(*narrow, 0, 0, 0, 36, 45, 60));
  // The input is untouched.
  CHECK(box_is(*letter, 0, 0, 0, 40, 45, 60));

  Affine uneven;
  uneven.linear = {{{0.9, 0, 0}, {0, 1.2, 0}, {0, 0, 0.75}}};
  const ShapePtr stretched = transform_shape(*letter, uneven);
  CHECK(BRepCheck_Analyzer(stretched->occt()).IsValid());
  CHECK(planes_and_lines(*stretched));
  CHECK_NEAR(volume(*stretched), 0.9 * 1.2 * 0.75 * area * 60);
  CHECK(box_is(*stretched, 0, 0, 0, 36, 54, 45));

  const ShapePtr turned = transform_shape(*letter, rotation_z(kPi / 6));
  const BoundingBox before = bounding_box(*turned);
  const ShapePtr turned_narrow = transform_shape(*turned, narrower);
  CHECK(BRepCheck_Analyzer(turned_narrow->occt()).IsValid());
  CHECK(planes_and_lines(*turned_narrow));
  CHECK(faces_named(*turned_narrow, slanted) == 1);
  CHECK_NEAR(volume(*turned_narrow), 0.9 * area * 60);
  CHECK(box_is(*turned_narrow, 0.9 * before.min.X(), before.min.Y(), before.min.Z(), 0.9 * before.max.X(),
               before.max.Y(), before.max.Z()));
}

// A sphere of radius r at `centre`, scaled along z by `z` about its centre.
ShapePtr flattened_sphere(const std::string& feature, const gp_Pnt& centre, double r, double z) {
  PrimitiveSpec sphere;
  sphere.feature = feature;
  sphere.kind = PrimitiveKind::Sphere;
  sphere.a = r;
  sphere.frame.origin = centre;
  Affine flat;
  flat.linear = {{{1, 0, 0}, {0, 1, 0}, {0, 0, z}}};
  flat.translation = {0, 0, centre.Z() * (1 - z)};
  return transform_shape(*primitive(sphere), flat);
}

// A sphere scaled along its axis (mitcad#1504): flattened by 0.1 and 0.15
// it came out of the B-spline conversion with an unorientable face; it is
// the exact ellipsoid of revolution, valid, of the sphere's volume times
// the scale, its face named as the sphere's. Elongated, its seam's circle
// would become an ellipse whose major axis moves the parameter, so it is
// still converted to a B-spline (and valid).
void test_flattened_spheres() {
  const gp_Pnt centre(40, -30, -100);
  const double r = 150;
  for (const double z : {0.1, 0.15, 0.2, 2.0}) {
    const ShapePtr flattened = flattened_sphere("F5", centre, r, z);
    CHECK(BRepCheck_Analyzer(flattened->occt()).IsValid());
    CHECK(flattened->face_count() == 1);
    const std::string surface = face_infos(*flattened).front().surface;
    const char* expected = z < 1.0 ? "revolution" : "bspline";
    if (surface != expected) {
      std::fprintf(stderr, "scale %g: the surface is %s, not %s\n", z, surface.c_str(), expected);
    }
    CHECK(surface == expected);
    const MassProperties mass = mass_properties(*flattened);
    CHECK_NEAR(mass.volume, 4.0 / 3.0 * kPi * r * r * r * z);
    CHECK(mass.center.Distance(centre) < 1e-6);
    CHECK(faces_named(*flattened, mitcad::geometry::face_name("F5", "side0")) == 1);
  }
}

// A plate joined with spheres flattened along z by 0.2 whose tops rise
// 3 mm above it and which overlap each other (mitcad#1504: 38 of them ended
// in BRepCheck_UnorientableShape after 2.5 GB): one valid solid. A Combine's
// Join unites the target with all its tools at once, as here (a compound of
// overlapping tools is no boolean tool: its solids interfere).
void test_plate_with_flattened_spheres() {
  const ShapePtr plate = extrude("F1", {rectangle(1, -300, -300, 600, 600)}, 0, 10);
  const double radii[] = {100, 137, 174, 110, 147, 120};
  std::vector<ShapePtr> caps;
  double caps_volume = 0.0;
  for (int i = 0; i < 6; ++i) {
    const double r = radii[i];
    const double z = 0.2;
    const gp_Pnt centre(-150 + 120 * (i % 3), -100 + 140 * (i / 3), 13.0 - z * r);
    caps.push_back(flattened_sphere("F" + std::to_string(2 + i), centre, r, z));
    caps_volume += 4.0 / 3.0 * kPi * r * r * r * z;
  }
  std::vector<const Shape*> all{plate.get()};
  for (const ShapePtr& cap : caps) {
    all.push_back(cap.get());
  }
  const ShapePtr joined = unite(all);
  const std::size_t pieces = solids(*joined).size();
  if (pieces != 1) {
    std::fprintf(stderr, "the plate and the flattened spheres joined into %zu solids\n", pieces);
  }
  CHECK(pieces == 1);
  if (pieces == 1) {
    const ShapePtr body = joined;
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    const double v = volume(*body);
    CHECK(v > 600.0 * 600 * 10);
    CHECK(v < 600.0 * 600 * 10 + caps_volume);
  }
}

// The case of mitcad#1493 and mitcad#1529: a 1000 x 1000 x 10 plate joined
// at once with 38 overlapping spheres of radius 100-199 flattened along z
// by 0.2, their tops 3 mm above it (the layout of the MCP reproduction
// cli.mcp_memory_boolean). As B-splines this union took 2.3-2.5 GiB and
// ended in BRepCheck_UnorientableShape; as ellipsoids of revolution
// (mitcad#1504) it is one valid closed solid, built in about 2 s with a
// peak of 1.8 GB on 32 threads.
void test_plate_with_38_flattened_spheres() {
  const ShapePtr plate = extrude("F1", {rectangle(1, -500, -500, 1000, 1000)}, 0, 10);
  std::vector<ShapePtr> caps;
  double caps_volume = 0.0;
  for (int k = 0; k < 38; ++k) {
    const int row = k / 7;
    const int column = k % 7;
    const double r = 100 + (37 * k) % 100;
    const double z = 0.2;
    const gp_Pnt centre(-420 + 150 * column + 40 * (row % 2), -430 + 130 * row, 13.0 - z * r);
    caps.push_back(flattened_sphere("F" + std::to_string(2 + k), centre, r, z));
    caps_volume += 4.0 / 3.0 * kPi * r * r * r * z;
  }
  std::vector<const Shape*> all{plate.get()};
  for (const ShapePtr& cap : caps) {
    all.push_back(cap.get());
  }
  const ShapePtr joined = unite(all);
  const std::size_t pieces = solids(*joined).size();
  if (pieces != 1) {
    std::fprintf(stderr, "the plate and the 38 flattened spheres joined into %zu solids\n", pieces);
  }
  CHECK(pieces == 1);
  if (pieces == 1) {
    CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
    int shells = 0;
    for (TopExp_Explorer it(joined->occt(), TopAbs_SHELL); it.More(); it.Next()) {
      ++shells;
      CHECK(BRep_Tool::IsClosed(it.Current()));
    }
    CHECK(shells == 1);
    // More than the plate, less than the plate and every sphere whole; and
    // the volume this union had when it was first built (mitcad#1529), to
    // 0.01 %.
    const double v = volume(*joined);
    CHECK(v > 1000.0 * 1000 * 10);
    CHECK(v < 1000.0 * 1000 * 10 + caps_volume);
    CHECK(std::abs(v - 63745105.55) < 1e-4 * v);
  }
}

// Each face's triangulation, in the order the faces are explored (null
// where a face has none).
std::vector<const Poly_Triangulation*> triangulations(const TopoDS_Shape& shape) {
  std::vector<const Poly_Triangulation*> found;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    found.push_back(BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).get());
  }
  return found;
}

// A Move of a body with curved faces (mitcad#838): move_shape turns and
// moves it as a location on the same B-rep, so every face keeps the
// triangulation it has (the same one, nothing meshed again, also when
// meshed again with the same options) and its names, the body is where
// the motion puts it, and the input is as it was: no location, its faces'
// own triangulations and its place. A mirror still moves a copy (without
// the meshes), and a mesh body still moves with its triangles.
void test_moves_keep_meshes() {
  // A peg of radius 5, 10 high: a cylinder and two caps.
  // Meshed as the view meshes a body's display: outside any operation, so
  // the input check (MITCAD_CHECK_INPUTS) would report the shape changed;
  // the peg is made and meshed while the check is off, and so is not
  // checked.
  const bool checking = mitcad::geometry::input_checks_enabled();
  mitcad::geometry::enable_input_checks(false);
  const ShapePtr original = extrude("F2", {circle(1, 0, 0, 5)}, 0, 10);
  BRepMesh_IncrementalMesh(original->occt(), 0.01, false, 0.5, false);
  mitcad::geometry::enable_input_checks(checking);
  const std::vector<const Poly_Triangulation*> meshes = triangulations(original->occt());
  CHECK(meshes.size() >= 3);
  for (const Poly_Triangulation* mesh : meshes) {
    CHECK(mesh != nullptr);
  }
  const TopLoc_Location placed = original->occt().Location();
  std::vector<TopLoc_Location> face_places;
  for (TopExp_Explorer it(original->occt(), TopAbs_FACE); it.More(); it.Next()) {
    face_places.push_back(it.Current().Location());
  }
  // 30 degrees about X, then 20 along X.
  Affine turn;
  const double c = std::cos(kPi / 6);
  const double s = std::sin(kPi / 6);
  turn.linear = {{{1, 0, 0}, {0, c, -s}, {0, s, c}}};
  turn.translation = {20, 0, 0};
  const ShapePtr moved = move_shape(*original, turn);
  CHECK(triangulations(moved->occt()) == meshes);
  CHECK(!moved->occt().Location().IsEqual(placed));
  CHECK(moved->face_count() == original->face_count());
  for (int i = 0; i < original->face_count() && i < moved->face_count(); ++i) {
    CHECK(moved->face_names(i) == original->face_names(i));
  }
  // Meshed again as the view meshes: the triangulations are kept.
  BRepMesh_IncrementalMesh(moved->occt(), 0.01, false, 0.5, false);
  CHECK(triangulations(moved->occt()) == meshes);
  const MassProperties at = mass_properties(*moved);
  CHECK_NEAR(at.volume, kPi * 25 * 10);
  CHECK(at.center.Distance(gp_Pnt(20, -5 * s, 5 * c)) < 1e-6);
  // The input is untouched.
  CHECK(original->occt().Location().IsEqual(placed));
  std::size_t face = 0;
  for (TopExp_Explorer it(original->occt(), TopAbs_FACE); it.More(); it.Next(), ++face) {
    CHECK(face < face_places.size() && it.Current().Location().IsEqual(face_places[face]));
  }
  CHECK(triangulations(original->occt()) == meshes);
  CHECK(mass_properties(*original).center.Distance(gp_Pnt(0, 0, 5)) < 1e-6);

  // A copy's faces renamed, sharing the meshes as well.
  const ShapePtr copy = move_shape(*original, turn, "F9:inst1");
  CHECK(triangulations(copy->occt()) == meshes);
  for (int i = 0; i < original->face_count() && i < copy->face_count(); ++i) {
    for (const std::string& name : original->face_names(i)) {
      CHECK(faces_named(*copy, "F9:inst1(" + name + ")") == 1);
    }
  }

  // A mirror is a copy, without the meshes.
  Affine mirror;
  mirror.linear = {{{-1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr mirrored = move_shape(*original, mirror);
  CHECK_NEAR(volume(*mirrored), kPi * 25 * 10);
  for (const Poly_Triangulation* mesh : triangulations(mirrored->occt())) {
    CHECK(mesh == nullptr);
  }
  CHECK(triangulations(original->occt()) == meshes);
}

// A mesh body as STL import makes it: one face without a surface carrying
// the 12 triangles of the box 0..60 x 0..40 x 0..20 (counter-clockwise seen
// from outside), named F7:import(0).
ShapePtr mesh_block() {
  occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(8, 12, false);
  // Node 1 + (x ? 1 : 0) + (y ? 2 : 0) + (z ? 4 : 0).
  for (int i = 0; i < 8; ++i) {
    mesh->SetNode(i + 1, gp_Pnt((i & 1) ? 60 : 0, (i & 2) ? 40 : 0, (i & 4) ? 20 : 0));
  }
  const int triangles[12][3] = {{1, 3, 4}, {1, 4, 2}, {5, 6, 8}, {5, 8, 7}, {1, 2, 6}, {1, 6, 5},
                                {3, 7, 8}, {3, 8, 4}, {1, 5, 7}, {1, 7, 3}, {2, 4, 8}, {2, 8, 6}};
  for (int t = 0; t < 12; ++t) {
    mesh->SetTriangle(t + 1, Poly_Triangle(triangles[t][0], triangles[t][1], triangles[t][2]));
  }
  TopoDS_Face face;
  BRep_Builder().MakeFace(face, mesh);
  return import_body(face, "F7", 0);
}

// A mesh body in a moved, turned, mirrored or scaled occurrence (and in a
// pattern or a Move): its triangles move with it, and OCCT's checker, which
// rejects a face without a surface (BRepCheck_NoSurface), is not asked
// about them (mitcad#20).
void test_mesh_bodies_move() {
  const std::string name = mitcad::geometry::face_name("F7", "import", "0");
  const ShapePtr original = mesh_block();
  CHECK(body_kind(original->occt()) == BodyKind::Mesh);
  CHECK_NEAR(volume(*original), 48000.0);

  const ShapePtr moved = transform_shape(*original, translation(10, 5, 0));
  CHECK(body_kind(moved->occt()) == BodyKind::Mesh);
  CHECK_NEAR(volume(*moved), 48000.0);
  CHECK(box_is(*moved, 10, 5, 0, 70, 45, 20));
  CHECK(faces_named(*moved, name) == 1);
  CHECK(box_is(*original, 0, 0, 0, 60, 40, 20));

  Affine placed = rotation_z(kPi / 2);
  placed.translation = {100, 0, 0};
  const ShapePtr turned = transform_shape(*original, placed, "F9:inst1");
  CHECK_NEAR(volume(*turned), 48000.0);
  CHECK(box_is(*turned, 60, 0, 0, 100, 60, 20));
  CHECK(faces_named(*turned, "F9:inst1(" + name + ")") == 1);
  const MassProperties mass = mass_properties(*turned);
  CHECK(mass.center.Distance(gp_Pnt(80, 30, 10)) < 1e-9);

  // A mirror keeps the triangles facing out: the volume stays positive.
  Affine mirror;
  mirror.linear = {{{-1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr mirrored = transform_shape(*original, mirror);
  CHECK_NEAR(volume(*mirrored), 48000.0);
  CHECK(box_is(*mirrored, -60, 0, 0, 0, 40, 20));

  Affine uneven;
  uneven.linear = {{{2, 0, 0}, {0, 1, 0}, {0, 0, 0.5}}};
  const ShapePtr scaled = transform_shape(*original, uneven);
  CHECK(body_kind(scaled->occt()) == BodyKind::Mesh);
  CHECK_NEAR(volume(*scaled), 48000.0);
  CHECK(box_is(*scaled, 0, 0, 0, 120, 40, 10));
  CHECK(faces_named(*scaled, name) == 1);

  // Next to a solid in a compound: both move, and the solid is checked.
  const ShapePtr both = compound({original.get(), block().get()});
  const ShapePtr far = transform_shape(*both, translation(0, 0, 50));
  CHECK(box_is(*far, 0, 0, 50, 60, 40, 70));
  CHECK_NEAR(volume(*far), 2 * 48000.0);

  // A Move's motion (move_shape, mitcad#838) moves its triangles too.
  const ShapePtr shifted = move_shape(*original, placed);
  CHECK(body_kind(shifted->occt()) == BodyKind::Mesh);
  CHECK(box_is(*shifted, 60, 0, 0, 100, 60, 20));
  CHECK(box_is(*original, 0, 0, 0, 60, 40, 20));
}

// mesh_block with texture coordinates as its UV nodes, as the glTF import
// keeps them (mitcad#1862): x across the block's 60 mm, y across its 40.
ShapePtr textured_mesh_block() {
  occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(8, 12, true);
  for (int i = 0; i < 8; ++i) {
    mesh->SetNode(i + 1, gp_Pnt((i & 1) ? 60 : 0, (i & 2) ? 40 : 0, (i & 4) ? 20 : 0));
    mesh->SetUVNode(i + 1, gp_Pnt2d((i & 1) ? 1.0 : 0.0, (i & 2) ? 1.0 : 0.0));
  }
  const int triangles[12][3] = {{1, 3, 4}, {1, 4, 2}, {5, 6, 8}, {5, 8, 7}, {1, 2, 6}, {1, 6, 5},
                                {3, 7, 8}, {3, 8, 4}, {1, 5, 7}, {1, 7, 3}, {2, 4, 8}, {2, 8, 6}};
  for (int t = 0; t < 12; ++t) {
    mesh->SetTriangle(t + 1, Poly_Triangle(triangles[t][0], triangles[t][1], triangles[t][2]));
  }
  TopoDS_Face face;
  BRep_Builder().MakeFace(face, mesh);
  return import_body(face, "F7", 0);
}

// The texture coordinates of a mesh body's one face, by node, in the
// face's own frame (each node's UV with its point placed); empty without.
std::vector<std::pair<gp_Pnt, gp_Pnt2d>> placed_uvs(const Shape& shape) {
  std::vector<std::pair<gp_Pnt, gp_Pnt2d>> found;
  for (TopExp_Explorer it(shape.occt(), TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    if (mesh.IsNull() || !mesh->HasUVNodes()) {
      continue;
    }
    for (int n = 1; n <= mesh->NbNodes(); ++n) {
      found.emplace_back(mesh->Node(n).Transformed(location.Transformation()), mesh->UVNode(n));
    }
  }
  return found;
}

// A mesh body with texture coordinates keeps them through a motion, a
// uniform and a non-uniform scale and a mirror (mitcad#1874): each node's
// UV is the one its point had before the map, and the input keeps its own.
void test_mesh_bodies_keep_texture_coordinates() {
  const ShapePtr original = textured_mesh_block();
  const std::vector<std::pair<gp_Pnt, gp_Pnt2d>> before = placed_uvs(*original);
  CHECK(before.size() == 8);
  const auto kept = [&before](const Shape& mapped, const Affine& map, const char* what) {
    const std::vector<std::pair<gp_Pnt, gp_Pnt2d>> after = placed_uvs(mapped);
    bool ok = after.size() == before.size();
    for (std::size_t i = 0; ok && i < after.size(); ++i) {
      // The node's point before the map: the one that maps onto it.
      const gp_Pnt& p = before[i].first;
      const auto& m = map.linear;
      const gp_Pnt image(m[0][0] * p.X() + m[0][1] * p.Y() + m[0][2] * p.Z() + map.translation[0],
                         m[1][0] * p.X() + m[1][1] * p.Y() + m[1][2] * p.Z() + map.translation[1],
                         m[2][0] * p.X() + m[2][1] * p.Y() + m[2][2] * p.Z() + map.translation[2]);
      ok = after[i].first.Distance(image) < 1e-9 && after[i].second.Distance(before[i].second) < 1e-12;
    }
    if (!ok) {
      std::fprintf(stderr, "%s: %zu texture coordinates of %zu kept\n", what, after.size(), before.size());
    }
    return ok;
  };
  Affine twice;
  twice.linear = {{{2, 0, 0}, {0, 2, 0}, {0, 0, 2}}};
  const ShapePtr bigger = transform_shape(*original, twice);
  CHECK(kept(*bigger, twice, "a uniform scale"));
  CHECK_NEAR(volume(*bigger), 8 * 48000.0);

  Affine uneven;
  uneven.linear = {{{2, 0, 0}, {0, 1, 0}, {0, 0, 0.5}}};
  const ShapePtr stretched = transform_shape(*original, uneven);
  CHECK(kept(*stretched, uneven, "a non-uniform scale"));

  Affine mirror;
  mirror.linear = {{{-1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr mirrored = transform_shape(*original, mirror);
  CHECK(kept(*mirrored, mirror, "a mirror"));
  CHECK_NEAR(volume(*mirrored), 48000.0);

  const Affine moved = translation(10, 5, 0);
  CHECK(kept(*transform_shape(*original, moved), moved, "a translation"));
  CHECK(kept(*move_shape(*original, mirror), mirror, "a Move's mirror"));
  // The input is as it was.
  const std::vector<std::pair<gp_Pnt, gp_Pnt2d>> still = placed_uvs(*original);
  CHECK(still.size() == before.size());
  for (std::size_t i = 0; i < still.size() && i < before.size(); ++i) {
    CHECK(still[i].first.Distance(before[i].first) < 1e-12 && still[i].second.Distance(before[i].second) < 1e-12);
  }
}

// A body OCCT's checker finds invalid, as some imported bodies are (one
// solid of two shells' faces in one shell, which is not connected): a
// rigid motion moves it as it is (mitcad#537: Reorient Design's Move of such
// a body failed); a general affine map still checks its result.
void test_invalid_bodies_move() {
  const ShapePtr first = block();
  const ShapePtr second = transform_shape(*first, translation(100, 0, 0), "F9:inst1");
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> faces;
  for (const ShapePtr& part : {first, second}) {
    for (int i = 0; i < part->face_count(); ++i) {
      builder.Add(shell, part->face(i));
      faces.push_back({part->face(i), part->face_names(i)});
    }
  }
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  const auto invalid = std::make_shared<Shape>(solid, faces);
  CHECK(!BRepCheck_Analyzer(invalid->occt()).IsValid());

  Affine quarter;
  quarter.linear = {{{0, -1, 0}, {1, 0, 0}, {0, 0, 1}}};
  const ShapePtr turned = transform_shape(*invalid, quarter);
  CHECK(box_is(*turned, -40, 0, 0, 0, 160, 20));
  CHECK(faces_named(*turned, end_cap("F2", 1)) == 1);
  CHECK(faces_named(*turned, "F9:inst1(" + end_cap("F2", 1) + ")") == 1);
  const ShapePtr moved = transform_shape(*invalid, translation(0, 0, 10));
  CHECK(box_is(*moved, 0, 0, 10, 160, 40, 30));

  Affine uneven;
  uneven.linear = {{{2, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  CHECK(throws_with([&] { transform_shape(*invalid, uneven); }, "the transform produced an invalid shape"));
}

// A mesh body in the surface operations (mitcad#399): the booleans,
// unions, dressups and face operations refuse it before OCCT's algorithms
// get it (their face intersection read its null surface, mitcad#392);
// a tool's contacts take it as apart, and its face's geometry is "mesh".
void test_mesh_bodies_refused() {
  const ShapePtr mesh = mesh_block();
  const ShapePtr solid = block();
  const char* refused = "a mesh body (faces without surfaces) cannot be used";
  CHECK(throws_with([&] { boolean(BooleanOp::Join, {solid.get()}, *mesh); }, refused));
  CHECK(throws_with([&] { boolean(BooleanOp::Cut, {mesh.get()}, *solid); }, refused));
  CHECK(throws_with([&] { unite({solid.get(), mesh.get()}); }, refused));
  CHECK(throws_with([&] { fillet("F9", *mesh, std::vector<std::string>{"E{a|b}"}, 1.0); }, refused));
  ShellSpec shell;
  shell.inside = 1.0;
  CHECK(throws_with([&] { ::mitcad::geometry::shell("F9", *mesh, shell); }, refused));
  CHECK(throws_with([&] { split_body("F9", *mesh, Tool::of_plane(gp_Pln(gp_Pnt(10, 0, 0), gp_Dir(1, 0, 0))), true); },
                    refused));
  CHECK(throws_with([&] { split_body("F9", *solid, Tool::of_body(mesh), true); }, refused));
  const std::vector<ToolContact> contacts = tool_contacts(*solid, {mesh.get()});
  CHECK(contacts.size() == 1 && contacts[0] == ToolContact::Apart);
  CHECK(face_geometry(*mesh, mitcad::geometry::face_name("F7", "import", "0")).type == "mesh");
}

void test_unions_keep_names() {
  // The reference model comb_join: A (x 0..40) and B (x 20..60), 20 mm cubes overlapping.
  const ShapePtr a = extrude("F2", {rectangle(1, 0, 0, 40, 20)}, 0, 20);
  const ShapePtr b = extrude("F4", {rectangle(5, 20, 0, 40, 20)}, 0, 20);
  const ShapePtr joined = unite({a.get(), b.get()});
  CHECK(near(volume(*joined), 60.0 * 20 * 20));
  CHECK(joined->face_count() == 6);
  CHECK(joined->find_faces(end_cap("F2", 1)) == joined->find_faces(end_cap("F4", 5)));
  CHECK(faces_named(*joined, side("F4", 5, 1)) == 1);
  CHECK(edge_names_unique(*joined));

  const ShapePtr far = extrude("F4", {rectangle(5, 100, 0, 10, 10)}, 0, 10);
  const ShapePtr both = unite({a.get(), far.get()});
  CHECK(solids(*both).size() == 2);
  CHECK(near(volume(*both), 40.0 * 20 * 20 + 1000.0));
  CHECK(unite({a.get()})->face_count() == 6);
}

void test_tools_of_faces() {
  // A plate with a hole cut through it: the hole's wall bounds empty space.
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 5);
  const ShapePtr drill = extrude("F4", {circle(5, 10, 10, 2.5)}, -1, 6);
  const BooleanResult holed = run(BooleanOp::Cut, plate, drill);
  CHECK(holed.pieces.size() == 1);
  const ShapePtr with_hole = holed.pieces.at(0).shape;
  const std::string wall = mitcad::geometry::face_name("F4", "side", "c5");
  const FaceTool hole = face_tool(*with_hole, {wall});
  CHECK(!hole.material);
  CHECK(near(volume(*hole.tool), kPi * 2.5 * 2.5 * 5, 1e-6));
  CHECK(faces_named(*hole.tool, wall) == 1);
  CHECK(hole.tool->face_count() == 3);
  // Patterned 20 mm along x, it cuts a second hole.
  const ShapePtr copy = transform_shape(*hole.tool, translation(20, 0, 0), "F9:inst1");
  const BooleanResult twice = run(BooleanOp::Cut, with_hole, copy);
  CHECK(near(volume(*twice.pieces.at(0).shape), 60.0 * 40 * 5 - 2 * kPi * 2.5 * 2.5 * 5, 1e-6));
  CHECK(faces_named(*twice.pieces.at(0).shape, "F9:inst1(" + wall + ")") == 1);

  // The walls of two separate holes: a solid of each (mitcad#719).
  const ShapePtr second = extrude("F5", {circle(7, 40, 10, 2)}, -1, 6);
  const ShapePtr two_holes = run(BooleanOp::Cut, with_hole, second).pieces.at(0).shape;
  const std::string other_wall = mitcad::geometry::face_name("F5", "side", "c7");
  const FaceTool holes = face_tool(*two_holes, {wall, other_wall});
  CHECK(!holes.material);
  CHECK(solids(*holes.tool).size() == 2);
  CHECK(near(volume(*holes.tool), (kPi * 2.5 * 2.5 + kPi * 2 * 2) * 5, 1e-6));
  CHECK(faces_named(*holes.tool, other_wall) == 1);

  // A boss on the plate: its side and top bound material.
  const ShapePtr peg = extrude("F6", {circle(9, 40, 20, 5)}, 0, 15);
  const BooleanResult bossed = run(BooleanOp::Join, plate, peg);
  const ShapePtr with_boss = bossed.pieces.at(0).shape;
  const std::string boss_side = mitcad::geometry::face_name("F6", "side", "c9");
  const std::string boss_top = mitcad::geometry::face_name("F6", "end", "r{c9}");
  const FaceTool boss = face_tool(*with_boss, {boss_side, boss_top});
  CHECK(boss.material);
  CHECK(near(volume(*boss.tool), kPi * 25 * 10, 1e-6));
  CHECK(faces_named(*boss.tool, boss_top) == 1);

  CHECK(throws_with([&] { face_tool(*with_boss, {"F6:side(c8)"}); }, "no face F6:side(c8)"));
}

void test_tools_of_faces_on_a_round_body() {
  // A slot cut into the side of a round bar (mitcad#3002): its opening lies
  // on the bar's cylinder, not in a plane; the cylinder closes it.
  const ShapePtr bar = extrude("F2", {circle(1, 0, 0, 10)}, 0, 20);
  const ShapePtr cutter = extrude("F3", {rectangle(3, 8, -2, 4, 4)}, 5, 15);
  const BooleanResult slotted = run(BooleanOp::Cut, bar, cutter);
  CHECK(slotted.pieces.size() == 1);
  const ShapePtr with_slot = slotted.pieces.at(0).shape;
  const double removed = volume(*bar) - volume(*with_slot);
  CHECK(removed > 70.0 && removed < 80.0);
  std::vector<std::string> slot;
  for (int i = 0; i < with_slot->face_count(); ++i) {
    for (const std::string& name : with_slot->face_names(i)) {
      if (name.rfind("F3:", 0) == 0) {
        slot.push_back(name);
      }
    }
  }
  CHECK(!slot.empty());
  const FaceTool tool = face_tool(*with_slot, slot);
  CHECK(!tool.material);
  CHECK(solids(*tool.tool).size() == 1);
  CHECK(near(volume(*tool.tool), removed, 1e-6));
  // Copied a quarter turn round the bar's axis, it cuts a second slot.
  const ShapePtr copy = transform_shape(*tool.tool, rotation_z(kPi / 2), "F9:inst1");
  const BooleanResult twice = run(BooleanOp::Cut, with_slot, copy);
  CHECK(twice.pieces.size() == 1);
  CHECK(near(volume(*twice.pieces.at(0).shape), volume(*bar) - 2 * removed, 1e-6));

  // A notch along the bar's whole length: its walls and floor open over the
  // bar's top, its bottom and its cylinder, which no one surface closes;
  // the bar's faces beside them, extended over the notch, do.
  const ShapePtr long_cutter = extrude("F4", {rectangle(7, 8, -2, 4, 4)}, -1, 21);
  const BooleanResult notched = run(BooleanOp::Cut, bar, long_cutter);
  CHECK(notched.pieces.size() == 1);
  const ShapePtr with_notch = notched.pieces.at(0).shape;
  const double notch = volume(*bar) - volume(*with_notch);
  CHECK(notch > 140.0 && notch < 160.0);
  std::vector<std::string> walls;
  for (int i = 0; i < with_notch->face_count(); ++i) {
    for (const std::string& name : with_notch->face_names(i)) {
      if (name.rfind("F4:", 0) == 0) {
        walls.push_back(name);
      }
    }
  }
  CHECK(!walls.empty());
  const FaceTool notch_tool = face_tool(*with_notch, walls);
  CHECK(!notch_tool.material);
  CHECK(near(volume(*notch_tool.tool), notch, 1e-6));
  CHECK(faces_named(*notch_tool.tool, walls.front()) == 1);
  const ShapePtr turned = transform_shape(*notch_tool.tool, rotation_z(kPi / 2), "F9:inst1");
  const BooleanResult two_notches = run(BooleanOp::Cut, with_notch, turned);
  CHECK(two_notches.pieces.size() == 1);
  CHECK(near(volume(*two_notches.pieces.at(0).shape), volume(*bar) - 2 * notch, 1e-6));
}

void test_primitives_name_their_faces() {
  PrimitiveSpec box;
  box.feature = "F3";
  box.a = 30;
  box.b = 20;
  box.c = 10;
  box.frame.origin = gp_Pnt(5, 5, 0);
  const ShapePtr made = primitive(box);
  CHECK(near(volume(*made), 6000.0));
  CHECK(box_is(*made, 5, 5, 0, 35, 25, 10));
  for (const char* role : {"bottom", "top", "side0", "side1", "side2", "side3"}) {
    CHECK(faces_named(*made, mitcad::geometry::face_name("F3", role)) == 1);
  }
  const SurfaceDescription right = face_geometry(*made, "F3:side1");
  CHECK(right.axis.IsEqual(gp_Dir(1, 0, 0), 1e-9));
  CHECK(std::abs(right.origin.X() - 35) < 1e-9);
  CHECK(edge_names_unique(*made));

  // On a frame whose normal is +Y (the XZ sketch plane).
  PrimitiveSpec cylinder;
  cylinder.feature = "F4";
  cylinder.kind = PrimitiveKind::Cylinder;
  cylinder.a = 10;
  cylinder.c = 30;
  cylinder.frame.y_axis = gp_Dir(0, 0, -1);
  const ShapePtr can = primitive(cylinder);
  CHECK(near(volume(*can), kPi * 100 * 30, 1e-6));
  CHECK(box_is(*can, -10, 0, -10, 10, 30, 10));
  CHECK(face_geometry(*can, "F4:top").origin.Distance(gp_Pnt(0, 30, 0)) < 1e-9);
  CHECK(faces_named(*can, "F4:side0") == 1);

  PrimitiveSpec sphere;
  sphere.feature = "F5";
  sphere.kind = PrimitiveKind::Sphere;
  sphere.a = 15;
  CHECK(near(volume(*primitive(sphere)), 4.0 / 3.0 * kPi * 15 * 15 * 15, 1e-6));

  PrimitiveSpec torus;
  torus.feature = "F6";
  torus.kind = PrimitiveKind::Torus;
  torus.a = 20;
  torus.b = 5;
  const ShapePtr ring = primitive(torus);
  CHECK(near(volume(*ring), 2 * kPi * kPi * 20 * 25, 1e-6));
  CHECK(faces_named(*ring, "F6:side0") == 1);
  torus.b = 25;
  CHECK(throws_with([&] { primitive(torus); }, "too large"));

  // A cone ending in an apex and a frustum (mitcad#2239): the base disc
  // `bottom`, the top disc `top` (a frustum only), the conical face
  // `side0`; pi r^2 h / 3 and pi h (R^2 + R r + r^2) / 3.
  PrimitiveSpec cone;
  cone.feature = "F7";
  cone.kind = PrimitiveKind::Cone;
  cone.a = 10;
  cone.c = 30;
  const ShapePtr point = primitive(cone);
  CHECK(near(volume(*point), kPi * 100 * 30 / 3, 1e-6));
  CHECK(faces_named(*point, "F7:bottom") == 1);
  CHECK(faces_named(*point, "F7:top") == 0);
  CHECK(faces_named(*point, "F7:side0") == 1);
  cone.b = 4;
  const ShapePtr frustum = primitive(cone);
  CHECK(near(volume(*frustum), kPi * 30 * (100 + 40 + 16) / 3, 1e-6));
  CHECK(box_is(*frustum, -10, -10, 0, 10, 10, 30));
  for (const char* role : {"bottom", "top", "side0"}) {
    CHECK(faces_named(*frustum, mitcad::geometry::face_name("F7", role)) == 1);
  }
  CHECK(face_geometry(*frustum, "F7:top").origin.Distance(gp_Pnt(0, 0, 30)) < 1e-9);
  // Refused: equal radii (a cylinder), no radius at all, a negative one.
  cone.b = 10;
  CHECK(throws_with([&] { primitive(cone); }, "a cylinder"));
  cone.a = 0;
  cone.b = 0;
  CHECK(throws_with([&] { primitive(cone); }, "needs a radius"));
  cone.a = -1;
  CHECK(throws_with([&] { primitive(cone); }, "must not be negative"));

  // A tube (mitcad#5761): the cylinder less a coaxial one,
  // pi (R^2 - r^2) h; the end discs `bottom` and `top`, the outside
  // `side0`, the bore `side1`; on the XZ frame as the cylinder above.
  PrimitiveSpec tube;
  tube.feature = "F8";
  tube.kind = PrimitiveKind::Tube;
  tube.a = 10;
  tube.b = 8;
  tube.c = 30;
  tube.frame.y_axis = gp_Dir(0, 0, -1);
  const ShapePtr pipe = primitive(tube);
  CHECK(near(volume(*pipe), kPi * (100 - 64) * 30, 1e-6));
  CHECK(box_is(*pipe, -10, 0, -10, 10, 30, 10));
  for (const char* role : {"bottom", "top", "side0", "side1"}) {
    CHECK(faces_named(*pipe, mitcad::geometry::face_name("F8", role)) == 1);
  }
  CHECK(std::abs(face_geometry(*pipe, "F8:side0").radius - 10) < 1e-9);
  CHECK(std::abs(face_geometry(*pipe, "F8:side1").radius - 8) < 1e-9);
  CHECK(face_geometry(*pipe, "F8:top").origin.Distance(gp_Pnt(0, 30, 0)) < 1e-9);
  CHECK(edge_names_unique(*pipe));
  // Refused: an inner radius not below the outer one.
  tube.b = 10;
  CHECK(throws_with([&] { primitive(tube); }, "below its outer radius"));
}

// A body adopted from a shape (mitcad#244) is the body its B-rep data reads
// as: the same faces in the same order with the same names, sharing the
// shape's B-rep, with what was measured of the shape that does not depend
// on names.
void test_adopted_bodies_are_their_data_read() {
  const ShapePtr block = extrude("F2", {rectangle(1, -10, 5, 60, 40), circle(5, 80, 0, 5)}, 0, 20);
  const MassProperties props = mass_properties(*block);
  bounding_box(*block);
  block->set_checked_valid(true);
  CHECK(!edge_middles(*block).empty());

  const std::string data = brep_data(block->occt());
  const ShapePtr read = import_body(read_brep_data(data.data(), data.size()), "F9", 3);
  const ShapePtr adopted = adopt_body(*block, "F9", 3);
  CHECK(adopted->occt().IsEqual(block->occt()));
  CHECK(!read->occt().IsSame(block->occt()));
  CHECK(adopted->face_count() == read->face_count());
  for (int i = 0; i < read->face_count(); ++i) {
    CHECK(adopted->face_names(i) == read->face_names(i));
  }
  CHECK(adopted->edge_count() == read->edge_count());
  for (int i = 0; i < read->edge_count(); ++i) {
    CHECK(adopted->edge_name(i) == read->edge_name(i));
  }
  CHECK(adopted->face_names(0).front() == face_name("F9", "import", "3"));
  // Measures carried over; edge middles carry names and are made anew.
  CHECK(adopted->measured() == block->measured());
  CHECK(adopted->bounds() == block->bounds());
  CHECK(adopted->checked_valid() == std::optional<bool>(true));
  CHECK(!read->checked_valid().has_value());
  CHECK(adopted->kept_edge_middles() == nullptr);
  CHECK(near(mass_properties(*read).volume, props.volume, 1e-9));
  const std::vector<EdgeMiddle> middles = edge_middles(*adopted);
  const std::vector<EdgeMiddle> read_middles = edge_middles(*read);
  CHECK(middles.size() == read_middles.size());
  for (std::size_t i = 0; i < middles.size() && i < read_middles.size(); ++i) {
    CHECK(middles[i].name == read_middles[i].name);
  }
}

// The faces of the shape without a surface.
int faces_without_surface(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    count += BRep_Tool::Surface(TopoDS::Face(it.Current()), location).IsNull() ? 1 : 0;
  }
  return count;
}

// A drawn body of B-spline faces scaled unevenly (mitcad#3047, GitHub
// #1038): the map goes through OCCT's GTransform (a cylinder beside it has
// no exact image), whose B-spline conversion rebuilt a B-spline face that
// carries a triangulation from the triangulation alone, without its
// surface, its edges' p-curves stored on no surface; the result was taken
// as a solid, and the view crashed on it. Scaled, every face keeps a
// surface, the result is a solid of its names with both pegs' seams found
// smooth and their volumes doubled, and the input still has its meshes and
// surfaces.
void test_uneven_scale_of_drawn_spline_body() {
  // A peg of radius 5, 10 high, its faces converted to B-splines, meshed
  // as the view meshes a body's display (outside any operation, with the
  // input check off, as test_moves_keep_meshes does).
  const ShapePtr peg = extrude("F2", {circle(1, 0, 0, 5)}, 0, 10);
  const ShapePtr spline = import_body(BRepBuilderAPI_NurbsConvert(peg->occt(), true).Shape(), "F3", 0);
  const bool checking = mitcad::geometry::input_checks_enabled();
  mitcad::geometry::enable_input_checks(false);
  BRepMesh_IncrementalMesh(spline->occt(), 0.01, false, 0.5, false);
  mitcad::geometry::enable_input_checks(checking);
  int splines = 0;
  for (TopExp_Explorer it(spline->occt(), TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    CHECK(!BRep_Tool::Triangulation(face, location).IsNull());
    splines += BRepAdaptor_Surface(face, false).GetType() == GeomAbs_BSplineSurface ? 1 : 0;
  }
  CHECK(splines >= 1);
  const std::vector<const Poly_Triangulation*> meshes = triangulations(spline->occt());
  const ShapePtr plain = extrude("F4", {circle(1, 20, 0, 5)}, 0, 10);
  const ShapePtr both = compound({spline.get(), plain.get()});

  Affine uneven;
  uneven.linear = {{{2, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr scaled = transform_shape(*both, uneven);
  CHECK(faces_without_surface(scaled->occt()) == 0);
  CHECK(body_kind(scaled->occt()) == BodyKind::Solid);
  CHECK(scaled->face_count() == both->face_count());
  for (int i = 0; i < spline->face_count(); ++i) {
    for (const std::string& name : spline->face_names(i)) {
      CHECK(faces_named(*scaled, name) == 1);
    }
  }
  CHECK(smooth_seams(scaled->occt(), scaled.get()).Extent() == 2);
  CHECK_NEAR_TOL(volume(*scaled), 2 * 2 * kPi * 25 * 10, 1e-4);

  // The input as it was: its faces' surfaces and meshes.
  CHECK(faces_without_surface(spline->occt()) == 0);
  CHECK(triangulations(spline->occt()) == meshes);
}

// Faces of a body's outside bound no pocket and no boss (mitcad#4409): the
// round side of a bar notched along its whole length opens over the bar's
// top, its bottom and the notch's two walls, and those faces, extended, do
// not close over it. The refusal says what Pattern Type Faces copies and
// what to use instead, not the kernel's terms; the bar is not changed.
void test_faces_of_the_outside_refused() {
  const ShapePtr bar = extrude("F2", {circle(1, 0, 0, 10)}, 0, 20);
  const ShapePtr long_cutter = extrude("F4", {rectangle(7, 8, -2, 4, 4)}, -1, 21);
  const BooleanResult notched = run(BooleanOp::Cut, bar, long_cutter);
  CHECK(notched.pieces.size() == 1);
  const ShapePtr with_notch = notched.pieces.at(0).shape;
  const double before = volume(*with_notch);
  const int faces = with_notch->face_count();
  const std::string round_side = mitcad::geometry::face_name("F2", "side", "c1");
  CHECK(faces_named(*with_notch, round_side) >= 1);
  CHECK(throws_with([&] { face_tool(*with_notch, {round_side}); },
                    "Pattern Type Faces copies the faces of a pocket or a boss; to copy another part "
                    "of a body's shape, use Pattern Type Features, or Pattern Type Bodies with "
                    "Operation Join where the command has it"));
  CHECK(near(volume(*with_notch), before));
  CHECK(with_notch->face_count() == faces);
}

// A pocket cut where a block's flat top meets a rounding tangent to it
// (mitcad#4476): its opening runs over the top and the rounding, which are
// tangent where the opening goes from the one to the other, so that the
// two, extended, do not cross and their removal cannot close it. The tool
// of the pocket's face is closed by the top and the rounding as the block
// had them, meeting along their edge. Mirrored, it cuts the same pocket on
// the other side.
void test_tools_of_faces_over_tangent_faces() {
  const double r = 5;
  const ShapePtr rounded = fillet("F3", *block(), {edge(end_cap("F2", 1), side("F2", 1, 2))}, r);
  CHECK(near(volume(*rounded), 60.0 * 40 * 20 - fillet_loss(r) * 60));
  // A ball whose centre lies on the edge between the top (z 20) and the
  // rounding (its axis at y 35, z 15); its poles and seam away from that edge.
  PrimitiveSpec ball;
  ball.feature = "F4";
  ball.kind = PrimitiveKind::Sphere;
  ball.a = 3;
  ball.frame.origin = gp_Pnt(20, 35, 20);
  ball.frame.x_axis = gp_Dir(0, 1, 0);
  ball.frame.y_axis = gp_Dir(-1, 0, 0);
  const BooleanResult cut = run(BooleanOp::Cut, rounded, primitive(ball));
  CHECK(cut.pieces.size() == 1);
  const ShapePtr with_pocket = cut.pieces.at(0).shape;
  const double removed = volume(*rounded) - volume(*with_pocket);
  // Less than half the ball: the rounding falls away below the top.
  CHECK(removed > 45.0 && removed < 2.0 / 3.0 * kPi * 27);
  std::vector<std::string> pocket;
  for (int i = 0; i < with_pocket->face_count(); ++i) {
    for (const std::string& name : with_pocket->face_names(i)) {
      if (name.rfind("F4:", 0) == 0) {
        pocket.push_back(name);
      }
    }
  }
  CHECK(!pocket.empty());
  const FaceTool tool = face_tool(*with_pocket, pocket);
  CHECK(!tool.material);
  CHECK(solids(*tool.tool).size() == 1);
  CHECK(near(volume(*tool.tool), removed, 1e-6));
  // The pocket's faces and one cap on each of the two faces.
  CHECK(tool.tool->face_count() == static_cast<int>(pocket.size()) + 2);
  CHECK(faces_named(*tool.tool, pocket.front()) == 1);
  // Mirrored across the plane x = 30: a second pocket at x 40.
  Affine mirror;
  mirror.linear = {{{-1.0, 0.0, 0.0}, {0.0, 1.0, 0.0}, {0.0, 0.0, 1.0}}};
  mirror.translation = {60.0, 0.0, 0.0};
  const ShapePtr copy = transform_shape(*tool.tool, mirror, "F9:inst1");
  const BooleanResult twice = run(BooleanOp::Cut, with_pocket, copy);
  CHECK(twice.pieces.size() == 1);
  CHECK(near(volume(*twice.pieces.at(0).shape), volume(*rounded) - 2 * removed, 1e-6));
  CHECK(faces_named(*twice.pieces.at(0).shape, "F9:inst1(" + pocket.front() + ")") == 1);
  CHECK(near(volume(*with_pocket), volume(*rounded) - removed));
}

// The radii of a shape's cylindrical faces; `others`: how many of its
// faces are neither cylinders nor planes.
std::vector<double> cylinder_radii(const Shape& shape, int& others) {
  std::vector<double> radii;
  others = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      radii.push_back(surface.Cylinder().Radius());
    } else if (surface.GetType() != GeomAbs_Plane) {
      ++others;
    }
  }
  return radii;
}

// A Size per Step across a pattern only (mitcad#5710) scales a cut's tool
// within the plane at right angles to its axis: its wall stays a cylinder,
// 4 × 0.9 mm across and as deep (3 mm), its discs planes, valid; cut from
// a 3 mm plate it opens both of the plate's faces (the plate's six faces
// and the wall). Stretched along its axis it stays a cylinder too; scaled
// unevenly across it, it is elliptic and goes through B-splines as before.
void test_scale_across_keeps_cylinders() {
  const ShapePtr tool = extrude("F3", {circle(5, 10, 10, 2)}, 0, 3);
  Affine across;
  across.linear = {{{0.9, 0.0, 0.0}, {0.0, 0.9, 0.0}, {0.0, 0.0, 1.0}}};
  across.translation = {1.0, 1.0, 0.0};
  const ShapePtr scaled = transform_shape(*tool, across, "F9:inst1");
  CHECK(BRepCheck_Analyzer(scaled->occt()).IsValid());
  int others = 0;
  const std::vector<double> radii = cylinder_radii(*scaled, others);
  CHECK(others == 0);
  CHECK(radii.size() == 1 && near(radii.front(), 1.8, 1e-9));
  CHECK_NEAR(volume(*scaled), kPi * 1.8 * 1.8 * 3);
  CHECK(box_is(*scaled, 8.2, 8.2, 0, 11.8, 11.8, 3));
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 20, 20)}, 0, 3);
  const BooleanResult cut = run(BooleanOp::Cut, plate, scaled);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() == 1) {
    const Shape& opened = *cut.pieces.at(0).shape;
    CHECK_NEAR(volume(opened), 1200 - kPi * 1.8 * 1.8 * 3);
    CHECK(opened.face_count() == 7);
  }

  Affine longer;
  longer.linear = {{{1.0, 0.0, 0.0}, {0.0, 1.0, 0.0}, {0.0, 0.0, 2.0}}};
  const ShapePtr stretched = transform_shape(*tool, longer);
  CHECK(BRepCheck_Analyzer(stretched->occt()).IsValid());
  const std::vector<double> kept = cylinder_radii(*stretched, others);
  CHECK(others == 0);
  CHECK(kept.size() == 1 && near(kept.front(), 2.0, 1e-9));
  CHECK_NEAR(volume(*stretched), kPi * 4 * 6);

  Affine uneven;
  uneven.linear = {{{0.9, 0.0, 0.0}, {0.0, 0.8, 0.0}, {0.0, 0.0, 1.0}}};
  const ShapePtr elliptic = transform_shape(*tool, uneven);
  CHECK(BRepCheck_Analyzer(elliptic->occt()).IsValid());
  CHECK(cylinder_radii(*elliptic, others).empty());
  CHECK(others >= 1);
  CHECK_NEAR_TOL(volume(*elliptic), kPi * 4 * 0.72 * 3, 1e-4);
}

} // namespace

void transform_tests() {
  test_moves_keep_or_rename_faces();
  test_carried_names_of_a_copy();
  test_rigid_copies_share_measures();
  test_mirrors_and_scales();
  test_flattened_spheres();
  test_plate_with_flattened_spheres();
  test_plate_with_38_flattened_spheres();
  test_mesh_bodies_move();
  test_mesh_bodies_keep_texture_coordinates();
  test_moves_keep_meshes();
  test_invalid_bodies_move();
  test_mesh_bodies_refused();
  test_unions_keep_names();
  test_tools_of_faces();
  test_tools_of_faces_on_a_round_body();
  test_primitives_name_their_faces();
  test_adopted_bodies_are_their_data_read();
  test_lettering_scales_keep_planes();
  test_uneven_scale_of_drawn_spline_body();
  test_faces_of_the_outside_refused();
  test_tools_of_faces_over_tangent_faces();
  test_scale_across_keeps_cylinders();
}

} // namespace test
