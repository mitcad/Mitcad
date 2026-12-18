// SPDX-License-Identifier: MIT
// The faces a run of features made (face_copy.hpp): a pin on a plate with a
// rounding at its foot, where the fillet leaves the plate tangentially, and
// a rounding on its top; a hole with a chamfer on its rim. The material
// the features added or removed, moved to other places and joined to or cut
// from the body there, gives the body the features' faces give: the foot
// roundings stay tangent to the plate, no rounding is worked out again.

#include <algorithm>
#include <cmath>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineSurface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/face_copy.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The circular edges at height z of a shape.
std::vector<TopoDS_Edge> circles_at(const TopoDS_Shape& shape, double z) {
  std::vector<TopoDS_Edge> found;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Location().Z() - z) < 1e-6) {
      found.push_back(edge);
    }
  }
  return found;
}

// A copy of the shape's B-rep, for OCCT's own operations (they write into
// their inputs' sub-shapes, which the library's shapes must not see).
TopoDS_Shape copy_of(const Shape& shape) { return BRepBuilderAPI_Copy(shape.occt()).Shape(); }

// A 60 x 40 x 5 plate.
Shape plate() { return Shape(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 5)).Shape()); }

// The plate with a pin of radius 4 and height 10 at (10, 10): a rounding of
// radius 1 at its foot and of 0.5 on its top.
Shape pinned(const Shape& base) {
  const TopoDS_Shape pin = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10, 10, 5), gp_Dir(0, 0, 1)), 4, 10).Shape();
  const TopoDS_Shape joined = BRepAlgoAPI_Fuse(copy_of(base), pin).Shape();
  BRepFilletAPI_MakeFillet fillet(joined);
  for (const TopoDS_Edge& edge : circles_at(joined, 5)) {
    fillet.Add(1.0, edge);
  }
  for (const TopoDS_Edge& edge : circles_at(joined, 15)) {
    fillet.Add(0.5, edge);
  }
  fillet.Build();
  CHECK(fillet.IsDone());
  return Shape(fillet.Shape());
}

// The plate with a hole of radius 3 through it at (10, 10) and a chamfer of
// 1 mm on its rim.
Shape drilled(const Shape& base) {
  const TopoDS_Shape tool = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10, 10, -1), gp_Dir(0, 0, 1)), 3, 7).Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(copy_of(base), tool).Shape();
  BRepFilletAPI_MakeChamfer chamfer(cut);
  for (const TopoDS_Edge& edge : circles_at(cut, 5)) {
    chamfer.Add(1.0, edge);
  }
  chamfer.Build();
  CHECK(chamfer.IsDone());
  return Shape(chamfer.Shape());
}

ShapePtr moved(const Shape& shape, double dx, double dy, const char* name) {
  Affine map;
  map.translation = {dx, dy, 0};
  return transform_shape(shape, map, name);
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

void test_added_material_is_the_pin_with_its_roundings() {
  const Shape before = plate();
  const Shape after = pinned(before);
  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.removed.empty());
  CHECK(changes.added.size() == 1);
  if (changes.added.size() != 1) {
    return;
  }
  const Shape& pin = *changes.added.front().solid;
  CHECK_NEAR(volume(pin), volume(after) - volume(before));
  CHECK(valid(pin));
  const BoundingBox box = bounding_box(pin);
  CHECK(near(box.min.Z(), 5.0, 1e-6) && near(box.max.Z(), 15.0, 1e-6));
  // The foot's rounding runs out 1 mm beyond the pin's side.
  CHECK(near(box.min.X(), 10.0 - 5.0, 1e-6) && near(box.max.X(), 10.0 + 5.0, 1e-6));

  // The pin and its roundings at two more places, joined to the body that
  // has the first: the body's faces gain the pin's four, twice.
  const ShapePtr second = moved(pin, 20, 0, "F9:inst1");
  const ShapePtr third = moved(pin, 40, 0, "F9:inst2");
  const ShapePtr both = unite({second.get(), third.get()});
  const BooleanResult joined = boolean(BooleanOp::Join, {&after}, *both);
  CHECK(joined.touched == std::vector<bool>{true});
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const Shape& result = *joined.pieces.front().shape;
  CHECK(valid(result));
  CHECK_NEAR(volume(result), volume(after) + 2.0 * volume(pin));
  CHECK(result.face_count() == after.face_count() + 8);
}

