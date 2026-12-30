// SPDX-License-Identifier: MIT
// The shell's words where Tangent Chain carries the removed face over the
// body, and its warning that the wall is thinner than given (mitcad#3070).
//
// A cylinder 40 across and 30 high:
// - with both rims rounded, every face is joined to its top through smooth
//   edges: a shell removing the top with Tangent Chain is refused in words
//   that name Tangent Chain and tell to turn it off (before, "the shell
//   cannot remove every face of the body" only); with Tangent Chain off the
//   top alone goes and the shell builds;
// - with its top rim rounded and its bottom rim bevelled, Tangent Chain
//   carries the removed top over the rounding and the side (three of the
//   five faces): a shell the geometry kernel and the cavity both refuse
//   (MITCAD_TEST_OCCT_REFUSES=shell) says the chain took most of the faces
//   and to turn it off, the faces left painted and the shell's own failure
//   in the detail; with Tangent Chain off the same refusal does not speak
//   of the chain;
// - with both rims rounded and a bead, a ball of 0.8 joined on its side,
//   Tangent Chain leaves the bead alone, which is tighter than the wall: no
//   wall has an inside there, and the shell says so at once, the kernel's
//   offset and the cavity not run (mitcad#7190);
// - with both rims rounded and a pin 0.8 across standing 0.5 out of its side,
//   the chain leaves the pin alone, smaller than the wall is thick, its flat
//   end no rounding: where the kernel's wall fails the cavity is not tried
//   (it would wait here until it is stopped,
//   MITCAD_TEST_OCCT_REFUSES="shell offset, cavity hangs"), and the shell
//   names the chain (mitcad#7190).
// A box 40 across with every edge rounded and nine balls on one side, 10
// apart: the chain takes the 26 faces of the box and leaves the nine balls,
// whose walls meet nowhere. Refused in the same words, the cavity not tried
// (mitcad#7190).
// A turned body, its top rim rounded and its side in four faces one above the
// other, the lowest third a cone 0.2 degrees off the side: the chain takes the
// top, the rounding and the side and stops at the cone, whose wall inside
// would meet the side only over half a metre past their edge. Refused in the
// same words, the cavity not tried (mitcad#7190).
// The warning's amounts (shell_cavity.hpp): a wall less than a hundredth
// thinner than given is no thinning, and the amounts never read
// "(0.00 mm less)".

#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

void set_environment(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  if (value[0] == '\0') {
    unsetenv(name);
  } else {
    setenv(name, value, 1);
  }
#endif
}

ShapePtr cylinder() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 20.0;
  spec.c = 30.0;
  return primitive(spec);
}

// The name of the rim between the cylinder's side and its face `end`;
// empty when there is none.
std::string rim(const Shape& body, const std::string& end) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0) {
      continue;
    }
    bool side = false;
    bool at_end = false;
    for (const int f : faces) {
      for (const std::string& name : body.face_names(f)) {
        side = side || name == "F1:side0";
        at_end = at_end || name == end;
      }
    }
    if (side && at_end) {
      return body.edge_name(e);
    }
  }
  return {};
}

ShellSpec top_removed(bool tangent_chain) {
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = 1.0;
  spec.tangent_chain = tangent_chain;
  return spec;
}

void test_chain_over_every_face() {
  const ShapePtr body = cylinder();
  const std::string top = rim(*body, "F1:top");
  const std::string bottom = rim(*body, "F1:bottom");
  CHECK(!top.empty());
  CHECK(!bottom.empty());
  const ShapePtr rounded = fillet("F2", *body, std::vector<std::string>{top, bottom}, 3.0);
  std::string said;
  try {
    shell("F3", *rounded, top_removed(true));
  } catch (const std::invalid_argument& error) {
    said = error.what();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "other error: %s\n", error.what());
  }
  std::fprintf(stderr, "every face: %s\n", said.c_str());
  const std::string message = error_message(said);
  CHECK(message.find("cannot remove every face") != std::string::npos);
  CHECK(message.find("Tangent Chain") != std::string::npos);
  CHECK(message.find("turn Tangent Chain off") != std::string::npos);
  CHECK(message.find("F1:") == std::string::npos);
  CHECK(said.find("1 of the body's 5 faces picked") != std::string::npos);

  // Only the top: a cup with rounded rims.
  try {
    const ShapePtr cup = shell("F3", *rounded, top_removed(false));
    CHECK(cup != nullptr);
    CHECK(cup && BRepCheck_Analyzer(cup->occt()).IsValid());
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the top alone: %s\n", error.what());
    CHECK(false);
  }
}

