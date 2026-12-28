// SPDX-License-Identifier: MIT
// 3D annotations in STEP AP242 files (mitcad#7236): every kind written and
// read back with its value, tolerance, letter, order and the face or edge
// it is on, in millimetres and in inches; a part placed twice with its own
// annotations at each place; what is not written; a file without
// annotations as before; and public AP242 files of other programs, whose
// own published counts are met: the MBE PMI validation test cases of NIST
// (National Institute of Standards and Technology), a work of the United
// States government in the public domain, which asks to be named as the
// source. The files are not in the repository.
// Usage: test_geometry_base step_annotations <directory> <group>
// (kinds, tree, files; one ctest geometry.io.annotations_<group> each).

#include "mitcad/io/exchange.hpp"
#include "mitcad/io/step_annotation.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <optional>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"

namespace {

using mitcad::io::Body;
using mitcad::io::StepAnnotation;
using mitcad::io::StepAnnotationKind;
using mitcad::io::StepDatumReference;
using mitcad::io::StepPick;
using mitcad::io::StepTolerance;
using mitcad::io::StepTree;
using mitcad::io::StepUnwritten;

int failures = 0;

void check(bool condition, const std::string& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_step_annotations.cpp:%d: check failed: %s\n", line, what.c_str());
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_OF(expr, name) check((expr), std::string(name) + ": " #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

bool close_to(double a, double b, double tolerance = 1e-9) { return std::abs(a - b) <= tolerance; }

TopAbs_ShapeEnum type_of(StepPick::Of of) {
  return of == StepPick::Of::Face ? TopAbs_FACE : of == StepPick::Of::Edge ? TopAbs_EDGE : TopAbs_VERTEX;
}

// The middle of a face or an edge.
gp_Pnt middle(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  if (shape.ShapeType() == TopAbs_FACE) {
    BRepGProp::SurfaceProperties(shape, properties);
  } else {
    BRepGProp::LinearProperties(shape, properties);
  }
  return properties.CentreOfMass();
}

gp_Pnt middle(const std::vector<Body>& bodies, const StepPick& pick) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(bodies.at(pick.body).shape, type_of(pick.of), all);
  return middle(all(static_cast<int>(pick.index) + 1));
}

// The face or the edge of a body whose middle is there.
StepPick pick_at(const TopoDS_Shape& shape, StepPick::Of of, const gp_Pnt& at, std::size_t body = 0) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, type_of(of), all);
  for (int i = 1; i <= all.Extent(); ++i) {
    if (middle(all(i)).Distance(at) < 1e-6) {
      return StepPick{body, of, static_cast<std::size_t>(i - 1)};
    }
  }
  check(false, "no face or edge is there", __LINE__);
  return StepPick{body, of, 0};
}

// A 40 x 20 x 10 plate with a hole of 10 mm through its middle.
TopoDS_Shape plate() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(40.0, 20.0, 10.0).Shape();
  const TopoDS_Shape drill =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.0, 10.0, -1.0), gp_Dir(0.0, 0.0, 1.0)), 5.0, 12.0).Shape();
  return BRepAlgoAPI_Cut(box, drill).Shape();
}

StepTolerance tolerance(StepTolerance::Form form, double upper, double lower) {
  StepTolerance out;
  out.form = form;
  out.upper = upper;
  out.lower = lower;
  return out;
}

StepAnnotation made(StepAnnotationKind kind, const std::string& name, std::vector<StepPick> a,
                    std::vector<StepPick> b = {}) {
  StepAnnotation out;
  out.kind = kind;
  out.name = name;
  out.a = std::move(a);
  out.b = std::move(b);
  // A square above the plate as its picture.
  out.picture.origin = {0.0, 0.0, 15.0};
  out.picture.lines = {{{0.0, 0.0, 15.0}, {5.0, 0.0, 15.0}, {5.0, 5.0, 15.0}, {0.0, 5.0, 15.0}, {0.0, 0.0, 15.0}}};
  return out;
}

const char* const kCharacteristics[] = {
    "straightness", "flatness",    "circularity", "cylindricity",  "line_profile", "surface_profile", "parallelism",
    "perpendicularity", "angularity", "position", "concentricity", "symmetry",     "circular_runout", "total_runout"};

