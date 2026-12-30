// SPDX-License-Identifier: MIT
// A modelled thread in a blind hole, shelled 1.2 mm inside with no face
// removed (a closed void) (mitcad#2968, the CAD acid tests' acid-3 with its
// thread).
//
// A block 40 x 40 x 30 with a hole 4.9175 across (the thread's minor diameter,
// as the Hole feature drills it) and 20 deep from the middle of its top, an
// M6x1 internal thread (the basic profile, roots at radius 3) modelled along
// its upper 15, running out through the hole's mouth. The thread's teeth are
// thinner than twice the wall: their flanks are the cavity's thin faces. The
// thin part grew from them across the convex edges at the hole's mouth over
// the top face into every face the block's convex edges reach, could not be
// taken away, and the shell was refused. It now grows only into the faces no
// wider than twice the wall (the crests and the flanks beside them), the teeth
// are taken away before the offset, and the wall runs round the roots: 1.2
// from the roots (radius 4.2 from 13.8 up) and from the plain bore under the
// thread (radius 3.6587 from 8.8 up).
//
// The cavity: the block 2.4 smaller (37.6 x 37.6 x 27.6 = 39 019.776 mm3)
// less those two cylinders up to the cavity's top at 28.8 (831.265 and
// 210.272 mm3): 37 978.2 mm3, within what the inside of the wall could do
// along the teeth (the offset of the flanks lies between radius 3.9 and
// 4.2).
//
// The shell first asks the kernel for the offset of the whole body, thread
// and all (mitcad#7359). Every flank vanishes there; without port patch 7359
// nearly all of them stayed, and each was intersected with its neighbours.
// The time of that step, as the shell's trace gives it, is held against a
// control's that meets the same faces: the common of the body with itself 0.3
// higher. In the OCCT lab, on the thread of the reported block: 1.1 s with the
// patch, 7.7 s without, the control 3.7 s.
//
// The reported block is cut again after its thread (small holes, a notch), and
// the first such cut's merge joins the thread's root, a face a turn as the
// thread is made, into one face over all the turns: the body the patch is for.
// So the block is made 1 mm too long here and cut to its length after the
// thread. The body as the thread leaves it, the same shape with 16 faces for
// the root, is held to the same bound, with the hole of the Hole feature, whose
// wall's seam lies where the thread's turns meet, and with one drilled by a
// cylinder on the world's axes, whose seam lies a quarter turn from there and
// cuts every crest (mitcad#7596). Without port patch 7596 the root's turns
// counted as gone, for their two ends lie in one line, and the flanks stayed: 8
// to 9 s in the lab for 1.1 s, the control 4.2 s.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/hole.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/reference.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 1.2;
// M6x1, the basic profile (H = 0.866025 P); the hole is drilled to its minor
// diameter, as the Hole feature drills a tapped hole.
constexpr double kH = 0.86602540378443864676;
constexpr double kMajor = 6.0;
constexpr double kMinor = 6.0 - 1.25 * kH;
constexpr double kPitchDiameter = 6.0 - 0.75 * kH;
// The block's corner: its hole stands at (40, 30), as in the reported block.
constexpr double kCornerX = 20.0;
constexpr double kCornerY = 10.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// (The point measured from the block's corner.)
bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point.Translated(gp_Vec(kCornerX, kCornerY, 0.0)), 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The faces of the shape with a name starting with `prefix`.
int faces_starting(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        ++count;
        break;
      }
    }
  }
  return count;
}

// The faces of the thread's root: those on cylinders of its major radius.
int root_faces(const Shape& shape) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f), false);
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kMajor / 2.0) < 1e-6) {
      ++count;
    }
  }
  return count;
}

// The name of the hole's wall, of this diameter; empty where there is none.
std::string bore_name(const Shape& body, double diameter) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f), false);
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - diameter / 2.0) < 1e-9 &&
        !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// How the threaded block is made, the same shape each time: cut to its length
// after the thread, 1 mm off its side at x = 40; as its thread leaves it; and
// so with its hole drilled by a cylinder on the world's axes.
enum class Made { CutAfter, AsThreaded, DrilledByCylinder };

