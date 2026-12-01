// SPDX-License-Identifier: MIT
// Midsurface (mitcad#2643): a shelled box, a ribbed plate and an L bracket
// each give their walls' mid-surfaces trimmed where they meet and the
// walls' thicknesses within 1e-6 mm; a tapered wall gives the plane
// bisecting its faces and its least and greatest thickness; a tube the
// cylinder halfway between its faces; a picked pair only its own wall;
// a block, a surface and a picked pair that is no wall are refused.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/midsurface.hpp"
#include "mitcad/geometry/shape.hpp"

namespace {

using mitcad::geometry::MidsurfacePatch;
using mitcad::geometry::MidsurfaceResult;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kExact = 1e-6;

// The solid with every face named F1:f<k> in the order OCCT lists them.
ShapePtr named(const TopoDS_Shape& solid) {
  std::vector<Shape::NamedFace> faces;
  int k = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back({TopoDS::Face(it.Current()), {"F1:f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(solid, faces);
}

TopoDS_Shape unified(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.Build();
  return unify.Shape();
}

TopoDS_Shape box(double x0, double y0, double z0, double x1, double y1, double z1) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
}

// The name of the body's face through the point.
std::string face_at(const Shape& body, const gp_Pnt& point) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  for (int i = 0; i < body.face_count(); ++i) {
    BRepExtrema_DistShapeShape distance(vertex, body.face(i));
    if (distance.IsDone() && distance.Value() < 1e-7) {
      return body.face_names(i).front();
    }
  }
  return {};
}

// The exact box of a patch's faces: x0, y0, z0, x1, y1, z1.
std::array<double, 6> box_of(const MidsurfaceResult& result, const MidsurfacePatch& patch) {
  Bnd_Box box;
  for (const int i : result.shape->find_faces(patch.face)) {
    BRepBndLib::AddOptimal(result.shape->face(i), box, false, false);
  }
  std::array<double, 6> out{};
  if (!box.IsVoid()) {
    box.Get(out[0], out[1], out[2], out[3], out[4], out[5]);
  }
  return out;
}

bool same_box(const std::array<double, 6>& got, const std::array<double, 6>& want) {
  for (std::size_t i = 0; i < 6; ++i) {
    if (std::abs(got[i] - want[i]) > kExact) {
      return false;
    }
  }
  return true;
}

// The patch whose faces span exactly the box; null (and a failed check)
// when none does.
const MidsurfacePatch* patch_in(const MidsurfaceResult& result, const std::array<double, 6>& want) {
  for (const MidsurfacePatch& patch : result.patches) {
    if (same_box(box_of(result, patch), want)) {
      return &patch;
    }
  }
  std::fprintf(stderr, "no patch spans [%g %g %g] - [%g %g %g]; the patches span:\n", want[0], want[1], want[2],
               want[3], want[4], want[5]);
  for (const MidsurfacePatch& patch : result.patches) {
    const std::array<double, 6> got = box_of(result, patch);
    std::fprintf(stderr, "  %s: [%.9g %.9g %.9g] - [%.9g %.9g %.9g]\n", patch.face.c_str(), got[0], got[1], got[2],
                 got[3], got[4], got[5]);
  }
  CHECK(false);
  return nullptr;
}

// A wall of constant thickness: the patch spans the box, `thickness` thick
// everywhere, its area as given.
void check_wall(const MidsurfaceResult& result, const std::array<double, 6>& want, double thickness, double area) {
  const MidsurfacePatch* patch = patch_in(result, want);
  if (patch == nullptr) {
    return;
  }
  CHECK(std::abs(patch->thickness - thickness) <= kExact);
  CHECK(std::abs(patch->min_thickness - thickness) <= kExact);
  CHECK(std::abs(patch->max_thickness - thickness) <= kExact);
  CHECK_NEAR_TOL(patch->area, area, 1e-9);
  CHECK(!patch->first.empty());
  CHECK(!patch->second.empty());
}

int face_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// A box 60 x 40 x 30 shelled 2 mm with its top open.
void test_shelled_box() {
  const ShapePtr body = named(BRepAlgoAPI_Cut(box(0, 0, 0, 60, 40, 30), box(2, 2, 2, 58, 38, 40)).Shape());
  const MidsurfaceResult result = mitcad::geometry::midsurface("F9", *body, {});
  CHECK(result.patches.size() == 5);
  CHECK(result.unmatched.empty());
  // The bottom halfway up its 2 mm, the walls halfway through theirs,
  // meeting at their mid-surfaces and up to the rim.
  check_wall(result, {1, 1, 1, 59, 39, 1}, 2.0, 58.0 * 38.0);
  check_wall(result, {1, 1, 1, 1, 39, 30}, 2.0, 38.0 * 29.0);
  check_wall(result, {59, 1, 1, 59, 39, 30}, 2.0, 38.0 * 29.0);
  check_wall(result, {1, 1, 1, 59, 1, 30}, 2.0, 58.0 * 29.0);
  check_wall(result, {1, 39, 1, 59, 39, 30}, 2.0, 58.0 * 29.0);
  // One shell of five faces sharing their edges, named by the feature.
  CHECK(result.shape->occt().ShapeType() == TopAbs_SHELL);
  CHECK(face_count(result.shape->occt()) == 5);
  for (const MidsurfacePatch& patch : result.patches) {
    CHECK(patch.face.rfind("F9:mid(F1:f", 0) == 0);
    CHECK(result.shape->find_faces(patch.face).size() == 1);
  }
}

// A plate 80 x 50 x 4 with a rib 3 wide and 20 high across it.
void test_ribbed_plate() {
  const ShapePtr body =
      named(unified(BRepAlgoAPI_Fuse(box(0, 0, 0, 80, 50, 4), box(38.5, 0, 4, 41.5, 50, 24)).Shape()));
  const MidsurfaceResult result = mitcad::geometry::midsurface("F9", *body, {});
  CHECK(result.patches.size() == 2);
  CHECK(result.unmatched.empty());
  // The plate's mid-surface whole, under the rib too, split by the rib's,
  // which runs from it up to the rib's top.
  check_wall(result, {0, 0, 2, 80, 50, 2}, 4.0, 80.0 * 50.0);
  check_wall(result, {40, 0, 2, 40, 50, 24}, 3.0, 50.0 * 22.0);
  const MidsurfacePatch* plate = patch_in(result, {0, 0, 2, 80, 50, 2});
  if (plate != nullptr) {
    CHECK(result.shape->find_faces(plate->face).size() == 2);
    // The plate's bottom and both halves of its top.
    CHECK(plate->first.size() + plate->second.size() == 3);
  }
  // Three faces on one edge: a compound.
  CHECK(result.shape->occt().ShapeType() == TopAbs_COMPOUND);
  CHECK(face_count(result.shape->occt()) == 3);
}

// An L bracket: a leg 3 thick and 40 high on a foot 5 thick and 50 long,
// 30 wide.
void test_l_bracket() {
  const ShapePtr body = named(unified(BRepAlgoAPI_Fuse(box(0, 0, 0, 3, 30, 40), box(0, 0, 0, 50, 30, 5)).Shape()));
  const MidsurfaceResult result = mitcad::geometry::midsurface("F9", *body, {});
  CHECK(result.patches.size() == 2);
  CHECK(result.unmatched.empty());
  // The leg's from the foot's mid-surface up, the foot's from the leg's
  // out.
  check_wall(result, {1.5, 0, 2.5, 1.5, 30, 40}, 3.0, 30.0 * 37.5);
  check_wall(result, {1.5, 0, 2.5, 50, 30, 2.5}, 5.0, 30.0 * 48.5);
  CHECK(result.shape->occt().ShapeType() == TopAbs_SHELL);
  CHECK(face_count(result.shape->occt()) == 2);
}

// A plate 60 long and 30 wide, 5 thick at one end and 3 at the other.
void test_tapered_wall() {
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(0, 0, 0), gp_Pnt(60, 0, 0), gp_Pnt(60, 0, 3), gp_Pnt(0, 0, 5), true);
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const ShapePtr body = named(BRepPrimAPI_MakePrism(profile, gp_Vec(0, 30, 0)).Shape());
  const MidsurfaceResult result = mitcad::geometry::midsurface("F9", *body, {});
  CHECK(result.patches.size() == 1);
  CHECK(result.unmatched.empty());
  if (result.patches.size() != 1) {
    return;
  }
  const MidsurfacePatch& patch = result.patches.front();
  CHECK(patch.min_thickness > 2.9 && patch.min_thickness < 3.1);
  CHECK(patch.max_thickness > 4.9 && patch.max_thickness < 5.1);
  CHECK(std::abs(patch.thickness - (patch.min_thickness + patch.max_thickness) / 2.0) <= kExact);
  // Every corner of the mid-surface as far from the bottom as from the
  // top (2x + 60z = 300).
  const double norm = std::sqrt(4.0 + 3600.0);
  int corners = 0;
  for (TopExp_Explorer it(result.shape->occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    CHECK(std::abs(std::abs(p.Z()) - std::abs(2.0 * p.X() + 60.0 * p.Z() - 300.0) / norm) <= kExact);
    ++corners;
  }
  CHECK(corners >= 4);
}

// A tube 40 long, 40 across outside and 36 inside.
void test_tube() {
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 20.0, 40.0).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -1), gp_Dir(0, 0, 1)), 18.0, 42.0).Shape();
  const ShapePtr body = named(BRepAlgoAPI_Cut(outer, inner).Shape());
  const MidsurfaceResult result = mitcad::geometry::midsurface("F9", *body, {});
  CHECK(result.patches.size() == 1);
  CHECK(result.unmatched.empty());
  if (result.patches.size() != 1) {
    return;
  }
  const MidsurfacePatch& patch = result.patches.front();
  CHECK(std::abs(patch.thickness - 2.0) <= kExact);
  CHECK_NEAR_TOL(patch.area, 2.0 * test::kPi * 19.0 * 40.0, 1e-9);
  // A cylinder of radius 19 from one end to the other.
  for (const int i : result.shape->find_faces(patch.face)) {
    const BRepAdaptor_Surface surface(result.shape->face(i));
    CHECK(surface.GetType() == GeomAbs_Cylinder);
    if (surface.GetType() == GeomAbs_Cylinder) {
      CHECK(std::abs(surface.Cylinder().Radius() - 19.0) <= kExact);
    }
  }
  const std::array<double, 6> span = box_of(result, patch);
  CHECK(std::abs(span[2]) <= kExact && std::abs(span[5] - 40.0) <= kExact);
}

