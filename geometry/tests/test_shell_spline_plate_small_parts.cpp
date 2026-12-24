// SPDX-License-Identifier: MIT
// Sharp closed shells of the stress items' spline plate with small parts on
// its top, each under a 0.24 mm wall (mitcad#4466, follow-up of
// mitcad#4369; the geometry rebuilt here from the items' descriptions).
//
// The plate: a closed periodic spline through (500, 0), (379, 75.7), (0, 90),
// (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110), (329, -65.7) extruded
// 1 up.
//
// - A ball 0.8 across centred on the top's centre, joined, and a 0.48 square
//   pad 0.48 tall turned 45 degrees about the vertical, its +X corner
//   0.0001 inside the top's edge at the +X point (the spline bends in
//   faster on the +Y side, so the pad stands out over the edge there, its
//   underside a face of its own). Moved 0.24 into the material, the ball's
//   sphere (radius 0.16) stays 0.08 clear of the top moved down to 0.76:
//   the ball is left solid (mitcad#4369); the pad's sides, and its top and
//   the underside, twice the wall apart, meet when moved in, and the pad is
//   left solid as a plate.
// - A 0.48 square notch 0.5 deep centred on the top's outer edge at +Y and a
//   tube 0.4 across swept from the top's centre along a quarter circle of
//   radius 1.2, up and then towards +Y: thinner than twice the wall, the
//   tube is left solid.
//
// Both parts were found and could not be taken away: the check that what
// is taken away holds no more than the wall times its area compared the
// whole bodies' volumes, whose fixed-order integration over the spline side
// is off by more than the 0.24 and 0.6 mm3 such a part is allowed (94 mm3
// for the ball's 0.134). Each
// shell is one valid solid with one void; the void is exactly the one of
// the plate without the parts (the shells differ by the parts' volumes
// alone), and the parts are solid.
//
// Each part is a ctest of its own (the argument `ball_and_pad` or `tube`;
// none: both), with the plate without it shelled beside it: together they
// took 125 to 140 s in the bundle checks (mitcad#6054). Every shell and
// every measurement of the walls prints its time.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.24;
constexpr double kPi = 3.14159265358979323846;

// Prints the time from its making to its end as `what`'s.
class Timed {
public:
  explicit Timed(std::string what) : m_what(std::move(what)), m_from(std::chrono::steady_clock::now()) {}
  Timed(const Timed&) = delete;
  Timed& operator=(const Timed&) = delete;
  ~Timed() {
    const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - m_from).count();
    std::printf("time %s: %.1f s\n", m_what.c_str(), seconds);
    std::fflush(stdout);
  }

private:
  std::string m_what;
  std::chrono::steady_clock::time_point m_from;
};

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(shape, gp_Pnt(x, y, z), 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The volume of `shape` less `tool` (adaptive integration), or -1 where the
// cut fails.
double volume_less(const TopoDS_Shape& shape, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Cut cut;
  {
    const Timed timed("the walls cut from each other");
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(shape);
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(tool);
    cut.SetArguments(arguments);
    cut.SetTools(tools);
    cut.Build();
  }
  if (!cut.IsDone() || cut.HasErrors()) {
    return -1.0;
  }
  const Timed timed("what is left of the cut measured");
  GProp_GProps props;
  BRepGProp::VolumeProperties(cut.Shape(), props, 1e-9, true);
  return std::abs(props.Mass());
}

// The plate (see the header), with the notch when asked; null where a step
// fails.
TopoDS_Shape plate(bool notch) {
  const double xy[8][2] = {{500.0, 0.0},   {379.0, 75.7},   {0.0, 90.0},   {-379.0, 75.7},
                           {-500.0, 0.0},  {-329.0, -65.7}, {0.0, -110.0}, {329.0, -65.7}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-5);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  if (!interpolate.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Face base =
      BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge()).Wire(), true);
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, 1.0)).Shape();
  if (!notch) {
    return body;
  }
  BRepAlgoAPI_Cut cut(body, BRepPrimAPI_MakeBox(gp_Pnt(-0.24, 89.76, 0.5), 0.48, 0.48, 0.5).Shape());
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  return cut.Shape();
}

// `body` with `part` joined to it; null where the join fails.
TopoDS_Shape joined(const TopoDS_Shape& body, const TopoDS_Shape& part) {
  if (body.IsNull()) {
    return body;
  }
  BRepAlgoAPI_Fuse fuse(body, part);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  return fuse.Shape();
}

// The plate with the turned pad near its +X point and the ball at the top's
// centre.
TopoDS_Shape plate_with_ball_and_pad() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(499.42048874503047, -0.24, 1.0), 0.48, 0.48, 0.48).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(499.6604887450305, 0.0, 1.0), gp_Dir(0, 0, 1)), 0.25 * kPi);
  const TopoDS_Shape pad = BRepBuilderAPI_Transform(box, turn, true).Shape();
  return joined(joined(plate(false), pad), BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 1.0), 0.4).Shape());
}