// The plate with a groove along y over x 28..34, 3 mm deep: nothing of the
// plate's top lies there.
Shape grooved(const Shape& base) {
  const TopoDS_Shape groove = BRepPrimAPI_MakeBox(gp_Pnt(28, -1, 2), gp_Pnt(34, 41, 6)).Shape();
  return Shape(BRepAlgoAPI_Cut(copy_of(base), groove).Shape());
}

// The volume of a shape inside the box.
double volume_within(const Shape& shape, double x0, double x1) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x0, -10, -10), gp_Pnt(x1, 50, 30)).Shape();
  return volume(Shape(BRepAlgoAPI_Common(copy_of(shape), box).Shape()));
}

void test_a_copy_stands_on_the_faces_under_its_seam() {
  const Shape before = plate();
  const Shape after = pinned(before);
  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.added.size() == 1);
  if (changes.added.size() != 1) {
    return;
  }
  const AddedMaterial& pin = changes.added.front();
  // The seam is the disc where the foot's rounding ends on the plate.
  CHECK(pin.seam != nullptr);
  if (!pin.seam) {
    return;
  }
  CHECK(pin.seam->face_count() == 1);
  CHECK_NEAR_TOL(mass_properties(*pin.seam).area, kPi * 25.0, 1e-6);

  const Shape body = grooved(plate());
  // The pin at x = 10 stands on the plate; at x = 30 its seam (x 25..35)
  // is over the groove (x 28..34); at x = 31 (x 26..36) it lies over the
  // groove too, and at x = 80 off the plate.
  const auto copy = [&](double dx) { return moved(*pin.solid, dx, 0, ""); };
  const auto seam = [&](double dx) { return moved(*pin.seam, dx, 0, ""); };
  const std::vector<ShapePtr> solids = {copy(0), copy(20), copy(40), copy(70)};
  const std::vector<ShapePtr> seams = {seam(0), seam(20), seam(40), seam(70)};
  const std::vector<ShapePtr> stands = supported_copies(body, solids, seams);
  CHECK(stands.size() == 4);
  if (stands.size() != 4) {
    return;
  }
  // x = 10: all of it.
  CHECK(stands[0] != nullptr);
  if (stands[0]) {
    CHECK_NEAR(volume(*stands[0]), volume(*pin.solid));
  }
  // x = 30: only what is over the plate's top, x 25..28 and 34..35.
  CHECK(stands[1] != nullptr);
  if (stands[1]) {
    const double whole = volume(*solids[1]);
    const double over_plate = volume_within(*solids[1], 0, 28) + volume_within(*solids[1], 34, 100);
    CHECK(over_plate < whole);
    CHECK_NEAR_TOL(volume(*stands[1]), over_plate, 1e-6);
    CHECK(valid(*stands[1]));
    const BoundingBox box = bounding_box(*stands[1]);
    CHECK(near(box.min.X(), 25.0, 1e-6) && near(box.max.X(), 35.0, 1e-6));
  }
  // x = 50: wholly on the plate again.
  CHECK(stands[2] != nullptr);
  if (stands[2]) {
    CHECK_NEAR(volume(*stands[2]), volume(*pin.solid));
  }
  // x = 80: nothing under it.
  CHECK(stands[3] == nullptr);
}

void test_removed_material_is_the_hole_with_its_chamfer() {
  const Shape before = plate();
  const Shape after = drilled(before);
  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.added.empty());
  CHECK(changes.removed.size() == 1);
  if (changes.removed.size() != 1) {
    return;
  }
  const Shape& hole = *changes.removed.front();
  CHECK_NEAR(volume(hole), volume(before) - volume(after));
  CHECK(valid(hole));

  const ShapePtr second = moved(hole, 20, 0, "F9:inst1");
  const ShapePtr third = moved(hole, 40, 0, "F9:inst2");
  const ShapePtr both = unite({second.get(), third.get()});
  const BooleanResult cut = boolean(BooleanOp::Cut, {&after}, *both);
  CHECK(cut.touched == std::vector<bool>{true});
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const Shape& result = *cut.pieces.front().shape;
  CHECK(valid(result));
  CHECK_NEAR(volume(result), volume(after) - 2.0 * volume(hole));
  // Three holes with their chamfers: the plate's six faces, a wall and a
  // bevel each.
  CHECK(result.face_count() == 6 + 3 * 2);
}

