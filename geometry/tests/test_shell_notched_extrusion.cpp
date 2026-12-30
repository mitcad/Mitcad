// SPDX-License-Identifier: MIT
// Shell of a prism whose side is a surface of extrusion, notched at its top
// (mitcad#4257, follow-up of mitcad#4249; OCCT port patch 4257). The
// geometry kernel's wall, the top removed, came back valid but with the top
// rebuilt across the opening, no wall's end at the top and no inside wall
// along the notch: the side's section with the top, closed where the
// outline closes and cut in two by the notch, had one piece trimmed across
// the notch.
//
// The bodies are made with OCCT as in the port's test of the patch
// (geometry/tests/port/p4257-thick-solid-of-a-notched-surface-of-extrusion.cpp),
// their faces named N1, N2, ...: an ellipse 2400 x 1440.316 and the closed
// periodic spline of mitcad#4249 (2450 mm across) extruded 1000 up, a box
// notch 150 wide (x -75..75, y 645..795, z 500..1000) cut from the top
// (flush with it). Each shelled by MitCad's shell 10 mm inside, Sharp, the
// top removed:
// - one valid solid of 13 faces without a note: the kernel's own wall. That
//   it is the wall by construction within 0.01 mm is the port test's proof
//   (geometry.port.4257), on the ellipse and with the same kernel call;
// - the inside of every kept face's wall named offset(<face>), the notch's
//   four faces among them;
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside the wall; the bottom wall (0, 0, 5), the notch's
//   back wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.
// The check that refuses a wall closed over a removed face's opening
// (detail::closed_opening_error): a block 100 x 80 x 50, its top removed,
// against the block itself as the wall: refused in words; against its
// right wall 5 thick: no refusal; each body against its wall: no refusal.
// Points the kernel's classifier puts in a right wall by mistake do not
// refuse it (mitcad#7190).

#include <cstdio>
#include <cstdlib>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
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

constexpr double kWall = 10.0;
constexpr double kHeight = 1000.0;

TopoDS_Edge ellipse() {
  return BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1200.0, 720.158));
}

TopoDS_Edge spline() {
  const double xy[8][2] = {{1329.42857143, -60.0},  {1031.14285714, 747.428571429},  {0.0, 706.285714286},
                           {-1031.14285714, 747.428571429}, {-1329.42857143, -60.0}, {-851.142857143, -507.428571429},
                           {0.0, -1066.28571429}, {851.142857143, -507.428571429}};
  NCollection_Array1<gp_Pnt> poles(1, 8);
  for (int i = 0; i < 8; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int> mults(1, 9);
  for (int i = 1; i <= 9; ++i) {
    knots.SetValue(i, i - 1.0);
    mults.SetValue(i, 1);
  }
  return BRepBuilderAPI_MakeEdge(occ::handle<Geom_BSplineCurve>(new Geom_BSplineCurve(poles, knots, mults, 3, true)));
}

TopoDS_Face face_of(const TopoDS_Edge& outline) {
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
}

ShapePtr named(const TopoDS_Shape& solid) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(solid, faces);
}

// The outline extruded 1000 up, the notch cut from its top, faces named.
ShapePtr notched(const TopoDS_Edge& outline) {
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face_of(outline), gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 500.0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  return named(cut.Shape());
}

// The index of the body's face lying at z = `z` (its box within 1e-3 of it).
int face_at_height(const Shape& body, double z) {
  for (int i = 0; i < body.face_count(); ++i) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(i), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > z - 1e-3 && z1 < z + 1e-3) {
      return i;
    }
  }
  return -1;
}

TopAbs_State state_of(const Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid.occt(), gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

void check_shelled(const TopoDS_Edge& outline, const char* what) {
  const ShapePtr body = notched(outline);
  const int top = face_at_height(*body, kHeight);
  CHECK(top >= 0);
  if (top < 0) {
    return;
  }
  const std::string removed = body->face_names(top).front();
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = false;
  spec.tangent_chain = false;
  ShapePtr wall;
  try {
    wall = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  // The kernel's wall, as the port's test measures it: its 13 faces, and no
  // note of a part left solid.
  int faces = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  std::printf("%s: %d faces\n", what, faces);
  CHECK(faces == 13);
  for (const std::string& note : wall->notes()) {
    std::printf("%s: note: %s\n", what, note.c_str());
  }
  CHECK(wall->notes().empty());
  // Open at the removed top, by the check that refuses a closed one.
  CHECK(detail::closed_opening_error(*body, {top}, kWall, wall->occt()).empty());
  for (int i = 0; i < body->face_count(); ++i) {
    const std::string& name = body->face_names(i).front();
    if (name == removed) {
      continue;
    }
    const bool inside = !wall->find_faces("F9:offset(" + name + ")").empty();
    if (!inside) {
      std::fprintf(stderr, "%s: no inside of the wall along %s\n", what, name.c_str());
    }
    CHECK(inside);
  }
  CHECK(state_of(*wall, 0, 0, 500) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 0, 995) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 700, 995) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 0, 5) == TopAbs_IN);
  CHECK(state_of(*wall, 0, 640, 995) == TopAbs_IN);
  CHECK(state_of(*wall, -80, 700, 995) == TopAbs_IN);
}

