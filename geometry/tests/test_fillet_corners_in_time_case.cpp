// SPDX-License-Identifier: MIT
// A rounding of eight edges that the import did not finish in its time
// (mitcad#2713), on the case `fillet-eight-corners-in-time` of
// MITCAD_GEOMETRY_CASES, written by the import's dressup dump
// (MITCAD_IMPORT_DRESSUPS, which writes a fillet cut short by its time) from
// a reported design: `input.shape`, the body the fillet was built on (its
// faces named as the import named them; it is the file's state before the
// fillet), `before.shape` and `after.shape`, the bodies the file stores
// before and after it, and `edges.txt`, the eight edges, one name per line;
// one constant radius of 3 mm, rolling ball corners, no tangent chain.
//
// The body has a recess with 45 degree side slopes above a pocket whose
// corners are rounded with 2, tangent to the recess's end walls and the
// slopes' feet, so that the recess floor is left only as curvilinear
// triangles 2 mm across at its corners. The edges are the concave corners
// between the end walls and the slopes. At its low end each rounding takes
// the floor's triangle away, and the pocket's corner cylinder and side wall
// grow up to meet it (the file's result keeps the input's 809 faces; the
// eight roundings add the same volume each).
//
// OCCT's fillet left an open result for one corner and failed for the
// eight; MitCad's way round a narrow face then took about 10 s a corner and
// built a result about 14 % off the file's, and the import ran out of its
// time. OCCT port patch 2713 ends such a rounding on the faces beyond,
// grown up to it. The test rounds one corner and then the eight at once:
// each the input's faces, in a time well inside the import's (printed).
//
// The one corner is checked by its faces (mitcad#2877): the surface the
// rounding changed at that corner lies within the import's geometric
// tolerance (0.01 mm, mitcad#224) of the file's after state, and the file's
// rounding at that corner within it of MitCad's (both printed). Its volume
// is not a check. The 7.16 mm3 a corner adds is the difference of two
// bodies of 139 700 mm3, and 1e-5 of it (0.00007 mm3) is 5e-10 of the
// bodies, finer than the analysis library's integral of a whole body (span
// by span with fixed rules) measures: the file's own two stored bodies are
// 57.340536 mm3 apart for the eight by the OCCT lab's integral and
// 57.307968 mm3 (7.163496 a corner) by the analysis library's, 0.0326 mm3
// of measuring alone; MitCad's eight were 57.340465 mm3 by the lab's and
// 57.339208 by the library's. The one corner's 7.167607 against the file's
// 7.163496 a corner (on dev, 30.11.2026) is that measuring: even if it were
// all geometry, 0.0041 mm3 over the rounding's about 19 mm2 would be a
// mean offset of about 0.0002 mm. The eight at once keep the volume check
// of the whole body (1e-5 relative, 1.4 mm3).
//
// `test_geometry_fillet_a_e fillet_corners_in_time_case --probe` prints the
// deviations face by face for the one corner, corner by corner for the
// eight at once, and the volumes of the bodies by the analysis library, by
// OCCT's adaptive integral and by the faces each change made
// (changed_volume, the import's check of an item's change).

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <filesystem>
#include <fstream>
#include <limits>
#include <map>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/analysis/compare.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

// The import's geometric tolerance (mitcad#224), mm: how far the surface
// MitCad's rounding made may lie from the file's.
constexpr double kTolerance = 0.01;
// A sampled point farther than this from the body before the rounding lies
// on surface the rounding made or moved, mm: well above the bodies' edge
// tolerances, well below kTolerance.
constexpr double kOff = 1e-3;
// How far a corner's rounding reaches from its edge, mm: the radius of 3 and
// the pocket's corner cylinder grown 2.24 up to it, with room to spare.
constexpr double kReach = 5.0;
// The spacing of the points sampled on a face, about, mm.
constexpr double kSpacing = 0.1;