const char* name_of(Made made) {
  switch (made) {
  case Made::CutAfter:
    return "cut after its thread";
  case Made::AsThreaded:
    return "as its thread leaves it";
  case Made::DrilledByCylinder:
    break;
  }
  return "drilled by a cylinder";
}

ShapePtr threaded_block(Made made) {
  const bool cut_after = made == Made::CutAfter;
  // (4.917 as mitcad#7596 gives it, on the thread's crest)
  const double diameter = made == Made::DrilledByCylinder ? 4.917 : kMinor;
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(kCornerX, kCornerY, 0.0);
  block.a = cut_after ? 41.0 : 40.0;
  block.b = 40.0;
  block.c = 30.0;
  const ShapePtr whole = primitive(block);
  ShapePtr tool;
  if (made == Made::DrilledByCylinder) {
    PrimitiveSpec cylinder;
    cylinder.feature = "F2";
    cylinder.kind = PrimitiveKind::Cylinder;
    cylinder.frame.origin = gp_Pnt(kCornerX + 20.0, kCornerY + 20.0, 10.0);
    cylinder.a = diameter / 2.0;
    cylinder.c = 21.0;
    tool = primitive(cylinder);
  } else {
    HoleSpec hole;
    hole.feature = "F2";
    hole.positions = {gp_Ax1(gp_Pnt(kCornerX + 20.0, kCornerY + 20.0, 30.0), gp_Dir(0, 0, -1))};
    hole.diameter = diameter;
    hole.flat = true;
    hole.extent = HoleExtent::Distance;
    hole.depth = 20.0;
    hole.bodies = {whole};
    tool = hole_tool(hole);
  }
  const BooleanResult cut = boolean(BooleanOp::Cut, {whole.get()}, *tool);
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr body = cut.pieces.front().shape;
  const std::string bore = bore_name(*body, diameter);
  CHECK(!bore.empty());
  if (bore.empty()) {
    return nullptr;
  }
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {bore};
  spec.pitch = 1.0;
  spec.major = kMajor;
  spec.minor = kMinor;
  spec.pitch_diameter = kPitchDiameter;
  spec.full_length = false;
  spec.length = 15.0;
  spec.offset = 0.0;
  // (from the hole's mouth, whichever way the wall's axis points)
  spec.high_end = face_cylinder(*body, bore).axis.Direction().Z() > 0.0;
  const ShapePtr threaded = modeled_thread(*body, spec);
  if (!cut_after) {
    return threaded;
  }
  PrimitiveSpec rest;
  rest.feature = "F3";
  rest.kind = PrimitiveKind::Box;
  rest.frame.origin = gp_Pnt(kCornerX + 40.0, kCornerY - 1.0, -1.0);
  rest.a = 2.0;
  rest.b = 42.0;
  rest.c = 32.0;
  const BooleanResult trimmed = boolean(BooleanOp::Cut, {threaded.get()}, *primitive(rest));
  CHECK(trimmed.pieces.size() == 1);
  return trimmed.pieces.size() == 1 ? trimmed.pieces.front().shape : nullptr;
}

// The seconds the common of the body with itself 0.3 higher takes.
double control_seconds(const TopoDS_Shape& body) {
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0.0, 0.0, 0.3));
  const TopoDS_Shape first = BRepBuilderAPI_Copy(body).Shape();
  const TopoDS_Shape second = BRepBuilderAPI_Transform(body, up, true).Shape();
  const auto start = std::chrono::steady_clock::now();
  BRepAlgoAPI_Common common(first, second);
  const std::chrono::duration<double> took = std::chrono::steady_clock::now() - start;
  CHECK(common.IsDone() && !common.HasErrors());
  return took.count();
}

// The seconds of the shell's first step in the kernel, the offset of the
// whole body, from the line of its trace ("offset: the kernel's offset: 1.234
// s", or ", failed: 1.234 s": the shell makes its cavity another way then);
// negative where there is none.
double offset_seconds(const std::vector<std::string>& trace) {
  const std::string step = "offset: the kernel's offset";
  for (const std::string& line : trace) {
    if (line.compare(0, step.size(), step) == 0) {
      const std::size_t colon = line.rfind(": ");
      return std::strtod(line.c_str() + colon + 2, nullptr);
    }
  }
  return -1.0;
}

