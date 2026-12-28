// SPDX-License-Identifier: MIT
// Base features, import and export through the document API with OCCT.
//
//   test_exchange <dir>                 self test; writes its files to <dir>:
//                                       round trips through STEP, IGES, BRep,
//                                       STL and OBJ, base features in project
//                                       files, base features from shapes,
//                                       the bodies of a small .f3d file and
//                                       3MF meshes for slicers and USDZ
//                                       packages
//   test_exchange --write-f3d <file>    writes that .f3d file (CLI tests)
//   test_exchange --write-f3d-references <dir> [<folder>]
//                                       writes an assembly of components of
//                                       other documents with its reference
//                                       folder (mitcad#196; CLI and UI tests);
//                                       with <folder>, the documents there
//                                       without references.json (".": in
//                                       <dir> beside the assembly)
//   test_exchange --write-f3d-deviation <dir>
//                                       writes a design whose rounding
//                                       deviates from the file's, with its
//                                       timeline as a dump (mitcad#379; CLI
//                                       and UI tests)
//   test_exchange --write-ipt <file>    writes a small .ipt part file
//                                       (mitcad_ipt::testdata; CLI and UI
//                                       tests)
//   test_exchange --write-ipt-design <file>
//                                       writes a small .ipt part file with
//                                       a design (a parameter, a sketch and
//                                       an extrusion; CLI tests)
//   test_exchange --write-iam <dir>     writes a small project with .iam
//                                       assemblies and parts into <dir>
//                                       (CLI tests)
//   test_exchange --write-iam-moved <dir>
//                                       writes that project's missing part,
//                                       moved (library/missing.ipt) and
//                                       renamed (renamed/bracket.ipt), into
//                                       <dir> outside the project
//                                       (mitcad#2658; CLI and UI tests)
//   test_exchange --write-rvt <file>   writes the .rvt reader's small test
//                                       project (--write-rfa: family; UI
//                                       tests)
//   test_exchange --write-rvt-building <dir>
//                                       writes the .rvt reader's building
//                                       test project and its linked model
//                                       into <dir> (CLI tests)
//   test_exchange --write-letter <file.step>
//                                       writes a raised letter "o" on a
//                                       cylinder of a large radius, dark,
//                                       and a light plate behind its
//                                       opening (mitcad#7291; UI tests)
//   test_exchange --corpus [dir]       imports every .f3d/.f3z under dir
//                                       (default MITCAD_F3D_CORPUS, else
//                                       ~/f3d-corpus) bodies only; exits 77
//                                       (skipped) when it is missing
//   --every N                           only every Nth file (quick runs)
//   --min-valid P                       fail when fewer than P % of the
//                                       imported solids are valid
//   --jobs N, --memory SIZE,            each file in a child process of its
//   --file-timeout S                    own, N at a time (parallel_runs.hpp;
//                                       --jobs 1: all in this process)
//
// The corpus run checks per file that every body A4's reader finds is
// imported or reported as not built, that each imported body has the
// volume of its build, and that the saved project opens again to the same
// bodies. Files are named by position (f01, ...), as in
// core/f3d/CORPUS_REPORT.md.

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <regex>
#include <map>
#include <string>
#include <vector>

#include <BRepLib.hxx>
#include <BRepMesh_MeshAlgoFactory.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IMeshTools_MeshAlgo.hxx>
#include <IMeshTools_MeshAlgoFactory.hxx>
#include <IMeshTools_Parameters.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>
#include <zlib.h>

#include "../../geometry/tests/letter_ring.hpp"
#include "bridge/exchange.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/io/body.hpp"
#include "mitcad/io/mesh.hpp"
#include "mitcad/io/step.hpp"
#include "mitcad_bridge/brep_import.h"
#include "mitcad_bridge/kernel/exchange.h"
#include "mitcad_bridge/lib.h"
#include "parallel_runs.hpp"
#include "rust/cxx.h"

namespace {

namespace fs = std::filesystem;

constexpr double kPi = 3.14159265358979323846;
constexpr int kSkipped = 77;
// The block of block(): 60 x 40 x 20 with a 5 mm fillet on one vertical edge.
const double kBlockVolume = 48000.0 - 20.0 * (25.0 - kPi * 25.0 / 4.0);
const char* const kRegion = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_exchange.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(double a, double b, double relative = 1e-9) {
  return std::abs(a - b) <= relative * std::max(1.0, std::abs(b));
}

bool contains(const std::string& text, const std::string& part) {
  return text.find(part) != std::string::npos;
}

// The text values of "<key>" in a compact JSON text, sorted.
std::vector<std::string> json_strings(const std::string& text, const std::string& key) {
  std::vector<std::string> out;
  const std::string marker = "\"" + key + "\":\"";
  for (std::size_t at = text.find(marker); at != std::string::npos; at = text.find(marker, at + 1)) {
    const std::size_t begin = at + marker.size();
    const std::size_t end = text.find('"', begin);
    if (end == std::string::npos) {
      break;
    }
    out.push_back(text.substr(begin, end - begin));
  }
  std::sort(out.begin(), out.end());
  return out;
}

std::string json_path(const fs::path& path) {
  std::string text = path.generic_string();
  std::string out;
  for (const char c : text) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return "\"" + out + "\"";
}

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

template <class F>
bool throws_with(F&& f, const char* text) {
  try {
    f();
  } catch (const rust::Error& error) {
    if (contains(error.what(), text)) {
      return true;
    }
    std::fprintf(stderr, "unexpected error: %s\n", error.what());
    return false;
  }
  std::fprintf(stderr, "no error, expected: %s\n", text);
  return false;
}

double volume(const mitcad::Document& document, const std::string& uid) {
  const auto body = document.body_shape(uid);
  return body ? mitcad::geometry::volume(*body) : -1.0;
}

// The block (Sketch1 F1, Extrude1 F2, Fillet1 F3) named Bracket.
rust::Box<mitcad::Document> block() {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "sketch.create"})");
  run(*document, R"({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40})");
  run(*document, std::string(R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": ")") +
                     kRegion + R"("}], "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
                      "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"], "radius": 5}})");
  run(*document, R"({"cmd": "rename_body", "uid": "F2.b0", "name": "Bracket"})");
  return document;
}

// Exports the block to each B-rep format and imports it back: the same
// solid, faces named by index, and a fillet on an imported edge works.
void test_brep_round_trips(const fs::path& dir) {
  auto document = block();
  CHECK(near(volume(*document, "F2.b0"), kBlockVolume));
  int feature = 4;
  for (const char* extension : {"step", "igs", "brep"}) {
    const fs::path file = dir / (std::string("block.") + extension);
    const std::string exported = run(*document, R"({"cmd": "export", "path": )" + json_path(file) +
                                                    R"(, "bodies": ["F2.b0"]})");
    CHECK(contains(exported, R"("bodies":["F2.b0"])"));
    // Into the block's component, as the bodies' names and the fillet below
    // expect (not wrapped in a component of its own, mitcad#1629).
    const std::string imported =
        run(*document, R"({"cmd": "import_file", "path": )" + json_path(file) + R"(, "wrap": false})");
    const std::string uid = "F" + std::to_string(feature++) + ".b0";
    CHECK(contains(imported, "\"uid\":\"" + uid + "\""));
    CHECK(contains(imported, R"("kind":"solid")"));
    CHECK(near(volume(*document, uid), kBlockVolume, 1e-9));
    const auto body = document->body_shape(uid);
    CHECK(body && body->face_count() == 7);
    if (body) {
      const std::string first = uid.substr(0, uid.find('.')) + ":import(0)";
      CHECK(body->find_faces(first).size() == 1);
      CHECK(body->find_faces(uid.substr(0, uid.find('.')) + ":import(6)").size() == 1);
    }
  }
  // STEP keeps the name; the BRep body is named after the file. The STEP
  // file carries the block's look (mitcad#3677), which comes back as the
  // body's appearance, listed before its name; BRep files hold no colour.
  const std::string bodies(document->query(R"({"query": "bodies"})"));
  CHECK(contains(bodies, R"j("name":"Bracket (2)","uid":"F4.b0"})j"));
  CHECK(contains(bodies, R"j({"appearance":"custom)j"));
  CHECK(contains(bodies, R"({"kind":"solid","name":"block","uid":"F6.b0"})"));

  // A fillet on an edge of the imported STEP body.
  const auto imported = document->body_shape("F4.b0");
  std::string edge;
  for (int i = 0; imported && i < imported->edge_count() && edge.empty(); ++i) {
    // A straight edge of length 20 between two planes: a vertical corner.
    const std::string name = imported->edge_name(i);
    if (!name.empty() && imported->find_edges(name).size() == 1) {
      edge = name;
    }
  }
  CHECK(!edge.empty());
  run(*document, R"({"cmd": "add_feature", "def": {"type": "fillet", "body": "F4.b0", "edges": [")" + edge +
                     R"("], "radius": 1}})");
  CHECK(contains(std::string(document->query(R"({"query": "feature", "uid": "F7"})")), R"("status":"ok")"));
  CHECK(volume(*document, "F4.b0") < kBlockVolume);

  // The design file keeps the imported bodies: it opens to the same shapes.
  const std::string saved(document->to_json());
  CHECK(contains(saved, R"("type": "base")"));
  CHECK(contains(saved, R"("compression": "zlib")"));
  CHECK(contains(saved, R"("source": "block.step")"));
  auto reloaded = mitcad::load_document(saved);
  run(*reloaded, R"({"cmd": "recompute"})");
  for (const char* uid : {"F2.b0", "F4.b0", "F5.b0", "F6.b0"}) {
    CHECK(near(volume(*reloaded, uid), volume(*document, uid), 1e-12));
  }
  CHECK(std::string(reloaded->to_json()) == saved);
  CHECK(std::string(reloaded->report(false)) == std::string(document->report(false)));

  // Errors.
  CHECK(throws_with([&] { document->command(R"({"cmd": "import_file", "path": "missing.step"})"); },
                    "missing.step"));
  CHECK(throws_with([&] { document->command(R"({"cmd": "import_file", "path": "model.dwg"})"); },
                    "unknown file type"));
  CHECK(throws_with([&] { document->command(R"({"cmd": "export", "path": "out.dwg"})"); },
                    "unknown file type"));
}

