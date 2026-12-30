// SPDX-License-Identifier: MIT
// A shell's built wall whose faces cross each other or came out broken is
// never kept without a word (mitcad#6761, GitHub mitcad/Mitcad#1939:
// "Shell completed but inside faces are messed up without warning").
//
//  - The check alone (wall_faults) on faces named as a shell names them: two
//    squares through each other are refused, both source faces and a point of
//    the crossing its places, at two degrees too; not where the one ends just
//    past the other at two degrees, a tenth of a millimetre along it but some
//    micrometres beyond (as the walls along a rim that is nearly smooth). A
//    square whose outline crosses itself cannot be drawn. A tube lying along
//    a square, one dipping a micrometre into it, a square standing on
//    another, and the wall of a plain block have no fault; a tube dipping
//    into the square by a third of the wall crosses it.
//  - The reporter's body, made again from its sizes with the functions its
//    features run: four plates 70 wide with half-round tops, G2 blends
//    between them, a neck of radius 30 above, and between neck, plates and
//    blend a boundary surface in each quarter, stitched and closed with flat
//    patches. Shelled 2 mm inside with the neck's end removed, Sharp and
//    Rounded: a wall every face of which can be drawn, on which Check
//    Geometry finds no crossing faces (mitcad#7333; before, either join's
//    offset faces did not close up where the angle between a shoulder and a
//    plate's half-round top fades out). Where it is refused, the body is
//    written beside the test, for the OCCT lab.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/shell_cavity.hpp"
#include "../src/wall_crossing.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/surface_fills.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

bool says(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

ShapePtr plain_block() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Box;
  spec.a = 40.0;
  spec.b = 30.0;
  spec.c = 20.0;
  return primitive(spec);
}

TopoDS_Face polygon(const std::vector<gp_Pnt>& corners, const gp_Pln& plane) {
  BRepBuilderAPI_MakePolygon outline;
  for (const gp_Pnt& p : corners) {
    outline.Add(p);
  }
  outline.Close();
  return BRepBuilderAPI_MakeFace(plane, outline.Wire()).Face();
}

// The square of side 20 about `centre` across the x or the z axis.
TopoDS_Face square(const gp_Pnt& centre, bool across_x) {
  const auto at = [&](double u, double v) {
    return across_x ? centre.Translated(gp_Vec(0.0, u, v)) : centre.Translated(gp_Vec(u, v, 0.0));
  };
  return polygon({at(-10, -10), at(10, -10), at(10, 10), at(-10, 10)},
                 gp_Pln(centre, across_x ? gp_Dir(1, 0, 0) : gp_Dir(0, 0, 1)));
}

// The square of side 20 through `line`, a point of its middle line, turned
// `angle` (radians) up from the plane z = 0 about the y axis there, from
// `back` before the line to 20 past that.
TopoDS_Face leaning(const gp_Pnt& line, double angle, double back) {
  const gp_Vec along(std::cos(angle), 0.0, std::sin(angle));
  const auto at = [&](double u, double v) { return line.Translated(along * u + gp_Vec(0.0, v, 0.0)); };
  return polygon({at(-back, -10), at(20 - back, -10), at(20 - back, 10), at(-back, 10)},
                 gp_Pln(line, gp_Dir(-std::sin(angle), 0.0, std::cos(angle))));
}

// The side of a tube of radius 4 along x, 10 long, its lowest line at `low`.
TopoDS_Face tube(double low) {
  const gp_Circ ring(gp_Ax2(gp_Pnt(-5, 0, 4 + low), gp_Dir(1, 0, 0)), 4.0);
  const TopoDS_Shape side =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeEdge(ring).Edge(), gp_Vec(10, 0, 0)).Shape();
  return TopoDS::Face(TopExp_Explorer(side, TopAbs_FACE).Current());
}

// The check of a wall of two such faces, named as the insides of the walls
// of the block's faces `a` and `b`, with `seconds` for it.
detail::WallFaults checked(const Shape& block, const TopoDS_Face& a, const TopoDS_Face& b,
                           double seconds = detail::kWallCheckSeconds) {
  BRep_Builder builder;
  TopoDS_Compound both;
  builder.MakeCompound(both);
  builder.Add(both, a);
  builder.Add(both, b);
  const std::vector<Shape::NamedFace> names = {{a, {"F9:offset(" + block.face_names(0).front() + ")"}},
                                               {b, {"F9:offset(" + block.face_names(1).front() + ")"}}};
  const Shape wall(both, names);
  return detail::wall_faults("F9", block, wall, 2.0, seconds);
}