// One annotation of every kind on the plate, and a frame of every
// characteristic.
std::vector<StepAnnotation> every_kind(const TopoDS_Shape& shape) {
  using Kind = StepAnnotationKind;
  using Form = StepTolerance::Form;
  using Of = StepPick::Of;
  const StepPick bottom = pick_at(shape, Of::Face, gp_Pnt(20.0, 10.0, 0.0));
  const StepPick top = pick_at(shape, Of::Face, gp_Pnt(20.0, 10.0, 10.0));
  const StepPick left = pick_at(shape, Of::Face, gp_Pnt(0.0, 10.0, 5.0));
  const StepPick right = pick_at(shape, Of::Face, gp_Pnt(40.0, 10.0, 5.0));
  const StepPick wall = pick_at(shape, Of::Face, gp_Pnt(20.0, 10.0, 5.0));
  const StepPick edge = pick_at(shape, Of::Edge, gp_Pnt(20.0, 0.0, 10.0));
  std::vector<StepAnnotation> out;

  StepAnnotation height = made(Kind::Distance, "Height", {top}, {bottom});
  height.value = 10.0;
  height.decimals = 2;
  height.measure = "offset";
  height.before = "2x";
  height.text = "TYP";
  height.tolerance = tolerance(Form::Deviations, 0.2, -0.1);
  out.push_back(height);
  // Both deviations above the value, as the two sizes.
  StepAnnotation width = made(Kind::Distance, "Width", {right}, {left});
  width.value = 40.0;
  width.tolerance = tolerance(Form::Limits, 0.3, 0.1);
  out.push_back(width);
  StepAnnotation words = made(Kind::Distance, "Words", {right}, {left});
  words.value = 40.0;
  words.replace = "see the table";
  out.push_back(words);
  StepAnnotation bore = made(Kind::Diameter, "Bore", {wall});
  bore.value = 10.0;
  bore.tolerance = tolerance(Form::Fit, 0.015, 0.0);
  bore.tolerance.has_deviations = true;
  bore.tolerance.hole = true;
  bore.tolerance.variance = "H";
  bore.tolerance.grade = "7";
  out.push_back(bore);
  StepAnnotation radius = made(Kind::Radius, "Wall radius", {wall});
  radius.value = 5.0;
  radius.tolerance = tolerance(Form::Deviations, 0.05, -0.05);
  out.push_back(radius);
  StepAnnotation square = made(Kind::Angle, "Square", {top}, {left});
  square.value = kPi / 2.0;
  square.tolerance = tolerance(Form::Deviations, 0.5 * kPi / 180.0, -0.25 * kPi / 180.0);
  out.push_back(square);
  StepAnnotation depth = made(Kind::Distance, "Bore depth", {wall});
  depth.value = 10.0;
  depth.measure = "depth";
  out.push_back(depth);
  StepAnnotation note = made(Kind::Note, "Note1", {edge});
  // (Letters outside ASCII and a line break.)
  note.text = "Deburr \xC3\x98 0.2 \xC2\xB0\nall edges";
  out.push_back(note);
  StepAnnotation a = made(Kind::Datum, "DatumA", {bottom});
  a.letter = "A";
  out.push_back(a);
  StepAnnotation b = made(Kind::Datum, "DatumB", {wall});
  b.letter = "B";
  out.push_back(b);
  // Under the bore, with every part a frame has: the datums in an order
  // that is not the letters', one with a condition of its own.
  StepAnnotation position = made(Kind::Frame, "Bore position", {wall});
  position.on = 3;
  position.frame.characteristic = "position";
  position.frame.value = 0.1;
  position.frame.diameter = true;
  position.frame.condition = 'M';
  position.frame.datums = {StepDatumReference{"B", 'M'}, StepDatumReference{"A", 0}};
  out.push_back(position);
  for (const char* const key : kCharacteristics) {
    const std::string characteristic = key;
    StepAnnotation frame = made(Kind::Frame, characteristic, {top});
    frame.frame.characteristic = characteristic;
    frame.frame.value = 0.05;
    const bool form = characteristic == "straightness" || characteristic == "flatness" ||
                      characteristic == "circularity" || characteristic == "cylindricity";
    if (!form) {
      frame.frame.datums = {StepDatumReference{"A", 0}};
    }
    // A condition without a datum, and the least material one.
    if (characteristic == "straightness") {
      frame.frame.condition = 'M';
    } else if (characteristic == "perpendicularity") {
      frame.frame.condition = 'L';
    }
    out.push_back(frame);
  }
  return out;
}

