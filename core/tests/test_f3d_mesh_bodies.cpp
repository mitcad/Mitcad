// SPDX-License-Identifier: MIT
// A design's mesh body imported with OCCT (mitcad#1366, mitcad#1376), on
// the synthetic design of mitcad_f3d::testmeshes (the bridge's
// f3d_write_test_meshes): its mesh body placed 20 mm along X, of four
// triangles, with the physical material steel and the appearance
// f3d_steel_satin, and a mesh container no record of the design places.
// These were the bridges' Rust tests, which never ran there (the bridges'
// crate has no test binary); the reading of the containers is tested in
// mitcad_import::f3d_stored (core.import-replay, mitcad#4444).
//
// Parts (one ctest each; the second argument is a directory for the file):
//   timeline: the import with the timeline (import_f3d_timeline): the
//     design's one item comes in parametric as a base feature of the mesh
//     body; the container no record places is a warning; the body is a
//     mesh of its four triangles where the file places them, named as the
//     file names it, with its material and appearance, and the report
//     counts them set (no gaps).
//   bodies: the import of the stored bodies alone (import_f3d): no B-rep
//     bodies, the mesh body and the container not read in the report, the
//     body as above, the appearance's parameters from the file's asset, one
//     undo step, and the text summary.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <string>
#include <system_error>
#include <vector>

#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/kernel/exchange.h"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_f3d_mesh_bodies.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The synthetic design's names (mitcad_f3d::testmeshes).
const std::string kMeshFile = "ParaMeshGeometry.6a1f0c2e-0000-4000-8000-000000000001.paramesh";
const std::string kStrayFile = "ParaMeshGeometry.6a1f0c2e-0000-4000-8000-000000000002.paramesh";
const std::string kMeshName = "Scanned part";
const std::string kAppearance = "f3d_steel_satin";
const std::string kAppearanceName = "Steel - satin";
constexpr double kRoughness = 0.2646;
constexpr double kBaseColor = 0.6262;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::size_t count_of(const std::string& text, const std::string& part) {
  std::size_t n = 0;
  for (std::size_t at = text.find(part); at != std::string::npos; at = text.find(part, at + part.size())) {
    ++n;
  }
  return n;
}

// JSON text without the white space outside its strings, so that the
// checks read pretty-printed and compact JSON alike.
std::string compact(const std::string& json) {
  std::string out;
  bool in_string = false;
  bool escaped = false;
  for (const char c : json) {
    if (in_string) {
      out += c;
      if (escaped) {
        escaped = false;
      } else if (c == '\\') {
        escaped = true;
      } else if (c == '"') {
        in_string = false;
      }
    } else if (c == '"') {
      in_string = true;
      out += c;
    } else if (c != ' ' && c != '\n' && c != '\r' && c != '\t') {
      out += c;
    }
  }
  return out;
}

// The number after the first `"key":` of compact JSON (NaN without one).
double number_after(const std::string& json, const std::string& key) {
  const std::string pattern = "\"" + key + "\":";
  const std::size_t at = json.find(pattern);
  if (at == std::string::npos) {
    return std::nan("");
  }
  return std::strtod(json.c_str() + at + pattern.size(), nullptr);
}

// The string after the first `"key":` of compact JSON (empty without one).
std::string string_after(const std::string& json, const std::string& key) {
  const std::string pattern = "\"" + key + "\":\"";
  const std::size_t at = json.find(pattern);
  if (at == std::string::npos) {
    return {};
  }
  const std::size_t start = at + pattern.size();
  const std::size_t end = json.find('"', start);
  return end == std::string::npos ? std::string() : json.substr(start, end - start);
}

// The objects of the array after the first `"key":[` of compact JSON, each
// as its text (the objects' keys may come in any order).
std::vector<std::string> array_objects(const std::string& json, const std::string& key) {
  std::vector<std::string> out;
  const std::string pattern = "\"" + key + "\":[";
  const std::size_t at = json.find(pattern);
  if (at == std::string::npos) {
    return out;
  }
  int depth = 0;
  bool in_string = false;
  bool escaped = false;
  std::size_t start = 0;
  for (std::size_t i = at + pattern.size(); i < json.size(); ++i) {
    const char c = json[i];
    if (in_string) {
      if (escaped) {
        escaped = false;
      } else if (c == '\\') {
        escaped = true;
      } else if (c == '"') {
        in_string = false;
      }
      continue;
    }
    if (c == '"') {
      in_string = true;
    } else if (c == '{' || c == '[') {
      if (depth == 0 && c == '{') {
        start = i;
      }
      ++depth;
    } else if (c == '}' || c == ']') {
      if (depth == 0) {
        break; // the array's end
      }
      --depth;
      if (depth == 0 && c == '}') {
        out.push_back(json.substr(start, i + 1 - start));
      }
    }
  }
  return out;
}

