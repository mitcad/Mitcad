// SPDX-License-Identifier: MIT
// Split body and split face: pieces, their order and names.

#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/split.hpp"

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cone.hxx>

#include "../src/face_select.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr block() { return extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20); }

const double kBlock = 60.0 * 40.0 * 20.0;

void test_split_body() {
  // T0 split_body_plane: a plane at x = 20 cuts 20 and 40 mm pieces.
  const Tool at20 = Tool::of_plane(gp_Pln(gp_Pnt(20, 0, 0), gp_Dir(1, 0, 0)));
  const std::vector<ShapePtr> pieces = split_body("F7", *block(), at20);
  CHECK(pieces.size() == 2);
  if (pieces.size() != 2) {
    return;
  }
  CHECK_NEAR(volume(*pieces[0]), 20.0 * 40.0 * 20.0);
  CHECK_NEAR(volume(*pieces[1]), 40.0 * 40.0 * 20.0);
  for (const ShapePtr& piece : pieces) {
    CHECK(faces_named(*piece, "F7:split") == 1);
    CHECK(piece->face_count() == 6);
    CHECK(edge_names_unique(*piece));
  }
  // The top face is cut in two, one piece in each body.
  CHECK(faces_named(*pieces[0], end_cap("F2", 1) + "#0") == 1);
  CHECK(faces_named(*pieces[1], end_cap("F2", 1) + "#1") == 1);
  // Against the normal the order reverses.
  const std::vector<ShapePtr> reversed =
      split_body("F7", *block(), Tool::of_plane(gp_Pln(gp_Pnt(20, 0, 0), gp_Dir(-1, 0, 0))));
  CHECK(reversed.size() == 2 && near(volume(*reversed.at(0)), 40.0 * 40.0 * 20.0));

  // A face of another body: its side at x = 50 covers only part of the
  // block's height unless extended.
  const ShapePtr post = extrude("F8", {rectangle(5, 50, 10, 5, 5)}, 5, 15);
  const Tool face = Tool::of_face(post, side("F8", 5, 3));
  const std::vector<ShapePtr> cut = split_body("F9", *block(), face, true);
  // In order along the face's outward normal (-x): the 10 mm piece first.
  CHECK(cut.size() == 2 && near(volume(*cut.at(0)), 10.0 * 40.0 * 20.0));
  CHECK(faces_named(*cut.at(0), "F9:split(" + side("F8", 5, 3) + ")") == 1);
  CHECK(throws_with([&] { split_body("F9", *block(), face, false); }, "does not divide"));

  // A body: a cylinder through the block takes out a core.
  const ShapePtr rod = extrude("F8", {circle(5, 30, 20, 5)}, -5, 30);
  const std::vector<ShapePtr> cored = split_body("F9", *block(), Tool::of_body(rod));
  CHECK(cored.size() == 2);
  double total = 0;
  for (const ShapePtr& piece : cored) {
    total += volume(*piece);
  }
  CHECK(near(total, kBlock));
  CHECK(near(std::min(volume(*cored.at(0)), volume(*cored.at(1))), kPi * 25.0 * 20.0));

  // Sketch curves swept along z: a circle cuts out a core named after its segment.
  Tool curves;
  curves.kind = Tool::Kind::Curves;
  curves.regions = {circle(9, 30, 20, 5)};
  curves.curves = {"c9"};
  const std::vector<ShapePtr> plug = split_body("F9", *block(), curves);
  CHECK(plug.size() == 2);
  if (plug.size() == 2) {
    CHECK_NEAR(std::min(volume(*plug[0]), volume(*plug[1])), kPi * 25.0 * 20.0);
    CHECK(faces_named(*plug[0], "F9:split(c9)") == 1);
  }

  CHECK(throws_with(
            [&] {
              split_body("F7", *block(), Tool::of_plane(gp_Pln(gp_Pnt(80, 0, 0), gp_Dir(1, 0, 0))));
            },
            "does not divide"));
}