std::string cases_root() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, "MITCAD_GEOMETRY_CASES") == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv("MITCAD_GEOMETRY_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// The case's folder; empty, with a line saying why, where it is not there.
std::string case_folder(const char* name) {
  const std::string root = cases_root();
  if (root.empty()) {
    std::printf("%s: skipped (MITCAD_GEOMETRY_CASES is not set)\n", name);
    return {};
  }
  const std::filesystem::path folder = std::filesystem::path(root) / name;
  if (!std::filesystem::is_directory(folder)) {
    std::printf("%s: skipped (MITCAD_GEOMETRY_CASES has no such case)\n", name);
    return {};
  }
  return folder.string();
}

// A body the import stored (serialize_shape's bytes), null where the file
// is missing.
mitcad::geometry::ShapePtr stored(const std::string& folder, const char* file) {
  std::ifstream in(std::filesystem::path(folder) / file, std::ios::binary);
  if (!in) {
    return nullptr;
  }
  std::ostringstream data;
  data << in.rdbuf();
  return mitcad::geometry::deserialize_shape(data.str());
}

// The non-empty lines of a text file of the case.
std::vector<std::string> lines(const std::string& folder, const char* file) {
  std::ifstream in(std::filesystem::path(folder) / file);
  std::vector<std::string> out;
  std::string line;
  while (std::getline(in, line)) {
    if (!line.empty() && line.back() == '\r') {
      line.pop_back();
    }
    if (!line.empty()) {
      out.push_back(line);
    }
  }
  return out;
}

// The case's input, stored bodies and edges; false where the case is not
// there or is not whole.
struct Case {
  mitcad::geometry::ShapePtr input, before, after;
  std::vector<std::string>   edges;
};

bool load(const char* name, Case& out) {
  const std::string folder = case_folder(name);
  if (folder.empty()) {
    return false;
  }
  out.input = stored(folder, "input.shape");
  out.before = stored(folder, "before.shape");
  out.after = stored(folder, "after.shape");
  out.edges = lines(folder, "edges.txt");
  CHECK(out.input && out.before && out.after);
  CHECK(out.edges.size() == 8);
  return out.input && out.before && out.after && out.edges.size() == 8;
}

// MitCad's fillet of `edges` with 3 on the case's input, timed; null with
// the error printed where it refuses.
mitcad::geometry::ShapePtr rounded(const char* name, const Case& c, const std::vector<std::string>& edges,
                                   double& seconds) {
  using namespace mitcad::geometry;
  FilletSet set;
  set.edges = edges;
  set.size = FilletSize::Constant;
  set.radius = 3.0;
  set.tangent_chain = false;
  ShapePtr result;
  std::string error;
  const auto start = std::chrono::steady_clock::now();
  try {
    result = fillet("F94", *c.input, {set}, true);
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  if (!result) {
    std::printf("%s: %zu edges refused after %.2f s: %s\n", name, edges.size(), seconds, error.c_str());
  }
  return result;
}

// The eight edges on the input, in the case's order; fewer where a name
// does not give one edge.
std::vector<TopoDS_Edge> corner_edges(const Case& c) {
  std::vector<TopoDS_Edge> out;
  for (const std::string& name : c.edges) {
    const std::vector<int> found = c.input->find_edges(name);
    CHECK(found.size() == 1);
    if (found.size() == 1) {
      out.push_back(c.input->edge(found.front()));
    }
  }
  return out;
}

// The faces of `shape` whose boxes meet `region`, as one compound.
TopoDS_Compound faces_meeting(const TopoDS_Shape& shape, const Bnd_Box& region) {
  BRep_Builder builder;
  TopoDS_Compound out;
  builder.MakeCompound(out);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(it.Current(), box, false);
    if (!box.IsOut(region)) {
      builder.Add(out, it.Current());
    }
  }
  return out;
}

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BSplineSurface:
    return "bspline";
  case GeomAbs_BezierSurface:
    return "bezier";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

// A point sampled on a face: the face's number among the faces sampled.
struct Sample {
  gp_Pnt point;
  int    face = 0;
};

// Points inside the faces of `faces` that lie in `region`: the middles of
// the cells of a grid over each face's parameters, about kSpacing apart on
// a face of its box's size (at least 16 and at most 120 a side).
std::vector<Sample> samples_in(const TopoDS_Shape& faces, const Bnd_Box& region, std::vector<TopoDS_Face>& sampled) {
  std::vector<Sample> out;
  for (TopExp_Explorer it(faces, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const int index = static_cast<int>(sampled.size());
    sampled.push_back(face);
    Bnd_Box box;
    BRepBndLib::Add(face, box, false);
    const int grid = std::clamp(static_cast<int>(std::ceil(std::sqrt(box.SquareExtent()) / kSpacing)), 16, 120);
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face);
    BRepTopAdaptor_FClass2d inside(face, 1e-9);
    for (int i = 0; i < grid; ++i) {
      const double u = u0 + (u1 - u0) * (i + 0.5) / grid;
      for (int j = 0; j < grid; ++j) {
        const double v = v0 + (v1 - v0) * (j + 0.5) / grid;
        const gp_Pnt p = surface.Value(u, v);
        if (region.IsOut(p) || inside.Perform(gp_Pnt2d(u, v)) != TopAbs_IN) {
          continue;
        }
        out.push_back({p, index});
      }
    }
  }
  return out;
}

// The distances of the samples from the faces of `shape`; infinite where
// none was found.
std::vector<double> distances(const std::vector<Sample>& samples, const TopoDS_Shape& shape) {
  std::vector<gp_Pnt> points;
  points.reserve(samples.size());
  for (const Sample& sample : samples) {
    points.push_back(sample.point);
  }
  const std::vector<std::optional<double>> found = mitcad::analysis::surface_distances(points, shape);
  std::vector<double> out;
  out.reserve(found.size());
  for (const std::optional<double>& distance : found) {
    out.push_back(distance ? *distance : std::numeric_limits<double>::infinity());
  }
  return out;
}

// An edge as a polyline of 64 pieces.
std::vector<gp_Pnt> polyline(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  std::vector<gp_Pnt> out;
  for (int i = 0; i <= 64; ++i) {
    out.push_back(curve.Value(first + (last - first) * i / 64.0));
  }
  return out;
}

double distance_to(const std::vector<gp_Pnt>& line, const gp_Pnt& p) {
  double best = std::numeric_limits<double>::infinity();
  for (std::size_t i = 1; i < line.size(); ++i) {
    const gp_Vec along(line[i - 1], line[i]);
    const gp_Vec to(line[i - 1], p);
    const double length = along.SquareMagnitude();
    const double t = length > 0.0 ? std::clamp(to.Dot(along) / length, 0.0, 1.0) : 0.0;
    best = std::min(best, p.Distance(line[i - 1].Translated(along * t)));
  }
  return best;
}

// How far the surface a rounding made at one corner lies from another body.
struct FaceDeviation {
  int    samples = 0;
  double max = 0.0;
  gp_Pnt at;
};

struct CornerDeviation {
  int                          samples = 0;
  double                       max = 0.0;
  gp_Pnt                       at;
  std::vector<TopoDS_Face>     sampled;
  std::map<int, FaceDeviation> faces; // by sampled face
};

// The points of `shape`'s faces within kReach of the box of edge `corner`,
// nearer to that edge than to the other corners' and farther than kOff
// from `unchanged` (the body before the rounding): their distances from
// `other`.
CornerDeviation deviation_at(const TopoDS_Shape& shape, const TopoDS_Shape& unchanged, const TopoDS_Shape& other,
                             const std::vector<TopoDS_Edge>& corners, std::size_t corner) {
  CornerDeviation out;
  Bnd_Box region;
  BRepBndLib::Add(corners[corner], region, false);
  region.Enlarge(kReach);
  // The faces of the others that may hold the nearest point of a sample
  // within a millimetre.
  Bnd_Box wider = region;
  wider.Enlarge(1.0);
  std::vector<std::vector<gp_Pnt>> lines;
  for (const TopoDS_Edge& edge : corners) {
    lines.push_back(polyline(edge));
  }
  std::vector<Sample> of_corner;
  for (const Sample& sample : samples_in(faces_meeting(shape, region), region, out.sampled)) {
    const double own = distance_to(lines[corner], sample.point);
    bool nearest = true;
    for (std::size_t k = 0; k < lines.size() && nearest; ++k) {
      nearest = k == corner || distance_to(lines[k], sample.point) > own;
    }
    if (nearest) {
      of_corner.push_back(sample);
    }
  }
  const std::vector<double> from_unchanged = distances(of_corner, faces_meeting(unchanged, wider));
  std::vector<Sample> changed;
  for (std::size_t i = 0; i < of_corner.size(); ++i) {
    if (from_unchanged[i] > kOff) {
      changed.push_back(of_corner[i]);
    }
  }
  const std::vector<double> from_other = distances(changed, faces_meeting(other, wider));
  for (std::size_t i = 0; i < changed.size(); ++i) {
    ++out.samples;
    FaceDeviation& face = out.faces[changed[i].face];
    ++face.samples;
    if (from_other[i] > face.max || face.samples == 1) {
      face.max = from_other[i];
      face.at = changed[i].point;
    }
    if (from_other[i] > out.max || out.samples == 1) {
      out.max = from_other[i];
      out.at = changed[i].point;
    }
  }
  return out;
}

void print_faces(const char* what, const CornerDeviation& deviation) {
  std::printf("  %s: %d points, at most %.6f mm at (%.4f, %.4f, %.4f)\n", what, deviation.samples, deviation.max,
              deviation.at.X(), deviation.at.Y(), deviation.at.Z());
  for (const auto& [index, face] : deviation.faces) {
    std::printf("    face %d (%s): %d points, at most %.6f mm at (%.4f, %.4f, %.4f)\n", index,
                surface_kind(deviation.sampled[static_cast<std::size_t>(index)]), face.samples, face.max,
                face.at.X(), face.at.Y(), face.at.Z());
  }
}

void test_one_corner() {
  using namespace mitcad::geometry;
  const char* name = "fillet-eight-corners-in-time";
  Case c;
  if (!load(name, c)) {
    return;
  }
  // The input is the file's state before the fillet.
  const double input_volume = mass_properties(*c.input).volume;
  CHECK_NEAR_TOL(input_volume, mass_properties(*c.before).volume, 1e-6);
  const std::vector<TopoDS_Edge> corners = corner_edges(c);
  CHECK(corners.size() == 8);
  if (corners.size() != 8) {
    return;
  }
  double seconds = 0.0;
  const ShapePtr result = rounded(name, c, {c.edges.front()}, seconds);
  // (The input stays as it was.)
  CHECK(std::abs(mass_properties(*c.input).volume - input_volume) <= 1e-9 * input_volume);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  // (The volume for the record: the file's eight roundings' share.)
  const double change = mass_properties(*result).volume - input_volume;
  const double file_share = (mass_properties(*c.after).volume - mass_properties(*c.before).volume) / 8.0;
  std::printf("%s: one corner in %.2f s, %d faces, adds %.6f mm3; the file's %.6f mm3 a corner\n", name, seconds,
              result->face_count(), change, file_share);
  CHECK(change > 0.0);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  // The rounding takes the floor's triangle away: the input's faces.
  CHECK(result->face_count() == c.input->face_count());
  // MitCad's rounding at that corner on the file's, and the file's on
  // MitCad's, within the import's tolerance.
  const CornerDeviation made = deviation_at(result->occt(), c.input->occt(), c.after->occt(), corners, 0);
  const CornerDeviation file = deviation_at(c.after->occt(), c.before->occt(), result->occt(), corners, 0);
  std::printf("%s: the rounding lies within %.6f mm of the file's (%d points), the file's within %.6f mm of it "
              "(%d points)\n",
              name, made.max, made.samples, file.max, file.samples);
  CHECK(made.samples >= 100);
  CHECK(file.samples >= 100);
  CHECK(made.max <= kTolerance);
  CHECK(file.max <= kTolerance);
}

void test_eight_at_once() {
  using namespace mitcad::geometry;
  const char* name = "fillet-eight-corners-in-time";
  Case c;
  if (!load(name, c)) {
    return;
  }
  double seconds = 0.0;
  const ShapePtr result = rounded(name, c, c.edges, seconds);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const double volume = mass_properties(*result).volume;
  const double stored_volume = mass_properties(*c.after).volume;
  std::printf("%s: eight at once in %.2f s, %.6f mm3 (%d faces); the file's %.6f mm3 (%d faces)\n", name, seconds,
              volume, result->face_count(), stored_volume, c.after->face_count());
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == c.after->face_count());
  // Within the history's exact match (1e-5 relative), and well inside the
  // 20 s share the import gives a definition (a loose bound: a loaded
  // machine and a debug build take longer than the kernel's own 0.2 s).
  CHECK_NEAR_TOL(volume, stored_volume, 1e-5);
  CHECK(mitcad::test_time::within(seconds, 20.0, std::string(name) + ": the eight corners at once"));
}