const StepAnnotation* named(const std::vector<StepAnnotation>& all, const std::string& name) {
  const auto found = std::find_if(all.begin(), all.end(), [&](const StepAnnotation& a) { return a.name == name; });
  return found == all.end() ? nullptr : &*found;
}

// Whether the picks of one side are the same faces and edges, `up` higher
// where the second's part is placed there.
bool same_side(const std::vector<StepPick>& one, const std::vector<Body>& on, const std::vector<StepPick>& two,
               const std::vector<Body>& there, double up) {
  if (one.size() != two.size()) {
    return false;
  }
  for (std::size_t i = 0; i < one.size(); ++i) {
    gp_Pnt at = middle(on, one[i]);
    at.SetZ(at.Z() + up);
    if (one[i].of != two[i].of || middle(there, two[i]).Distance(at) > 1e-4) {
      return false;
    }
  }
  return true;
}

void check_same(const std::vector<StepAnnotation>& given, const std::vector<Body>& on,
                const std::vector<StepAnnotation>& read, const std::vector<Body>& there, bool millimetres,
                double up = 0.0) {
  CHECK(read.size() == given.size());
  for (const StepAnnotation& one : given) {
    const StepAnnotation* two = named(read, one.name);
    CHECK_OF(two != nullptr, one.name);
    if (two == nullptr) {
      continue;
    }
    CHECK_OF(two->kind == one.kind, one.name);
    CHECK_OF(same_side(one.a, on, two->a, there, up), one.name);
    CHECK_OF(same_side(one.b, on, two->b, there, up), one.name);
    CHECK_OF(close_to(two->value, one.value), one.name);
    CHECK_OF(two->nominal, one.name);
    CHECK_OF(two->measure == one.measure, one.name);
    // Decimals are of millimetres.
    CHECK_OF(two->decimals == (millimetres ? one.decimals : std::nullopt), one.name);
    CHECK_OF(two->tolerance.form == one.tolerance.form, one.name);
    CHECK_OF(close_to(two->tolerance.upper, one.tolerance.upper), one.name);
    CHECK_OF(close_to(two->tolerance.lower, one.tolerance.lower), one.name);
    CHECK_OF(two->tolerance.has_deviations == one.tolerance.has_deviations, one.name);
    CHECK_OF(two->tolerance.hole == one.tolerance.hole, one.name);
    CHECK_OF(two->tolerance.variance == one.tolerance.variance, one.name);
    CHECK_OF(two->tolerance.grade == one.tolerance.grade, one.name);
    CHECK_OF(two->text == one.text, one.name);
    CHECK_OF(two->before == one.before, one.name);
    CHECK_OF(two->replace == one.replace, one.name);
    CHECK_OF(two->letter == one.letter, one.name);
    CHECK_OF(two->frame.characteristic == one.frame.characteristic, one.name);
    CHECK_OF(close_to(two->frame.value, one.frame.value), one.name);
    CHECK_OF(two->frame.diameter == one.frame.diameter, one.name);
    CHECK_OF(two->frame.condition == one.frame.condition, one.name);
    CHECK_OF(two->frame.datums.size() == one.frame.datums.size(), one.name);
    for (std::size_t i = 0; i < std::min(two->frame.datums.size(), one.frame.datums.size()); ++i) {
      CHECK_OF(two->frame.datums[i].letter == one.frame.datums[i].letter, one.name);
      CHECK_OF(two->frame.datums[i].condition == one.frame.datums[i].condition, one.name);
    }
    CHECK_OF(two->on.has_value() == one.on.has_value(), one.name);
    if (two->on && one.on) {
      CHECK_OF(read.at(*two->on).name == given.at(*one.on).name, one.name);
    }
  }
}