// STL and OBJ: mesh bodies, refinement and units.
void test_mesh_round_trips(const fs::path& dir) {
  auto document = block();
  const fs::path coarse = dir / "coarse.stl";
  const fs::path fine = dir / "fine.stl";
  const fs::path obj = dir / "block.obj";
  run(*document, R"({"cmd": "export", "path": )" + json_path(coarse) + R"(, "refinement": "low"})");
  run(*document, R"({"cmd": "export", "path": )" + json_path(fine) +
                     R"(, "refinement": {"deviation": 0.002, "angle": 0.05}, "ascii": true})");
  run(*document, R"({"cmd": "export", "path": )" + json_path(obj) + "}");
  CHECK(fs::file_size(fine) > fs::file_size(coarse));

  const std::string imported = run(*document, R"({"cmd": "import_file", "path": )" + json_path(fine) + "}");
  CHECK(contains(imported, R"("kind":"mesh")"));
  CHECK(near(volume(*document, "F4.b0"), kBlockVolume, 1e-5));
  run(*document, R"({"cmd": "import_file", "path": )" + json_path(obj) + R"(, "unit_mm": 10})");
  CHECK(near(volume(*document, "F5.b0"), kBlockVolume * 1000.0, 1e-4));
  const std::string bodies(document->query(R"({"query": "bodies", "properties": true})"));
  CHECK(contains(bodies, R"("kind":"mesh")"));
  CHECK(contains(bodies, R"("kind":"solid")"));

  // Mesh bodies stay meshes through the design file and go to STL only.
  auto reloaded = mitcad::load_document(std::string(document->to_json()));
  run(*reloaded, R"({"cmd": "recompute"})");
  CHECK(near(volume(*reloaded, "F4.b0"), volume(*document, "F4.b0"), 1e-12));
  CHECK(throws_with(
      [&] { document->command(R"({"cmd": "export", "path": "mesh.step", "bodies": ["F4.b0"]})"); },
      "is a mesh body"));
  run(*document, R"({"cmd": "export", "path": )" + json_path(dir / "mesh.stl") + R"(, "bodies": ["F4.b0"]})");
  CHECK(fs::exists(dir / "mesh.stl"));
}

