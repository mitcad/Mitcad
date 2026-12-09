// SPDX-License-Identifier: MIT
// Shell with a face's own wall exactly as thick as the body is high there,
// so that its inside reaches the plane of a removed face (mitcad#2698,
// GitHub mitcad/Mitcad#800; OCCT port patch 2698).
//
// Bodies with a flange 8 high, shelled 2 inside with Sharp corners, their
// top and bottom removed, the flange's top (the face "ledge", z = 8) at a
// wall of its own: 7.99, which built before, and exactly 8, which failed
// ("the shell produced an invalid shape"). At 8 the flange's side has no
// inside of its own: the flange's top's wall fills the flange down to the
// open bottom.
//   - A vase revolved about z: a boss of radius 15 from z = 80 to 92, a cone
//     from radius 23 at z = 80 to 52.7 at z = 8, a flange of radius 59 from
//     z = 0 to 8. Its wall by hand (Pappus over the wall's r-z section):
//     58878.851092 mm3 at 7.99, 58889.873391 at 8.
//   - A plate 60 x 40 x 8 with a block 30 x 20 x 22 on it, its four sides
//     8 high: the body less the cavity 26 x 16 x 30 and, at 7.99, the
//     plate's inside 56 x 36 less the block's 26 x 16, 0.01 high: 19904 and
//     19920 mm3.
// Each one solid with the exact volume and the inside of the flange's top
// at 8 - own; nothing is noted at 7.99, nor at 8 (mitcad#3891: the faces
// whose inside the flange top's wall fills, a wall that runs exactly to the
// open bottom, are not left solid beyond the walls asked for; before, they
// were noted as left solid, mitcad#2698).
// mitcad#2914: the vase with its flange's outer top corner chamfered (a chain
// of two faces whose insides vanish between the open bottom and the flange's
// top, OCCT port patch 2698), and at 8.01 the vase and the plate refused in
// words: the wall reaches 0.01 mm through the opening. mitcad#2936: the vase
// with that corner rounded, the flange's side and the rounding taking the
// top's own wall (Tangent Chain).

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

Bnd_Box bounds_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

bool flat_at(const TopoDS_Shape& face, int axis, double value) {
  double low[3] = {0, 0, 0};
  double high[3] = {0, 0, 0};
  bounds_of(face).Get(low[0], low[1], low[2], high[0], high[1], high[2]);
  return std::abs(low[axis] - value) < 1e-6 && std::abs(high[axis] - value) < 1e-6;
}

// The faces of the shape named by `name_of` (a face's name from where it
// lies).
template <class NameOf>
ShapePtr named(const TopoDS_Shape& shape, NameOf&& name_of) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {name_of(f.Current())}});
  }
  return std::make_shared<Shape>(shape, faces);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

int solids(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The faces named `name` lie flat at `value` along z.
void check_height(const Shape& shape, const std::string& name, double value) {
  Bnd_Box box;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& face : shape.face_names(i)) {
      if (face == name) {
        BRepBndLib::AddOptimal(shape.face(i), box, false, false);
      }
    }
  }
  CHECK(!box.IsVoid());
  if (box.IsVoid()) {
    std::fprintf(stderr, "no face %s\n", name.c_str());
    return;
  }
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  CHECK_NEAR_TOL(z1 + 1.0, value + 1.0, 1e-7);
  CHECK_NEAR_TOL(z2 + 1.0, value + 1.0, 1e-7);
}

// The notes of the shell: none at 7.99 and none at 8 (mitcad#3891: the
// faces whose inside the flange top's wall fills down to the open bottom
// are part of that wall, not left solid).
void check_notes(const Shape& wall, double own) {
  const std::vector<std::string>& notes = wall.notes();
  for (const std::string& note : notes) {
    std::fprintf(stderr, "at %g: note: %s\n", own, note.c_str());
  }
  CHECK(notes.empty());
}

// The shell, or null with its error printed.
ShapePtr shelled(const Shape& body, double own, const char* what) {
  ShellSpec spec;
  spec.faces = {"bottom", "top"};
  spec.inside = 2;
  spec.own = {{"ledge", own, 0}};
  try {
    const ShapePtr wall = shell("F9", body, spec);
    CHECK(solids(wall->occt()) == 1);
    return wall;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s at %g: %s\n", what, own, error.what());
  }
  CHECK(false);
  return nullptr;
}

// The vase's section in the plane y = 0 (r along x), from the axis round.
const std::vector<std::pair<double, double>> kVase = {{0, 0},  {59, 0},  {59, 8},  {52.7, 8},
                                                      {23, 80}, {15, 80}, {15, 92}, {0, 92}};

