// SPDX-License-Identifier: MIT
// Fillet on the reporter's design of MitCad Cloud report #1381 (mitcad#3817,
// follow-up of mitcad#3776), through the model and the real kernel, preview
// and commit: `cloud-1381/` under MITCAD_MITCAD_REPORTED (never committed),
// the design (SHA-256 967fac81...) as it is or in the report's archive
// (SHA-256 fe97ffb1...), found by tests/fillet-web-reported-test.cmake and
// given as the second argument; skipped without it.
//
// Body1 (F2.b0) after Extrude3: three hollow bosses joined by a 12 mm web
// (Extrude2, F3) whose three sides are concave arcs of R80 tangent to the
// bosses, two 9 mm pockets cut into the web's top whose walls are 3 mm wide
// (rims of R83 concentric with the sides). The web's top is three strips
// (F3:end(...) pieces), each between two cusps where its outer edge runs
// tangentially into a boss's foot.
//
// The reporter's Fillet: one set at 1.5 mm, Tangent Chain on, Rolling Ball
// corners, nine picks with one "Face of Body1" entry. The screenshot does
// not show which edges each pick is; the edge picks are taken as the four
// pocket rims and the three outer top edges of the web, and the face pick
// as each of the three strips and each of the two pocket floors in turn.
// The right strip (the one along the side about the third centre, F3's
// side c17) is also picked alone: the case mitcad#3776 left open on the
// rebuilt body (geometry/tests/test_fillet_web_pocket_cusps.cpp). On the
// reporter's own body it is built, or refused in words that name the
// limit: within the cusp's corner, where the outer edge runs tangentially
// into the boss's foot, the strip is narrower than the convex and the
// concave rounding reach along it, so that the one would take away the
// material the other adds. It is never left open.
//
// Every case is previewed (as the command panel does) and then committed
// with the same command, and preview and commit must agree: both build one
// valid closed solid of the same volume (the roundings fit), or both refuse
// with the same message, in Fillet's words (no bevels), with places (the
// picks or the corner that stops it). Each outcome is printed.
//
// Parts (one ctest each): right_strip, strips, floors.

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <sstream>
#include <string>
#include <system_error>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_fillet_web_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kRadius = 1.5;
// The web's outer sides and the pockets' walls (about the same centres).
constexpr double kSide = 80.0;
constexpr double kRim = 83.0;
// The pockets' depth below the web's top.
constexpr double kDepth = 9.0;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::string read_text(const std::filesystem::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

// The JSON string value after `"key":` in `text` as it is written there
// (escapes kept), or empty.
std::string string_field(const std::string& text, const std::string& key) {
  const std::string marker = "\"" + key + "\":\"";
  const std::size_t at = text.find(marker);
  if (at == std::string::npos) {
    return {};
  }
  std::string value;
  for (std::size_t i = at + marker.size(); i < text.size(); ++i) {
    if (text[i] == '\\' && i + 1 < text.size()) {
      value += text[i];
      value += text[++i];
      continue;
    }
    if (text[i] == '"') {
      break;
    }
    value += text[i];
  }
  return value;
}

// A feature's error without the "<feature name>: " a command's result puts
// before it.
std::string without_feature_name(const std::string& error) {
  const std::size_t colon = error.find(": ");
  if (colon != std::string::npos && error.compare(0, 6, "Fillet") == 0 && colon < 12) {
    return error.substr(colon + 2);
  }
  return error;
}

// A message without the line of places after it (`\n[placed: …]`, as the
// text holds it or escaped in JSON).
std::string first_line(const std::string& message) {
  std::size_t end = message.find("\\n");
  end = std::min(end, message.find('\n'));
  return end == std::string::npos ? message : message.substr(0, end);
}

// The timeline's entry of the feature named `name`, or empty.
std::string timeline_entry(const mitcad::Document& document, const std::string& name) {
  const std::string timeline(document.query(R"({"query": "timeline"})"));
  const std::size_t at = timeline.find("\"name\":\"" + name + "\"");
  if (at == std::string::npos) {
    return {};
  }
  std::size_t begin = at;
  int depth = 0;
  while (begin > 0) {
    --begin;
    if (timeline[begin] == '}') {
      ++depth;
    } else if (timeline[begin] == '{' && depth-- == 0) {
      break;
    }
  }
  depth = 0;
  for (std::size_t i = begin; i < timeline.size(); ++i) {
    depth += timeline[i] == '{' ? 1 : timeline[i] == '}' ? -1 : 0;
    if (depth == 0) {
      return timeline.substr(begin, i - begin + 1);
    }
  }
  return timeline.substr(begin);
}

int solid_count(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer ex(shape, TopAbs_SOLID); ex.More(); ex.Next()) {
    ++count;
  }
  return count;
}

bool closed_shells(const TopoDS_Shape& shape) {
  bool any = false;
  for (TopExp_Explorer ex(shape, TopAbs_SHELL); ex.More(); ex.Next()) {
    any = true;
    if (!BRep_Tool::IsClosed(ex.Current())) {
      return false;
    }
  }
  return any;
}