// Base features from shapes the caller built (the .f3d import's way):
// new bodies with names and colours, and a cut into a body as a fallback
// replay would do it.
void test_base_features_from_shapes(const fs::path& dir) {
  const fs::path f3d = dir / "bodies.f3d";
  mitcad::bridge::f3d_write_test_file(f3d.string());
  auto shapes = mitcad::bridge::new_shape_list();
  const rust::Vec<mitcad::bridge::F3dBody> bodies = mitcad::bridge::f3d_bodies(f3d.string(), false, false, *shapes);
  CHECK(bodies.size() == 2 && shapes->size() == 2);
  if (bodies.size() != 2 || shapes->size() != 2) {
    return;
  }
  CHECK(bodies[0].built && bodies[0].solid && bodies[0].valid);
  CHECK(near(bodies[0].volume, 1000.0, 1e-9));
  CHECK(near(bodies[1].volume, kPi * 100.0 * 20.0, 1e-6));

  auto document = block();
  const std::string added(document->add_base_feature(
      *shapes, R"({"name": "Stored bodies", "source": "bodies.f3d",
                   "bodies": [{"name": "Cube", "color": [1, 0.5, 0]}, {"name": "Cylinder"}]})"));
  CHECK(contains(added, R"("name":"Stored bodies")"));
  CHECK(contains(added, R"({"kind":"solid","name":"Cube","uid":"F4.b0"})"));
  CHECK(contains(added, R"({"kind":"solid","name":"Cylinder","uid":"F4.b1"})"));
  CHECK(near(volume(*document, "F4.b0"), 1000.0, 1e-9));
  CHECK(near(volume(*document, "F4.b1"), kPi * 100.0 * 20.0, 1e-6));
  // Faces are numbered over both bodies: the cube has 6.
  const auto cylinder = document->body_shape("F4.b1");
  CHECK(cylinder && cylinder->find_faces("F4:import(6)").size() == 1);

  // The colour goes to STEP and comes back.
  const fs::path step = dir / "cube.step";
  run(*document, R"({"cmd": "export", "path": )" + json_path(step) + R"(, "bodies": ["Cube"]})");
  run(*document, R"({"cmd": "import_file", "path": )" + json_path(step) + R"(, "wrap": false})");
  const std::string feature(document->query(R"({"query": "feature", "uid": "F5"})"));
  CHECK(contains(feature, R"("color":[1.0,0.5,0.0],"name":"Cube")"));
  // The colour is the body's appearance too, which the view draws
  // (mitcad#2423): the body lists it before its name.
  const std::string listed(document->query(R"({"query": "bodies"})"));
  CHECK(contains(listed, R"j("name":"Cube (2)","uid":"F5.b0"})j"));
  CHECK(contains(listed, R"j({"appearance":"custom)j"));
  CHECK(contains(std::string(document->query(R"({"query": "appearances"})")), "Imported color 255 128 0"));

  // The cube cut out of the block's corner, as a fallback replay of a cut.
  auto cube = mitcad::bridge::new_shape_list();
  cube->push(shapes->at(0));
  document->add_base_feature(*cube, R"({"operation": "cut", "participants": ["F2.b0"]})");
  CHECK(near(volume(*document, "F2.b0"), kBlockVolume - 1000.0, 1e-9));
  CHECK(document->body_shape("F6.b0") == nullptr);
  CHECK(throws_with([&] { document->add_base_feature(*cube, R"({"operation": "join", "participants": ["F1.b0"]})"); },
                    "does not create bodies"));
  CHECK(throws_with([&] { document->add_base_feature(*cube, R"({"bodies": [{}, {}]})"); }, "2 body options for 1"));

  // The .f3d bodies without history, as mitcad-cli import-f3d does it.
  auto imported = mitcad::new_document();
  const std::string report(imported->import_f3d(f3d.string(), "{}"));
  CHECK(contains(report, R"("file":"bodies.f3d")"));
  CHECK(contains(report, R"("skipped":[])"));
  CHECK(contains(report, R"("source":"FusionAssetName[Active]/Breps.BlobParts/BREP.mitcad-test-cube.smb#)"));
  CHECK(near(volume(*imported, "F1.b0"), 1000.0, 1e-9));
  CHECK(near(volume(*imported, "F2.b0"), kPi * 100.0 * 20.0, 1e-6));
  const std::string text(imported->import_f3d(f3d.string(), R"({"text": true})"));
  CHECK(contains(text, "Imported 2 bodies of bodies.f3d without history (2 solids, 2 valid; 0 not built)"));
  CHECK(contains(text, "F3 Body3 (F3.b0): valid solid, volume 1000.000 mm3, 6 faces from "
                       "FusionAssetName[Active]/Breps.BlobParts/BREP.mitcad-test-cube.smb#"));
  CHECK(throws_with([&] { imported->import_f3d((dir / "none.f3d").string(), "{}"); }, "none.f3d"));
  CHECK(throws_with([&] { imported->import_f3d(f3d.string(), R"({"timeline": true})"); }, "unknown field"));
}

// How often `part` occurs in `text`.
std::size_t occurrences_in(const std::string& text, const std::string& part) {
  std::size_t n = 0;
  for (std::size_t at = text.find(part); at != std::string::npos; at = text.find(part, at + 1)) {
    ++n;
  }
  return n;
}

// A STEP assembly written by MitCad's own export (mitcad#1274): a plate
// component placed four times and an arm (a sub-assembly placing a pin
// component twice) placed twice. Imported with its structure, each part is
// one component holding its body once, placed by an occurrence per
// instance, and the design file holds each part's B-rep once; as one base
// feature, a body per placed copy. The export keeps the arm a sub-assembly
// (mitcad#1915): it comes back as one component placed twice, placing the
// pin twice.
void test_step_assembly_import(const fs::path& dir) {
  auto source = mitcad::new_document();
  run(*source, R"({"cmd": "create_component", "name": "Plate"})");
  run(*source, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
                    "length": 100, "width": 50, "height": 2, "operation": "new_body"}})");
  run(*source, R"({"cmd": "rename_body", "uid": "F1.b0", "name": "Plate"})");
  run(*source, R"({"cmd": "activate_component", "component": "C0"})");
  for (int i = 1; i < 4; ++i) {
    run(*source, R"({"cmd": "copy_occurrence", "occurrence": "Plate:1", "transform": {"translation": [)" +
                     std::to_string(150 * i) + R"(, 0, 0]}})");
  }
  run(*source, R"({"cmd": "create_component", "name": "Arm",
                   "transform": {"translation": [0, 100, 0]}})");
  run(*source, R"({"cmd": "create_component", "name": "Pin"})");
  run(*source, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                    "diameter": 10, "height": 30, "operation": "new_body"}})");
  run(*source, R"({"cmd": "rename_body", "uid": "F2.b0", "name": "Pin"})");
  run(*source, R"({"cmd": "activate_component", "component": "Arm"})");
  run(*source, R"({"cmd": "copy_occurrence", "occurrence": "Arm:1/Pin:1",
                   "transform": {"translation": [0, 20, 0]}})");
  run(*source, R"({"cmd": "activate_component", "component": "C0"})");
  run(*source, R"({"cmd": "copy_occurrence", "occurrence": "Arm:1",
                   "transform": {"translation": [300, 100, 0],
                                 "rotation": {"axis": [0, 0, 1], "angle": 1.5707963267948966}}})");
  const fs::path step = dir / "machine.step";
  run(*source, R"({"cmd": "export", "path": )" + json_path(step) + "}");

  auto document = mitcad::new_document();
  const std::string imported = run(*document, R"({"cmd": "import_file", "path": )" + json_path(step) + "}");
  CHECK(contains(imported, R"("structure":"components")"));
  CHECK(contains(imported, R"("occurrences":8)"));
  const std::string components(document->query(R"({"query": "components"})"));
  CHECK(contains(components, R"("name":"Plate","occurrences":4)"));
  CHECK(contains(components, R"("name":"Arm","occurrences":2)"));
  CHECK(contains(components, R"("name":"Pin","occurrences":2)"));
  // Two body definitions, eight placed instances.
  const std::string bodies(document->query(R"({"query": "bodies"})"));
  CHECK(occurrences_in(bodies, R"("uid":")") == 2);
  const std::string instances(document->query(R"({"query": "instances", "properties": true})"));
  CHECK(occurrences_in(instances, R"("body":")") == 8);
  double total = 0.0;
  for (const char* uid : {"F1.b0", "F2.b0"}) {
    total += volume(*document, uid) * 4.0;
  }
  CHECK(near(total, 4.0 * 100.0 * 50.0 * 2.0 + 4.0 * kPi * 25.0 * 30.0, 1e-6));
  // The design file holds each part's B-rep once.
  const std::string saved(document->to_json());
  CHECK(occurrences_in(saved, "\"occt\"") == 2);
  auto reloaded = mitcad::load_document(saved);
  run(*reloaded, R"({"cmd": "recompute"})");
  CHECK(occurrences_in(std::string(reloaded->query(R"({"query": "instances"})")), R"("body":")") == 8);

  // As one base feature: a body per placed copy, each stored again.
  auto flat = mitcad::new_document();
  const std::string base =
      run(*flat, R"({"cmd": "import_file", "path": )" + json_path(step) + R"(, "structure": "base"})");
  CHECK(!contains(base, "structure"));
  CHECK(occurrences_in(std::string(flat->query(R"({"query": "bodies"})")), R"("uid":")") == 8);
  CHECK(occurrences_in(std::string(flat->to_json()), "\"occt\"") == 8);
  // A STEP file of one part keeps importing as one base feature.
  const fs::path single = dir / "plate.step";
  run(*document, R"({"cmd": "export", "path": )" + json_path(single) + R"(, "coordinates": "component",
                     "bodies": ["F1.b0"]})");
  // Into the flat design, which has content: wrapped in a component named
  // after the file (mitcad#1629).
  const std::string wrapped = run(*flat, R"({"cmd": "import_file", "path": )" + json_path(single) + "}");
  CHECK(!contains(wrapped, "structure"));
  CHECK(contains(wrapped, R"("component":{"name":"plate",)"));
  CHECK(contains(std::string(flat->query(R"({"query": "file_structure", "path": )" + json_path(step) + "}")),
                 R"("wrap":true)"));
  CHECK(contains(std::string(flat->query(R"({"query": "file_structure", "path": )" + json_path(step) + "}")),
                 R"("assembly":true)"));
  CHECK(contains(std::string(flat->query(R"({"query": "file_structure", "path": )" + json_path(single) + "}")),
                 R"("assembly":false)"));
}

// The bodies stored in an .ipt part file (mitcad#60): Mitcad's own test
// part (a cube and a cylinder in B-rep records of their own, inches,
// aluminium), compared with a STEP file of its bodies, and files that are
// not part files.
void test_ipt_import(const fs::path& dir) {
  const fs::path ipt = dir / "part.ipt";
  mitcad::bridge::ipt_write_test_file(ipt.string());
  auto document = mitcad::new_document();
  const std::string text(document->import_ipt(ipt.string(), R"({"text": true})"));
  CHECK(contains(text, "Imported 2 bodies of part.ipt (2 solids, 2 valid; 0 not built)"));
  CHECK(contains(text, "part number: MITCAD-TEST-1; material: Aluminum (MitCad's aluminum); units: in"));
  CHECK(contains(text, "F1 Body1 (F1.b0): valid solid, volume 1000.000 mm3, area 600.000 mm2, 6 faces from "
                       "PmBRepSegment#1/1"));
  CHECK(contains(text, "F2 Body2 (F2.b0): valid solid, volume 6283.185 mm3"));
  CHECK(near(volume(*document, "F1.b0"), 1000.0, 1e-9));
  CHECK(near(volume(*document, "F2.b0"), kPi * 100.0 * 20.0, 1e-6));
  const std::string state(document->query(R"({"query": "document"})"));
  CHECK(contains(state, R"("length":"in")"));
  CHECK(contains(state, R"("undo":"Import part.ipt")"));
  CHECK(contains(std::string(document->query(R"({"query": "bodies"})")), R"("material":"aluminum")"));
  // One undo step takes it all back: the bodies, the units.
  run(*document, R"({"cmd": "undo"})");
  CHECK(document->body_shape("F1.b0") == nullptr);
  CHECK(contains(std::string(document->query(R"({"query": "document"})")), R"("length":"mm")"));

  // The bodies written to STEP are the reference: they match.
  run(*document, R"({"cmd": "redo"})");
  const fs::path step = dir / "part.step";
  run(*document, R"({"cmd": "export", "path": )" + json_path(step) + "}");
  auto checked = mitcad::new_document();
  const std::string report(checked->import_ipt(ipt.string(), R"({"reference": )" + json_path(step) + "}"));
  CHECK(contains(report, R"("pass": true)"));
  CHECK(contains(report, R"("step_solids": 2)"));
  CHECK(contains(report, R"("format": "ipt")"));
  // Each body's build step by step (mitcad#5286): healed, oriented, checked
  // once (valid there, not again) and measured; the build's own box is not
  // made for the import.
  CHECK(contains(report, R"("steps": {)"));
  CHECK(contains(report, R"("healed": )"));
  CHECK(contains(report, R"("oriented": )"));
  CHECK(contains(report, R"("checked": )"));
  CHECK(contains(report, R"("measured": )"));
  CHECK(!contains(report, R"("checked again": )"));
  CHECK(!contains(report, R"("boxed": )"));
  // The import stage by stage (mitcad#5341), adding up to its total: the
  // conversion, the handing over and the build of each body, the base
  // features, the comparison with the reference; and the offsets the
  // conversion made from their definition (none here).
  CHECK(contains(report, R"("stages": {)"));
  CHECK(contains(report, R"("read": )"));
  CHECK(contains(report, R"("converted": )"));
  CHECK(contains(report, R"("handed over": )"));
  CHECK(contains(report, R"("added": )"));
  CHECK(contains(report, R"("reference compared": )"));
  CHECK(contains(report, R"("total": )"));
  CHECK(contains(report, R"("offsets": {)"));
  CHECK(contains(report, R"("checks": 0)"));
  // Against the cube alone, the cylinder has no counterpart.
  const fs::path cube = dir / "part-cube.step";
  run(*document, R"({"cmd": "export", "path": )" + json_path(cube) + R"(, "bodies": ["F1.b0"]})");
  auto partial = mitcad::new_document();
  const std::string missing(
      partial->import_ipt(ipt.string(), R"({"text": true, "reference": )" + json_path(cube) + "}"));
  CHECK(contains(missing, "reference part-cube.step: 1 STEP solids"));
  CHECK(contains(missing, ": FAILED\n"));
  CHECK(contains(missing, "Body2 (F2.b0) has no STEP solid"));

  // As a document command (the application's import process).
  auto command = mitcad::new_document();
  const std::string result(command->command(R"({"cmd": "import_ipt", "path": )" + json_path(ipt) + "}"));
  CHECK(contains(result, R"("bodies":2)"));
  CHECK(contains(result, R"("design":"MITCAD-TEST-1")"));

  // Into a document with features: its units stay.
  auto existing = block();
  const std::string into(existing->import_ipt(ipt.string(), R"({"text": true})"));
  CHECK(contains(into, "warning: the part's length unit (in) is not applied to a document that has features"));
  CHECK(contains(std::string(existing->query(R"({"query": "document"})")), R"("length":"mm")"));
  CHECK(near(volume(*existing, "F4.b0"), 1000.0, 1e-9));

  // A history import must not repaint or hide an existing matching body
  // (mitcad#608, #624). Verified replay and unchecked replay both create a
  // separate cube; only that new body inherits Steel and the hidden flag.
  const fs::path hiddenDesign = dir / "hidden-design.ipt";
  mitcad::bridge::ipt_write_test_hidden_design_file(hiddenDesign.string());
  for (bool uncheckedReplay : {false, true}) {
    auto seeded = mitcad::new_document();
    run(*seeded, R"({"cmd":"add_feature","def":{"type":"box",
      "plane":{"type":"origin","plane":"xy"},"corner":[0,0],
      "length":10,"width":10,"height":10,"operation":"new_body"}})");
    run(*seeded, R"({"cmd":"set_body_material","uid":"F1.b0","material":"aluminum"})");
    seeded->run_script(R"([{"expect":{"bodies":1,"instances":1,
      "query":{"query":"bodies"},"result":[{"uid":"F1.b0","material":"aluminum"}]}}])");
    const std::string original(seeded->query(R"({"query":"bodies"})"));
    const char* options = uncheckedReplay ? R"({"no_verify":true,"no_fallback":true})" : "{}";
    const std::string importReport(seeded->import_ipt(hiddenDesign.string(), options));
    const char* expected = R"([{"expect":{"bodies":2,"instances":1,
      "query":{"query":"bodies","volumes":true},"result":[
        {"uid":"F1.b0","material":"aluminum","volume":1000},
        {"material":"steel","visible":false,"volume":1000}]}}])";
    const auto diagnostic = [&] {
      std::fprintf(stderr, "IPT coincident-body attribute import options: %s\nreport: %s\nbodies: %s\ntimeline: %s\n",
                   options, importReport.c_str(),
                   std::string(seeded->query(R"({"query":"bodies","properties":true})")).c_str(),
                   std::string(seeded->query(R"({"query":"timeline"})")).c_str());
    };
    const auto verifyImported = [&] {
      const int before = failures;
      // Outside CHECK: its #expr turns the raw strings' backslashes into
      // escapes MSVC warns about (C4129).
      const std::regex existingUid(R"re("uid"\s*:\s*"F1\.b0")re");
      const std::regex hiddenBody(R"re("hidden"\s*:\s*true)re");
      CHECK(!std::regex_search(importReport, existingUid));
      CHECK(std::regex_search(importReport, hiddenBody));
      CHECK(near(volume(*seeded, "F1.b0"), 1000.0, 1e-6));
      CHECK(contains(std::string(seeded->query(R"({"query":"bodies"})")), original.substr(1, original.size() - 2)));
      try {
        seeded->run_script(expected);
      } catch (const rust::Error& error) {
        std::fprintf(stderr, "IPT attribute expectation failed: %s\n", error.what());
        ++failures;
      }
      if (failures != before) { diagnostic(); }
    };
    verifyImported();
    run(*seeded, R"({"cmd":"undo"})");
    CHECK(std::string(seeded->query(R"({"query":"bodies"})")) == original);
    run(*seeded, R"({"cmd":"redo"})");
    verifyImported();
  }

  // Not part files.
  const fs::path f3d = dir / "bodies.f3d";
  mitcad::bridge::f3d_write_test_file(f3d.string());
  CHECK(throws_with([&] { command->import_ipt(f3d.string(), "{}"); }, "bodies.f3d: not a compound file"));
  CHECK(throws_with([&] { command->import_ipt((dir / "none.ipt").string(), "{}"); }, "none.ipt"));
  CHECK(throws_with([&] { command->import_ipt(ipt.string(), R"({"timeline": true})"); }, "unknown field"));

  // A part with a design (mitcad#60, stages 2 and 3): its parameters, the
  // sketch and the extrusion come in parametric and make the stored cube.
  const fs::path designed = dir / "designed.ipt";
  mitcad::bridge::ipt_write_test_design_file(designed.string());
  auto history = mitcad::new_document();
  const std::string replayed(history->import_ipt(designed.string(), R"({"text": true})"));
  CHECK(contains(replayed, "2 timeline items: 2 parametric, 0 partial, 0 fallback, 0 skipped"));
  CHECK(contains(replayed, "expressions: 5 translated, 5 agree with the stored values"));
  CHECK(contains(replayed, "parameters: 5 imported, 0 as values"));
  CHECK(contains(replayed, "Imported 1 bodies of designed.ipt (1 solids, 1 valid; 0 not built)"));
  CHECK(near(volume(*history, "F2.b0"), 1000.0, 1e-9));
  CHECK(contains(std::string(history->query(R"({"query": "parameters"})")), R"("name":"Side")"));
  // The bodies only, as before.
  auto bodies = mitcad::new_document();
  const std::string plain(bodies->import_ipt(designed.string(), R"({"text": true, "bodies_only": true})"));
  CHECK(contains(plain, "F1 Body1 (F1.b0): valid solid, volume 1000.000 mm3"));

  // A part whose body is a mesh feature's (no B-rep bodies): a mesh body
  // of its triangles, a tetrahedron of 10, 15 and 20 mm legs.
  const fs::path meshed = dir / "mesh.ipt";
  mitcad::bridge::ipt_write_test_mesh_file(meshed.string());
  auto mesh = mitcad::new_document();
  const std::string triangles(mesh->import_ipt(meshed.string(), R"({"text": true})"));
  CHECK(contains(triangles, "Imported 1 bodies of mesh.ipt (0 solids, 1 valid; 0 not built)"));
  CHECK(contains(triangles, "F1 Body1 (F1.b0): valid mesh, volume 500.000 mm3"));
  CHECK(contains(triangles, "from PmGraphicsSegment#1"));
  // An empty part opens empty, and says so.
  const fs::path empty = dir / "empty.ipt";
  mitcad::bridge::ipt_write_test_empty_file(empty.string());
  auto nothing = mitcad::new_document();
  const std::string none(nothing->import_ipt(empty.string(), R"({"text": true})"));
  CHECK(contains(none, "Imported 0 bodies of empty.ipt (0 solids, 0 valid; 0 not built)"));
  CHECK(contains(none, "warning: the part has no bodies"));
  // A body the part's result list keeps hidden comes in hidden, matched
  // by its range box, without and with the history.
  const fs::path hidden = dir / "hidden.ipt";
  mitcad::bridge::ipt_write_test_hidden_file(hidden.string());
  for (const char* options : {R"({"text": true, "bodies_only": true})", R"({"text": true})"}) {
    auto part = mitcad::new_document();
    const std::string shown(part->import_ipt(hidden.string(), options));
    CHECK(contains(shown, "Imported 2 bodies of hidden.ipt (2 solids, 2 valid; 0 not built)"));
    CHECK(contains(shown, "Body2 (F2.b0): valid solid (hidden), volume 6283.185 mm3"));
    CHECK(!contains(shown, "Body1 (F1.b0): valid solid (hidden)"));
    CHECK(contains(std::string(part->query(R"({"query": "bodies"})")), R"("visible":false)"));
  }
  // A part with appearances and a design (mitcad#1367, mitcad#1375): the
  // import with the history and the import of the bodies only give the
  // cube the part's default appearance and its top and its face x = 10 mm
  // their own, the same in both.
  const fs::path looks = dir / "appearances.ipt";
  mitcad::bridge::ipt_write_test_appearance_file(looks.string());
  std::vector<std::vector<std::string>> appearances;
  for (const char* options : {R"({"text": true})", R"({"text": true, "bodies_only": true})"}) {
    auto part = mitcad::new_document();
    const std::string imported(part->import_ipt(looks.string(), options));
    CHECK(contains(imported, "Imported 1 bodies of appearances.ipt (1 solids, 1 valid; 0 not built)"));
    CHECK(contains(imported, "appearances: bodies 1/1, faces 1/1"));
    const std::string listed(part->query(R"({"query": "bodies"})"));
    CHECK(contains(listed, R"("face_appearances")"));
    appearances.push_back(json_strings(listed, "appearance"));
  }
  // The body's and its two faces'.
  CHECK(appearances.size() == 2);
  CHECK(appearances[0].size() == 3);
  CHECK(appearances[0] == appearances[1]);
}