void test_nothing_changed() {
  const Shape before = plate();
  const Shape after = pinned(before);
  const FeatureChanges same = feature_changes(after, after);
  CHECK(same.added.empty() && same.removed.empty());
}

double area_of_face(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// How many faces of `shape` have the area, to the integrals' noise (1e-7;
// a rounding cut out of the body only to the kernel's tolerance was 9e-5
// smaller).
int faces_of_area(const Shape& shape, double area) {
  int found = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (std::abs(area_of_face(shape.face(i)) - area) <= 1e-7 * std::max(1.0, area)) {
      ++found;
    }
  }
  return found;
}

// (mitcad#3815) The added material is the features' own faces: every face
// of the pin but the disc it stands on has the area of a face of `after`
// exactly (the foot's rounding, which leaves the plate tangentially, too),
// and the disc is the hole the pin left in the plate's top.
void test_added_material_is_the_features_own_faces() {
  const Shape before = plate();
  const Shape after = pinned(before);
  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.added.size() == 1);
  if (changes.added.size() != 1) {
    return;
  }
  const Shape& pin = *changes.added.front().solid;
  CHECK(valid(pin));
  int own = 0;
  int disc = 0;
  for (int i = 0; i < pin.face_count(); ++i) {
    const double area = area_of_face(pin.face(i));
    if (faces_of_area(after, area) == 1) {
      ++own;
    } else if (std::abs(area - kPi * 25.0) <= 1e-6 * kPi * 25.0) {
      ++disc;
    }
  }
  CHECK(disc == 1);
  CHECK(own == pin.face_count() - 1);
}

// (mitcad#3815) Copies of the pin glued onto the body that has the first:
// the body's faces gain the pin's four, twice, each copy's face with the
// area of the pin's (the foot's roundings as the features made them), and
// the volumes add up. A tool that reaches into the body is not glued.
void test_copies_glued_onto_the_body() {
  const Shape before = plate();
  const Shape after = pinned(before);
  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.added.size() == 1);
  if (changes.added.size() != 1) {
    return;
  }
  const Shape& pin = *changes.added.front().solid;
  const ShapePtr second = moved(pin, 20, 0, "F9:inst1");
  const ShapePtr third = moved(pin, 40, 0, "F9:inst2");
  const ShapePtr both = unite({second.get(), third.get()});
  const std::optional<BooleanResult> glued = glued_join(after, *both);
  CHECK(glued.has_value());
  if (!glued || glued->pieces.size() != 1) {
    CHECK(false);
    return;
  }
  CHECK(glued->touched == std::vector<bool>{true});
  const Shape& result = *glued->pieces.front().shape;
  CHECK(valid(result));
  CHECK_NEAR(volume(result), volume(after) + 2.0 * volume(pin));
  CHECK(result.face_count() == after.face_count() + 8);
  for (int i = 0; i < pin.face_count(); ++i) {
    const double area = area_of_face(pin.face(i));
    if (faces_of_area(after, area) == 1) {
      // The pin's own face and its two copies'.
      CHECK(faces_of_area(result, area) == 3);
    }
  }
  // Sunk 2 mm into the plate: material in common, not glued.
  const Shape sunk(BRepPrimAPI_MakeBox(gp_Pnt(50, 30, 3), gp_Pnt(55, 35, 8)).Shape());
  CHECK(!glued_join(after, sunk).has_value());
}

void test_a_hole_filled_adds_material() {
  // The bodies the other way round: the hole's material is what `after`
  // has more, nothing is removed.
  const Shape before = drilled(plate());
  const Shape after = plate();
  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.removed.empty());
  CHECK(changes.added.size() == 1);
}

// Whether a face lies on a rational B-spline surface (a rounding's, or a
// cylinder's made one by BRepBuilderAPI_NurbsConvert).
bool on_rational_spline(const TopoDS_Shape& face) {
  TopLoc_Location location;
  const occ::handle<Geom_BSplineSurface> spline =
      occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(face), location));
  return !spline.IsNull() && (spline->IsURational() || spline->IsVRational());
}

// The faces of the shape on rational B-spline surfaces.
std::vector<int> rational_faces(const Shape& shape) {
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (on_rational_spline(shape.face(i))) {
      found.push_back(i);
    }
  }
  return found;
}