void test_threaded_hole(Made made) {
  const char* const which = name_of(made);
  const ShapePtr body = threaded_block(made);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int teeth = faces_starting(*body, "T:thread(");
  CHECK(teeth > 0);
  const int roots = root_faces(*body);
  std::printf("threaded hole, %s: %d faces, %d of them the thread's root\n", which, body->face_count(), roots);
  // (One face over all the turns after the cut, a face a turn before it.)
  CHECK(made == Made::CutAfter ? roots == 1 : roots > 1);
  ShellSpec spec;
  spec.inside = kWall;
  const double control = control_seconds(body->occt());
  ShapePtr result;
  std::vector<std::string> trace;
  {
    const mitcad::geometry::detail::ShellTraceCapture capture;
    try {
      result = shell("F9", *body, spec);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the shell failed: %s\n", error.what());
    }
    trace = capture.lines();
  }
  const double offset = offset_seconds(trace);
  std::printf("threaded hole, %s: the kernel's offset %.2f s, the control %.2f s\n", which, offset, control);
  CHECK(offset >= 0.0);
  const bool in_time = offset < control;
  CHECK(in_time);
  if (!result || offset < 0.0 || !in_time) {
    for (const std::string& line : trace) {
      std::printf("threaded hole: trace: %s\n", line.c_str());
    }
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow inside.
  CHECK(!in_solid(wall, gp_Pnt(8.0, 8.0, 15.0)));
  CHECK(!in_solid(wall, gp_Pnt(32.0, 32.0, 20.0)));
  // The hole open, the wall round the thread's roots, hollow beyond it.
  CHECK(!in_solid(wall, gp_Pnt(20.0, 20.0, 22.0)));
  CHECK(in_solid(wall, gp_Pnt(23.6, 20.0, 22.0)));
  CHECK(in_solid(wall, gp_Pnt(20.0, 16.4, 25.0)));
  CHECK(!in_solid(wall, gp_Pnt(24.8, 20.0, 22.0)));
  CHECK(!in_solid(wall, gp_Pnt(20.0, 15.2, 25.0)));
  // Round the plain bore under the thread and under its floor.
  CHECK(in_solid(wall, gp_Pnt(23.0, 20.0, 12.0)));
  CHECK(!in_solid(wall, gp_Pnt(24.2, 20.0, 12.0)));
  CHECK(in_solid(wall, gp_Pnt(20.0, 20.0, 9.5)));
  CHECK(!in_solid(wall, gp_Pnt(20.0, 20.0, 8.0)));
  // The outer walls 1.2.
  CHECK(in_solid(wall, gp_Pnt(0.6, 20.0, 15.0)));
  CHECK(in_solid(wall, gp_Pnt(8.0, 20.0, 29.4)));
  CHECK(!in_solid(wall, gp_Pnt(8.0, 20.0, 28.5)));
  CHECK(in_solid(wall, gp_Pnt(8.0, 20.0, 0.6)));
  // The teeth keep their faces.
  CHECK(faces_starting(*result, "T:thread(") == teeth);
  const double cavity = volume_of(body->occt()) - volume_of(wall);
  std::printf("threaded hole, %s: cavity %.3f mm3\n", which, cavity);
  CHECK(cavity > 37880.0);
  CHECK(cavity < 38060.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_threaded_hole) {
  test::guarded("test_threaded_hole, cut after the thread", [] { test::test_threaded_hole(test::Made::CutAfter); });
  test::guarded("test_threaded_hole, as the thread leaves it",
                [] { test::test_threaded_hole(test::Made::AsThreaded); });
  test::guarded("test_threaded_hole, drilled by a cylinder",
                [] { test::test_threaded_hole(test::Made::DrilledByCylinder); });
  if (test::failures == 0) {
    std::puts("test_shell_threaded_hole: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