// The number after "<key>": in a JSON text from `from` on.
double json_number(const std::string& text, const std::string& key, std::size_t from = 0) {
  const std::size_t at = text.find("\"" + key + "\":", from);
  return at == std::string::npos ? -1.0 : std::atof(text.c_str() + at + key.size() + 3);
}

// The chosen assembly's file can open while its definitions cannot. Its
// placeholder survives the refusal and accepts a valid assembly on retry.
void test_iam_placement_and_locate(const fs::path& dir) {
  const fs::path project = dir / "iam-placements";
  mitcad::bridge::ipt_write_test_assembly(project.string());

  auto copies_only = mitcad::new_document();
  const std::string copies_report(
      copies_only->import_iam((project / "copies-only.iam").string(), R"({"history":true,"text":true})"));
  CHECK(contains(copies_report, "0 replayed, 0 as their stored bodies, 1 as transformed body copies"));
  CHECK(contains(copies_report, "transformed body copies: the placements mirror or scale the part"));
  CHECK(!contains(copies_report, "hidden by the file"));

  for (const char* assembly : {"copies-first.iam", "mirrored.iam"}) {
    auto mixed = mitcad::new_document();
    const std::string mixed_report(
        mixed->import_iam((project / assembly).string(), R"({"history":true,"text":true})"));
    CHECK(contains(mixed_report, "parts with their design history: 1 replayed"));
    CHECK(contains(mixed_report, "replayed: 2 items"));
    CHECK(!contains(mixed_report, "as transformed body copies"));
    CHECK(contains(mixed_report, "1 hidden by the file"));
  }

  // A part's stored bodies stage by stage (mitcad#5341): the `.ipt`
  // import's stages, the time outside them and the offsets made.
  {
    auto bodies = mitcad::new_document();
    const std::string report(bodies->import_iam((project / "copies-first.iam").string(), "{}"));
    CHECK(contains(report, R"("build_steps": {)"));
    CHECK(contains(report, R"("stages": {)"));
    CHECK(contains(report, R"("converted": )"));
    CHECK(contains(report, R"("added": )"));
    CHECK(contains(report, R"("outside": )"));
    CHECK(contains(report, R"("offsets": {)"));
  }

  auto located = mitcad::new_document();
  located->import_iam((project / "locate.iam").string(), "{}");
  const std::string before(located->to_json());
  CHECK(contains(before, "absent.iam"));
  const std::string locate = R"({"cmd":"locate_missing_file","saved":"absent.iam","path":)";
  CHECK(throws_with([&] { located->command(locate + json_path(project / "broken.iam") + "}"); },
                    "the chosen assembly's occurrences cannot be read"));
  CHECK(std::string(located->to_json()) == before);
  const std::string filled = run(*located, locate + json_path(project / "sub" / "sub.iam") + "}");
  CHECK(contains(filled, R"("kind":"assembly")"));
  CHECK(contains(filled, R"("placed":2)"));
  CHECK(!contains(std::string(located->to_json()), "absent.iam"));
  run(*located, R"({"cmd":"undo"})");
  CHECK(contains(std::string(located->to_json()), "absent.iam"));
}