void test_split_faces() {
  // T0 split_face_plane: the top face cut at x = 20.
  const Tool at20 = Tool::of_plane(gp_Pln(gp_Pnt(20, 0, 0), gp_Dir(1, 0, 0)));
  const ShapePtr split = split_faces("F7", *block(), {end_cap("F2", 1)}, at20);
  CHECK_NEAR(volume(*split), kBlock);
  CHECK(split->face_count() == 7);
  CHECK(faces_named(*split, end_cap("F2", 1) + "#0") == 1);
  CHECK(faces_named(*split, end_cap("F2", 1) + "#1") == 1);
  CHECK(split->find_faces(end_cap("F2", 1)).size() == 2);
  CHECK(edge_names_unique(*split));
  const std::vector<FaceInfo> faces = face_infos(*split);
  double first = 0;
  for (const FaceInfo& info : faces) {
    if (has_name(info.names, end_cap("F2", 1) + "#0")) {
      first = info.area;
    }
  }
  CHECK(near(first, 20.0 * 40.0));

  // Sketch curves swept along the sketch normal: a circle on the top.
  Tool curves;
  curves.kind = Tool::Kind::Curves;
  curves.regions = {circle(9, 30, 20, 5)};
  curves.curves = {"c9"};
  const ShapePtr ringed = split_faces("F7", *block(), {end_cap("F2", 1)}, curves);
  CHECK(ringed->face_count() == 7);
  CHECK_NEAR(volume(*ringed), kBlock);

  CHECK(throws_with([&] { split_faces("F7", *block(), {side("F2", 1, 0)}, curves); },
                    "does not cross face"));
}

// A short curved face cannot split the block until extended. Its extended
// bounds must stay finite: the unrestricted cylinder and cone have infinite V.
void test_split_extended_curved_faces_have_finite_bounds() {
  const ShapePtr target = block();
  const ShapePtr cylinder = extrude("F8", {circle(5, 30, 20, 5)}, 5, 15);
  const TopoDS_Face conical =
      BRepBuilderAPI_MakeFace(gp_Cone(gp_Ax3(gp_Pnt(30, 20, 5), gp_Dir(0, 0, 1)), kPi / 12, 5),
                              0, 2 * kPi, 0, 10).Face();
  const ShapePtr cone = std::make_shared<Shape>(
      conical, std::vector<Shape::NamedFace>{{conical, {"F8:cone"}}});
  for (const Tool& tool : {Tool::of_face(cylinder, "F8:side(c5)"), Tool::of_face(cone, "F8:cone")}) {
    const detail::Cutter cutter = detail::make_cutter(tool, detail::box_of(target->occt()), true);
    CHECK(cutter.faces.size() == 1);
    if (cutter.faces.size() != 1) {
      continue;
    }
    const TopoDS_Face face = TopoDS::Face(cutter.faces.front());
    double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    CHECK(std::isfinite(v0) && std::isfinite(v1) && v0 > -1000 && v1 < 1000);
    const BRepAdaptor_Surface surface(face);
    const double first_z = surface.Value(0, v0).Z();
    const double last_z = surface.Value(0, v1).Z();
    CHECK(std::min(first_z, last_z) < -1e-6);
    CHECK(std::max(first_z, last_z) > 20 + 1e-6);
    CHECK(throws_with([&] { split_body("F9", *target, tool, false); }, "does not divide"));
    const std::vector<ShapePtr> pieces = split_body("F9", *target, tool, true);
    CHECK(pieces.size() == 2);
    double total = 0;
    for (const ShapePtr& piece : pieces) {
      total += volume(*piece);
    }
    CHECK_NEAR(total, kBlock);
    if (tool.shape == cylinder && pieces.size() == 2) {
      CHECK_NEAR(std::min(volume(*pieces[0]), volume(*pieces[1])), kPi * 25 * 20);
    }
  }
}

