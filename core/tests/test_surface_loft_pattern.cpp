// SPDX-License-Identifier: MIT
// Patterns of Features that repeat a surface loft, through the model and
// the real kernel (mitcad#4151, the follow-up of mitcad#4049, whose model
// tests use the mock kernel). The reported case, rebuilt with commands (no
// design was attached): Sketch1 (F1) on XY with an open line from (20, -10)
// to (40, -10), Sketch2 (F2) on XZ with an open three-point arc from
// (20, 10) through (30, 14) to (40, 10), and a Surface Loft of the two
// (Loft1, F3): one surface body, F3.b0, a curved sheet away from the Z
// axis.
//
// Parts (one ctest each; the second argument is a directory for the files):
//   circular: Circular Pattern, Pattern Type Features, Objects Loft1, the Z
//     axis, Quantity 4, Total Angle 360 deg, with Adjust and with
//     Identical. The preview (as the command panel shows it) and the
//     pattern after OK each give four surface bodies: F3.b0 and F4.b0 to
//     F4.b2, each a sheet (faces, no solid, valid) of the loft's area, the
//     copies turned 90, 180 and 270 degrees about Z. The design with the
//     Adjust pattern is saved as `surface-loft-circular-pattern.mitcad` in
//     the directory (the rebuilt reported design) and opened again: the
//     same four surface bodies.
//   rectangular: Rectangular Pattern of Loft1 along Y, Quantity 3, Spacing
//     50 mm, with Adjust and with Identical: one surface body per copy
//     (F3.b0, F4.b0, F4.b1), 50 and 100 mm along Y, in the preview and
//     after OK.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <regex>
#include <set>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_surface_loft_pattern.cpp:%d: check failed: %s\n", line, expression);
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

// The first curve an answer says the command made ("c1").
std::string made_curve(const std::string& answer) {
  static const std::regex curve(R"re("made":\[[^\]]*?"(c[0-9]+)")re");
  std::smatch found;
  return std::regex_search(answer, found, curve) ? found[1].str() : std::string();
}

// The body ids an answer names as uids ("F3.b0"), in any order: the
// bodies query's list, or a preview's `bodies`.
std::set<std::string> body_uids(const std::string& answer) {
  static const std::regex body(R"re("uid":"(F[0-9]+\.b[0-9]+)")re");
  std::set<std::string> uids;
  for (auto it = std::sregex_iterator(answer.begin(), answer.end(), body); it != std::sregex_iterator(); ++it) {
    uids.insert((*it)[1].str());
  }
  return uids;
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int n = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// A body as a surface body: whether it is a sheet (faces, no solid, valid),
// its area and the middle of its box.
struct Sheet {
  bool sheet = false;
  double area = 0.0;
  double x = 0.0;
  double y = 0.0;
  double z = 0.0;
};

Sheet sheet_of(const mitcad::geometry::Shape& shape) {
  Sheet result;
  const TopoDS_Shape& occt = shape.occt();
  result.sheet = count(occt, TopAbs_FACE) > 0 && count(occt, TopAbs_SOLID) == 0 && BRepCheck_Analyzer(occt).IsValid();
  GProp_GProps props;
  BRepGProp::SurfaceProperties(occt, props);
  result.area = props.Mass();
  Bnd_Box box;
  BRepBndLib::AddOptimal(occt, box, false, false);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  result.x = 0.5 * (x0 + x1);
  result.y = 0.5 * (y0 + y1);
  result.z = 0.5 * (z0 + z1);
  return result;
}

// Where a body's box is expected to be: the middle in x and y (the sheet's
// height in z is the loft's in every copy).
using Place = std::pair<double, double>;

// The rebuilt reported design: Sketch1, Sketch2 and Loft1, one surface body
// F3.b0. Its sheet, for the copies to be compared with.
Sheet surface_loft(mitcad::Document& document) {
  run(document, R"({"cmd": "sketch.create", "plane": "xy"})");
  const std::string line =
      made_curve(run(document, R"({"cmd": "sketch.add_line", "sketch": "F1", "start": [20, -10], "end": [40, -10]})"));
  run(document, R"({"cmd": "sketch.create", "plane": "xz"})");
  const std::string arc = made_curve(run(document, R"({"cmd": "sketch.arc", "sketch": "F2", "mode": "three_point", )"
                                                   R"("start": [20, 10], "through": [30, 14], "end": [40, 10]})"));
  CHECK(!line.empty() && !arc.empty());
  const std::string loft = run(document, R"({"cmd": "add_feature", "def": {"type": "loft", "sections": [)"
                                         R"({"type": "curves", "sketch": "F1", "curves": [")" +
                                             line +
                                             R"("]}, {"type": "curves", "sketch": "F2", "curves": [")" + arc +
                                             R"("]}], "surface": true, "operation": "new_body"}})");
  CHECK(contains(loft, R"("uid":"F3")"));
  CHECK(body_uids(std::string(document.query(R"({"query": "bodies"})"))) == std::set<std::string>{"F3.b0"});
  const auto shape = document.body_shape("F3.b0");
  CHECK(shape != nullptr);
  if (!shape) {
    return {};
  }
  const Sheet loft_sheet = sheet_of(*shape);
  CHECK(loft_sheet.sheet && loft_sheet.area > 100.0);
  std::printf("Loft1: sheet %d, area %.3f mm2, middle (%.3f, %.3f, %.3f)\n", loft_sheet.sheet ? 1 : 0, loft_sheet.area,
              loft_sheet.x, loft_sheet.y, loft_sheet.z);
  return loft_sheet;
}