// 3MF for slicers (mitcad#13): the block and a cylinder as the parts of one
// object; each body's mesh closed by the kernel and within the
// refinement's deviation (times the area) of the body's volume.
void test_3mf_export(const fs::path& dir) {
  auto document = block();
  run(*document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [100, 0],
                      "diameter": 20, "height": 30, "operation": "new_body"}})");
  const fs::path file = dir / "parts.3mf";
  for (const char* refinement : {R"("low")", R"("high")", R"({"deviation": 0.002, "angle": 0.05})"}) {
    const std::string result =
        run(*document, R"({"cmd": "export", "path": )" + json_path(file) + R"(, "refinement": )" + refinement + "}");
    CHECK(contains(result, R"("format":"3mf")"));
    CHECK(contains(result, R"("skipped":[])"));
    double deviation = 0.1;
    if (std::string(refinement) != R"("low")") {
      deviation = std::string(refinement) == R"("high")" ? 0.01 : 0.002;
    }
    std::size_t at = 0;
    for (const char* uid : {"F2.b0", "F4.b0"}) {
      at = result.find(std::string(R"({"body":")") + uid, at);
      CHECK(at != std::string::npos);
      const auto body = document->body_shape(uid);
      if (at == std::string::npos || !body) {
        continue;
      }
      const mitcad::geometry::MassProperties exact = mitcad::geometry::mass_properties(*body);
      const double meshed = json_number(result, "volume", at);
      std::fprintf(stderr, "3MF %s %s: %d triangles, %.4f mm3 of %.4f\n", refinement, uid,
                   static_cast<int>(json_number(result, "triangles", at)), meshed, exact.volume);
      CHECK(json_number(result, "triangles", at) >= 12);
      CHECK(std::abs(meshed - exact.volume) <= exact.area * deviation);
    }
  }
  // A zip package.
  std::ifstream written(file, std::ios::binary);
  char magic[2] = {0, 0};
  CHECK(written.read(magic, 2) && magic[0] == 'P' && magic[1] == 'K');
  // Explicit bodies, colours of the caller's; a mesh body goes as it is.
  const fs::path stl = dir / "bracket-3mf.stl";
  run(*document, R"({"cmd": "export", "path": )" + json_path(stl) + R"(, "bodies": ["Bracket"]})");
  run(*document, R"({"cmd": "import_file", "path": )" + json_path(stl) + "}");
  const std::string some = run(*document, R"({"cmd": "export", "path": )" + json_path(file) +
                                              R"(, "bodies": ["F5.b0", "Bracket"], "colors": {"Bracket": [1, 0, 0]}})");
  CHECK(contains(some, R"("bodies":["F5.b0","F2.b0"])"));
  CHECK(near(json_number(some, "volume"), volume(*document, "F5.b0"), 1e-9));
}

