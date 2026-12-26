// SPDX-License-Identifier: MIT
// A screw whose thread is long rational B-spline faces, opened and shaded
// as the 3D view does it (mitcad#4726, GitHub mitcad/Mitcad#1629).
//
// The reported design (`github-1629/` under MITCAD_MITCAD_REPORTED, a STEP
// file in a zip archive found by its content id, never committed): one
// solid of 376 faces, 800 mm long, its thread five helical faces of
// about 160 turns each (rational B-spline surfaces of up to 6 x 1785
// poles, their edges B-spline curves of up to 1775 points). It took 90 s
// to open on the reporter's machine, and the thread's faces stayed
// unshaded: the view's final tier gave them up after its time for a face
// (kViewFaceSeconds). The test reads the file as the import reads it
// (io::read_step), meshes the body with the view's final tier
// (viewMeshOptions, its time for a face included, through a range that can
// be stopped, as the job's), and checks that the solid is the file's (one
// valid solid of 376 faces) and that every face got a triangulation: none
// failed, given up or abandoned, and the triangles enclose the solid's
// volume within what the view's deviation allows (the solid's area times
// it: a body of 800 mm meshes at 0.5 mm, its thread's helix edges and the
// shank's circles cut by their size, 12 to 14 pieces a turn, mitcad#879 and
// mitcad#4726). The meshing takes at most kMeshSeconds (times
// MITCAD_TEST_TIME_SCALE), on the wall clock, as it runs on several threads:
// the ctest is a timed test (RUN_SERIAL, label `timing`, mitcad#4872), run
// alone on a calm host. The read before it is printed, not bounded: it is
// the import's time, not the view's (mitcad#7017).
// Skipped without the variable or the archive.
//
// test_app_view view_thread_reported <work folder>: the archive's STEP
// file is unpacked there.

#include "view/ViewTessellation.hpp"
#include "mitcad/io/mesh.hpp"
#include "mitcad/io/step.hpp"

#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <string>
#include <utility>
#include <vector>

#include <zlib.h>

#include <QByteArray>
#include <QCryptographicHash>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace {

int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_thread_reported.cpp:%d: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

// The reporter's archive: the first 8 hex digits of its SHA-256.
constexpr const char* kContentId = "4b88bf43";
// The meshing's own limit: 1.5 s on a calm host, 7 to 8 s on one the
// check's other tests loaded. A thread face the mesher does not get through
// takes the view's whole time for a face (kViewFaceSeconds, 60 s).
constexpr double kMeshSeconds = 10.0;

using Clock = std::chrono::steady_clock;

double seconds_since(Clock::time_point start) {
  return std::chrono::duration<double>(Clock::now() - start).count();
}

// A range that is never stopped but can be (the display job's): the faces
// are meshed on the meshing's own threads and given up after their time
// (io::mesh_in_place, MeshOptions::face_seconds).
class NeverStop : public Message_ProgressIndicator {
public:
  bool UserBreak() override { return false; }
  void Show(const Message_ProgressScope&, const bool) override {}
};

std::string env(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, name) == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv(name);
  return value == nullptr ? std::string() : std::string(value);
#endif
}