// A half cylinder of radius 5 about the z axis between heights z0 and z1,
// its side a rational B-spline surface of its own (each call converts the
// cylinder again: two calls give two copies of one surface).
TopoDS_Shape spline_half_cylinder(double z0, double z1) {
  const TopoDS_Shape half = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -1), gp_Dir(0, 0, 1)), 5, 12, kPi).Shape();
  const TopoDS_Shape spline = BRepBuilderAPI_NurbsConvert(half).Shape();
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-6, -6, z0), gp_Pnt(6, 6, z1)).Shape();
  return BRepAlgoAPI_Common(spline, box).Shape();
}

// (mitcad#5153) A body whose side is two faces on copies of one rational
// B-spline surface, named as two pieces of one face, after copies whose
// faces hold that face's name twice: the pieces are joined into the one
// face, named as it, and nothing else changes. Where the copies hold the
// name once, nothing is joined.
void test_pieces_of_one_face_joined() {
  const TopoDS_Shape lower = spline_half_cylinder(0, 5);
  const TopoDS_Shape upper = spline_half_cylinder(5, 10);
  const TopoDS_Shape fused = BRepAlgoAPI_Fuse(lower, upper).Shape();
  const std::string side = "F9:inst1(F1:side)";
  const auto tool = [&side](const TopoDS_Shape& shape) {
    std::vector<Shape::NamedFace> named;
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      if (on_rational_spline(it.Current())) {
        named.push_back({it.Current(), {side}});
      }
    }
    return std::make_shared<Shape>(shape, named);
  };
  std::vector<Shape::NamedFace> named;
  int pieces = 0;
  int others = 0;
  double side_area = 0.0;
  for (TopExp_Explorer it(fused, TopAbs_FACE); it.More(); it.Next()) {
    if (on_rational_spline(it.Current())) {
      named.push_back({it.Current(), {side + "#" + std::to_string(pieces++)}});
      side_area += area_of_face(it.Current());
    } else {
      named.push_back({it.Current(), {"F9:f" + std::to_string(others++)}});
    }
  }
  CHECK(pieces == 2);
  const Shape body(fused, named);
  CHECK(rational_faces(body).size() == 2);

  const ShapePtr joined = join_copied_pieces(body, {tool(lower), tool(upper)});
  CHECK(joined != nullptr);
  if (!joined) {
    return;
  }
  CHECK(valid(*joined));
  CHECK(joined->face_count() == body.face_count() - 1);
  CHECK_NEAR(volume(*joined), volume(body));
  const std::vector<int> sides = rational_faces(*joined);
  CHECK(sides.size() == 1);
  if (sides.size() == 1) {
    CHECK(joined->face_names(sides.front()) == NameList{side});
    CHECK_NEAR_TOL(area_of_face(joined->face(sides.front())), side_area, 1e-6);
  }
  // The other faces keep their names.
  for (int k = 0; k < others; ++k) {
    const std::string name = "F9:f" + std::to_string(k);
    int holders = 0;
    for (int i = 0; i < joined->face_count(); ++i) {
      const NameList& names = joined->face_names(i);
      holders += std::count(names.begin(), names.end(), name) > 0 ? 1 : 0;
    }
    CHECK(holders == 1);
  }

  // The copies hold the side's name once: no face of theirs is in pieces.
  CHECK(join_copied_pieces(body, {tool(lower)}) == nullptr);
}