// The shelled box with only its +X wall's faces picked: that wall's
// mid-surface alone, through the whole section of the body.
void test_picked_pair() {
  const ShapePtr body = named(BRepAlgoAPI_Cut(box(0, 0, 0, 60, 40, 30), box(2, 2, 2, 58, 38, 40)).Shape());
  const std::string outer = face_at(*body, gp_Pnt(60, 20, 15));
  const std::string inner = face_at(*body, gp_Pnt(58, 20, 15));
  const std::string bottom = face_at(*body, gp_Pnt(30, 20, 0));
  CHECK(!outer.empty() && !inner.empty() && !bottom.empty());
  const MidsurfaceResult result = mitcad::geometry::midsurface("F9", *body, {{inner, outer}, {outer, bottom}});
  CHECK(result.patches.size() == 1);
  check_wall(result, {59, 0, 0, 59, 40, 30}, 2.0, 40.0 * 30.0);
  // The second pair meets at a right angle: no wall, its faces named.
  CHECK(result.unmatched_pairs == 1);
  CHECK(std::find(result.unmatched.begin(), result.unmatched.end(), bottom) != result.unmatched.end());
  // None of the picked pairs a wall: refused.
  CHECK(test::throws_with([&] { mitcad::geometry::midsurface("F9", *body, {{outer, bottom}}); },
                          "None of the picked face pairs"));
}

void test_refusals() {
  // A block 10 thick is thicker than it is wide: no wall.
  const ShapePtr block = named(box(0, 0, 0, 10, 10, 10));
  CHECK(test::throws_with([&] { mitcad::geometry::midsurface("F9", *block, {}); }, "No thin wall"));
  // A surface: no solid.
  const ShapePtr sheet = named(BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0, 10, 0, 10).Face());
  CHECK(test::throws_with([&] { mitcad::geometry::midsurface("F9", *sheet, {}); }, "needs a solid body"));
  // A pair with a name of no face.
  CHECK(test::throws_with([&] { mitcad::geometry::midsurface("F9", *block, {{"F1:f0", "F7:nothing"}}); }, ""));
}

} // namespace

MITCAD_BUNDLED_TEST(midsurface) {
  test::guarded("shelled box", test_shelled_box);
  test::guarded("ribbed plate", test_ribbed_plate);
  test::guarded("L bracket", test_l_bracket);
  test::guarded("tapered wall", test_tapered_wall);
  test::guarded("tube", test_tube);
  test::guarded("picked pair", test_picked_pair);
  test::guarded("refusals", test_refusals);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("midsurface: all checks passed\n");
  return 0;
}