// Whether the sheets are at the places, each place taken by one sheet
// (within 0.01 mm, the import's geometric tolerance), every sheet of the
// loft's area and height. `say`: what is not so is printed.
bool at_places(const std::vector<Sheet>& sheets, std::vector<Place> places, const Sheet& loft, bool say = true) {
  bool all = sheets.size() == places.size();
  for (const Sheet& sheet : sheets) {
    bool found = false;
    for (std::size_t i = 0; i < places.size(); ++i) {
      if (std::abs(sheet.x - places[i].first) <= 0.01 && std::abs(sheet.y - places[i].second) <= 0.01) {
        places.erase(places.begin() + static_cast<std::ptrdiff_t>(i));
        found = true;
        break;
      }
    }
    const bool same = sheet.sheet && std::abs(sheet.area - loft.area) <= 1e-4 * loft.area &&
                      std::abs(sheet.z - loft.z) <= 0.01;
    if (say && (!found || !same)) {
      std::fprintf(stderr, "a body at (%.3f, %.3f, %.3f), sheet %d, area %.3f: %s\n", sheet.x, sheet.y, sheet.z,
                   sheet.sheet ? 1 : 0, sheet.area, found ? "not like the loft" : "at no expected place");
    }
    all = all && found && same;
  }
  return all;
}

// The bodies as the open preview leaves them (a body the pattern does not
// change as the design has it).
std::vector<Sheet> previewed(mitcad::Document& document, const std::set<std::string>& uids) {
  std::vector<Sheet> sheets;
  for (const std::string& uid : uids) {
    auto shape = document.preview_body_shape(uid);
    if (!shape) {
      shape = document.body_shape(uid);
    }
    CHECK(shape != nullptr);
    if (shape) {
      sheets.push_back(sheet_of(*shape));
    }
  }
  return sheets;
}

std::vector<Sheet> committed(const mitcad::Document& document, const std::set<std::string>& uids) {
  std::vector<Sheet> sheets;
  for (const std::string& uid : uids) {
    const auto shape = document.body_shape(uid);
    CHECK(shape != nullptr);
    if (shape) {
      sheets.push_back(sheet_of(*shape));
    }
  }
  return sheets;
}

// Whether the sheets are at one of the sets of places (a direction either
// way round), what is not so of the last set printed when none holds.
bool at_some_places(const std::vector<Sheet>& sheets, const std::vector<std::vector<Place>>& choices,
                    const Sheet& loft) {
  for (std::size_t i = 0; i < choices.size(); ++i) {
    if (at_places(sheets, choices[i], loft, i + 1 == choices.size())) {
      return true;
    }
  }
  return false;
}