void test_elliptic_prism() {
  check_shelled(ellipse(), "the elliptic prism");
}

void test_spline_extrusion() {
  check_shelled(spline(), "the spline extrusion");
}

void test_closed_opening_refused() {
  const ShapePtr block = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 100.0, 80.0, 50.0).Shape());
  const int top = face_at_height(*block, 50.0);
  CHECK(top >= 0);
  const std::set<int> removed = {top};
  // The block itself as the wall: closed over the whole top.
  const std::string closed = detail::closed_opening_error(*block, removed, 5.0, block->occt());
  std::printf("the block as its own wall: '%s'\n", closed.c_str());
  CHECK(!closed.empty());
  CHECK(error_message(closed) == detail::kClosedOverOpening);
  // The opening is painted, and named in the detail alone (mitcad#6761).
  CHECK(!block->face_names(top).empty());
  CHECK(closed.find(places_json({face_place(block->face_names(top).front())})) != std::string::npos);
  // Its right wall: the block less its inside (5..95, 5..75, 5..51).
  const TopoDS_Shape inside = BRepPrimAPI_MakeBox(gp_Pnt(5, 5, 5), 90.0, 70.0, 46.0).Shape();
  BRepAlgoAPI_Cut cut(block->occt(), inside);
  CHECK(cut.IsDone() && !cut.HasErrors());
  CHECK(detail::closed_opening_error(*block, removed, 5.0, cut.Shape()).empty());
}

// A block 200 x 200 x 50, its wall 5 thick, every point under the opening taken
// for one in the wall (MITCAD_TEST_OCCT_REFUSES="opening points out of the
// wall", as the kernel's classifier does where its line slips between two faces
// of a wall of hundreds; mitcad#7190): no face of the wall is near them, so the
// right wall is not refused; the block itself, closed over its top, is.
void test_misjudged_points_do_not_count() {
  const ShapePtr block = named(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 200.0, 200.0, 50.0).Shape());
  const int top = face_at_height(*block, 50.0);
  CHECK(top >= 0);
  const TopoDS_Shape inside = BRepPrimAPI_MakeBox(gp_Pnt(5, 5, 5), 190.0, 190.0, 46.0).Shape();
  BRepAlgoAPI_Cut cut(block->occt(), inside);
  CHECK(cut.IsDone() && !cut.HasErrors());
  set_environment("MITCAD_TEST_OCCT_REFUSES", "opening points out of the wall");
  std::vector<std::string> trace;
  std::string right;
  {
    const detail::ShellTraceCapture capture;
    right = detail::closed_opening_error(*block, {top}, 5.0, cut.Shape());
    trace = capture.lines();
  }
  const std::string closed = detail::closed_opening_error(*block, {top}, 5.0, block->occt());
  set_environment("MITCAD_TEST_OCCT_REFUSES", "");
  CHECK(right.empty());
  CHECK(!trace.empty() && trace.back().find("25 points under the removed faces") == 0);
  CHECK(!closed.empty());
}

void test_elliptic_wall_not_refused() {
  const ShapePtr body = notched(ellipse());
  const int top = face_at_height(*body, kHeight);
  CHECK(top >= 0);
  const std::string removed = body->face_names(top).front();
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = false;
  spec.tangent_chain = false;
  ShapePtr wall;
  try {
    wall = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the elliptic wall: %s\n", error.what());
  }
  CHECK(wall != nullptr);
  if (wall) {
    CHECK(detail::closed_opening_error(*body, {top}, kWall, wall->occt()).empty());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_notched_extrusion) {
  test::guarded("test_elliptic_prism", test::test_elliptic_prism);
  test::guarded("test_spline_extrusion", test::test_spline_extrusion);
  test::guarded("test_closed_opening_refused", test::test_closed_opening_refused);
  test::guarded("test_misjudged_points_do_not_count", test::test_misjudged_points_do_not_count);
  test::guarded("test_elliptic_wall_not_refused", test::test_elliptic_wall_not_refused);
  if (test::failures == 0) {
    std::puts("test_shell_notched_extrusion: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
