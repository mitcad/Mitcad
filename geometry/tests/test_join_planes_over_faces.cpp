// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) takes
// two faces on planes for one by how far each face lies from the other's
// plane over its bounds, against 1e-6 mm, not by the angle between the
// planes (mitcad#5727): a side a sketch's solve turned 1.2e-8 rad joins the
// face beside it, and a face that runs on far enough for a smaller angle
// to put its end more than 1e-6 mm off stays apart.
//
//
// Sides of two sketch curves (faces named only `F:side(c…)`, of different
// curves) also need their planes within 1e-9 rad, as the join takes for
// other surfaces (mitcad#5840): the replay draws sketches at the file's
// coordinates, and the bodies the files store keep the sides of two lines
// 1e-9 to 4e-9 rad apart as faces of their own. A side beside a face
// another operation made (a chamfer's bevel), and two pieces of one curve's
// side, are judged by the distance alone.
//
// A box from x 10 - width to 10, 10 deep and 10 high, and beside it a block
// from x 10 to 10 + length, 10 deep, whose top rises from z 10 at x 10 by
// `tilt` rad, fused without the merge: the bottoms, fronts and backs are
// each two faces on one plane, and the tops two faces on planes `tilt`
// apart that meet along x = 10.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The faces of `shape` on planes that face up (their normals within 1e-3
// rad of z either way): the tops.
std::vector<int> tops(const Shape& shape) {
  std::vector<int> found;
  for (int i = 0; i < shape.face_count(); ++i) {
    const BRepAdaptor_Surface surface(shape.face(i), false);
    if (surface.GetType() == GeomAbs_Plane &&
        surface.Plane().Axis().Direction().IsParallel(gp_Dir(0, 0, 1), 1.0e-3)) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(shape.face(i), props);
      if (props.CentreOfMass().Z() > 5.0) {
        found.push_back(i);
      }
    }
  }
  return found;
}

// The names the tops get: the box's (`box`) and the block's (`block`);
// empty, B:f<k> as the other faces.
struct TopNames {
  NameList box;
  NameList block;
};