// The volume of the region (r, z) revolved about the axis (Pappus).
double revolved(const std::vector<std::pair<double, double>>& section) {
  double sum = 0.0;
  for (std::size_t i = 0; i < section.size(); ++i) {
    const auto& [r0, z0] = section[i];
    const auto& [r1, z1] = section[(i + 1) % section.size()];
    sum += (r0 + r1) * (r0 * z1 - r1 * z0);
  }
  return std::abs(kPi / 3.0 * sum);
}

// The cone's inside 2 deep at height z.
double cone_inside(double z) {
  const double dr = 23 - 52.7;
  const double dz = 80 - 8;
  const double length = std::hypot(dr, dz);
  const double r0 = 52.7 - 2 * dz / length;
  const double z0 = 8 + 2 * dr / length;
  return r0 + (z - z0) * dr / dz;
}

// The chamfered vase's section (mitcad#2914): the flange's outer top corner
// chamfered 1, from (59, 7) to (58, 8). The chamfer's inside lies above the
// cavity's flange part, so the cavity is the vase's.
const std::vector<std::pair<double, double>> kChamferedVase = {{0, 0},  {59, 0},  {59, 7},  {58, 8}, {52.7, 8},
                                                               {23, 80}, {15, 80}, {15, 92}, {0, 92}};

// The vase's wall with the flange's top at `own` (the cavity open at both
// ends, the flange's inside up to z = 8 - own).
double vase_wall(double own, const std::vector<std::pair<double, double>>& section = kVase) {
  const double h = 8 - own;
  std::vector<std::pair<double, double>> cavity = {{0, 0}, {57, 0}, {57, h}, {cone_inside(h), h}};
  if (h <= 0) {
    cavity = {{0, 0}, {cone_inside(0), 0}};
  }
  cavity.emplace_back(cone_inside(78), 78.0);
  cavity.emplace_back(13.0, 78.0);
  cavity.emplace_back(13.0, 92.0);
  cavity.emplace_back(0.0, 92.0);
  return revolved(section) - revolved(cavity);
}

// The name of a face of the vase from where it lies; the face between z = 7
// and 8 is `corner` (the chamfer, or the rounding of mitcad#2936).
std::string vase_face_name(const TopoDS_Shape& face, const char* corner = "chamfer") {
  if (flat_at(face, 2, 0)) {
    return "bottom";
  }
  if (flat_at(face, 2, 8)) {
    return "ledge";
  }
  if (flat_at(face, 2, 80)) {
    return "step";
  }
  if (flat_at(face, 2, 92)) {
    return "top";
  }
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  bounds_of(face).Get(x1, y1, z1, x2, y2, z2);
  if (z1 > 7 - 1e-6 && z2 < 8 + 1e-6) {
    return corner;
  }
  return z2 < 8 + 1e-6 ? "flange" : z2 < 80 + 1e-6 ? "cone" : "boss";
}

TopoDS_Shape revolved_vase(const std::vector<std::pair<double, double>>& section) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const auto& [r, z] : section) {
    polygon.Add(gp_Pnt(r, 0, z));
  }
  polygon.Close();
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2 * kPi).Shape();
}

ShapePtr vase(const std::vector<std::pair<double, double>>& section = kVase) {
  return named(revolved_vase(section), [](const TopoDS_Shape& face) { return vase_face_name(face); });
}

// mitcad#2936: the vase with the flange's outer top edge (the circle r 59 at
// z = 8) rounded 1, the rounding tangent to the flange's side and top; null
// where the rounding fails.
ShapePtr rounded_vase() {
  const TopoDS_Shape plain = revolved_vase(kVase);
  BRepFilletAPI_MakeFillet fillet(plain);
  for (TopExp_Explorer e(plain, TopAbs_EDGE); e.More(); e.Next()) {
    double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
    bounds_of(e.Current()).Get(x1, y1, z1, x2, y2, z2);
    if (flat_at(e.Current(), 2, 8) && std::abs(x2 - 59) < 1e-3) {
      fillet.Add(1.0, TopoDS::Edge(e.Current()));
      break;
    }
  }
  fillet.Build();
  CHECK(fillet.IsDone());
  if (!fillet.IsDone()) {
    return nullptr;
  }
  return named(fillet.Shape(), [](const TopoDS_Shape& face) { return vase_face_name(face, "rounding"); });
}