// The notched plate with the tube: the circle 0.4 across swept along the
// quarter circle of radius 1.2 centred at (0, 1.2, 1) from (0, 0, 1),
// heading up, to (0, 1.2, 2.2), heading towards +Y (a quarter of a torus,
// its start on the top).
TopoDS_Shape notched_plate_with_tube() {
  // Turning about -X from -Y towards +Z.
  const gp_Ax2 axes(gp_Pnt(0.0, 1.2, 1.0), gp_Dir(-1, 0, 0), gp_Dir(0, -1, 0));
  return joined(plate(true), BRepPrimAPI_MakeTorus(axes, 1.2, 0.2, 0.5 * kPi).Shape());
}

ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The body's sharp closed shell 0.24 inside; null (a failed check) where
// it fails.
ShapePtr shelled(const TopoDS_Shape& body, const char* what) {
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return nullptr;
  }
  ShellSpec spec;
  spec.inside = kWall;
  spec.rounded = false;
  const Timed timed(std::string(what) + ": the shell");
  try {
    ShapePtr result = shell("F9", *named(body), spec);
    CHECK(result != nullptr);
    return result;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
    CHECK(false);
    return nullptr;
  }
}

// The wall: one valid solid with one void, a note that the part is left
// solid, and the same void as the plain plate's shell (`plain`): the wall
// less the plain one holds the part's volume above the top (`part`), the
// plain one less the wall nothing.
void check_wall(const ShapePtr& result, const ShapePtr& plain, double part, const char* what) {
  const TopoDS_Shape& wall = result->occt();
  {
    const Timed timed(std::string(what) + ": the wall checked");
    CHECK(BRepCheck_Analyzer(wall).IsValid());
  }
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  bool left_solid = false;
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", what, note.c_str());
    left_solid = left_solid || note.find("left solid") != std::string::npos;
  }
  CHECK(left_solid);
  CHECK(plain != nullptr);
  if (!plain) {
    return;
  }
  const double more = volume_less(wall, plain->occt());
  const double less = volume_less(plain->occt(), wall);
  std::printf("%s: the wall holds %.6f mm3 more than the plain plate's (the part %.6f), %.6f less\n", what, more,
              part, less);
  CHECK(more >= 0.0 && std::abs(more - part) < 1e-3);
  CHECK(less >= 0.0 && less < 1e-3);
}

void test_ball_and_pad() {
  const ShapePtr result = shelled(plate_with_ball_and_pad(), "the plate with a ball and a pad");
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  // The void under the top's wall, under the ball too; the top's wall, the
  // ball and the pad solid.
  CHECK(!in_solid(wall, 0.0, 30.0, 0.5));
  CHECK(!in_solid(wall, -400.0, 0.0, 0.5));
  CHECK(!in_solid(wall, 0.0, 0.0, 0.5));
  CHECK(!in_solid(wall, 0.0, 0.0, 0.7));
  CHECK(in_solid(wall, 0.0, 0.0, 0.88));
  CHECK(in_solid(wall, 0.0, 0.0, 1.2));
  CHECK(in_solid(wall, 0.0, 0.3, 1.1));
  CHECK(in_solid(wall, 499.66, 0.0, 1.3));
  CHECK(in_solid(wall, 0.0, 30.0, 0.12));
  CHECK(in_solid(wall, 0.0, 30.0, 0.88));
  // The half ball above the top and the pad.
  const double part = 2.0 / 3.0 * kPi * 0.4 * 0.4 * 0.4 + 0.48 * 0.48 * 0.48;
  check_wall(result, shelled(plate(false), "the plain plate"), part, "the plate with a ball and a pad");
}

void test_tube() {
  const ShapePtr result = shelled(notched_plate_with_tube(), "the notched plate with a tube");
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  // The void, under the tube too, and round the notch as without the tube;
  // the top's wall and the tube solid; the notch open.
  CHECK(!in_solid(wall, 0.0, 30.0, 0.5));
  CHECK(!in_solid(wall, 0.0, 0.0, 0.5));
  CHECK(!in_solid(wall, 0.0, 89.4, 0.7));
  CHECK(!in_solid(wall, 0.0, 89.6, 0.25));
  CHECK(in_solid(wall, 0.0, 0.0, 0.88));
  CHECK(in_solid(wall, 0.0, 0.0, 1.1));
  CHECK(in_solid(wall, 0.0, 1.2 - 1.2 * std::sqrt(0.5), 1.0 + 1.2 * std::sqrt(0.5)));
  CHECK(in_solid(wall, 0.0, 1.15, 2.2));
  CHECK(in_solid(wall, 0.0, 89.6, 0.7));
  CHECK(in_solid(wall, 0.36, 89.9, 0.8));
  CHECK(!in_solid(wall, 0.0, 89.9, 0.8));
  // The quarter torus: its tube's section times the length of its centre
  // line.
  const double part = kPi * 0.2 * 0.2 * (0.5 * kPi * 1.2);
  check_wall(result, shelled(plate(true), "the notched plate"), part, "the notched plate with a tube");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(shell_spline_plate_small_parts) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (argc > 2 || !(part.empty() || part == "ball_and_pad" || part == "tube")) {
    std::fprintf(stderr, "usage: test_shell_spline_plate_small_parts [ball_and_pad | tube]\n");
    return 2;
  }
  if (part.empty() || part == "ball_and_pad") {
    test::guarded("test_ball_and_pad", test::test_ball_and_pad);
  }
  if (part.empty() || part == "tube") {
    test::guarded("test_tube", test::test_tube);
  }
  if (test::failures == 0) {
    std::puts("test_shell_spline_plate_small_parts: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
