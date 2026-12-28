// SPDX-License-Identifier: MIT
// The shell of a threaded rod whose wall is thinner than the thread is deep
// (mitcad#3733): the inside of the wall follows the thread.
//
// A rod 1 across and 2 long with an M1x0.25 thread (the basic profile: the
// roots at radius 0.364684, 0.135 deep) over its side, shelled 0.1 inside
// with no face removed. No point of the void's faces along the thread lies
// nearer than 0.1 to the threaded body's surface, and each of those faces
// lies exactly 0.1 from it where its foot is on the thread's face (the wall
// is sharp: past a groove's root corners the offsets of the root and the
// flanks are extended until they meet, a little farther away from the
// corner than the wall), and the void is the rod's
// inside from 0.1 to 1.9 less the offsets of the grooves: its section
// across the axis is the same all along (the thread is screw-symmetric),
// (pi / P) times the integral over a pitch of r^2 along the axis of the
// void's section through the axis. That section, worked out from the
// offsets of the thread's screw surfaces (a flank's normal leaves its
// section's plane, so its offset is screwed back into it): the root's
// offset at radius 0.264684, the flanks' meeting in a ridge at 0.326097
// (the crests vanish: a crest is narrower than twice the wall); the
// section's area 0.235593063976, 0.233806618342 for two starts (the helix
// twice as steep), either hand. The void: 1.8 times that.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.1;
constexpr double kPitch = 0.25;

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

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

bool starts_with(const std::string& name, const std::string& prefix) {
  return name.compare(0, prefix.size(), prefix) == 0;
}

ShapePtr rod() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  spec.a = 0.5;
  spec.c = 2.0;
  return primitive(spec);
}

// M1x0.25, the basic profile, over the rod's side.
ThreadSpec m1(bool right_handed, int starts) {
  const double h = std::sqrt(3.0) / 2.0 * kPitch;
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {"F1:side0"};
  spec.pitch = kPitch;
  spec.starts = starts;
  spec.major = 1.0;
  spec.minor = 1.0 - 1.25 * h;
  spec.pitch_diameter = 1.0 - 0.75 * h;
  spec.right_handed = right_handed;
  return spec;
}

// The farthest a point of the void may lie from the threaded body's surface.
constexpr double kFarthest = 1.5 * kWall;

// A face of the threaded body's surface, its box grown by kFarthest, and
// the measurement with the face loaded once for every point.
struct OutsideFace {
  Bnd_Box box;
  std::unique_ptr<BRepExtrema_DistShapeShape> distance;
};

std::vector<OutsideFace> faces_of(const TopoDS_Shell& surface) {
  std::vector<OutsideFace> faces;
  for (TopExp_Explorer it(surface, TopAbs_FACE); it.More(); it.Next()) {
    OutsideFace face;
    BRepBndLib::Add(it.Current(), face.box);
    face.box.Enlarge(kFarthest);
    face.distance = std::make_unique<BRepExtrema_DistShapeShape>();
    face.distance->LoadS2(it.Current());
    faces.push_back(std::move(face));
  }
  return faces;
}

// The point's distance from the surface: from the faces whose grown box
// holds it, for any other face is farther than kFarthest. Farther than that
// (1e9) where no box holds it; -1 where a measurement is not done.
double distance_to(std::vector<OutsideFace>& faces, const gp_Pnt& point) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point).Vertex();
  double nearest = 1.0e9;
  for (OutsideFace& face : faces) {
    if (face.box.IsOut(point)) {
      continue;
    }
    face.distance->LoadS1(vertex);
    if (!face.distance->Perform() || !face.distance->IsDone()) {
      return -1.0;
    }
    nearest = std::min(nearest, face.distance->Value());
  }
  return nearest;
}