bool starts_with(const std::string& text, const std::string& prefix) { return text.rfind(prefix, 0) == 0; }

// The picks of Body1 by their geometry and names.
struct Picks {
  std::vector<std::string> strips; // the web's top strips (faces)
  std::string right_strip;         // the strip along the side c17
  std::vector<std::string> rims;   // the pockets' rims (R83 edges of the strips)
  std::vector<std::string> outer;  // the web's outer top edges (R80 edges of the strips)
  std::vector<std::string> floors; // the pockets' floors (faces 9 below the strips)
};

void add_once(std::vector<std::string>& list, const std::string& name) {
  for (const std::string& known : list) {
    if (known == name) {
      return;
    }
  }
  list.push_back(name);
}

Picks picks_of(const mitcad::geometry::Shape& body) {
  Picks picks;
  bool have_plane = false;
  gp_Pln top;
  for (int f = 0; f < body.face_count(); ++f) {
    const auto& names = body.face_names(f);
    bool strip = false;
    for (const std::string& name : names) {
      strip = strip || starts_with(name, "F3:end(");
    }
    const BRepAdaptor_Surface surface(body.face(f));
    if (!strip || names.empty() || surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    picks.strips.push_back(names.front());
    if (!have_plane) {
      top = surface.Plane();
      have_plane = true;
    }
    for (TopExp_Explorer ex(body.face(f), TopAbs_EDGE); ex.More(); ex.Next()) {
      const int e = body.edge_index(ex.Current());
      if (e < 0 || BRep_Tool::Degenerated(TopoDS::Edge(ex.Current())) || body.edge_name(e).empty()) {
        continue;
      }
      const BRepAdaptor_Curve curve(body.edge(e));
      if (curve.GetType() != GeomAbs_Circle) {
        continue;
      }
      const double r = curve.Circle().Radius();
      const std::string& name = body.edge_name(e);
      if (std::abs(r - kRim) < 1e-6) {
        add_once(picks.rims, name);
      } else if (std::abs(r - kSide) < 1e-6) {
        add_once(picks.outer, name);
        if (contains(name, "F3:side(c17")) {
          picks.right_strip = names.front();
        }
      }
    }
  }
  if (!have_plane) {
    return picks;
  }
  // The floors: planar faces parallel to the top, kDepth from its plane.
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Plane || body.face_names(f).empty()) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (!plane.Axis().Direction().IsParallel(top.Axis().Direction(), 1e-9)) {
      continue;
    }
    if (std::abs(top.Distance(plane.Location()) - kDepth) < 1e-6) {
      add_once(picks.floors, body.face_names(f).front());
    }
  }
  return picks;
}

std::string quoted_list(const std::vector<std::string>& names) {
  std::string out = "[";
  for (const std::string& name : names) {
    out += (out.size() > 1 ? ", \"" : "\"") + name + "\"";
  }
  return out + "]";
}