bool sound(const detail::WallFaults& faults) {
  if (!faults.crossing.empty()) {
    std::printf("found: %s\n", faults.crossing.c_str());
  }
  return faults.crossing.empty() && faults.undrawn.empty() && !faults.unfinished;
}

void test_the_check() {
  const ShapePtr block = plain_block();
  CHECK(block != nullptr);
  const std::string first_name = block->face_names(0).front();
  const std::string first = "\"name\":" + json_text(first_name);
  const std::string second = "\"name\":" + json_text(block->face_names(1).front());
  const gp_Pnt origin(0.0, 0.0, 0.0);

  const std::string crossing = checked(*block, square(origin, false), square(origin, true)).crossing;
  std::printf("two squares through each other: %s\n", crossing.c_str());
  CHECK(error_message(crossing) == detail::kWallFacesCross);
  CHECK(says(crossing, first));
  CHECK(says(crossing, second));
  CHECK(says(crossing, "\"kind\":\"point\""));
  // (Out of time before it has looked: no crossing is found, and the check
  // says that it did not finish, mitcad#7333.)
  const detail::WallFaults cut_short = checked(*block, square(origin, false), square(origin, true), 0.0);
  CHECK(cut_short.crossing.empty());
  CHECK(cut_short.unfinished);
  const double shallow = 2.0 * kPi / 180.0;
  CHECK(error_message(checked(*block, square(origin, false), leaning(origin, shallow, 10.0)).crossing) ==
        detail::kWallFacesCross);
  CHECK(sound(checked(*block, square(origin, false), leaning(gp_Pnt(9.9, 0, 0), shallow, 0.1))));

  // (An outline that crosses itself: no triangles can be made of it. Its
  // two loops of different sizes, so that their areas do not cancel.)
  const TopoDS_Face bow_tie = polygon({gp_Pnt(-10, -10, 0), gp_Pnt(10, 10, 0), gp_Pnt(10, -10, 0), gp_Pnt(-10, 0, 0)},
                                      gp_Pln(origin, gp_Dir(0, 0, 1)));
  const detail::WallFaults broken = checked(*block, bow_tie, square(gp_Pnt(0, 0, 50), false));
  std::printf("an outline that crosses itself: %s\n", broken.undrawn.c_str());
  CHECK(broken.crossing.empty());
  CHECK(broken.undrawn == detail::kWallFaceUndrawn);
  CHECK(!broken.unfinished);
  CHECK(broken.undrawn_places.size() == 1);
  CHECK(!broken.undrawn_places.empty() && broken.undrawn_places.front().name == first_name);

  // A square standing on the other, and a tube lying along it, dipping into
  // it by a micrometre, and by a third of the wall.
  CHECK(sound(checked(*block, square(origin, false), square(gp_Pnt(0, 0, 10), true))));
  CHECK(sound(checked(*block, square(origin, false), tube(0.0))));
  CHECK(sound(checked(*block, square(origin, false), tube(-0.001))));
  CHECK(error_message(checked(*block, square(origin, false), tube(-0.7)).crossing) == detail::kWallFacesCross);

  ShellSpec spec;
  spec.inside = 2.0;
  spec.faces = {block->face_names(0).front()};
  const ShapePtr wall = shell("F9", *block, spec);
  CHECK(wall != nullptr);
  if (wall) {
    CHECK(sound(detail::wall_faults("F9", *block, *wall, 2.0)));
    CHECK(wall->notes().empty());
  }
}

// --- The reporter's body

TopoDS_Edge line(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

ShapePtr sheet(const TopoDS_Face& face, const std::string& name) {
  return std::make_shared<Shape>(face, std::vector<Shape::NamedFace>{{face, {name}}});
}

ShapePtr swept(const TopoDS_Edge& edge, const gp_Vec& along, const std::string& name) {
  const TopoDS_Shape shape = BRepPrimAPI_MakePrism(edge, along).Shape();
  return sheet(TopoDS::Face(shape), name);
}

ShapePtr turned(const Shape& shape, int quarters, const std::string& name) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0.5 * kPi * quarters);
  const TopoDS_Shape moved = BRepBuilderAPI_Transform(shape.occt(), turn, true).Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer it(moved, TopAbs_FACE); it.More(); it.Next()) {
    faces.push_back({it.Current(), {name + ":" + shape.face_names(i++).front()}});
  }
  return std::make_shared<Shape>(moved, faces);
}

