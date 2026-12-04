// SPDX-License-Identifier: MIT
// Split Body's Separate Pieces (`keep_pieces`, mitcad#3208, GitHub
// mitcad/Mitcad#907) through a STEP import, the model and the real kernel.
//
// Parts (one ctest each; the second argument is a directory for the
// files):
//   mixed: a part of one 10 mm cube and an unnamed square sheet 40 mm above
//     it, written to STEP and imported, comes in as one body of both. A
//     face of the cube kept: the body (same id) is the cube alone, a solid,
//     where it was, with its colour and its painted face; the sheet's face
//     kept: the sheet alone; both: both. One Undo brings the sheet back;
//     the design saved and opened again keeps the cube alone.
//   grouped: a body of two solids (a 10 mm and a 5 mm cube, the pieces of
//     one body as MitCad writes them), imported as one body: either cube is
//     kept by a face of it, and both by one face each.

#include <cmath>
#include <cstdio>
#include <filesystem>
#include <regex>
#include <system_error>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/step.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_keep_pieces.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

std::string json_path(const fs::path& path) {
  std::string out = "\"";
  for (const char c : path.generic_string()) {
    if (c == '"' || c == '\\') {
      out += '\\';
    }
    out += c;
  }
  return out + "\"";
}

// The first body id an answer names ("F1.b0").
std::string first_body(const std::string& answer) {
  static const std::regex body(R"re("uid":"(F[0-9]+\.b[0-9]+)")re");
  std::smatch found;
  return std::regex_search(answer, found, body) ? found[1].str() : std::string();
}

// The first feature id an answer names ("F2"), not a body's.
std::string first_feature(const std::string& answer) {
  static const std::regex feature(R"re("uid":"(F[0-9]+)")re");
  std::smatch found;
  return std::regex_search(answer, found, feature) ? found[1].str() : std::string();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int n = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  return box;
}