std::string fillet_command(const std::vector<std::string>& edges, const std::vector<std::string>& faces) {
  std::ostringstream radius;
  radius << kRadius;
  return R"({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0", "sets": [{"edges": )" +
         quoted_list(edges) + R"(, "faces": )" + quoted_list(faces) +
         R"(, "size": {"type": "constant", "radius": )" + radius.str() +
         R"(}, "continuity": "tangent", "tangent_chain": true}], "rolling_ball_corners": true}})";
}

// A fresh document of the reporter's design, recomputed.
rust::Box<mitcad::Document> opened(const std::string& text) {
  rust::Box<mitcad::Document> document = mitcad::load_document(text);
  document->command(R"({"cmd": "recompute"})");
  return document;
}

// One case: previewed, then committed on the same document; preview and
// commit agree, as one valid closed solid or the same placed refusal.
// The committed refusal's first line, empty where both built.
std::string previewed_and_committed(const std::string& text, const char* what, const std::vector<std::string>& edges,
                             const std::vector<std::string>& faces) {
  rust::Box<mitcad::Document> document = opened(text);
  const auto before = document->body_shape("F2.b0");
  CHECK(before != nullptr);
  const double input_volume = before ? mitcad::geometry::volume(*before) : 0.0;
  const std::string command = fillet_command(edges, faces);

  std::string preview;
  std::string preview_error;
  try {
    preview = std::string(document->preview(command));
  } catch (const rust::Error& error) {
    preview_error = error.what();
  }
  const bool preview_ok = preview_error.empty() && contains(preview, R"("status":"ok")");
  if (preview_error.empty() && !preview_ok) {
    preview_error = string_field(preview, "error");
  }
  double preview_volume = -1.0;
  if (preview_ok) {
    const auto shape = document->preview_body_shape("F2.b0");
    CHECK(shape != nullptr);
    if (shape) {
      preview_volume = mitcad::geometry::volume(*shape);
      CHECK(solid_count(shape->occt()) == 1);
      CHECK(closed_shells(shape->occt()));
      CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
    }
  }

  // Committed: the fillet added (in error where it fails), or the command
  // refused as a whole (its error then the refusal).
  std::string entry;
  std::string commit_error;
  try {
    document->command(command);
    entry = timeline_entry(*document, "Fillet1");
    CHECK(!entry.empty());
  } catch (const rust::Error& error) {
    commit_error = error.what();
  }
  const bool commit_ok =
      commit_error.empty() && (contains(entry, R"("status":"ok")") || contains(entry, R"("status":"warning")"));
  const auto body = document->body_shape("F2.b0");
  CHECK(body != nullptr);
  if (!body) {
    return "no body";
  }
  const double volume = mitcad::geometry::volume(*body);
  if (commit_ok) {
    std::printf("%s: built, preview %.6f, committed %.6f (the input %.6f)\n", what, preview_volume, volume,
                input_volume);
  } else {
    std::printf("%s: refused, preview: %s\n  committed: %s%s\n", what, preview_error.c_str(), entry.c_str(),
                commit_error.c_str());
  }
  // Preview and commit agree.
  CHECK(preview_ok == commit_ok);
  CHECK(solid_count(body->occt()) == 1);
  CHECK(closed_shells(body->occt()));
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  if (preview_ok && commit_ok) {
    CHECK(std::abs(volume - preview_volume) <= 1e-6 * input_volume);
    CHECK(std::abs(volume - input_volume) > 1e-3);
    return {};
  }
  const std::string committed =
      first_line(without_feature_name(commit_error.empty() ? string_field(entry, "error") : commit_error));
  if (!preview_ok && !commit_ok) {
    // The same refusal, in Fillet's words, placed; the body as before.
    const std::string previewed = first_line(without_feature_name(preview_error));
    CHECK(!committed.empty());
    CHECK(!previewed.empty());
    CHECK(contains(committed, previewed) || contains(previewed, committed));
    CHECK(!contains(committed, "bevel"));
    CHECK(contains(entry, R"("places":[{)") || contains(commit_error, "\"places\":[{"));
    CHECK(std::abs(volume - input_volume) <= 1e-6 * input_volume);
  }
  return committed.empty() ? std::string("refused") : committed;
}

std::vector<std::string> both(std::vector<std::string> a, const std::vector<std::string>& b) {
  a.insert(a.end(), b.begin(), b.end());
  return a;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(fillet_web_reported) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part != "right_strip" && part != "strips" && part != "floors") {
    std::fprintf(stderr, "usage: fillet_web_reported right_strip|strips|floors <design>\n");
    return 2;
  }
  // (Found by tests/fillet-web-reported-test.cmake, as it is or in the
  // report's archive.)
  const std::filesystem::path design = argc > 2 ? std::filesystem::path(argv[2]) : std::filesystem::path();
  std::error_code missing;
  if (design.empty() || !std::filesystem::is_regular_file(design, missing)) {
    std::puts("fillet web reported: skipped (no design given)");
    return 0;
  }
  const std::string text = read_text(design);
  for (const char* marker : {R"("name": "Extrude3")", R"("uid": "F2.b0")"}) {
    if (!contains(text, marker)) {
      std::printf("fillet web reported: skipped (%s holds no %s)\n", design.filename().string().c_str(), marker);
      return 0;
    }
  }
  Picks picks;
  {
    rust::Box<mitcad::Document> document = opened(text);
    CHECK(!contains(std::string(document->query(R"({"query": "timeline"})")), R"("status":"error")"));
    const auto body = document->body_shape("F2.b0");
    CHECK(body != nullptr);
    if (!body) {
      return 1;
    }
    picks = picks_of(*body);
  }
  std::printf("strips %zu, rims %zu, outer edges %zu, floors %zu, right strip %s\n", picks.strips.size(),
              picks.rims.size(), picks.outer.size(), picks.floors.size(), picks.right_strip.c_str());
  CHECK(picks.strips.size() == 3);
  CHECK(picks.rims.size() == 4);
  CHECK(picks.outer.size() == 3);
  CHECK(picks.floors.size() == 2);
  CHECK(!picks.right_strip.empty());
  if (failures != 0) {
    return 1;
  }
  const std::vector<std::string> edges = both(picks.rims, picks.outer);
  if (part == "right_strip") {
    // Built, or refused naming in words the strip as narrower within the
    // cusp's corner than the roundings reach along it (mitcad#3817), never
    // left open.
    const std::string refusal = previewed_and_committed(text, "the right strip", {}, {picks.right_strip});
    CHECK(refusal.empty() || contains(refusal, "narrower"));
    CHECK(!contains(refusal, "open"));
  } else if (part == "strips") {
    for (const std::string& strip : picks.strips) {
      const std::string what = "rims, outer edges and strip " + strip;
      previewed_and_committed(text, what.c_str(), edges, {strip});
    }
  } else {
    for (const std::string& floor : picks.floors) {
      const std::string what = "rims, outer edges and floor " + floor;
      previewed_and_committed(text, what.c_str(), edges, {floor});
    }
  }
  return failures == 0 ? 0 : 1;
}