void check_rod(const char* what, bool right_handed, int starts, double area) {
  const ShapePtr plain = rod();
  CHECK(plain != nullptr);
  if (!plain) {
    return;
  }
  const ThreadSpec spec = m1(right_handed, starts);
  ShapePtr threaded;
  ShapePtr result;
  try {
    threaded = modeled_thread(*plain, spec);
    ShellSpec shell_spec;
    shell_spec.inside = kWall;
    const ShapePtr hollow_plain = shell("S", *plain, shell_spec);
    result = threaded_shell("S", *threaded, *plain, *hollow_plain, spec, kWall);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow on the axis, solid in the wall at the ends.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 1.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 0.15)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 0.05)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1.95)));
  // The void.
  const double cavity = volume_of(threaded->occt()) - volume_of(wall);
  const double expected = area * (2.0 - 2.0 * kWall);
  std::printf("%s: void %.9f mm3, expected %.9f\n", what, cavity, expected);
  CHECK(std::abs(cavity - expected) < 1e-5);
  // The void's faces along the thread, 0.1 from the threaded body's
  // surface where they lie away from the rod's ends.
  TopExp_Explorer solids(threaded->occt(), TopAbs_SOLID);
  CHECK(solids.More());
  if (!solids.More()) {
    return;
  }
  std::vector<OutsideFace> outside = faces_of(BRepClass3d::OuterShell(TopoDS::Solid(solids.Current())));
  int along = 0;
  int measured = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    const auto& names = result->face_names(f);
    if (std::none_of(names.begin(), names.end(),
                     [](const std::string& name) { return starts_with(name, "S:offset(T:thread(F1:side0))"); })) {
      continue;
    }
    ++along;
    const TopoDS_Face& face = result->face(f);
    double u1 = 0.0;
    double u2 = 0.0;
    double v1 = 0.0;
    double v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const BRepAdaptor_Surface adaptor(face);
    const gp_Pnt middle = adaptor.Value(0.5 * (u1 + u2), 0.5 * (v1 + v2));
    if (middle.Z() < 0.5 || middle.Z() > 1.5 || measured >= 24) {
      continue;
    }
    // The wall is sharp: the offsets of a groove's root and flanks are
    // extended until they meet, so where a point's foot on its face's
    // offset surface lies past that face's edge (on a flank's extension
    // below the root), the nearest point of the thread is the root's
    // corner, a little farther than the wall. No point of the void lies
    // nearer than the wall, and each face lies exactly the wall away where
    // its foot is on the thread's face (the middle of a root's offset, a
    // flank's offset towards its ridge): a grid over the face's points.
    constexpr int kGrid = 9;
    double nearest = 1.0e9;
    int sampled = 0;
    for (int i = 1; i <= kGrid; ++i) {
      for (int j = 1; j <= kGrid; ++j) {
        const gp_Pnt2d uv(u1 + (u2 - u1) * i / (kGrid + 1), v1 + (v2 - v1) * j / (kGrid + 1));
        if (BRepClass_FaceClassifier(face, uv, 1e-9).State() != TopAbs_IN) {
          continue;
        }
        const gp_Pnt p = adaptor.Value(uv.X(), uv.Y());
        const double distance = distance_to(outside, p);
        CHECK(distance >= 0.0);
        if (distance < 0.0) {
          continue;
        }
        ++sampled;
        nearest = std::min(nearest, distance);
        if (distance < kWall - 2e-6 || distance > kFarthest) {
          std::fprintf(stderr, "%s: a point of the void lies %.9f from the thread\n", what, distance);
          CHECK(false);
        }
      }
    }
    if (sampled < 3) {
      continue;
    }
    ++measured;
    if (std::abs(nearest - kWall) > 2e-6) {
      std::fprintf(stderr, "%s: a face of the void lies at least %.9f from the thread\n", what, nearest);
      CHECK(false);
    }
  }
  std::printf("%s: %d faces of the void along the thread, %d measured\n", what, along, measured);
  CHECK(along > 0);
  CHECK(measured > 6);
  // The thread's faces stay as they were.
  int teeth = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    const auto& names = result->face_names(f);
    if (std::any_of(names.begin(), names.end(),
                    [](const std::string& name) { return starts_with(name, "T:thread(F1:side0)"); })) {
      ++teeth;
    }
  }
  int threaded_teeth = 0;
  for (int f = 0; f < threaded->face_count(); ++f) {
    const auto& names = threaded->face_names(f);
    if (std::any_of(names.begin(), names.end(),
                    [](const std::string& name) { return starts_with(name, "T:thread(F1:side0)"); })) {
      ++threaded_teeth;
    }
  }
  CHECK(teeth == threaded_teeth);
}

void test_right_hand() { check_rod("right-hand", true, 1, 0.235593063976); }

void test_left_hand_two_starts() { check_rod("left-hand, two starts", false, 2, 0.233806618342); }

// A wall that leaves no void inside the thread's core is refused in words.
void test_no_core() {
  const ShapePtr plain = rod();
  const ThreadSpec spec = m1(true, 1);
  const ShapePtr threaded = modeled_thread(*plain, spec);
  ShellSpec shell_spec;
  shell_spec.inside = 0.12;
  const ShapePtr hollow_plain = shell("S", *plain, shell_spec);
  CHECK(throws_with([&] { threaded_shell("S", *threaded, *plain, *hollow_plain, spec, 0.4); },
                    "the shell's wall is thicker than the thread's core is wide: no void is left"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(threaded_shell) {
  test::guarded("test_right_hand", test::test_right_hand);
  test::guarded("test_left_hand_two_starts", test::test_left_hand_two_starts);
  test::guarded("test_no_core", test::test_no_core);
  if (test::failures == 0) {
    std::puts("test_threaded_shell: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