bool near(const gp_Pnt& p, double x, double y, double z) {
  return std::abs(p.X() - x) < 1e-6 && std::abs(p.Y() - y) < 1e-6 && std::abs(p.Z() - z) < 1e-6;
}

// The document's one body: the mesh body, where the file places it (its
// first two points at (20, 0, 0) and (21, 0, 0), one at (20, 0, 1)), named
// as the file names it, with its material and appearance.
void check_mesh_body(const mitcad::Document& document) {
  const std::string bodies = compact(std::string(document.query(R"({"query": "bodies", "properties": true})")));
  CHECK(count_of(bodies, "\"uid\":") == 1);
  CHECK(string_after(bodies, "name") == kMeshName);
  CHECK(contains(bodies, "\"kind\":\"mesh\""));
  CHECK(contains(bodies, "\"material\":\"steel\""));
  CHECK(contains(bodies, "\"appearance\":\"" + kAppearance + "\""));
  const std::string uid = string_after(bodies, "uid");
  CHECK(!uid.empty());
  if (uid.empty()) {
    return;
  }
  const auto body = document.body_shape(uid);
  CHECK(body != nullptr);
  if (body == nullptr) {
    return;
  }
  CHECK(mitcad::geometry::body_kind(body->occt()) == mitcad::geometry::BodyKind::Mesh);
  // Its triangles as the faces' triangulations hold them, placed.
  int triangles = 0;
  std::vector<gp_Pnt> points;
  for (TopExp_Explorer faces(body->occt(), TopAbs_FACE); faces.More(); faces.Next()) {
    TopLoc_Location location;
    const auto triangulation = BRep_Tool::Triangulation(TopoDS::Face(faces.Current()), location);
    if (triangulation.IsNull()) {
      continue;
    }
    triangles += triangulation->NbTriangles();
    for (int i = 1; i <= triangulation->NbNodes(); ++i) {
      points.push_back(triangulation->Node(i).Transformed(location.Transformation()));
    }
  }
  CHECK(triangles == 4);
  const auto has = [&points](double x, double y, double z) {
    for (const gp_Pnt& p : points) {
      if (near(p, x, y, z)) {
        return true;
      }
    }
    return false;
  };
  CHECK(has(20.0, 0.0, 0.0));
  CHECK(has(21.0, 0.0, 0.0));
  CHECK(has(20.0, 0.0, 1.0));
}

// The import with the timeline: the design's one item a base feature of
// the mesh body (mitcad#1366), its material and appearance from its
// envelopes (mitcad#1376).
void timeline(const fs::path& dir) {
  const fs::path file = dir / "mesh.f3d";
  mitcad::bridge::f3d_write_test_meshes(file.string());
  auto document = mitcad::new_document();
  const std::string report = compact(std::string(document->import_f3d_timeline(file.string(), "{}")));
  CHECK(contains(report, "\"outcome\":\"parametric\""));
  CHECK(!contains(report, "\"outcome\":\"fallback\""));
  // The container no record places is a warning.
  CHECK(contains(report, kStrayFile));
  // Its appearance and material set, nothing left out.
  CHECK(contains(report, "\"bodies\":1,\"bodies_set\":1,"));
  CHECK(contains(report, "\"materials\":1,\"materials_set\":1,"));
  CHECK(contains(report, "\"gaps\":[]"));
  check_mesh_body(*document);
  // The text report says the same.
  auto again = mitcad::new_document();
  const std::string text(again->import_f3d_timeline(file.string(), R"({"text": true})"));
  CHECK(contains(text, ": 1 timeline items: 1 parametric, 0 partial, 0 fallback, 0 skipped"));
  CHECK(contains(text, "  appearances: bodies 1/1,"));
  CHECK(contains(text, "materials set 1/1"));
  bool warned = false;
  for (std::size_t at = text.find("  warning: "); at != std::string::npos; at = text.find("  warning: ", at + 1)) {
    const std::size_t end = text.find('\n', at);
    warned = warned || contains(text.substr(at, end - at), kStrayFile);
  }
  CHECK(warned);
  if (failures > 0) {
    std::fprintf(stderr, "the report:\n%s\n", text.c_str());
  }
}