// (mitcad#5153) A 50 x 10 x 10 bar (before) whose first 20 mm get a
// crowned top (after): a cylinder of radius 50.5 about the line x = 10,
// z = -40 along y, its side a rational B-spline surface, 10.5 high at
// x = 10 and under the bar's top (z = 10) within 2.9 mm of x = 0 and of
// x = 20. The crown crosses the bar's top: its middle bounds the material
// it adds, its ends the material it removes, so feature_changes gives its
// face in three pieces, one to the added solid and one to each removed
// one, each named as the crown's face. Copied 25 mm along x (the removed
// material cut, the added joined) the crown's copy comes back in three
// faces, which join_copied_pieces joins into one with the crown's area.
void test_a_face_split_between_added_and_removed_material() {
  const Shape before(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(50, 10, 10)).Shape());
  const TopoDS_Shape wedge =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10, -1, -40), gp_Dir(0, 1, 0), gp_Dir(-1, 0, 1)), 50.5, 12, kPi / 2)
          .Shape();
  const TopoDS_Shape drum = BRepBuilderAPI_NurbsConvert(wedge).Shape();
  const TopoDS_Shape crown =
      BRepAlgoAPI_Common(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(20, 10, 12)).Shape(), drum).Shape();
  const Shape head(BRepPrimAPI_MakeBox(gp_Pnt(-1, -1, -1), gp_Pnt(20, 11, 13)).Shape());
  const BooleanResult rest = boolean(BooleanOp::Cut, {&before}, head);
  CHECK(rest.pieces.size() == 1);
  if (rest.pieces.size() != 1) {
    return;
  }
  const BooleanResult crowned = boolean(BooleanOp::Join, {rest.pieces.front().shape.get()}, Shape(crown));
  CHECK(crowned.pieces.size() == 1);
  if (crowned.pieces.size() != 1) {
    return;
  }
  // `after` with every face named.
  const Shape& raw = *crowned.pieces.front().shape;
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < raw.face_count(); ++i) {
    named.push_back({raw.face(i), {"F1:f" + std::to_string(i)}});
  }
  const Shape after(raw.occt(), named);
  const std::vector<int> tops = rational_faces(after);
  CHECK(tops.size() == 1);
  if (tops.size() != 1) {
    return;
  }
  const std::string top = after.face_names(tops.front()).front();
  const double top_area = area_of_face(after.face(tops.front()));

  const FeatureChanges changes = feature_changes(before, after);
  CHECK(changes.added.size() == 1);
  CHECK(changes.removed.size() == 2);
  if (changes.added.size() != 1 || changes.removed.size() != 2) {
    return;
  }
  // Each piece of the crown is named as the crown's face.
  const auto holds_top = [&top](const Shape& piece) {
    int found = 0;
    for (const int i : rational_faces(piece)) {
      found += piece.face_names(i) == NameList{top} ? 1 : 0;
    }
    return found;
  };
  CHECK(holds_top(*changes.added.front().solid) == 1);
  CHECK(holds_top(*changes.removed[0]) == 1);
  CHECK(holds_top(*changes.removed[1]) == 1);

  const ShapePtr hump = moved(*changes.added.front().solid, 25, 0, "F9:inst1");
  const ShapePtr left = moved(*changes.removed[0], 25, 0, "F9:inst1");
  const ShapePtr right = moved(*changes.removed[1], 25, 0, "F9:inst1");
  const ShapePtr ends = unite({left.get(), right.get()});
  const BooleanResult cut = boolean(BooleanOp::Cut, {&after}, *ends);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const BooleanResult copied = boolean(BooleanOp::Join, {cut.pieces.front().shape.get()}, *hump);
  CHECK(copied.pieces.size() == 1);
  if (copied.pieces.size() != 1) {
    return;
  }
  const Shape& body = *copied.pieces.front().shape;
  // The crown and its copy's three pieces, which the booleans leave apart.
  CHECK(rational_faces(body).size() == 4);

  const ShapePtr whole = join_copied_pieces(body, {ends, hump});
  CHECK(whole != nullptr);
  if (!whole) {
    return;
  }
  CHECK(valid(*whole));
  CHECK_NEAR(volume(*whole), volume(body));
  CHECK(whole->face_count() == body.face_count() - 2);
  const std::vector<int> crowns = rational_faces(*whole);
  CHECK(crowns.size() == 2);
  int copies = 0;
  for (const int i : crowns) {
    CHECK_NEAR_TOL(area_of_face(whole->face(i)), top_area, 1e-6);
    copies += whole->face_names(i) == NameList{"F9:inst1(" + top + ")"} ? 1 : 0;
  }
  CHECK(copies == 1);
}

} // namespace

void face_copy_tests() {
  guarded("face copy: added", test_added_material_is_the_pin_with_its_roundings);
  guarded("face copy: standing on faces", test_a_copy_stands_on_the_faces_under_its_seam);
  guarded("face copy: removed", test_removed_material_is_the_hole_with_its_chamfer);
  guarded("face copy: nothing changed", test_nothing_changed);
  guarded("face copy: a hole filled", test_a_hole_filled_adds_material);
  guarded("face copy: added of the features' own faces", test_added_material_is_the_features_own_faces);
  guarded("face copy: copies glued", test_copies_glued_onto_the_body);
  guarded("face copy: pieces of one face joined", test_pieces_of_one_face_joined);
  guarded("face copy: a face split between added and removed material",
          test_a_face_split_between_added_and_removed_material);
}

} // namespace test