// A pattern previewed as its command panel shows it, then committed by
// OK: the bodies and their sheets both times.
void preview_and_ok(mitcad::Document& document, const std::string& label, const std::string& command,
                    const std::set<std::string>& uids, const std::vector<std::vector<Place>>& places,
                    const Sheet& loft) {
  std::string report;
  try {
    report = std::string(document.preview(command));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "%s: the preview failed: %s\n", label.c_str(), error.what());
    ++failures;
  }
  std::printf("%s: preview %s\n", label.c_str(), report.c_str());
  CHECK(contains(report, R"("status":"ok")"));
  CHECK(body_uids(report) == uids);
  for (const std::string& uid : uids) {
    // Every copy is new in the preview, shown from its own shape.
    if (uid.rfind("F4.", 0) == 0) {
      CHECK(document.preview_body_shape(uid) != nullptr);
    }
  }
  CHECK(at_some_places(previewed(document, uids), places, loft));

  const std::string done = run(document, command);
  CHECK(contains(done, R"("uid":"F4")"));
  CHECK(!contains(std::string(document.query(R"({"query": "timeline"})")), R"("status":"error")"));
  CHECK(body_uids(std::string(document.query(R"({"query": "bodies"})"))) == uids);
  CHECK(at_some_places(committed(document, uids), places, loft));
}

std::string circular(const std::string& compute) {
  return R"({"cmd": "add_feature", "def": {"type": "circular_pattern", )"
         R"("objects": {"type": "features", "features": ["F3"]}, "axis": {"type": "origin", "axis": "z"}, )"
         R"("quantity": 4, "angle": 6.283185307179586, "symmetric": false, "compute": ")" +
         compute + R"("}})";
}

std::string rectangular(const std::string& compute) {
  return R"({"cmd": "add_feature", "def": {"type": "rectangular_pattern", )"
         R"("objects": {"type": "features", "features": ["F3"]}, )"
         R"("direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 3, "distance": 50}, )"
         R"("distance_type": "spacing", "compute": ")" +
         compute + R"("}})";
}

void circular_part(const fs::path& dir) {
  for (const char* compute : {"adjust", "identical"}) {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const Sheet loft = surface_loft(*document);
    // The loft's middle turned 0, 90, 180 and 270 degrees about Z (the set
    // is the same either way round).
    const std::vector<Place> places = {
        {loft.x, loft.y}, {-loft.y, loft.x}, {-loft.x, -loft.y}, {loft.y, -loft.x}};
    const std::set<std::string> uids = {"F3.b0", "F4.b0", "F4.b1", "F4.b2"};
    preview_and_ok(*document, std::string("circular ") + compute, circular(compute), uids, {places}, loft);
    if (std::string(compute) != "adjust") {
      continue;
    }
    // The rebuilt reported design, saved and opened again.
    const fs::path design = dir / "surface-loft-circular-pattern.mitcad";
    try {
      document->save_design(design.string(), "single");
      std::printf("saved %s\n", design.generic_string().c_str());
      rust::Box<mitcad::Document> reopened = mitcad::load_design(design.string());
      run(*reopened, R"({"cmd": "recompute"})");
      CHECK(!contains(std::string(reopened->query(R"({"query": "timeline"})")), R"("status":"error")"));
      CHECK(body_uids(std::string(reopened->query(R"({"query": "bodies"})"))) == uids);
      CHECK(at_places(committed(*reopened, uids), places, loft));
    } catch (const rust::Error& error) {
      std::fprintf(stderr, "the design %s: %s\n", json_path(design).c_str(), error.what());
      ++failures;
    }
  }
}

void rectangular_part() {
  for (const char* compute : {"adjust", "identical"}) {
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const Sheet loft = surface_loft(*document);
    // 50 and 100 mm along Y (either way along the axis).
    const std::vector<std::vector<Place>> places = {
        {{loft.x, loft.y}, {loft.x, loft.y + 50.0}, {loft.x, loft.y + 100.0}},
        {{loft.x, loft.y}, {loft.x, loft.y - 50.0}, {loft.x, loft.y - 100.0}}};
    const std::set<std::string> uids = {"F3.b0", "F4.b0", "F4.b1"};
    preview_and_ok(*document, std::string("rectangular ") + compute, rectangular(compute), uids, places, loft);
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(surface_loft_pattern) {
  const std::string part = argc > 1 ? argv[1] : "";
  const fs::path dir = argc > 2 ? fs::path(argv[2]) : fs::path("surface-loft-pattern-files");
  std::error_code ignored;
  fs::create_directories(dir, ignored);
  if (part == "circular") {
    circular_part(dir);
  } else if (part == "rectangular") {
    rectangular_part();
  } else {
    std::fprintf(stderr, "usage: surface_loft_pattern circular|rectangular <directory>\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