void test_chain_over_most_faces() {
  const ShapePtr body = cylinder();
  const std::string top = rim(*body, "F1:top");
  CHECK(!top.empty());
  const ShapePtr rounded = fillet("F2", *body, std::vector<std::string>{top}, 3.0);
  const std::string bottom = rim(*rounded, "F1:bottom");
  CHECK(!bottom.empty());
  ChamferSpec bevel;
  bevel.distance = 2.0;
  const ShapePtr body2 = chamfer("F3", *rounded, std::vector<std::string>{bottom}, bevel);
  CHECK(body2->face_count() == 5);
  set_environment("MITCAD_TEST_OCCT_REFUSES", "shell");
  std::string chained;
  try {
    shell("F4", *body2, top_removed(true));
  } catch (const std::exception& error) {
    chained = error.what();
  }
  std::string alone;
  try {
    shell("F4", *body2, top_removed(false));
  } catch (const std::exception& error) {
    alone = error.what();
  }
  set_environment("MITCAD_TEST_OCCT_REFUSES", "");
  std::fprintf(stderr, "most faces: %s\nthe top alone: %s\n", chained.c_str(), alone.c_str());
  const std::string message = error_message(chained);
  CHECK(message.find("shell failed") != std::string::npos);
  CHECK(message.find("most of the body's faces") != std::string::npos);
  CHECK(message.find("turn Tangent Chain off") != std::string::npos);
  CHECK(message.find("F1:") == std::string::npos);
  // The counts, the faces left and the shell's own failure for agents.
  CHECK(chained.find("3 of the body's 5 faces removed, 1 picked") != std::string::npos);
  CHECK(chained.find("\"F1:bottom\"") != std::string::npos);
  CHECK(chained.find("the shell failed with: shell failed;") != std::string::npos);
  // Without the chain the shell's own refusal.
  CHECK(!alone.empty());
  CHECK(error_message(alone).find("Tangent Chain") == std::string::npos);
}

// The chain leaves one face, a cap of a ball of 0.8 (mitcad#7190).
void test_chain_leaves_a_face_tighter_than_the_wall() {
  const ShapePtr body = cylinder();
  const ShapePtr rounded =
      fillet("F2", *body, std::vector<std::string>{rim(*body, "F1:top"), rim(*body, "F1:bottom")}, 3.0);
  PrimitiveSpec ball;
  ball.feature = "F3";
  ball.kind = PrimitiveKind::Sphere;
  ball.a = 0.8;
  // (On the side away from its seam.)
  ball.frame.origin = gp_Pnt(-20.0, 0.0, 15.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {rounded.get()}, *primitive(ball));
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  const Shape& beaded = *joined.pieces.front().shape;
  std::string said;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      shell("F4", beaded, top_removed(true));
    } catch (const std::exception& error) {
      said = error.what();
    }
    trace = capture.lines();
  }
  std::fprintf(stderr, "a bead left: %s\n", said.c_str());
  const std::string message = error_message(said);
  CHECK(message.find("most of the body's faces") != std::string::npos);
  CHECK(message.find("turn Tangent Chain off") != std::string::npos);
  CHECK(said.find("the wall has no inside") != std::string::npos);
  for (const std::string& line : trace) {
    CHECK(line.find("step the thick solid") == std::string::npos);
    CHECK(line.find("step the cavity") == std::string::npos);
  }
}