// The name of the first face of the body whose box lies within the heights
// and the x range given; empty when none.
std::string face_where(const mitcad::geometry::Shape& body, double z_min, double z_max, double x_min, double x_max) {
  for (int f = 0; f < body.face_count(); ++f) {
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box_of(body.face(f)).Get(x0, y0, z0, x1, y1, z1);
    const bool within = z0 >= z_min - 1e-6 && z1 <= z_max + 1e-6 && x0 >= x_min - 1e-6 && x1 <= x_max + 1e-6;
    if (within && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return {};
}

std::string keep(const std::string& body, const std::vector<std::string>& faces) {
  std::string list;
  for (const std::string& face : faces) {
    list += (list.empty() ? "\"" : ", \"") + face + "\"";
  }
  return R"({"type": "keep_pieces", "body": ")" + body + R"(", "faces": [)" + list + "]}";
}

// The body: its solids and faces, its volume and its lowest x.
struct Seen {
  int solids = -1;
  int faces = -1;
  double volume = 0.0;
  double x_min = 0.0;
  double z_max = 0.0;
};

Seen seen(mitcad::Document& document, const std::string& body) {
  Seen result;
  const auto shape = document.body_shape(body);
  CHECK(shape != nullptr);
  if (!shape) {
    return result;
  }
  result.solids = count(shape->occt(), TopAbs_SOLID);
  result.faces = shape->face_count();
  result.volume = result.solids > 0 ? mitcad::geometry::volume(*shape) : 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  box_of(shape->occt()).Get(result.x_min, y0, z0, x1, y1, result.z_max);
  return result;
}

bool near(double a, double b, double tolerance) { return std::abs(a - b) <= tolerance; }

// One body in the design, as the bodies query lists them.
int body_count(mitcad::Document& document) {
  const std::string listed(document.query(R"({"query": "bodies"})"));
  int n = 0;
  for (std::size_t at = listed.find("\"uid\":\"F"); at != std::string::npos; at = listed.find("\"uid\":\"F", at + 1)) {
    ++n;
  }
  return n;
}

void mixed(const fs::path& dir) {
  // The cube and the sheet, one part of the file, the sheet unnamed; the
  // cube's first face painted green, the part red.
  BRep_Builder builder;
  TopoDS_Compound part;
  builder.MakeCompound(part);
  builder.Add(part, BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape());
  builder.Add(part, BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(gp_Pnt(0.0, 0.0, 50.0), gp_Dir(0, 0, 1))), 0.0, 20.0,
                                            0.0, 20.0)
                        .Face());
  const fs::path step = dir / "cube-and-sheet.step";
  mitcad::io::Body body{"Part", part, mitcad::io::Color{1.0, 0.0, 0.0}, {}, {}};
  body.face_colors.push_back({0, mitcad::io::Color{0.0, 1.0, 0.0}});
  mitcad::io::write_step(step.string(), {body});

  rust::Box<mitcad::Document> document = mitcad::new_document();
  const std::string imported =
      run(*document, R"({"cmd": "import_file", "path": )" + json_path(step) + R"(, "wrap": false})");
  const std::string uid = first_body(imported);
  std::printf("mixed: imported %s\n", uid.c_str());
  CHECK(!uid.empty());
  if (uid.empty()) {
    return;
  }
  // One body of both: the cube and the sheet.
  CHECK(body_count(*document) == 1);
  const Seen whole = seen(*document, uid);
  CHECK(whole.solids == 1 && whole.faces == 7);
  const auto shape = document->body_shape(uid);
  if (!shape) {
    return;
  }
  const std::string cube_face = face_where(*shape, -1.0, 11.0, -1.0, 11.0);
  const std::string sheet_face = face_where(*shape, 49.0, 51.0, -1.0, 21.0);
  std::printf("mixed: cube face %s, sheet face %s\n", cube_face.c_str(), sheet_face.c_str());
  CHECK(!cube_face.empty() && !sheet_face.empty());
  const std::string before(document->query(R"({"query": "bodies"})"));
  const bool painted = contains(before, "face_appearances");

  // The cube kept: a solid, where it was, with its colour.
  const std::string added = run(*document, R"({"cmd": "add_feature", "def": )" + keep(uid, {cube_face}) + "}");
  const Seen cube = seen(*document, uid);
  std::printf("mixed: cube kept: %d solid(s), %d faces, %.6f mm3\n", cube.solids, cube.faces, cube.volume);
  CHECK(cube.solids == 1 && cube.faces == 6);
  CHECK(near(cube.volume, 1000.0, 1e-6));
  CHECK(near(cube.x_min, 0.0, 1e-6) && near(cube.z_max, 10.0, 1e-6));
  CHECK(body_count(*document) == 1);
  const std::string listed(document->query(R"({"query": "bodies", "properties": true})"));
  CHECK(contains(listed, R"("kind":"solid")"));
  CHECK(contains(listed, R"("appearance":"custom)"));
  CHECK(!painted || contains(listed, "face_appearances"));

  // One Undo takes the feature away and the whole body is back; Redo keeps
  // the cube again.
  run(*document, R"({"cmd": "undo"})");
  CHECK(seen(*document, uid).faces == 7);
  run(*document, R"({"cmd": "redo"})");
  CHECK(seen(*document, uid).faces == 6);

  // The sheet kept alone, then both.
  const std::string uid_of_feature = first_feature(added);
  run(*document, R"({"cmd": "edit_feature", "uid": ")" + uid_of_feature + R"(", "def": )" +
                     keep(uid, {sheet_face}) + "}");
  const Seen sheet = seen(*document, uid);
  CHECK(sheet.solids == 0 && sheet.faces == 1);
  CHECK(near(sheet.z_max, 50.0, 1e-6));
  CHECK(contains(std::string(document->query(R"({"query": "bodies", "properties": true})")), R"("kind":"sheet")"));
  run(*document, R"({"cmd": "edit_feature", "uid": ")" + uid_of_feature + R"(", "def": )" +
                     keep(uid, {sheet_face, cube_face}) + "}");
  const Seen both = seen(*document, uid);
  CHECK(both.solids == 1 && both.faces == 7);

  // Back to the cube alone.
  run(*document, R"({"cmd": "edit_feature", "uid": ")" + uid_of_feature + R"(", "def": )" + keep(uid, {cube_face}) +
                     "}");
  CHECK(seen(*document, uid).faces == 6);

  // Saved and opened again.
  const std::string saved(document->to_json());
  CHECK(contains(saved, R"("keep_pieces")"));
  try {
    rust::Box<mitcad::Document> opened = mitcad::load_document(saved);
    run(*opened, R"({"cmd": "recompute", "all": true})");
    const Seen again = seen(*opened, uid);
    CHECK(again.solids == 1 && again.faces == 6);
    CHECK(near(again.volume, 1000.0, 1e-6));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "the saved design does not open: %s\n", error.what());
    ++failures;
  }
}