// The preview of an extended tool (mitcad#712): the faces the split cuts
// with, clipped to the bodies' box grown by 2 mm.
void test_extended_tool_reaches_the_bodies_box() {
  const gp_Pnt low(-2, -2, -2);
  const gp_Pnt high(62, 42, 22);
  const auto box_of_shape = [](const Shape& shape) {
    const BoundingBox box = bounding_box(shape);
    CHECK(!box.empty);
    return box;
  };
  // A side face of a small post at x = 50 (y 10..15, z 5..15), extended:
  // the whole plane across the box, as the split cuts with it.
  const ShapePtr post = extrude("F8", {rectangle(5, 50, 10, 5, 5)}, 5, 15);
  const double post_volume = volume(*post);
  const Tool face = Tool::of_face(post, side("F8", 5, 3));
  const ShapePtr grown = extended_tool(face, low, high, true);
  CHECK_NEAR(mass_properties(*grown).area, 44.0 * 24.0);
  const BoundingBox box = box_of_shape(*grown);
  CHECK(std::abs(box.min.X() - 50) < 1e-6 && std::abs(box.max.X() - 50) < 1e-6);
  CHECK(std::abs(box.min.Y() + 2) < 1e-6 && std::abs(box.max.Y() - 42) < 1e-6);
  CHECK(std::abs(box.min.Z() + 2) < 1e-6 && std::abs(box.max.Z() - 22) < 1e-6);
  // The split with that tool divides the block where the preview shows it.
  const std::vector<ShapePtr> cut = split_body("F9", *block(), face, true);
  CHECK(cut.size() == 2 && near(volume(*cut.at(0)), 10.0 * 40.0 * 20.0));
  // Not extended: the face as it is.
  CHECK_NEAR(mass_properties(*extended_tool(face, low, high, false)).area, 5.0 * 10.0);
  // The post is left as it is.
  CHECK_NEAR(volume(*post), post_volume);
  CHECK(post->face_count() == 6);

  // A cylinder's side, extended along its axis through the box.
  const ShapePtr rod = extrude("F8", {circle(5, 30, 20, 5)}, 5, 15);
  const ShapePtr tube = extended_tool(Tool::of_face(rod, "F8:side(c5)"), low, high, true);
  CHECK_NEAR_TOL(mass_properties(*tube).area, 2.0 * kPi * 5.0 * 24.0, 1e-4);
  const BoundingBox tube_box = box_of_shape(*tube);
  CHECK(tube_box.min.Z() < -2 + 1e-6 && tube_box.max.Z() > 22 - 1e-6);

  // A plane: the face across the box.
  const Tool at20 = Tool::of_plane(gp_Pln(gp_Pnt(20, 0, 0), gp_Dir(1, 0, 0)));
  CHECK_NEAR(mass_properties(*extended_tool(at20, low, high, true)).area, 44.0 * 24.0);
  // A plane past the box reaches nothing.
  const Tool beyond = Tool::of_plane(gp_Pln(gp_Pnt(100, 0, 0), gp_Dir(1, 0, 0)));
  CHECK(throws_with([&] { extended_tool(beyond, low, high, true); }, "does not reach"));
  CHECK(throws_with([&] { extended_tool(at20, high, low, true); }, "box is empty"));
}

// A surface body of two crossing walls through the block (mitcad#4456, as
// two crossing open sketch lines swept chain by chain): F8:a in the plane
// y = 20 and F8:b in the plane x = 30, each a 200 mm square about the
// block's middle.
ShapePtr crossing_walls() {
  const gp_Pnt middle(30, 20, 10);
  const TopoDS_Face a =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(middle, gp_Dir(0, 1, 0), gp_Dir(1, 0, 0))), -100, 100, -100, 100).Face();
  const TopoDS_Face b =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(middle, gp_Dir(1, 0, 0), gp_Dir(0, 1, 0))), -100, 100, -100, 100).Face();
  BRep_Builder builder;
  TopoDS_Compound both;
  builder.MakeCompound(both);
  builder.Add(both, a);
  builder.Add(both, b);
  return std::make_shared<Shape>(both, std::vector<Shape::NamedFace>{{a, {"F8:a"}}, {b, {"F8:b"}}});
}

// GitHub mitcad/Mitcad#1554, mitcad#4456: a tool body whose parts cross
// each other cuts along all of them, not only along one.
void test_split_by_crossing_walls() {
  const ShapePtr walls = crossing_walls();
  const std::vector<ShapePtr> quarters = split_body("F9", *block(), Tool::of_body(walls));
  CHECK(quarters.size() == 4);
  double total = 0;
  for (const ShapePtr& piece : quarters) {
    total += volume(*piece);
    CHECK_NEAR(volume(*piece), 30.0 * 20.0 * 20.0);
    CHECK(piece->face_count() == 6);
    // A piece of each wall's cut.
    CHECK(piece->find_faces("F9:split(F8:a)").size() == 1);
    CHECK(piece->find_faces("F9:split(F8:b)").size() == 1);
  }
  CHECK_NEAR(total, kBlock);
  // The tool is left as it is.
  CHECK(walls->face_count() == 2);

  // Split Face: the top cut in four by the two walls.
  const ShapePtr top = split_faces("F9", *block(), {end_cap("F2", 1)}, Tool::of_body(walls));
  CHECK_NEAR(volume(*top), kBlock);
  CHECK(top->face_count() == 9);
  CHECK(top->find_faces(end_cap("F2", 1)).size() == 4);
}

} // namespace

void split_tests() {
  guarded("test_split_body", test_split_body);
  guarded("test_split_faces", test_split_faces);
  guarded("test_split_extended_curved_faces_have_finite_bounds",
          test_split_extended_curved_faces_have_finite_bounds);
  guarded("test_extended_tool_reaches_the_bodies_box", test_extended_tool_reaches_the_bodies_box);
  guarded("test_split_by_crossing_walls", test_split_by_crossing_walls);
}

} // namespace test