// The plate 60 x 40 x 8 with the block 30 x 20 x 22 on it, from (15, 10),
// its coplanar faces merged.
ShapePtr plate() {
  BRepAlgoAPI_Fuse fuse(BRepPrimAPI_MakeBox(60, 40, 8).Shape(),
                        BRepPrimAPI_MakeBox(gp_Pnt(15, 10, 8), 30, 20, 22).Shape());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape(), true, true, false);
  unify.Build();
  return named(unify.Shape(), [](const TopoDS_Shape& face) -> std::string {
    const std::pair<int, double> planes[] = {{2, 0}, {2, 8}, {2, 30}, {0, 0},  {0, 60},
                                             {1, 0}, {1, 40}, {0, 15}, {0, 45}, {1, 10}, {1, 30}};
    const char* names[] = {"bottom", "ledge", "top", "left", "right", "front", "back",
                           "block left", "block right", "block front", "block back"};
    for (std::size_t i = 0; i < sizeof names / sizeof names[0]; ++i) {
      if (flat_at(face, planes[i].first, planes[i].second)) {
        return names[i];
      }
    }
    return "other";
  });
}

void test_vase_flange_top_as_thick_as_the_flange() {
  for (const double own : {7.99, 8.0}) {
    // A body of its own for each shell.
    const ShapePtr body = vase();
    if (const ShapePtr wall = shelled(*body, own, "vase")) {
      CHECK_NEAR(volume_of(wall->occt()), vase_wall(own));
      check_height(*wall, "F9:offset(ledge)", 8 - own);
      check_height(*wall, "F9:offset_cap(bottom)", 0);
      // The flange's side, filled at 8 by the top's wall, not noted.
      check_notes(*wall, own);
    }
  }
}

void test_plate_sides_as_high_as_its_top_is_thick() {
  for (const double own : {7.99, 8.0}) {
    const ShapePtr body = plate();
    if (const ShapePtr wall = shelled(*body, own, "plate")) {
      const double cavity = 26.0 * 16.0 * 30.0 + (56.0 * 36.0 - 26.0 * 16.0) * (8.0 - own);
      CHECK_NEAR(volume_of(wall->occt()), 60.0 * 40.0 * 8.0 + 30.0 * 20.0 * 22.0 - cavity);
      check_height(*wall, "F9:offset(ledge)", 8 - own);
      // The plate's four sides, filled at 8 by the top's wall, not noted.
      check_notes(*wall, own);
    }
  }
}

// Whether a note of the wall names the face `name` among its places.
bool noted(const Shape& wall, const std::string& name) {
  for (const auto& places : wall.note_places()) {
    for (const Shape::NotePlace& place : places) {
      if (place.name == name) {
        return true;
      }
    }
  }
  return false;
}

// mitcad#2914: the chamfered vase, a chain of two faces between the open
// bottom and the flange's top (the chamfer, whose inside turns inside out at
// any wall over 0.7, and the flange's side, whose inside has no height at
// 8). At 7.99 and exactly 8 one solid with the volume by hand (the vase's
// wall less the chamfer's ring, 176 pi / 3 mm3), the inside of the flange
// top's wall at 8 - own and the bottom's cap at 0. At 7.99 the faces
// without an inside are noted left solid, none "thinner"; at 8 nothing is
// noted (mitcad#3891: the chamfer and the side lie within the flange top's
// wall, which runs exactly to the open bottom; before, the side was noted).
void test_chamfered_vase_flange_top_as_thick_as_the_flange() {
  for (const double own : {7.99, 8.0}) {
    const ShapePtr body = vase(kChamferedVase);
    if (const ShapePtr wall = shelled(*body, own, "chamfered vase")) {
      CHECK_NEAR(volume_of(wall->occt()), vase_wall(own, kChamferedVase));
      CHECK_NEAR(vase_wall(own) - vase_wall(own, kChamferedVase), 176.0 * kPi / 3.0);
      check_height(*wall, "F9:offset(ledge)", 8 - own);
      check_height(*wall, "F9:offset_cap(bottom)", 0);
      for (const std::string& note : wall->notes()) {
        std::fprintf(stderr, "chamfered vase at %g: note: %s\n", own, note.c_str());
        CHECK(note.find("thinner") == std::string::npos);
        CHECK(note.find("left solid") != std::string::npos);
      }
      // The side has an inside 0.01 high at 7.99; none at 8, where the
      // flange top's wall fills it, not noted either.
      CHECK(!noted(*wall, "flange"));
      if (own == 8.0) {
        CHECK(wall->notes().empty());
      }
    }
  }
}