// The shell of `body` with `removed` taken by the chain is refused in words
// that name the chain, the detail saying `left` of the faces it left, and
// the cavity is not tried.
void check_cavity_not_tried(const char* what, const Shape& body, const ShellSpec& spec, const char* left) {
  std::string said;
  std::vector<std::string> trace;
  {
    const detail::ShellTraceCapture capture;
    try {
      shell("F9", body, spec);
    } catch (const std::exception& error) {
      said = error.what();
    }
    trace = capture.lines();
  }
  std::fprintf(stderr, "%s: %s\n", what, said.c_str());
  const std::string message = error_message(said);
  CHECK(message.find("most of the body's faces") != std::string::npos);
  CHECK(message.find("turn Tangent Chain off") != std::string::npos);
  CHECK(said.find(left) != std::string::npos);
  bool kernel_ran = false;
  for (const std::string& line : trace) {
    kernel_ran = kernel_ran || line.find("step the thick solid") != std::string::npos;
    CHECK(line.find("step the cavity") == std::string::npos);
  }
  CHECK(kernel_ran);
}

// The chain leaves a pin smaller than the wall is thick (mitcad#7190).
void test_chain_leaves_a_scrap() {
  const ShapePtr body = cylinder();
  const ShapePtr rounded =
      fillet("F2", *body, std::vector<std::string>{rim(*body, "F1:top"), rim(*body, "F1:bottom")}, 3.0);
  PrimitiveSpec pin;
  pin.feature = "F3";
  pin.kind = PrimitiveKind::Cylinder;
  pin.a = 0.4;
  pin.c = 1.5;
  // (On the side away from its seam, along -X.)
  pin.frame.origin = gp_Pnt(-19.0, 0.0, 15.0);
  pin.frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  pin.frame.y_axis = gp_Dir(0.0, 0.0, -1.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {rounded.get()}, *primitive(pin));
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  set_environment("MITCAD_TEST_OCCT_REFUSES", "shell offset, cavity hangs");
  check_cavity_not_tried("a scrap left", *joined.pieces.front().shape, top_removed(true),
                         "no larger than twice the wall");
  set_environment("MITCAD_TEST_OCCT_REFUSES", "");
}

// The chain leaves nine balls that share no edge (mitcad#7190).
void test_chain_leaves_many_groups() {
  PrimitiveSpec box;
  box.feature = "F1";
  box.kind = PrimitiveKind::Box;
  box.a = 40.0;
  box.b = 40.0;
  box.c = 40.0;
  const ShapePtr block = primitive(box);
  std::vector<std::string> edges;
  for (int e = 0; e < block->edge_count(); ++e) {
    edges.push_back(block->edge_name(e));
  }
  ShapePtr body = fillet("F2", *block, edges, 3.0);
  CHECK(body->face_count() == 26);
  // The middle of the box's side at its largest x.
  Bnd_Box extent;
  BRepBndLib::AddOptimal(block->occt(), extent, false, false);
  const gp_Pnt low = extent.CornerMin();
  const gp_Pnt high = extent.CornerMax();
  for (int i = 0; i < 9; ++i) {
    PrimitiveSpec ball;
    ball.feature = "F" + std::to_string(10 + i);
    ball.kind = PrimitiveKind::Sphere;
    ball.a = 2.0;
    // (Its centre inside the box and its seam turned inwards, so that its
    // poles and its seam are off the part that stands out.)
    ball.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
    ball.frame.y_axis = gp_Dir(0.0, -1.0, 0.0);
    ball.frame.origin = gp_Pnt(high.X() - 0.5, 0.5 * (low.Y() + high.Y()) + 10.0 * (i % 3 - 1),
                               0.5 * (low.Z() + high.Z()) + 10.0 * (i / 3 - 1));
    const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *primitive(ball));
    CHECK(joined.pieces.size() == 1);
    if (joined.pieces.size() != 1) {
      return;
    }
    body = joined.pieces.front().shape;
  }
  CHECK(body->face_count() == 35);
  check_cavity_not_tried("nine balls left", *body, top_removed(true), "9 groups that share no edge");
}