// The plate at y = -50, 70 wide from z = -35, its half-round top reaching
// z = 70, in two halves split at x = 0.
ShapePtr plate() {
  const gp_Pln plane(gp_Pnt(0, -50, 0), gp_Dir(0, -1, 0));
  // (About -y: from +x over the top to -x.)
  const gp_Circ top(gp_Ax2(gp_Pnt(0, -50, 35), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)), 35.0);
  const gp_Pnt apex(0, -50, 70);
  const gp_Pnt foot(0, -50, -35);
  std::vector<ShapePtr> halves;
  for (const double side : {1.0, -1.0}) {
    const gp_Pnt low(35 * side, -50, -35);
    const gp_Pnt high(35 * side, -50, 35);
    BRepBuilderAPI_MakeWire outline;
    outline.Add(line(foot, low));
    outline.Add(line(low, high));
    outline.Add(side > 0 ? BRepBuilderAPI_MakeEdge(top, 0.0, 0.5 * kPi).Edge()
                         : BRepBuilderAPI_MakeEdge(top, 0.5 * kPi, kPi).Edge());
    outline.Add(line(apex, foot));
    halves.push_back(
        sheet(BRepBuilderAPI_MakeFace(plane, outline.Wire()).Face(), side > 0 ? "plate:right" : "plate:left"));
  }
  return stitch({halves[0].get(), halves[1].get()}, 0.01);
}

// The free edge of `body` nearest `at`.
EdgeChain edge_at(const Shape& body, const gp_Pnt& at) {
  EdgeChain chain;
  chain.body = &body;
  OpeningEdges opening;
  opening.at = {at};
  chain.openings = {opening};
  return chain;
}

BoundaryCurve side(const Shape& body, const gp_Pnt& at, Continuity continuity) {
  BoundaryCurve curve;
  curve.kind = BoundaryCurve::Kind::Edges;
  curve.edges = edge_at(body, at);
  curve.continuity = continuity;
  return curve;
}

// The closed body and the name of the face over its neck.
std::pair<ShapePtr, std::string> reported_body() {
  const ShapePtr front = plate();
  const ShapePtr right = turned(*front, 1, "q1");
  BlendEnd from;
  from.chain = edge_at(*front, gp_Pnt(35, -50, 0));
  from.continuity = Continuity::G2;
  BlendEnd to;
  to.chain = edge_at(*right, gp_Pnt(50, -35, 0));
  to.continuity = Continuity::G2;
  const ShapePtr corner = blend_surface("corner", from, to);
  const gp_Circ rim(gp_Ax2(gp_Pnt(0, 0, 95), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0)), 30.0);
  const ShapePtr neck =
      swept(BRepBuilderAPI_MakeEdge(rim, 0.0, 0.5 * kPi).Edge(), gp_Vec(0, 0, 20), "neck");
  const ShapePtr across_front = swept(line(gp_Pnt(0, -50, 70), gp_Pnt(0, -30, 95)), gp_Vec(-10, 0, 0), "front");
  const ShapePtr across_right = swept(line(gp_Pnt(50, 0, 70), gp_Pnt(30, 0, 95)), gp_Vec(0, 10, 0), "right");
  const ShapePtr shoulder = boundary_fill(
      "shoulder", {side(*neck, gp_Pnt(21.213203, -21.213203, 95), Continuity::G0),
                   side(*across_front, gp_Pnt(0, -40, 82.5), Continuity::G1),
                   side(*front, gp_Pnt(24.748737, -50, 59.748737), Continuity::G0),
                   side(*corner, gp_Pnt(45.814563, -45.814563, 35), Continuity::G1),
                   side(*right, gp_Pnt(50, -24.748737, 59.748737), Continuity::G0),
                   side(*across_right, gp_Pnt(40, 0, 82.5), Continuity::G1)});
  std::vector<ShapePtr> parts;
  for (int k = 0; k < 4; ++k) {
    const std::string name = "q" + std::to_string(k);
    for (const ShapePtr& part : {front, corner, neck, shoulder}) {
      parts.push_back(turned(*part, k, name));
    }
  }
  std::vector<const Shape*> all;
  for (const ShapePtr& part : parts) {
    all.push_back(part.get());
  }
  const ShapePtr open = stitch(all, 0.01);
  const std::vector<OpenBoundary> openings = open_boundaries(*open);
  CHECK(openings.size() == 2);
  if (openings.size() != 2) {
    return {nullptr, {}};
  }
  std::string end;
  std::vector<ShapePtr> caps;
  for (int i = 0; i < 2; ++i) {
    PatchLoop loop;
    loop.opening = i;
    caps.push_back(patch_loop("cap" + std::to_string(i), *open, loop));
    if (openings[static_cast<std::size_t>(i)].points.front().Z() > 100.0) {
      end = caps.back()->face_names(0).front();
    }
  }
  return {stitch({open.get(), caps[0].get(), caps[1].get()}, 0.01), end};
}