// mitcad#2914: the flange's top at 8.01, its wall's inside 0.01 past the
// open bottom. Refused in words: the wall reaches through the opening of a
// removed face, 0.01 mm deeper than the body beside it, painting the
// flange's top and the bottom; no names in the words.
void check_through_opening(const Shape& body, const char* what) {
  ShellSpec spec;
  spec.faces = {"bottom", "top"};
  spec.inside = 2;
  spec.own = {{"ledge", 8.01, 0}};
  std::string error;
  try {
    shell("F9", body, spec);
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  std::fprintf(stderr, "%s at 8.01: %s\n", what, error.c_str());
  CHECK(error.find("reaches through the opening of a removed face, 0.01 mm deeper than the body beside the "
                   "opening") != std::string::npos);
  const std::size_t tail = error.find("\n[placed: ");
  CHECK(tail != std::string::npos);
  // The words a person reads name no face.
  const std::string words = error.substr(0, tail);
  CHECK(words.find("ledge") == std::string::npos);
  CHECK(words.find("bottom") == std::string::npos);
  CHECK(error.find("\"name\":\"ledge\"", tail) != std::string::npos);
  CHECK(error.find("\"name\":\"bottom\"", tail) != std::string::npos);
}

void test_flange_top_thicker_than_the_flange() {
  check_through_opening(*vase(), "vase");
  check_through_opening(*plate(), "plate");
}

// The rounded vase's wall with the flange's top at `own` (mitcad#2936):
// Tangent Chain gives the flange's side and the rounding the top's own wall
// (the kernel offsets faces met smoothly as one). The insides of the
// rounding and of the flange's top turn inside out (the top's between the
// side's inside, r = 59 - own, and the cone's inside, r 53.83 at
// z = 8 - own): the side's inside meets the cone's. The body is the vase
// less the rounding's corner (the unit square less the quarter disc about
// (58, 7), the integral of r over it 58.5 - 14.5 pi - 1/3); the cavity's
// flange part ends at r = 59 - own, up to the cone's inside. 61971.698247
// mm3 at 7.99, 61993.696541 at 8.
double rounded_vase_wall(double own) {
  const double r = 59 - own;
  const double z = 78 * (r - cone_inside(0)) / (cone_inside(78) - cone_inside(0));
  const std::vector<std::pair<double, double>> cavity = {{0, 0}, {r, 0}, {r, z}, {cone_inside(78), 78},
                                                         {13, 78}, {13, 92}, {0, 92}};
  return revolved(kVase) - 2 * kPi * (58.5 - 14.5 * kPi - 1.0 / 3.0) - revolved(cavity);
}

// The faces named `name` are a cylinder about z of radius r.
void check_radius(const Shape& shape, const std::string& name, double r) {
  Bnd_Box box;
  for (const int i : shape.find_faces(name)) {
    BRepBndLib::AddOptimal(shape.face(i), box, false, false);
  }
  CHECK(!box.IsVoid());
  if (box.IsVoid()) {
    std::fprintf(stderr, "no face %s\n", name.c_str());
    return;
  }
  double x1 = 0, y1 = 0, z1 = 0, x2 = 0, y2 = 0, z2 = 0;
  box.Get(x1, y1, z1, x2, y2, z2);
  CHECK_NEAR(x2, r);
  CHECK_NEAR(y2, r);
}

// mitcad#2936: the vase with the flange's outer top edge rounded 1, the
// flange's top at 7.99 and exactly 8. Before, the shell failed at both (the
// kernel's thick solid invalid: the top's inside, turned inside out, kept).
// Now one solid with the volume by hand, the side's inside at 59 - own, no
// insides of the rounding and the flange's top, the bottom's cap at 0.
void test_rounded_vase_flange_top_as_thick_as_the_flange() {
  for (const double own : {7.99, 8.0}) {
    const ShapePtr body = rounded_vase();
    if (!body) {
      continue;
    }
    if (const ShapePtr wall = shelled(*body, own, "rounded vase")) {
      CHECK_NEAR(volume_of(wall->occt()), rounded_vase_wall(own));
      check_radius(*wall, "F9:offset(flange)", 59 - own);
      CHECK(wall->find_faces("F9:offset(ledge)").empty());
      CHECK(wall->find_faces("F9:offset(rounding)").empty());
      check_height(*wall, "F9:offset_cap(bottom)", 0);
      for (const std::string& note : wall->notes()) {
        std::fprintf(stderr, "rounded vase at %g: note: %s\n", own, note.c_str());
      }
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_own_thickness_to_opening) {
  test::guarded("test_vase_flange_top_as_thick_as_the_flange", test::test_vase_flange_top_as_thick_as_the_flange);
  test::guarded("test_plate_sides_as_high_as_its_top_is_thick", test::test_plate_sides_as_high_as_its_top_is_thick);
  test::guarded("test_flange_top_thicker_than_the_flange", test::test_flange_top_thicker_than_the_flange);
  test::guarded("test_chamfered_vase_flange_top_as_thick_as_the_flange",
                test::test_chamfered_vase_flange_top_as_thick_as_the_flange);
  test::guarded("test_rounded_vase_flange_top_as_thick_as_the_flange",
                test::test_rounded_vase_flange_top_as_thick_as_the_flange);
  if (test::failures == 0) {
    std::puts("test_shell_own_thickness_to_opening: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