void grouped(const fs::path& dir) {
  BRep_Builder builder;
  TopoDS_Compound pair;
  builder.MakeCompound(pair);
  builder.Add(pair, BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape());
  builder.Add(pair, BRepPrimAPI_MakeBox(gp_Pnt(40.0, 0.0, 0.0), 5.0, 5.0, 5.0).Shape());
  mitcad::io::StepTree tree;
  tree.definitions.resize(1);
  tree.definitions[0].bodies = {mitcad::io::Body{"Pair", pair, mitcad::io::Color{0.0, 0.0, 1.0}, {}, {}}};
  const fs::path step = dir / "pair.step";
  mitcad::io::write_step_tree(step.string(), tree);

  rust::Box<mitcad::Document> document = mitcad::new_document();
  const std::string imported =
      run(*document, R"({"cmd": "import_file", "path": )" + json_path(step) + R"(, "wrap": false})");
  const std::string uid = first_body(imported);
  std::printf("grouped: imported %s\n", uid.c_str());
  CHECK(!uid.empty());
  if (uid.empty()) {
    return;
  }
  CHECK(body_count(*document) == 1);
  CHECK(seen(*document, uid).solids == 2);
  const auto shape = document->body_shape(uid);
  if (!shape) {
    return;
  }
  const std::string big = face_where(*shape, -1.0, 11.0, -1.0, 11.0);
  const std::string little = face_where(*shape, -1.0, 6.0, 39.0, 46.0);
  std::printf("grouped: big cube face %s, little cube face %s\n", big.c_str(), little.c_str());
  CHECK(!big.empty() && !little.empty() && big != little);

  const std::string added = run(*document, R"({"cmd": "add_feature", "def": )" + keep(uid, {little}) + "}");
  const std::string feature = first_feature(added);
  Seen kept = seen(*document, uid);
  CHECK(kept.solids == 1 && near(kept.volume, 125.0, 1e-6) && near(kept.x_min, 40.0, 1e-6));
  run(*document, R"({"cmd": "edit_feature", "uid": ")" + feature + R"(", "def": )" + keep(uid, {big}) + "}");
  kept = seen(*document, uid);
  CHECK(kept.solids == 1 && near(kept.volume, 1000.0, 1e-6) && near(kept.x_min, 0.0, 1e-6));
  run(*document, R"({"cmd": "edit_feature", "uid": ")" + feature + R"(", "def": )" + keep(uid, {big, little}) + "}");
  kept = seen(*document, uid);
  CHECK(kept.solids == 2 && near(kept.volume, 1125.0, 1e-6));
  CHECK(body_count(*document) == 1);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(keep_pieces) {
  const std::string part = argc > 1 ? argv[1] : "";
  const fs::path dir = argc > 2 ? fs::path(argv[2]) : fs::path("keep-pieces-files");
  std::error_code ignored;
  fs::create_directories(dir, ignored);
  if (part == "mixed") {
    mixed(dir);
  } else if (part == "grouped") {
    grouped(dir);
  } else {
    std::fprintf(stderr, "usage: keep_pieces mixed|grouped <directory>\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