// A body's volume by OCCT's adaptive integral (relative error 1e-9 a face).
double adaptive_volume(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties, 1e-9, true);
  return properties.Mass();
}

void print_volumes(const char* what, const mitcad::geometry::Shape& shape) {
  std::printf("  %s: analysis %.6f mm3, adaptive %.6f mm3\n", what, mitcad::geometry::mass_properties(shape).volume,
              adaptive_volume(shape.occt()));
}

// The deviations face by face and corner by corner, and the volumes three
// ways (the diagnosis of mitcad#2877).
int probe() {
  using namespace mitcad::geometry;
  const char* name = "fillet-eight-corners-in-time";
  Case c;
  if (!load(name, c)) {
    return 1;
  }
  const std::vector<TopoDS_Edge> corners = corner_edges(c);
  if (corners.size() != 8) {
    return 1;
  }
  double seconds = 0.0;
  const ShapePtr one = rounded(name, c, {c.edges.front()}, seconds);
  const ShapePtr eight = rounded(name, c, c.edges, seconds);
  if (!one || !eight) {
    return 1;
  }
  std::printf("one corner (edge 0), face by face:\n");
  print_faces("MitCad's from the file's", deviation_at(one->occt(), c.input->occt(), c.after->occt(), corners, 0));
  print_faces("the file's from MitCad's", deviation_at(c.after->occt(), c.before->occt(), one->occt(), corners, 0));
  std::printf("eight at once, corner by corner:\n");
  for (std::size_t k = 0; k < corners.size(); ++k) {
    const CornerDeviation made = deviation_at(eight->occt(), c.input->occt(), c.after->occt(), corners, k);
    const CornerDeviation file = deviation_at(c.after->occt(), c.before->occt(), eight->occt(), corners, k);
    std::printf("  corner %zu: MitCad's from the file's %.6f mm (%d points, at (%.4f, %.4f, %.4f)), the file's "
                "from MitCad's %.6f mm (%d points, at (%.4f, %.4f, %.4f))\n",
                k, made.max, made.samples, made.at.X(), made.at.Y(), made.at.Z(), file.max, file.samples,
                file.at.X(), file.at.Y(), file.at.Z());
  }
  std::printf("volumes:\n");
  print_volumes("input", *c.input);
  print_volumes("before", *c.before);
  print_volumes("after", *c.after);
  print_volumes("one corner", *one);
  print_volumes("eight at once", *eight);
  const auto changed = [](const Shape& from, const Shape& to) {
    return changed_volume(std::vector<const Shape*>{&from}, std::vector<const Shape*>{&to});
  };
  const ChangedVolume file = changed(*c.before, *c.after);
  const ChangedVolume made_one = changed(*c.input, *one);
  const ChangedVolume made_eight = changed(*c.input, *eight);
  std::printf("  by the faces changed: the file's eight %.6f mm3 (slack %.6f), a corner %.6f; MitCad's one corner "
              "%.6f mm3 (slack %.6f); MitCad's eight %.6f mm3 (slack %.6f), a corner %.6f\n",
              file.volume, file.slack, file.volume / 8.0, made_one.volume, made_one.slack, made_eight.volume,
              made_eight.slack, made_eight.volume / 8.0);
  return 0;
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST_ARGS(fillet_corners_in_time_case) {
  if (argc > 1 && std::strcmp(argv[1], "--probe") == 0) {
    return test::probe();
  }
  test::guarded("one corner rounded", test::test_one_corner);
  test::guarded("eight corners at once", test::test_eight_at_once);
  if (test::failures == 0) {
    std::puts("test_fillet_corners_in_time_case: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