// USDZ for AR viewers (mitcad#123): the block and a chrome cylinder as
// shaded meshes; the package's first file is the binary layer, stored and
// 64-byte aligned (mitcad-usdz's reader checks the rest in core.usdz).
void test_usdz_export(const fs::path& dir) {
  auto document = block();
  run(*document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [100, 0],
                      "diameter": 20, "height": 30, "operation": "new_body"}})");
  run(*document, R"({"cmd": "set_body_appearance", "uid": "F4.b0", "appearance": "chrome"})");
  const fs::path file = dir / "parts.usdz";
  const std::string result =
      run(*document, R"({"cmd": "export", "path": )" + json_path(file) + R"(, "refinement": "high"})");
  CHECK(contains(result, R"("bodies":["F2.b0","F4.b0"])"));
  CHECK(contains(result, R"("format":"usdz")"));
  CHECK(contains(result, R"("materials":["default look","chrome"])"));
  CHECK(contains(result, R"("skipped":[])"));
  std::ifstream in(file, std::ios::binary);
  const std::string data((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
  CHECK(data.size() > 200 && data.compare(0, 4, "PK\x03\x04") == 0);
  if (data.size() <= 200) {
    return;
  }
  const auto u16 = [&](std::size_t at) {
    return static_cast<std::size_t>(static_cast<unsigned char>(data[at])) |
           (static_cast<std::size_t>(static_cast<unsigned char>(data[at + 1])) << 8);
  };
  CHECK(u16(8) == 0); // stored
  const std::size_t name = u16(26);
  CHECK(data.compare(30, name, "parts.usdc") == 0);
  const std::size_t start = 30 + name + u16(28);
  CHECK(start % 64 == 0);
  CHECK(data.compare(start, 8, "PXR-USDC") == 0);
  CHECK(data[start + 8] == 0 && data[start + 9] == 8 && data[start + 10] == 0);
}

// A triangle mesh read back from a file: its corners, and the triangles by
// their corners' indices.
struct ReadMesh {
  std::vector<std::array<double, 3>> vertices;
  std::vector<std::array<std::size_t, 3>> triangles;
};

// A binary STL file's triangles, their corners shared where the file's
// numbers are the same (the bits of the floats).
ReadMesh read_binary_stl(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  const std::string data((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
  ReadMesh mesh;
  if (data.size() < 84) {
    return mesh;
  }
  std::uint32_t count = 0;
  std::memcpy(&count, data.data() + 80, 4);
  if (data.size() < 84 + 50 * static_cast<std::size_t>(count)) {
    return mesh;
  }
  std::map<std::array<std::uint32_t, 3>, std::size_t> corners;
  for (std::size_t t = 0; t < count; ++t) {
    std::array<std::size_t, 3> triangle{};
    for (std::size_t k = 0; k < 3; ++k) {
      std::array<std::uint32_t, 3> bits{};
      std::array<float, 3> xyz{};
      for (std::size_t c = 0; c < 3; ++c) {
        const char* at = data.data() + 84 + 50 * t + 12 * (k + 1) + 4 * c;
        std::memcpy(&bits[c], at, 4);
        std::memcpy(&xyz[c], at, 4);
      }
      const auto found = corners.emplace(bits, mesh.vertices.size());
      if (found.second) {
        mesh.vertices.push_back({xyz[0], xyz[1], xyz[2]});
      }
      triangle[k] = found.first->second;
    }
    mesh.triangles.push_back(triangle);
  }
  return mesh;
}

// Text between `open` and the next `close` from `at`, `at` moved past it;
// empty at the end.
std::string next_between(const std::string& text, const std::string& open, const std::string& close,
                         std::size_t& at) {
  const std::size_t begin = text.find(open, at);
  if (begin == std::string::npos) {
    at = text.size();
    return {};
  }
  const std::size_t end = text.find(close, begin + open.size());
  if (end == std::string::npos) {
    at = text.size();
    return {};
  }
  at = end + close.size();
  return text.substr(begin + open.size(), end - begin - open.size());
}

double xml_number(const std::string& element, const std::string& name) {
  const std::string marker = " " + name + "=\"";
  const std::size_t at = element.find(marker);
  return at == std::string::npos ? std::nan("") : std::strtod(element.c_str() + at + marker.size(), nullptr);
}

// The meshes of a 3MF package's model part (3D/3dmodel.model, deflated or
// stored), one per mesh object.
std::vector<ReadMesh> read_3mf_meshes(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  const std::string data((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
  const auto u16 = [&data](std::size_t at) {
    return static_cast<std::size_t>(static_cast<unsigned char>(data[at])) |
           (static_cast<std::size_t>(static_cast<unsigned char>(data[at + 1])) << 8);
  };
  const auto u32 = [&u16](std::size_t at) { return u16(at) | (u16(at + 2) << 16); };
  std::vector<ReadMesh> meshes;
  const std::size_t end = data.rfind(std::string("PK\x05\x06", 4));
  if (end == std::string::npos || end + 22 > data.size()) {
    return meshes;
  }
  std::string model;
  std::size_t entry = u32(end + 16);
  for (std::size_t i = 0; i < u16(end + 10) && entry + 46 <= data.size(); ++i) {
    const std::size_t method = u16(entry + 10);
    const std::size_t packed = u32(entry + 20);
    const std::size_t size = u32(entry + 24);
    const std::size_t name_length = u16(entry + 28);
    const std::string name = data.substr(entry + 46, name_length);
    const std::size_t local = u32(entry + 42);
    entry += 46 + name_length + u16(entry + 30) + u16(entry + 32);
    if (name != "3D/3dmodel.model" || local + 30 > data.size()) {
      continue;
    }
    const std::size_t start = local + 30 + u16(local + 26) + u16(local + 28);
    if (start + packed > data.size()) {
      break;
    }
    if (method == 0) {
      model = data.substr(start, packed);
      break;
    }
    model.assign(size, '\0');
    z_stream stream{};
    if (inflateInit2(&stream, -MAX_WBITS) != Z_OK) {
      break;
    }
    stream.next_in = reinterpret_cast<Bytef*>(const_cast<char*>(data.data() + start));
    stream.avail_in = static_cast<uInt>(packed);
    stream.next_out = reinterpret_cast<Bytef*>(&model[0]);
    stream.avail_out = static_cast<uInt>(size);
    const int status = inflate(&stream, Z_FINISH);
    inflateEnd(&stream);
    if (status != Z_STREAM_END) {
      model.clear();
    }
    break;
  }
  std::size_t at = 0;
  for (std::string mesh_text = next_between(model, "<mesh>", "</mesh>", at); !mesh_text.empty();
       mesh_text = next_between(model, "<mesh>", "</mesh>", at)) {
    ReadMesh mesh;
    std::size_t in_mesh = 0;
    for (std::string vertex = next_between(mesh_text, "<vertex ", "/>", in_mesh); !vertex.empty();
         vertex = next_between(mesh_text, "<vertex ", "/>", in_mesh)) {
      mesh.vertices.push_back({xml_number(" " + vertex, "x"), xml_number(" " + vertex, "y"),
                               xml_number(" " + vertex, "z")});
    }
    in_mesh = 0;
    for (std::string triangle = next_between(mesh_text, "<triangle ", "/>", in_mesh); !triangle.empty();
         triangle = next_between(mesh_text, "<triangle ", "/>", in_mesh)) {
      mesh.triangles.push_back({static_cast<std::size_t>(xml_number(" " + triangle, "v1")),
                                static_cast<std::size_t>(xml_number(" " + triangle, "v2")),
                                static_cast<std::size_t>(xml_number(" " + triangle, "v3"))});
    }
    meshes.push_back(std::move(mesh));
  }
  return meshes;
}

void test_3mf_color_round_trip(const fs::path& dir) {
  auto design = mitcad::new_document();
  run(*design, R"({"cmd":"add_feature","def":{"type":"box","plane":"xy","corner":[0,0],
                  "length":10,"width":10,"height":10,"operation":"new_body"}})");
  run(*design, R"({"cmd":"create_appearance","id":"red","name":"Red","base_color":[1,0,0]})");
  run(*design, R"({"cmd":"create_appearance","id":"blue","name":"Blue","base_color":[0,0,1]})");
  run(*design, R"({"cmd":"set_face_appearance","uid":"F1.b0","faces":["F1:top"],"appearance":"red"})");
  run(*design, R"({"cmd":"set_face_appearance","uid":"F1.b0","faces":["F1:bottom"],"appearance":"blue"})");

  const fs::path file = dir / "colored.3mf";
  run(*design, R"({"cmd":"export","path":)" + json_path(file) + "}");
  auto imported = mitcad::new_document();
  run(*imported, R"({"cmd":"import_file","path":)" + json_path(file) + "}");
  const std::string report(imported->query(R"({"query":"bodies","properties":true})"));
  CHECK(contains(report, R"("kind":"mesh")"));
  const auto faces = json_strings(report, "face");
  CHECK((faces == std::vector<std::string>{"F1:import(1)", "F1:import(2)"}));
  const std::string saved(imported->to_json());
  CHECK(contains(saved, "Imported color 255 0 0"));
  CHECK(contains(saved, "Imported color 0 0 255"));

  auto reopened = mitcad::load_document(saved);
  run(*reopened, R"({"cmd":"recompute"})");
  CHECK(json_strings(std::string(reopened->query(R"({"query":"bodies"})")), "face") == faces);
  const fs::path exported = dir / "colored-reexport.3mf";
  const std::string result = run(*reopened, R"({"cmd":"export","path":)" + json_path(exported) + "}");
  CHECK(near(json_number(result, "volume"), 1000.0));
}

// Whether a mesh is closed: each edge used by two triangles, once in each
// direction, and no triangle without an area (corners all apart and not in
// a line).
bool closed_mesh(const ReadMesh& mesh, const char* what) {
  std::map<std::pair<std::size_t, std::size_t>, int> edges;
  std::size_t flat = 0;
  for (const auto& t : mesh.triangles) {
    if (t[0] >= mesh.vertices.size() || t[1] >= mesh.vertices.size() || t[2] >= mesh.vertices.size()) {
      std::fprintf(stderr, "%s: a corner out of range\n", what);
      return false;
    }
    for (std::size_t k = 0; k < 3; ++k) {
      ++edges[{t[k], t[(k + 1) % 3]}];
    }
    const auto& a = mesh.vertices[t[0]];
    const auto& b = mesh.vertices[t[1]];
    const auto& c = mesh.vertices[t[2]];
    const double u[3] = {b[0] - a[0], b[1] - a[1], b[2] - a[2]};
    const double v[3] = {c[0] - a[0], c[1] - a[1], c[2] - a[2]};
    const double n[3] = {u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]};
    if (!(n[0] * n[0] + n[1] * n[1] + n[2] * n[2] > 0.0)) {
      ++flat;
    }
  }
  std::size_t open = 0;
  for (const auto& [edge, uses] : edges) {
    const auto back = edges.find({edge.second, edge.first});
    if (uses != 1 || back == edges.end() || back->second != 1) {
      ++open;
    }
  }
  std::fprintf(stderr, "%s: %zu triangles, %zu without area, %zu edges not shared by two\n", what,
               mesh.triangles.size(), flat, open);
  return !mesh.triangles.empty() && flat == 0 && open == 0;
}

double read_mesh_volume(const ReadMesh& mesh) {
  double six = 0.0;
  for (const auto& t : mesh.triangles) {
    const auto& a = mesh.vertices[t[0]];
    const auto& b = mesh.vertices[t[1]];
    const auto& c = mesh.vertices[t[2]];
    six += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) +
           a[2] * (b[0] * c[1] - b[1] * c[0]);
  }
  return six / 6.0;
}

// The helmet of mitcad#1567 (a user's report): a sphere of 6.9 mm moved to
// (0, 0, 1.2) (Sphere1, Move1), with `turned` turned 37 degrees about
// (1, 1, 0) through its centre first (mitcad#1568), cut flat at z = 0 by a
// cylinder below (Cylinder1, Move, Combine), and joined with a revolved
// cone of radius 3.2344 at z = 0 and a pin of radius 1.2 down to z = -4.
// The sphere's cut circle has a radius of 3.234579: a plane ring 0.18 µm
// wide is left between the two circles. Body1 (F1.b0), its print bed face
// the pin's end.
rust::Box<mitcad::Document> helmet(bool turned) {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "add_feature", "def": {"type": "sphere", "plane": {"type": "origin", "plane": "xy"},
                      "center": [0, 0], "diameter": 6.9, "operation": "new_body"}})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "move", "bodies": ["F1.b0"], "copy": false,
                      "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 1.2}}})");
  int next = 3;
  if (turned) {
    // 37 degrees about (1, 1, 0) / sqrt(2) through (0, 0, 1.2).
    const double angle = 37.0 * kPi / 180.0;
    const double c = std::cos(angle);
    const double s = std::sin(angle);
    const double k = 1.0 / std::sqrt(2.0);
    const double r[3][3] = {{c + k * k * (1.0 - c), k * k * (1.0 - c), k * s},
                            {k * k * (1.0 - c), c + k * k * (1.0 - c), -k * s},
                            {-k * s, k * s, c}};
    std::string matrix = "[";
    for (int i = 0; i < 3; ++i) {
      char row[160];
      std::snprintf(row, sizeof(row), "%s[%.17g, %.17g, %.17g, %.17g]", i > 0 ? ", " : "", r[i][0], r[i][1],
                    r[i][2], 1.2 * (i == 2 ? 1.0 : 0.0) - r[i][2] * 1.2);
      matrix += row;
    }
    matrix += "]";
    run(*document, R"({"cmd": "add_feature", "def": {"type": "move", "bodies": ["F1.b0"], "copy": false,
                        "transform": {"type": "free", "matrix": )" + matrix + "}}}");
    next = 4;
  }
  const std::string cylinder = "F" + std::to_string(next);
  const std::string sketch = "F" + std::to_string(next + 3);
  const std::string revolve = "F" + std::to_string(next + 4);
  run(*document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": {"type": "origin", "plane": "xy"},
                      "center": [0, 0], "diameter": 10, "height": 5, "operation": "new_body"}})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "move", "bodies": [")" + cylinder +
                     R"(.b0"], "copy": false, "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": -5}}})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0", "tools": [")" + cylinder +
                     R"(.b0"], "operation": "cut"}})");
  // The sketch on XZ: its y runs along -Z.
  run(*document, R"({"cmd": "sketch.create", "plane": "xz"})");
  const double points[5][2] = {{0, 0}, {3.2344, 0}, {1.2, 2.0344}, {1.2, 4}, {0, 4}};
  for (int i = 0; i < 5; ++i) {
    char line[200];
    std::snprintf(line, sizeof(line), R"({"cmd": "sketch.add_line", "sketch": "%s", "start": [%g, %g], "end": [%g, %g]})",
                  sketch.c_str(), points[i][0], points[i][1], points[(i + 1) % 5][0], points[(i + 1) % 5][1]);
    run(*document, line);
  }
  run(*document, R"({"cmd": "add_feature", "def": {"type": "revolve", "profiles": [{"sketch": ")" + sketch +
                     R"(", "region": "r{c1[c13,c4],c4[c1,c7],c7[c4,c10],c10[c7,c13],c13[c10,c1]}"}],
                      "axis": "z", "extent": {"type": "full"}, "operation": "new_body"}})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0", "tools": [")" + revolve +
                     R"(.b0"], "operation": "join"}})");
  run(*document, R"({"cmd": "set_print_bed_face", "uid": "F1.b0", "face": ")" + revolve +
                     R"x(:side(c10[c7,c13])"})x");
  return document;
}