// The chain stops at a face it meets at 0.2 degrees (mitcad#7190).
void test_chain_leaves_a_face_almost_smooth() {
  const double low = 20.0 - 10.0 * std::tan(0.2 * 3.14159265358979323846 / 180.0);
  // The half section, from the bottom's middle round to the top's.
  const std::vector<gp_Pnt> below = {gp_Pnt(0, 0, 0),   gp_Pnt(low, 0, 0), gp_Pnt(20, 0, 10), gp_Pnt(20, 0, 14),
                                     gp_Pnt(20, 0, 18), gp_Pnt(20, 0, 22), gp_Pnt(20, 0, 27)};
  BRepBuilderAPI_MakeWire section;
  for (std::size_t i = 0; i + 1 < below.size(); ++i) {
    section.Add(BRepBuilderAPI_MakeEdge(below[i], below[i + 1]).Edge());
  }
  const double half = 3.0 * std::sqrt(0.5);
  section.Add(BRepBuilderAPI_MakeEdge(
                  GC_MakeArcOfCircle(gp_Pnt(20, 0, 27), gp_Pnt(17 + half, 0, 27 + half), gp_Pnt(17, 0, 30)).Value())
                  .Edge());
  section.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(17, 0, 30), gp_Pnt(0, 0, 30)).Edge());
  section.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 30), gp_Pnt(0, 0, 0)).Edge());
  CHECK(section.IsDone());
  TopoDS_Solid turned = TopoDS::Solid(
      BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(section.Wire(), true).Face(), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)))
          .Shape());
  CHECK(BRepLib::OrientClosedSolid(turned));
  std::vector<Shape::NamedFace> faces;
  std::string top;
  for (TopExp_Explorer f(turned, TopAbs_FACE); f.More(); f.Next()) {
    const std::string name = "N" + std::to_string(faces.size() + 1);
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    if (box.CornerMin().Z() > 29.9) {
      top = name;
    }
    faces.push_back({f.Current(), {name}});
  }
  CHECK(faces.size() == 8);
  CHECK(!top.empty());
  const ShapePtr body = std::make_shared<Shape>(turned, faces);
  ShellSpec spec = top_removed(true);
  spec.faces = {top};
  set_environment("MITCAD_TEST_OCCT_REFUSES", "shell offset, cavity hangs");
  check_cavity_not_tried("a face almost smooth left", *body, spec, "almost smoothly, so the wall inside it has no end");
  set_environment("MITCAD_TEST_OCCT_REFUSES", "");
}

// Whether the amount before " mm less)" has a digit other than 0.
bool shows(const std::string& amounts) {
  const std::size_t end = amounts.find(" mm less)");
  const std::size_t start = amounts.rfind('(', end);
  if (end == std::string::npos || start == std::string::npos) {
    return false;
  }
  return amounts.substr(start + 1, end - start - 1).find_first_of("123456789") != std::string::npos;
}

void test_thinning_amounts() {
  // A few nanometres beside a tiny bevel is no thinning; a hundredth is.
  CHECK(!detail::wall_thinner(0.4 - 0.00002, 0.4));
  CHECK(!detail::wall_thinner(1.99, 2.0));
  CHECK(detail::wall_thinner(1.97, 2.0));
  CHECK(detail::wall_thinner(0.39, 0.4));
  CHECK(!detail::wall_thinner(2.0, 2.0));
  CHECK(detail::thinning_amounts(1.5, 0.5) == ": down to 1.50 mm (0.50 mm less)");
  CHECK(detail::thinning_amounts(0.396, 0.004) == ": down to 0.396 mm (0.004 mm less)");
  for (const double wall : {0.06, 0.4, 2.0, 3.0}) {
    const double shortfall = 0.01 * wall;
    const std::string amounts = detail::thinning_amounts(wall - shortfall, shortfall);
    if (!shows(amounts)) {
      std::fprintf(stderr, "wall %g: %s\n", wall, amounts.c_str());
    }
    CHECK(shows(amounts));
    CHECK(amounts.find("(0.00 mm less)") == std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_tangent_chain_words) {
  test::guarded("test_chain_over_every_face", test::test_chain_over_every_face);
  test::guarded("test_chain_over_most_faces", test::test_chain_over_most_faces);
  test::guarded("test_chain_leaves_a_face_tighter_than_the_wall",
                test::test_chain_leaves_a_face_tighter_than_the_wall);
  test::guarded("test_chain_leaves_a_scrap", test::test_chain_leaves_a_scrap);
  test::guarded("test_chain_leaves_many_groups", test::test_chain_leaves_many_groups);
  test::guarded("test_chain_leaves_a_face_almost_smooth", test::test_chain_leaves_a_face_almost_smooth);
  test::guarded("test_thinning_amounts", test::test_thinning_amounts);
  if (test::failures == 0) {
    std::puts("test_shell_tangent_chain_words: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