// The import of the stored bodies alone (import_f3d without the timeline,
// mitcad#1376).
void bodies(const fs::path& dir) {
  const fs::path file = dir / "mesh.f3d";
  mitcad::bridge::f3d_write_test_meshes(file.string());
  auto document = mitcad::new_document();
  const std::string report = compact(std::string(document->import_f3d(file.string(), "{}")));
  // No B-rep bodies; the mesh body and the stray container, in that order.
  CHECK(contains(report, "\"imported\":[]"));
  const std::vector<std::string> meshes = array_objects(report, "meshes");
  CHECK(meshes.size() == 2);
  if (meshes.size() == 2) {
    CHECK(string_after(meshes[0], "source") == kMeshFile);
    CHECK(std::abs(number_after(meshes[0], "triangles") - 4.0) < 1e-12);
    CHECK(string_after(meshes[0], "material") == "steel");
    CHECK(string_after(meshes[0], "appearance") == kAppearance);
    CHECK(string_after(meshes[1], "source") == kStrayFile);
    CHECK(contains(string_after(meshes[1], "error"), "places it"));
  }
  CHECK(!contains(report, "\"mesh_gaps\""));
  check_mesh_body(*document);
  // The appearance's parameters, from the asset.
  const std::string looks =
      compact(std::string(document->query(R"({"query": "appearances", "ids": [")" + kAppearance + R"("]})")));
  CHECK(contains(looks, "\"name\":\"" + kAppearanceName + "\""));
  CHECK(std::abs(number_after(looks, "metalness") - 1.0) < 1e-12);
  CHECK(std::abs(number_after(looks, "roughness") - kRoughness) < 1e-12);
  const std::size_t color = looks.find("\"base_color\":[");
  CHECK(color != std::string::npos);
  if (color != std::string::npos) {
    const char* at = looks.c_str() + color + std::string("\"base_color\":[").size();
    for (int i = 0; i < 3; ++i) {
      char* end = nullptr;
      CHECK(std::abs(std::strtod(at, &end) - kBaseColor) < 1e-12);
      at = (*end == ',') ? end + 1 : end;
    }
  }
  // One undo step for the whole import: the body and the appearance go.
  CHECK(contains(compact(std::string(document->query(R"({"query": "document"})"))), "\"undo\":\"Import mesh.f3d\""));
  document->command(R"({"cmd": "undo"})");
  CHECK(contains(compact(std::string(document->query(R"({"query": "document"})"))), "\"bodies\":0"));
  const std::string gone =
      compact(std::string(document->query(R"({"query": "appearances", "ids": [")" + kAppearance + R"("]})")));
  CHECK(!contains(gone, "\"id\":\"" + kAppearance + "\""));
  // The text summary.
  auto again = mitcad::new_document();
  const std::string text(again->import_f3d(file.string(), R"({"text": true})"));
  CHECK(contains(text, "Imported 1 mesh bodies (1 not read)"));
  CHECK(contains(text, "mesh body of 4 triangles, appearance f3d_steel_satin, material steel"));
  if (failures > 0) {
    std::fprintf(stderr, "the report:\n%s\n%s\n", report.c_str(), text.c_str());
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(f3d_mesh_bodies) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (argc < 3 || (part != "timeline" && part != "bodies")) {
    std::fprintf(stderr, "usage: f3d_mesh_bodies timeline|bodies <dir>\n");
    return 2;
  }
  const fs::path dir = argv[2];
  std::error_code error;
  fs::create_directories(dir, error);
  try {
    if (part == "timeline") {
      timeline(dir);
    } else {
      bodies(dir);
    }
  } catch (const std::exception& e) {
    std::fprintf(stderr, "f3d_mesh_bodies %s: %s\n", part.c_str(), e.what());
    return 1;
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("f3d_mesh_bodies %s passed\n", part.c_str());
  return 0;
}