// The helmet on the print bed (mitcad#1567, mitcad#1568): its STL in the
// design's place and with `on_bed` (turned onto the pin's end, centred on
// the plate) are closed, with no triangle without an area, the same
// triangles and the same volume, that of the body within the refinement's
// deviation; the sphere turned too, whose ring could not be triangulated
// (mitcad#1568). So is a 3MF of a print plate it is on.
void test_mesh_on_bed(const fs::path& dir) {
  for (const bool turned : {false, true}) {
    auto document = helmet(turned);
    const char* kind = turned ? "turned" : "plain";
    const std::string revolve = turned ? "F8" : "F7";
    const double exact = volume(*document, "F1.b0");
    CHECK(near(exact, 171.58102641, 1e-8));
    const std::string name = std::string("helmet-") + kind;
    for (const char* refinement : {R"("medium")", R"({"deviation": 0.03, "angle": 0.052})"}) {
      const fs::path in_place = dir / (name + ".stl");
      const fs::path on_bed = dir / (name + "-bed.stl");
      run(*document, R"({"cmd": "export", "path": )" + json_path(in_place) +
                         R"(, "bodies": ["F1.b0"], "refinement": )" + refinement + "}");
      const std::string bed = run(*document, R"({"cmd": "export", "path": )" + json_path(on_bed) +
                                                 R"(, "bodies": ["F1.b0"], "on_bed": true, "refinement": )" +
                                                 refinement + "}");
      // Laid on the pin's end.
      CHECK(contains(bed, R"x("face":")x" + revolve + R"x(:side(c10[c7,c13])")x"));
      CHECK(contains(bed, R"("auto":false)"));
      const ReadMesh placed = read_binary_stl(in_place);
      const ReadMesh laid = read_binary_stl(on_bed);
      CHECK(closed_mesh(placed, (name + " STL in place").c_str()));
      CHECK(closed_mesh(laid, (name + " STL on the bed").c_str()));
      CHECK(placed.triangles.size() == laid.triangles.size());
      const double v1 = read_mesh_volume(placed);
      const double v2 = read_mesh_volume(laid);
      std::fprintf(stderr, "%s %s: volume %.5f in place, %.5f on the bed, %.5f modelled\n", name.c_str(), refinement,
                   v1, v2, exact);
      CHECK(near(v1, v2, 1e-5));
      // Medium: 0.03 mm times the area (160 mm2).
      CHECK(std::abs(v1 - exact) <= 0.03 * 160.3);
    }
    // A print plate's 3MF (on the bed by its rules).
    run(*document, R"({"cmd": "add_print_plate", "name": "Helmet"})");
    run(*document, R"({"cmd": "place_on_plate", "plate": "Helmet", "items": [{"body": "F1.b0"}]})");
    const fs::path plate = dir / (name + "-plate.3mf");
    const std::string written = run(*document, R"({"cmd": "export", "path": )" + json_path(plate) +
                                                   R"(, "plate": "Helmet"})");
    CHECK(contains(written, R"("format":"3mf")"));
    const std::vector<ReadMesh> meshes = read_3mf_meshes(plate);
    CHECK(meshes.size() == 1);
    for (const ReadMesh& mesh : meshes) {
      CHECK(closed_mesh(mesh, (name + " 3MF plate").c_str()));
      CHECK(std::abs(read_mesh_volume(mesh) - exact) <= 0.03 * 160.3);
    }
  }
}

// A face the kernel cannot triangulate is named in the export's error by
// its topological name (mitcad#1568): here every cylinder's face fails.
class FailingCylinders : public IMeshTools_MeshAlgoFactory {
public:
  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    if (type == GeomAbs_Cylinder) {
      return occ::handle<IMeshTools_MeshAlgo>();
    }
    return BRepMesh_MeshAlgoFactory().GetAlgo(type, parameters);
  }
};

void test_untriangulated_face_named(const fs::path& dir) {
  auto document = mitcad::new_document();
  run(*document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                      "diameter": 20, "height": 30, "operation": "new_body"}})");
  mitcad::io::use_face_algorithms_for_tests(new FailingCylinders());
  for (const char* file : {"failing.stl", "failing.3mf", "failing.usdz"}) {
    std::string message;
    try {
      document->command(R"({"cmd": "export", "path": )" + json_path(dir / file) + "}");
    } catch (const rust::Error& error) {
      message = error.what();
    }
    std::fprintf(stderr, "untriangulated face, %s: %s\n", file, message.c_str());
    // A person reads plain words, the face painted; agents read its name in
    // the detail (mitcad#1612).
    CHECK(contains(message, "Body1: a face could not be triangulated (its surface: cylinder)"));
    CHECK(contains(message, "a face could not be triangulated: F1:side0 (cylinder)"));
    CHECK(contains(message, "\"kind\":\"face\""));
  }
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
}

// Sketch geometry to DXF.
void test_sketch_export(const fs::path& dir) {
  auto document = block();
  const fs::path dxf = dir / "sketch.dxf";
  const std::string result =
      run(*document, R"({"cmd": "export_sketch", "sketch": "Sketch1", "path": )" + json_path(dxf) + "}");
  CHECK(contains(result, R"("entities":4)"));
  CHECK(fs::exists(dxf) && fs::file_size(dxf) > 0);
}

// Corpus: every file bodies only.

struct Totals {
  int files = 0;
  int failed = 0;
  int bodies = 0;
  int not_built = 0;
  int solids = 0;
  int valid_solids = 0;
  int sheets = 0;
};

// The numbers after each `"key":` in a JSON text, in order.
std::vector<double> numbers_of(const std::string& json, const std::string& key) {
  std::vector<double> out;
  const std::string pattern = "\"" + key + "\":";
  for (std::size_t at = json.find(pattern); at != std::string::npos; at = json.find(pattern, at + 1)) {
    out.push_back(std::strtod(json.c_str() + at + pattern.size(), nullptr));
  }
  return out;
}

std::size_t count_of(const std::string& json, const std::string& part) {
  std::size_t count = 0;
  for (std::size_t at = json.find(part); at != std::string::npos; at = json.find(part, at + 1)) {
    ++count;
  }
  return count;
}

void import_corpus_file(const std::string& id, const std::string& path, Totals& t) {
  ++t.files;
  const auto start = std::chrono::steady_clock::now();
  std::size_t expected = 0;
  try {
    for (const auto& body : mitcad::f3d::f3d_read_bodies(path)) {
      expected += body.top_level && !body.history ? 1 : 0;
    }
  } catch (const std::exception& e) {
    ++t.failed;
    std::printf("%s: read failed: %s\n", id.c_str(), e.what());
    return;
  }
  auto document = mitcad::new_document();
  std::string report;
  try {
    report = std::string(document->import_f3d(path, "{}"));
  } catch (const std::exception& e) {
    // A file without top-level bodies (an assembly of references) has
    // nothing to import.
    if (expected == 0 && contains(e.what(), "no bodies to import")) {
      std::printf("%s: no top-level bodies\n", id.c_str());
      return;
    }
    ++t.failed;
    std::printf("%s: import failed: %s\n", id.c_str(), e.what());
    return;
  }
  const std::size_t skipped_at = report.find(R"("skipped":)");
  const std::string imported = report.substr(0, skipped_at);
  const std::vector<double> volumes = numbers_of(imported, "volume");
  const std::vector<double> areas = numbers_of(imported, "area");
  const std::size_t not_built = count_of(report.substr(skipped_at), R"("error":)");
  bool ok = volumes.size() + not_built == expected;
  if (!ok) {
    std::printf("%s: %zu bodies read, %zu imported, %zu not built\n", id.c_str(), expected, volumes.size(),
                not_built);
  }
  // Each body has the volume of its build, also after saving and opening.
  auto reloaded = mitcad::load_document(std::string(document->to_json()));
  reloaded->command(R"({"cmd": "recompute"})");
  int valid = 0;
  int solid_count = 0;
  std::size_t at = 0;
  for (std::size_t i = 0; i < volumes.size(); ++i) {
    // Items are objects with sorted keys: ..."solid":<b>,"source":...,"valid":<b>,"volume":<v>}.
    at = imported.find(R"("solid":)", at + 1);
    const bool is_solid = imported.compare(at, 13, R"("solid":true,)") == 0;
    const std::size_t valid_at = imported.find(R"("valid":)", at);
    const bool is_valid = imported.compare(valid_at, 12, R"("valid":true)") == 0;
    solid_count += is_solid ? 1 : 0;
    valid += is_solid && is_valid ? 1 : 0;
    // Solids by volume, sheets by area (the build reports no volume).
    const std::string uid = "F" + std::to_string(i + 1) + ".b0";
    const double built = is_solid ? volumes[i] : areas[i];
    const double tolerance = 1e-9 * std::max(1.0, std::abs(built));
    for (const auto* doc : {&*document, &*reloaded}) {
      const auto body = doc->body_shape(uid);
      const double v = !body ? -1.0
                       : is_solid ? mitcad::geometry::volume(*body)
                                  : mitcad::geometry::mass_properties(*body).area;
      if (std::abs(v - built) > tolerance) {
        ok = false;
        std::printf("%s: %s %s %.9g, built %.9g\n", id.c_str(), uid.c_str(), is_solid ? "volume" : "area", v,
                    built);
        break;
      }
    }
  }
  t.bodies += static_cast<int>(volumes.size());
  t.not_built += static_cast<int>(not_built);
  t.solids += solid_count;
  t.valid_solids += valid;
  t.sheets += static_cast<int>(volumes.size()) - solid_count;
  t.failed += ok ? 0 : 1;
  const double ms =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
  std::printf("%s: %zu bodies, %d solids (%d valid), %zu sheets, %zu not built, %.0f ms%s\n", id.c_str(),
              volumes.size(), solid_count, valid, volumes.size() - static_cast<std::size_t>(solid_count),
              not_built, ms, ok ? "" : " FAILED");
}

std::string env(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, name) != 0 || value == nullptr) {
    return {};
  }
  std::string out(value);
  std::free(value);
  return out;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? value : "";
#endif
}

fs::path default_corpus() {
  if (const std::string dir = env("MITCAD_F3D_CORPUS"); !dir.empty()) {
    return dir;
  }
#ifdef _WIN32
  const std::string home = env("USERPROFILE");
#else
  const std::string home = env("HOME");
#endif
  return home.empty() ? fs::path() : fs::path(home) / "f3d-corpus";
}

// The totals as totals lines (parallel_runs.hpp) and back.
std::map<std::string, double> totals_of(const Totals& t) {
  return {{"files", t.files},   {"failed", t.failed},           {"bodies", t.bodies}, {"not_built", t.not_built},
          {"solids", t.solids}, {"valid_solids", t.valid_solids}, {"sheets", t.sheets}};
}

void add_totals(const std::map<std::string, double>& in, Totals& t) {
  const auto get = [&](const char* key) {
    const auto at = in.find(key);
    return at == in.end() ? 0 : static_cast<int>(at->second);
  };
  t.files += get("files");
  t.failed += get("failed");
  t.bodies += get("bodies");
  t.not_built += get("not_built");
  t.solids += get("solids");
  t.valid_solids += get("valid_solids");
  t.sheets += get("sheets");
}