// The box and the block beside it fused, each face named B:f<k>, the tops
// as `names` gives where it does.
ShapePtr box_and_block(double width, double tilt, double length, const TopNames& top_names = {}) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(10 - width, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(10, 0, 0));
  outline.Add(gp_Pnt(10 + length, 0, 0));
  outline.Add(gp_Pnt(10 + length, 0, 10 + length * std::tan(tilt)));
  outline.Add(gp_Pnt(10, 0, 10));
  outline.Close();
  CHECK(outline.IsDone());
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape block = BRepPrimAPI_MakePrism(profile, gp_Vec(0, 10, 0)).Shape();
  BRepAlgoAPI_Fuse fuse(box, block);
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer x(fuse.Shape(), TopAbs_FACE); x.More(); x.Next()) {
    NameList face_names{"B:f" + std::to_string(k++)};
    const BRepAdaptor_Surface surface(TopoDS::Face(x.Current()), false);
    if (surface.GetType() == GeomAbs_Plane &&
        surface.Plane().Axis().Direction().IsParallel(gp_Dir(0, 0, 1), 1.0e-3)) {
      GProp_GProps props;
      BRepGProp::SurfaceProperties(x.Current(), props);
      const gp_Pnt centre = props.CentreOfMass();
      const NameList& given = centre.X() < 10.0 ? top_names.box : top_names.block;
      if (centre.Z() > 5.0 && !given.empty()) {
        face_names = given;
      }
    }
    names.push_back({x.Current(), face_names});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

// The fused body joined: `tops_after` faces on top (1 joined, 2 apart),
// the other pairs joined as ever (6 or 7 faces in all), valid, its volume
// kept (only faces on one plane are joined).
void joined(double width, double tilt, double length, int tops_after, const char* what,
            const TopNames& top_names = {}) {
  const ShapePtr body = box_and_block(width, tilt, length, top_names);
  CHECK(body->face_count() == 10);
  CHECK(tops(*body).size() == 2);
  const ShapePtr result = detail::join_same_surfaces(body);
  CHECK(result != nullptr);
  if (result == nullptr) {
    return;
  }
  const std::vector<int> top = tops(*result);
  // The joined top lies on one of the two planes, so the volume moves by the
  // wedge between them under the other top: at most the tops' area (10 deep)
  // times the 1e-6 mm the planes may part by over the faces. Where the tops
  // stay apart only faces on one plane are joined and the volume is kept.
  const double moved = std::abs(volume_of(result->occt()) - volume_of(body->occt()));
  const double allowed =
      tops_after == 1 ? 10.0 * (width + length) * detail::kOneSurface : 1.0e-9 * volume_of(body->occt());
  std::printf("join planes over their faces: %s: %d faces, %zu on top, volume moved by %.3g mm3 (allowed %.3g)\n",
              what, result->face_count(), top.size(), moved, allowed);
  CHECK(static_cast<int>(top.size()) == tops_after);
  CHECK(result->face_count() == 5 + tops_after);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(moved <= allowed);
  if (tops_after == 1 && top.size() == 1) {
    // The joined top holds both tops' names.
    const std::size_t box_names = top_names.box.empty() ? 1 : top_names.box.size();
    const std::size_t block_names = top_names.block.empty() ? 1 : top_names.block.size();
    CHECK(result->face_names(top.front()).size() == box_names + block_names);
  }
}

// Level tops, the box and the block 10 mm each: one face.
void test_level_tops_join() { joined(10.0, 0.0, 10.0, 1, "level"); }

// 1.2e-8 rad over 50 mm (a sketch's solve turned a side so): the block's
// top lies at most 6e-7 mm off the box's plane at its far end, the box's
// top 1.2e-7 mm off the block's, both within 1e-6 mm: one face, though the
// planes lie twelve times the 1e-9 rad the join takes for other surfaces
// apart.
void test_tops_turned_over_50_mm_join() { joined(10.0, 1.2e-8, 50.0, 1, "1.2e-8 rad over 50 mm"); }

// 4e-8 rad over 50 mm: the block's far end 2e-6 mm off the box's plane,
// beyond 1e-6 mm: two faces.
void test_tops_turned_further_stay() { joined(10.0, 4.0e-8, 50.0, 2, "4e-8 rad over 50 mm"); }

// 5e-10 rad over 3000 mm: an angle under 1e-9 rad, but the block's far end
// 1.5e-6 mm off the box's plane: two faces.
void test_long_tops_a_hair_turned_stay() { joined(10.0, 5.0e-10, 3000.0, 2, "5e-10 rad over 3000 mm"); }

// (mitcad#5840) The sides of a plate's wall and of a line of a later
// extrusion's sketch beside it.
TopNames sides_of_two_curves() { return {{"F142:side(c66[c83,c67])"}, {"F144:side(c28[c29+c43,c44])"}}; }

// Sides of two sketch curves 3.3e-9 rad apart over 32 mm (the block's far
// end 1.1e-7 mm off the box's plane, within 1e-6 mm): two faces, as the
// file has them.
void test_sides_of_two_curves_turned_stay() {
  joined(10.0, 3.3e-9, 32.0, 2, "sides of two sketch curves, 3.3e-9 rad over 32 mm", sides_of_two_curves());
}

// Sides of two sketch curves on one plane: one face.
void test_sides_of_two_curves_level_join() {
  joined(10.0, 0.0, 32.0, 1, "sides of two sketch curves, level", sides_of_two_curves());
}

// A side of a sketch line 1.2e-8 rad off a face that a side and a
// chamfer's bevel make together: one face, by the distance alone.
void test_side_beside_bevel_joins() {
  const TopNames names{{"F31:side(c7[c8,c6])", "F32:chamfer(E{F31:end(r{c6[c9,c7]})|F31:side(c7[c8,c6])})"},
                       {"F34:side(c20[c19,c21])"}};
  joined(10.0, 1.2e-8, 50.0, 1, "a side beside a bevel, 1.2e-8 rad over 50 mm", names);
}

// Two pieces of one curve's side 3.3e-9 rad apart: one face, by the
// distance alone.
void test_pieces_of_one_side_join() {
  const TopNames names{{"F144:side(c47[c31+c41,c38])"}, {"F144:side(c47[c38,c33])"}};
  joined(10.0, 3.3e-9, 32.0, 1, "pieces of one curve's side, 3.3e-9 rad over 32 mm", names);
}

} // namespace

MITCAD_BUNDLED_TEST(join_planes_over_faces) {
  test::guarded("level_tops_join", test_level_tops_join);
  test::guarded("tops_turned_over_50_mm_join", test_tops_turned_over_50_mm_join);
  test::guarded("tops_turned_further_stay", test_tops_turned_further_stay);
  test::guarded("long_tops_a_hair_turned_stay", test_long_tops_a_hair_turned_stay);
  test::guarded("sides_of_two_curves_turned_stay", test_sides_of_two_curves_turned_stay);
  test::guarded("sides_of_two_curves_level_join", test_sides_of_two_curves_level_join);
  test::guarded("side_beside_bevel_joins", test_side_beside_bevel_joins);
  test::guarded("pieces_of_one_side_join", test_pieces_of_one_side_join);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("faces on planes join where each lies within 1e-6 mm of the other's plane: ok\n");
  return 0;
}