// The reporter's archive in `github-1629/` under MITCAD_MITCAD_REPORTED, by
// its content id; empty when it is not there.
std::filesystem::path reported_archive() {
  const std::string reported = env("MITCAD_MITCAD_REPORTED");
  if (reported.empty()) {
    return {};
  }
  const std::filesystem::path folder = std::filesystem::path(reported) / "github-1629";
  std::error_code error;
  if (!std::filesystem::is_directory(folder, error)) {
    return {};
  }
  for (const auto& entry : std::filesystem::directory_iterator(folder, error)) {
    if (!entry.is_regular_file() || entry.path().extension() != ".zip") {
      continue;
    }
    std::ifstream in(entry.path(), std::ios::binary);
    const std::string bytes((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
    const QByteArray hash =
        QCryptographicHash::hash(QByteArray(bytes.data(), static_cast<int>(bytes.size())), QCryptographicHash::Sha256)
            .toHex();
    if (hash.startsWith(kContentId)) {
      return entry.path();
    }
  }
  return {};
}

// The archive's first entry (its deflated STEP file) unpacked into
// `folder`; empty when it cannot be.
std::string unpack(const std::filesystem::path& archive, const std::filesystem::path& folder) {
  std::ifstream in(archive, std::ios::binary);
  const std::string zip((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
  const auto u16 = [&zip](std::size_t at) {
    return static_cast<std::uint32_t>(static_cast<unsigned char>(zip[at])) |
           (static_cast<std::uint32_t>(static_cast<unsigned char>(zip[at + 1])) << 8);
  };
  const auto u32 = [&u16](std::size_t at) { return u16(at) | (u16(at + 2) << 16); };
  if (zip.size() < 30 || u32(0) != 0x04034b50u || u16(8) != 8) {
    std::fprintf(stderr, "the archive's first entry is not deflated\n");
    return {};
  }
  const std::size_t packed = u32(18);
  const std::size_t size = u32(22);
  const std::size_t data = 30 + u16(26) + u16(28);
  if (data + packed > zip.size()) {
    std::fprintf(stderr, "the archive is cut short\n");
    return {};
  }
  std::string text(size, '\0');
  z_stream stream{};
  if (inflateInit2(&stream, -MAX_WBITS) != Z_OK) {
    return {};
  }
  stream.next_in = reinterpret_cast<Bytef*>(const_cast<char*>(zip.data() + data));
  stream.avail_in = static_cast<uInt>(packed);
  stream.next_out = reinterpret_cast<Bytef*>(text.data());
  stream.avail_out = static_cast<uInt>(size);
  const int status = inflate(&stream, Z_FINISH);
  inflateEnd(&stream);
  if (status != Z_STREAM_END) {
    std::fprintf(stderr, "the archive's entry could not be unpacked\n");
    return {};
  }
  std::filesystem::create_directories(folder);
  const std::string path = (folder / "reported-1629.step").string();
  std::ofstream out(path, std::ios::binary);
  out.write(text.data(), static_cast<std::streamsize>(text.size()));
  return out ? path : std::string();
}

// The volume the faces' triangulations enclose (each triangle's signed
// volume about the origin, by its face's orientation), and how many faces
// have none.
double triangulated_volume(const TopoDS_Shape& shape, int& bare) {
  double sixfold = 0.0;
  bare = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      ++bare;
      continue;
    }
    const bool reversed = face.Orientation() == TopAbs_REVERSED;
    for (int t = 1; t <= triangulation->NbTriangles(); ++t) {
      int a = 0;
      int b = 0;
      int c = 0;
      triangulation->Triangle(t).Get(a, b, c);
      if (reversed) {
        std::swap(b, c);
      }
      const gp_Vec pa(triangulation->Node(a).Transformed(location.Transformation()).XYZ());
      const gp_Vec pb(triangulation->Node(b).Transformed(location.Transformation()).XYZ());
      const gp_Vec pc(triangulation->Node(c).Transformed(location.Transformation()).XYZ());
      sixfold += pa.Dot(pb.Crossed(pc));
    }
  }
  return sixfold / 6.0;
}

void check_reported_screw(const std::filesystem::path& work) {
  const std::filesystem::path archive = reported_archive();
  if (archive.empty()) {
    std::printf("view_thread_reported: skipped (MITCAD_MITCAD_REPORTED has no github-1629 archive %s)\n",
                kContentId);
    return;
  }
  const std::string path = unpack(archive, work);
  CHECK(!path.empty());
  if (path.empty()) {
    return;
  }

  const Clock::time_point start = Clock::now();
  const std::vector<mitcad::io::Body> bodies = mitcad::io::read_step(path);
  const double read = seconds_since(start);
  CHECK(bodies.size() == 1);
  if (bodies.size() != 1) {
    return;
  }
  const TopoDS_Shape& solid = bodies.front().shape;

  const Clock::time_point meshStart = Clock::now();
  const occ::handle<NeverStop> never = new NeverStop();
  mitcad::io::MeshReport report;
  const bool done = mitcad::io::mesh_in_place(solid, mitcad::viewMeshOptions(), never->Start(), &report);
  const double meshing = seconds_since(meshStart);
  std::printf("view_thread_reported: read %.1f s, meshed %.1f s (limit %g s); %s\n", read, meshing,
              mitcad::test_time::limit(kMeshSeconds), report.line().c_str());

  // The solid is the file's.
  int faces = 0;
  int solids = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  for (TopExp_Explorer it(solid, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  GProp_GProps properties;
  BRepGProp::VolumeProperties(solid, properties);
  const double volume = properties.Mass();
  GProp_GProps surface;
  BRepGProp::SurfaceProperties(solid, surface);
  const double area = surface.Mass();
  const double deviation = mitcad::viewShapeDeviation(solid);
  CHECK(faces == 376);
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(volume > 0.0);

  // Every face shaded.
  CHECK(done);
  CHECK(report.failed == 0);
  CHECK(report.overdue == 0);
  CHECK(report.abandoned == 0);
  CHECK(mitcad::io::has_triangulation(solid));
  int bare = 0;
  const double enclosed = triangulated_volume(solid, bare);
  std::printf("view_thread_reported: %d faces, volume %.3f mm3, area %.3f mm2, deviation %.3g mm, the triangles' "
              "%.3f mm3, %d faces without triangles\n",
              faces, volume, area, deviation, enclosed, bare);
  CHECK(bare == 0);
  CHECK(std::abs(enclosed - volume) <= area * deviation);

  CHECK(mitcad::test_time::within(meshing, kMeshSeconds, "meshing the reported screw for the view"));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(view_thread_reported) {
  if (argc != 2) {
    return 2;
  }
  try {
    check_reported_screw(argv[1]);
  } catch (const Standard_Failure& error) {
    std::fprintf(stderr, "OCCT: %s\n", error.what());
    return 1;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s\n", error.what());
    return 1;
  }
  const int status = failures == 0 ? 0 : 1;
  // A face given up may still be meshed on its thread (io::abandoned_faces,
  // mitcad#936): then the process ends without its static destructors, as
  // the application does.
  if (mitcad::io::abandoned_faces() > 0) {
    std::fflush(stdout);
    std::fflush(stderr);
    std::_Exit(status);
  }
  return status;
}