void shell_the_reported_body(const ShapePtr& body, const std::string& end, bool rounded) {
  const char* const type = rounded ? "Rounded" : "Sharp";
  GeometryCheckLimits limits;
  ShellSpec spec;
  spec.faces = {end};
  spec.inside = 2.0;
  spec.rounded = rounded;
  ShapePtr wall;
  std::string refused;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      wall = shell("F30", *body, spec);
    } catch (const std::exception& error) {
      refused = error.what();
    }
    trace = capture.lines();
  }
  // (What the check found, for the cause: which walls, and where.)
  for (const std::string& text : trace) {
    if (says(text, "the wall's faces: ") || says(text, "failed") || says(text, "refused: ") ||
        says(text, "crease fades out")) {
      std::printf("%.600s\n", text.c_str());
    }
  }
  if (!wall) {
    std::printf("%s: refused: %s\n", type, refused.c_str());
    // (One file, written over by the next run.)
    const char* const written = "shell-wall-crossing-body.brep";
    std::printf("the body: %s %s\n", BRepTools::Write(body->occt(), written) ? "written to" : "could not write",
                written);
    for (const std::string& text : trace) {
      std::printf("trace: %.300s\n", text.c_str());
    }
    CHECK(wall != nullptr);
    return;
  }
  std::printf("%s: built: %d faces\n", type, wall->face_count());
  const detail::WallFaults faults = detail::wall_faults("F30", *body, *wall, 2.0);
  CHECK(faults.crossing.empty());
  CHECK(faults.undrawn.empty());
  const std::vector<std::string>& notes = wall->notes();
  for (const std::string& note : notes) {
    std::printf("%s: note: %s\n", type, note.c_str());
    CHECK(note != detail::kWallFaceUndrawn && note != detail::kWallFacesUndrawn);
  }
  const GeometryCheck after = check_geometry(*wall, limits);
  CHECK(after.solid);
  CHECK(after.valid);
  CHECK(!after.intersections_failed);
  for (const CheckFinding& finding : after.findings) {
    if (finding.kind == CheckKind::IntersectingFaces) {
      std::printf("crossing faces at (%g, %g, %g)\n", finding.at.X(), finding.at.Y(), finding.at.Z());
      CHECK(finding.kind != CheckKind::IntersectingFaces);
    }
  }
}

void test_the_reported_body() {
  const auto [body, end] = reported_body();
  CHECK(body != nullptr);
  CHECK(!end.empty());
  if (!body || end.empty()) {
    return;
  }
  GeometryCheckLimits limits;
  const GeometryCheck before = check_geometry(*body, limits);
  std::printf("the body: %d faces, solid %d, valid %d\n", body->face_count(), before.solid, before.valid);
  CHECK(before.solid);
  CHECK(before.valid);
  CHECK(body->face_count() == 22);
  for (const bool rounded : {false, true}) {
    shell_the_reported_body(body, end, rounded);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_wall_crossing) {
  test::guarded("test_the_check", test::test_the_check);
  test::guarded("test_the_reported_body", test::test_the_reported_body);
  if (test::failures == 0) {
    std::puts("test_shell_wall_crossing: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