std::string read_text(const std::string& path) {
  std::ifstream file(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
}

// The entities of a type that a file has.
int count(const std::string& text, const std::string& type) {
  const std::string head = "= " + type + "(";
  int found = 0;
  for (std::size_t at = text.find(head); at != std::string::npos; at = text.find(head, at + 1)) {
    ++found;
  }
  return found;
}

// Every kind out and back in millimetres and in inches, and the names of
// the entities in the file.
void test_kinds(const std::string& dir) {
  const std::vector<Body> bodies = {Body{"Plate", plate(), std::nullopt, {}, {}}};
  const std::vector<StepAnnotation> annotations = every_kind(bodies.front().shape);
  StepTree tree;
  tree.definitions.resize(1);
  tree.definitions[0].bodies = bodies;
  tree.definitions[0].annotations = annotations;
  mitcad::io::StepView view;
  view.name = "Front";
  view.eye = {20.0, -200.0, 5.0};
  view.target = {20.0, 0.0, 5.0};
  view.up = {0.0, 0.0, 1.0};
  view.height = 60.0;
  view.annotations = {0, 3};
  tree.views = {view};
  for (const auto unit : {mitcad::io::LengthUnit::Millimeter, mitcad::io::LengthUnit::Inch}) {
    const bool millimetres = unit == mitcad::io::LengthUnit::Millimeter;
    const std::string path = dir + (millimetres ? "/kinds-mm.step" : "/kinds-inch.step");
    CHECK(mitcad::io::write_step_tree(path, tree, {mitcad::io::StepSchema::AP242, unit}).empty());
    const mitcad::io::StepRead read = mitcad::io::read_step_structured(path, true, Message_ProgressRange(), true);
    CHECK(!read.assembly.has_value());
    CHECK(read.bodies.size() == 1);
    CHECK(read.annotation_report.pictures_only == 0);
    CHECK(read.annotation_report.left_out.empty());
    for (const std::string& line : read.annotation_report.left_out) {
      std::fprintf(stderr, "left out: %s\n", line.c_str());
    }
    if (read.bodies.size() == 1) {
      check_same(annotations, bodies, read.annotations, read.bodies, millimetres);
    }
    // Not asked for: the bodies alone.
    CHECK(mitcad::io::read_step_structured(path, true).annotations.empty());

    // As the standard's entities, that any AP242 reader knows.
    const std::string text = read_text(path);
    CHECK(text.find("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING") != std::string::npos);
    const std::map<std::string, int> expected = {
        {"DIMENSIONAL_LOCATION", 3},
        {"ANGULAR_LOCATION", 1},
        {"DIMENSIONAL_SIZE", 3},
        {"DIMENSIONAL_CHARACTERISTIC_REPRESENTATION", 7},
        {"PLUS_MINUS_TOLERANCE", 4},
        {"TOLERANCE_VALUE", 3},
        {"LIMITS_AND_FITS", 1},
        {"DATUM", 2},
        {"DATUM_FEATURE", 2},
        // The frames that refer to datums: ten characteristics, the bore's.
        {"DATUM_SYSTEM", 11},
        {"DATUM_REFERENCE_COMPARTMENT", 12},
        // Those without a datum or a condition are of one type.
        {"FLATNESS_TOLERANCE", 1},
        {"ROUNDNESS_TOLERANCE", 1},
        {"CYLINDRICITY_TOLERANCE", 1},
        {"TOLERANCE_ZONE", 1},
        {"RUNOUT_ZONE_DEFINITION", 0},
        {"DRAUGHTING_CALLOUT", static_cast<int>(annotations.size())},
        {"TESSELLATED_ANNOTATION_OCCURRENCE", static_cast<int>(annotations.size())},
        {"ANNOTATION_PLANE", static_cast<int>(annotations.size())},
        {"CAMERA_MODEL_D3", 1},
    };
    for (const auto& [type, number] : expected) {
      check(count(text, type) == number,
            path + ": " + std::to_string(count(text, type)) + " " + type + " instead of " + std::to_string(number),
            __LINE__);
    }
    for (const char* const words : {"'linear distance'", "'nominal value'", "'upper limit'", "'lower limit'",
                                    "'diameter'", "'radius'", "'semantic text'", "'cylindrical or circular'",
                                    "'ISO 286'"}) {
      check(text.find(words) != std::string::npos, path + ": no " + words, __LINE__);
    }
  }
}

// A part placed twice whose places have annotations of their own is two
// parts, each with its own; what cannot be data is said; a file without
// annotations is what it was, and AP214 has no place for them.
void test_tree(const std::string& dir) {
  const std::vector<Body> bodies = {Body{"Plate", plate(), std::nullopt, {}, {}}};
  const std::vector<StepAnnotation> lower = every_kind(bodies.front().shape);
  // Above: a dimension of its own, and a datum of the same letter.
  std::vector<StepAnnotation> upper = {lower[0], lower[8]};
  upper[0].name = "Upper height";
  upper[1].name = "Upper datum";
  StepTree tree;
  tree.definitions.resize(3);
  mitcad::io::Placement low;
  low.name = "Plate:1";
  mitcad::io::Placement high;
  high.name = "Plate:2";
  high.translation = {0.0, 0.0, 50.0};
  tree.definitions[0].instances = {StepTree::Instance{1, low}, StepTree::Instance{2, high}};
  for (const std::size_t i : {std::size_t{1}, std::size_t{2}}) {
    tree.definitions[i].name = "Plate";
    tree.definitions[i].bodies = bodies;
    tree.definitions[i].annotations = i == 1 ? lower : upper;
  }
  const mitcad::io::StepWriteOptions ap242{mitcad::io::StepSchema::AP242, mitcad::io::LengthUnit::Millimeter};
  const std::string path = dir + "/tree.step";
  CHECK(mitcad::io::write_step_tree(path, tree, ap242).empty());
  const mitcad::io::StepRead read = mitcad::io::read_step_structured(path, true, Message_ProgressRange(), true);
  CHECK(read.assembly.has_value() && read.assembly->nodes.size() == 2 && read.assembly->roots.size() == 2);
  CHECK(read.annotation_report.left_out.empty());
  if (read.assembly && read.assembly->nodes.size() == 2 && read.assembly->roots.size() == 2) {
    const auto& first = read.assembly->nodes[read.assembly->roots[0].node];
    const auto& second = read.assembly->nodes[read.assembly->roots[1].node];
    CHECK(close_to(read.assembly->roots[1].placement.translation[2], 50.0, 1e-6));
    // In the part's own coordinates.
    check_same(lower, bodies, first.annotations, first.bodies, true);
    check_same(upper, bodies, second.annotations, second.bodies, true);
  }
  // Flattened: each on the body at its place.
  const mitcad::io::StepRead flat = mitcad::io::read_step_structured(path, false, Message_ProgressRange(), true);
  CHECK(flat.bodies.size() == 2);
  CHECK(flat.annotations.size() == lower.size() + upper.size());
  const StepAnnotation* above = named(flat.annotations, "Upper height");
  CHECK(above != nullptr);
  if (above != nullptr && flat.bodies.size() == 2) {
    CHECK(same_side(upper[0].a, bodies, above->a, flat.bodies, 50.0));
    CHECK(same_side(upper[0].b, bodies, above->b, flat.bodies, 50.0));
  }

  // One part at both places, flattened: its annotations on each copy, a
  // frame under the dimension of its own copy.
  StepTree twice = tree;
  twice.definitions[0].instances[1].definition = 1;
  twice.definitions.resize(2);
  CHECK(mitcad::io::write_step_tree(dir + "/twice.step", twice, ap242).empty());
  const mitcad::io::StepRead copies =
      mitcad::io::read_step_structured(dir + "/twice.step", false, Message_ProgressRange(), true);
  CHECK(copies.bodies.size() == 2);
  CHECK(copies.annotations.size() == 2 * lower.size());
  for (const StepAnnotation& one : copies.annotations) {
    CHECK_OF(one.a.size() == 1, one.name);
    if (one.on && one.a.size() == 1) {
      const StepAnnotation& dimension = copies.annotations.at(*one.on);
      CHECK_OF(dimension.name == "Bore" && dimension.a.front().body == one.a.front().body, one.name);
    }
  }

  // About faces of two bodies of one part: one annotation with both.
  const TopoDS_Shape beside = BRepPrimAPI_MakeBox(gp_Pnt(60.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape();
  const std::vector<Body> pair = {Body{"Plate", plate(), std::nullopt, {}, {}},
                                  Body{"Block", beside, std::nullopt, {}, {}}};
  StepAnnotation both = made(StepAnnotationKind::Note, "Both tops",
                             {pick_at(pair[0].shape, StepPick::Of::Face, gp_Pnt(20.0, 10.0, 10.0), 0),
                              pick_at(pair[1].shape, StepPick::Of::Face, gp_Pnt(65.0, 5.0, 10.0), 1)});
  both.text = "Level";
  StepTree two;
  two.definitions.resize(1);
  two.definitions[0].bodies = pair;
  two.definitions[0].annotations = {both};
  CHECK(mitcad::io::write_step_tree(dir + "/two-bodies.step", two, ap242).empty());
  const mitcad::io::StepRead level =
      mitcad::io::read_step_structured(dir + "/two-bodies.step", false, Message_ProgressRange(), true);
  CHECK(level.bodies.size() == 2);
  CHECK(level.annotations.size() == 1);
  if (level.bodies.size() == 2 && level.annotations.size() == 1) {
    CHECK(same_side(both.a, pair, level.annotations.front().a, level.bodies, 0.0));
  }

  // Not data, each with why, its picture in the file: a face that is not
  // there, a datum without a label, a characteristic without an entity.
  std::vector<StepAnnotation> gaps = {lower[0], lower[10], lower[12]};
  gaps[0].a.front().index = 99;
  gaps[1].name = "No datum";
  gaps[1].on.reset();
  gaps[2].name = "No entity";
  gaps[2].frame.characteristic = "waviness";
  StepTree gappy;
  gappy.definitions.resize(1);
  gappy.definitions[0].bodies = bodies;
  gappy.definitions[0].annotations = gaps;
  std::vector<StepUnwritten> unwritten = mitcad::io::write_step_tree(dir + "/gaps.step", gappy, ap242);
  std::sort(unwritten.begin(), unwritten.end(),
            [](const StepUnwritten& x, const StepUnwritten& y) { return x.annotation < y.annotation; });
  CHECK(unwritten.size() == 3);
  if (unwritten.size() == 3) {
    CHECK(unwritten[0].why == StepUnwritten::Why::PickNotWritten);
    CHECK(unwritten[1].why == StepUnwritten::Why::DatumMissing);
    CHECK(unwritten[2].why == StepUnwritten::Why::KindUnknown);
    CHECK(std::all_of(unwritten.begin(), unwritten.end(), [](const StepUnwritten& u) { return u.picture; }));
  }
  const mitcad::io::StepRead pictures =
      mitcad::io::read_step_structured(dir + "/gaps.step", true, Message_ProgressRange(), true);
  CHECK(pictures.annotations.empty());
  CHECK(pictures.annotation_report.pictures_only == 3);

  // Without annotations: none of their entities, and the parts shared by
  // the two places as they always were.
  for (StepTree::Definition& definition : tree.definitions) {
    definition.annotations.clear();
  }
  tree.definitions[0].instances[1].definition = 1;
  tree.definitions.resize(2);
  const std::string plain = dir + "/plain.step";
  CHECK(mitcad::io::write_step_tree(plain, tree, ap242).empty());
  const std::string text = read_text(plain);
  for (const char* const type : {"SHAPE_ASPECT", "DATUM", "DRAUGHTING_CALLOUT", "DRAUGHTING_MODEL", "ANNOTATION_PLANE",
                                 "CAMERA_MODEL_D3", "GEOMETRIC_ITEM_SPECIFIC_USAGE"}) {
    CHECK_OF(count(text, type) == 0, type);
  }
  CHECK(count(text, "MANIFOLD_SOLID_BREP") == 1);
  CHECK(mitcad::io::read_step_structured(plain, true, Message_ProgressRange(), true).annotation_report.left_out.empty());

  // AP214 has no entities for them.
  bool refused = false;
  try {
    mitcad::io::write_step_tree(dir + "/refused.step", gappy);
  } catch (const mitcad::io::Error&) {
    refused = true;
  }
  CHECK(refused);
}

// What a public file has of each kind, by its own published counts (its
// validation properties; its entities where it publishes none), and how
// many of them come in. The rest is in the report: notes and tolerances
// that the file ties to no face or edge.
struct PublicFile {
  const char* name;
  std::size_t dimensions; // locations and sizes
  std::size_t frames;     // geometric tolerances, composite ones line by line
  std::size_t datums;
  std::size_t notes;
  std::size_t untied;         // of the frames and the notes
  std::size_t pictures_only;
};

constexpr PublicFile kPublicFiles[] = {
    {"ftc_06", 17, 25, 6, 1, 1, 0}, {"ftc_07", 45, 22, 5, 4, 2, 2}, {"ftc_08", 7, 30, 8, 3, 2, 0},
    {"ftc_09", 22, 27, 8, 3, 1, 0}, {"ftc_10", 27, 37, 9, 18, 1, 0},
};

// The first AP242 file under the folders whose name has `name` in it.
std::optional<std::string> public_file(const std::string& folders, const std::string& name) {
#ifdef _WIN32
  const char separator = ';';
#else
  const char separator = ':';
#endif
  std::size_t from = 0;
  while (from <= folders.size()) {
    const std::size_t end = std::min(folders.find(separator, from), folders.size());
    const std::string folder = folders.substr(from, end - from);
    from = end + 1;
    if (folder.empty()) {
      continue;
    }
    std::error_code error;
    for (std::filesystem::recursive_directory_iterator it(folder, error), last; !error && it != last;
         it.increment(error)) {
      const std::string file = it->path().filename().string();
      if (it->path().extension() != ".stp" || file.find(name) == std::string::npos) {
        continue;
      }
      std::ifstream stream(it->path(), std::ios::binary);
      std::string head(8192, '\0');
      stream.read(head.data(), static_cast<std::streamsize>(head.size()));
      if (head.find("AP242") != std::string::npos) {
        return it->path().string();
      }
    }
  }
  return std::nullopt;
}

int test_files() {
  const char* const value = std::getenv("MITCAD_IPT_CORPUS");
  const std::string folders = value == nullptr ? std::string() : value;
  std::size_t read_files = 0;
  for (const PublicFile& file : kPublicFiles) {
    const std::optional<std::string> path = public_file(folders, file.name);
    if (!path) {
      std::printf("skip %s: not under MITCAD_IPT_CORPUS\n", file.name);
      continue;
    }
    ++read_files;
    const mitcad::io::StepRead read = mitcad::io::read_step_structured(*path, false, Message_ProgressRange(), true);
    std::size_t dimensions = 0;
    std::size_t frames = 0;
    std::size_t datums = 0;
    std::size_t notes = 0;
    for (const StepAnnotation& one : read.annotations) {
      switch (one.kind) {
      case StepAnnotationKind::Distance:
      case StepAnnotationKind::Angle:
      case StepAnnotationKind::Radius:
      case StepAnnotationKind::Diameter:
        ++dimensions;
        break;
      case StepAnnotationKind::Note:
        ++notes;
        break;
      case StepAnnotationKind::Datum:
        ++datums;
        break;
      case StepAnnotationKind::Frame:
        ++frames;
        break;
      }
      // Each is on a face or an edge of the part.
      CHECK_OF(!one.a.empty(), one.name);
    }
    const std::size_t untied = read.annotation_report.left_out.size();
    std::printf("%s: %zu dimensions, %zu frames, %zu datums, %zu notes; %zu left out, %zu pictures only\n", file.name,
                dimensions, frames, datums, notes, untied, read.annotation_report.pictures_only);
    for (const std::string& line : read.annotation_report.left_out) {
      std::printf("  left out: %.160s\n", line.c_str());
    }
    CHECK_OF(dimensions == file.dimensions, file.name);
    CHECK_OF(datums == file.datums, file.name);
    // Nothing of the file is lost without a word.
    CHECK_OF(frames + notes + untied == file.frames + file.notes, file.name);
    CHECK_OF(frames <= file.frames && notes <= file.notes, file.name);
    CHECK_OF(untied >= file.untied, file.name);
    CHECK_OF(read.annotation_report.pictures_only == file.pictures_only, file.name);
  }
  if (failures == 0 && read_files == 0) {
    return 77; // skipped
  }
  return failures == 0 ? 0 : 1;
}

} // namespace

// Usage: test_geometry_base step_annotations <directory> kinds|tree|files
MITCAD_BUNDLED_TEST_ARGS(step_annotations) {
  if (argc != 3) {
    std::fprintf(stderr, "usage: step_annotations <directory> kinds|tree|files\n");
    return 2;
  }
  const std::string dir = argv[1];
  const std::string group = argv[2];
  std::filesystem::create_directories(dir);
  mitcad::io::silence_occt_messages();
  try {
    if (group == "kinds") {
      test_kinds(dir);
    } else if (group == "tree") {
      test_tree(dir);
    } else if (group == "files") {
      return test_files();
    } else {
      std::fprintf(stderr, "no group %s\n", group.c_str());
      return 2;
    }
  } catch (const std::exception& error) {
    std::fprintf(stderr, "unexpected exception: %s\n", error.what());
    return 1;
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("step annotations: the group %s passed\n", group.c_str());
  return 0;
}