int corpus(const fs::path& dir, int every, double min_valid, const mitcad::runs::Settings& parallel,
           const std::string& self) {
  std::error_code ec;
  if (dir.empty() || !fs::is_directory(dir, ec)) {
    std::printf("corpus not found; skipped\n");
    return kSkipped;
  }
  std::vector<std::string> files;
  for (const auto& entry : fs::recursive_directory_iterator(dir)) {
    const auto extension = entry.path().extension().string();
    if (entry.is_regular_file() && (extension == ".f3d" || extension == ".f3z")) {
      files.push_back(entry.path().string());
    }
  }
  std::sort(files.begin(), files.end());
  Totals totals;
  std::vector<std::string> ids;
  std::vector<mitcad::runs::Command> commands;
  std::vector<double> weights;
  std::vector<std::string> keys;
  for (std::size_t i = 0; i < files.size(); i += static_cast<std::size_t>(every)) {
    const std::string number = std::to_string(i + 1);
    const std::string id = (number.size() < 2 ? "f0" : "f") + number;
    if (parallel.jobs <= 1) {
      import_corpus_file(id, files[i], totals);
    } else {
      // Each file in a child process of its own (mitcad#70).
      ids.push_back(id);
      weights.push_back(mitcad::runs::file_weight(files[i]));
      keys.push_back(files[i]);
      commands.push_back({self, "--corpus-file", files[i], id});
    }
  }
  mitcad::runs::run_all(commands, parallel, [&](std::size_t i, const mitcad::runs::Outcome& outcome) {
    std::string text;
    std::map<std::string, double> child;
    const bool finished = mitcad::runs::split_totals(outcome.output, text, child);
    std::fputs(text.c_str(), stdout);
    std::fputs(mitcad::runs::describe_failure(ids[i], outcome, finished).c_str(), stdout);
    if (finished) {
      add_totals(child, totals);
    } else {
      ++totals.files;
      ++totals.failed;
    }
    std::fflush(stdout);
  }, weights, keys);
  std::printf("files %d (failed %d), bodies imported %d (not built %d): solids %d (valid %d), sheets %d\n",
              totals.files, totals.failed, totals.bodies, totals.not_built, totals.solids, totals.valid_solids,
              totals.sheets);
  const double valid_percent = totals.solids > 0 ? 100.0 * totals.valid_solids / totals.solids : 100.0;
  if (valid_percent < min_valid) {
    std::printf("only %.1f %% of the solids are valid (required %.1f %%)\n", valid_percent, min_valid);
    return 1;
  }
  return totals.failed == 0 ? 0 : 1;
}

} // namespace

// The .rvt import (mitcad#274): the reader's test project (two levels, a
// column of a family type at its transform, a wall, a surface's saved
// mesh) as one component per level, and its test family's metadata.
void test_rvt_import(const fs::path& dir) {
  const fs::path rvt = dir / "project.rvt";
  const fs::path rfa = dir / "family.rfa";
  mitcad::rvt_write_test_file(rvt.string(), false);
  mitcad::rvt_write_test_file(rfa.string(), true);
  auto document = mitcad::new_document();
  const std::string text(document->import_rvt(rvt.string(), R"({"text": true})"));
  CHECK(contains(text, "project.rvt (rvt), saved by release 2024"));
  CHECK(contains(text, "Imported 3 bodies: 1 saved meshes, 1 boxes at a family type's transform, 1 boxes"));
  CHECK(contains(text, "  Ground: 2 bodies (1 meshes, 1 boxes) at 0.0 mm"));
  CHECK(contains(text, "  Upper: 1 bodies (0 meshes, 1 boxes) at 3048.0 mm"));
  // The wall's box, 10 x 0.5 x 10 ft; the column's type box at its
  // transform, 2 x 2 x 9 ft.
  const double cubic_foot = 304.8 * 304.8 * 304.8;
  // (F1 and F2 are the levels' construction planes, mitcad#275.)
  CHECK(near(volume(*document, "F3.b0"), 50.0 * cubic_foot, 1e-6));
  CHECK(near(volume(*document, "F4.b0"), 36.0 * cubic_foot, 1e-6));
  auto command = mitcad::new_document();
  const std::string result(command->command(R"({"cmd": "import_rvt", "path": )" + json_path(rvt) + "}"));
  CHECK(contains(result, R"("bodies":3)"));
  auto family = mitcad::new_document();
  const std::string metadata(family->import_rvt(rfa.string(), R"({"text": true})"));
  CHECK(contains(metadata, "family.rfa (rfa), saved by release 2020"));
  CHECK(contains(metadata, "family: Test Family & Co"));
  CHECK(throws_with([&] { family->import_rvt((dir / "none.rvt").string(), "{}"); }, "none.rvt"));
  CHECK(throws_with([&] { family->import_rvt(rvt.string(), R"({"timeline": true})"); }, "unknown field"));
}

// A STEP file of two bodies for the UI tests (mitcad#7291): Letter, a raised
// "o" of 0.3 mm (letter_ring.hpp, the reported letters' size and cylinder,
// the parameter curves of its opening's sides 0.0005 mm apart at the bottom)
// seen from the front round the origin, and Plate, 2 mm behind it and
// smaller than the letter, so that from the front only the opening shows it.
void write_letter(const std::string& path) {
  const TopoDS_Shape face = letter::face_of(letter::opening(), gp_XY(0.0, 0.0), gp_XY(5e-4, 0.0));
  TopoDS_Solid ring = TopoDS::Solid(BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.3, 0.0)).Shape());
  BRepLib::OrientClosedSolid(ring);
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-1.9, 2.0, -2.7), 3.8, 1.0, 5.4).Shape();
  mitcad::io::write_step(path, {mitcad::io::Body{"Letter", ring, mitcad::io::Color{0.16, 0.16, 0.16}, {}, {}},
                                mitcad::io::Body{"Plate", plate, mitcad::io::Color{0.85, 0.85, 0.85}, {}, {}}});
}

int main(int argc, char** argv) {
  mitcad::runs::no_core_dumps();
  mitcad::io::silence_occt_messages();
  std::vector<std::string> args(argv + 1, argv + argc);
  try {
    if (args.size() == 2 && args[0] == "--write-f3d") {
      mitcad::bridge::f3d_write_test_file(args[1]);
      return 0;
    }
    if ((args.size() == 2 || args.size() == 3) && args[0] == "--write-f3d-references") {
      mitcad::bridge::f3d_write_test_references(args[1], args.size() == 3 ? args[2] : std::string());
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-f3d-package") {
      mitcad::bridge::f3d_write_test_package(args[1]);
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-f3d-deviation") {
      mitcad::bridge::f3d_write_test_deviation(args[1]);
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-ipt") {
      mitcad::bridge::ipt_write_test_file(args[1]);
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-ipt-design") {
      mitcad::bridge::ipt_write_test_design_file(args[1]);
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-iam") {
      mitcad::bridge::ipt_write_test_assembly(args[1]);
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-iam-moved") {
      mitcad::bridge::ipt_write_test_moved_parts(args[1]);
      return 0;
    }
    if (args.size() == 2 && (args[0] == "--write-rvt" || args[0] == "--write-rfa")) {
      mitcad::rvt_write_test_file(args[1], args[0] == "--write-rfa");
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-rvt-building") {
      mitcad::rvt_write_building_test(args[1]);
      return 0;
    }
    if (args.size() == 2 && args[0] == "--write-letter") {
      write_letter(args[1]);
      return 0;
    }
    if (args.size() == 3 && args[0] == "--corpus-file") {
      // A child of a parallel run (mitcad#70): one file, then its totals.
      Totals totals;
      import_corpus_file(args[2], args[1], totals);
      mitcad::runs::print_totals(totals_of(totals));
      return 0;
    }
    std::string jobs;
    std::string memory;
    std::string timeout;
    mitcad::runs::take_options(args, jobs, memory, timeout);
    if (!args.empty() && args[0] == "--corpus") {
      fs::path dir;
      int every = 1;
      double min_valid = 0.0;
      for (std::size_t i = 1; i < args.size(); ++i) {
        if (args[i] == "--every" && i + 1 < args.size()) {
          every = std::max(1, std::atoi(args[++i].c_str()));
        } else if (args[i] == "--min-valid" && i + 1 < args.size()) {
          min_valid = std::atof(args[++i].c_str());
        } else {
          dir = args[i];
        }
      }
      return corpus(dir.empty() ? default_corpus() : dir, every, min_valid,
                    mitcad::runs::settings(jobs, memory, timeout), mitcad::runs::executable_path(argv[0]));
    }
    if (args.size() != 1) {
      std::fprintf(stderr, "usage: test_exchange <dir> | --write-f3d <file> | --write-ipt <file> | "
                           "--corpus [dir] [--every N] "
                           "[--min-valid P] [--jobs N] [--memory SIZE] [--file-timeout S]\n");
      return 2;
    }
    const fs::path dir = args[0];
    fs::create_directories(dir);
    test_brep_round_trips(dir);
    test_step_assembly_import(dir);
    test_mesh_round_trips(dir);
    test_base_features_from_shapes(dir);
    test_sketch_export(dir);
    test_3mf_export(dir);
    test_3mf_color_round_trip(dir);
    test_usdz_export(dir);
    test_mesh_on_bed(dir);
    test_untriangulated_face_named(dir);
    test_ipt_import(dir);
    test_iam_placement_and_locate(dir);
    test_rvt_import(dir);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "test_exchange: %s\n", e.what());
    return 2;
  }
  if (failures == 0) {
    std::printf("test_exchange: all checks passed\n");
  }
  return failures == 0 ? 0 : 1;
}
