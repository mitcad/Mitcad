// SPDX-License-Identifier: MIT
// The open of a design of 390 features under the commands' memory guard
// while an allocation in the geometry kernel fails with ample memory
// (mitcad#8181): an open was refused at 1.7 GiB of 223 GiB each time, near
// the fillets at the positions 50 to 56, after an update had made the stored
// results unusable. Those were in the join of faces on one surface, which is
// not in the count that the guard looks at.
//
//   - None fails: the open gives every body as it was built, with nothing taken
//     from the store of another build, alone and with other designs open;
//     the design can be edited, and saved and opened again it is the same.
//   - In other work beside the recompute (here a thread of the test, in the
//     window the view's meshes of the bodies that are final already): the
//     open is refused as a whole, in words that do not blame the system's
//     memory, as nothing tells every failure of its own from those (W-1034).
//   - In one of the open's own fillets: the open is refused in the same words,
//     and the design open beside it is as it was.
//   - In the join of faces on one surface after a rounding, whose body stands
//     without it: the open goes on, every body whole. In the check of a
//     rounding's result: the open is refused in the same words (W-1030).
//   - In an IGES file's import, caught inside by OCCT: the import is refused
//     instead of going on without the face it was for.
//   - In the test of a mirrored component's own planes: the mirror is refused
//     instead of placing the copy by a plane nothing tested (W-1030).
//   - In the contact tests of an extrusion's preview: the preview is refused
//     instead of suggesting an operation without them (W-1032).
//   - In other work while a join of faces that outlasts the command runs: the
//     command goes on, and the guard's line in the log tells of it (W-1035).
//
// Usage: open_failed_allocation <dir> [<design>]; with a design (the
// reported one, open-failed-allocation-reported-test.cmake) that one alone is
// opened, in which two allocations of its own fail, both in the join of faces,
// and the body of its rounding whose clean-up asked for 2^64 - 1 bytes is
// compared with that of the same roundings in another order.
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <optional>
#include <regex>
#include <set>
#include <string>
#include <system_error>
#include <thread>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../../geometry/src/util.hpp"
#include "bridge/memory.hpp"
#include "bundled_test.hpp"
#include "json_reader.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace {

namespace fs = std::filesystem;

constexpr int kFeatures = 390;
constexpr int kFirstFillet = 51; // the features before it: a sketch, its extrusion and boxes
constexpr int kFillets = 6;
constexpr const char* kFails = "MITCAD_TEST_OCCT_ALLOCATION_FAILS";
constexpr const char* kLabel = "fillets.mitcad";

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_open_failed_allocation.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void set_env(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  setenv(name, value, 1);
#endif
}

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %.300s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

// How many times `part` stands in what the query `name` answers.
int count(const mitcad::Document& document, const std::string& name, const std::string& part) {
  const std::string answer(document.query(R"({"query": ")" + name + R"("})"));
  int found = 0;
  for (std::size_t at = answer.find(part); at != std::string::npos; at = answer.find(part, at + part.size())) {
    ++found;
  }
  return found;
}

double block_volume(const mitcad::Document& document) {
  const auto body = document.body_shape("F2.b0");
  return body ? mitcad::geometry::volume(*body) : -1.0;
}

// The name of the block's straight edge between `a` and `b` or, after
// roundings, on the line between them, as a pick names it.
std::string edge_name(const mitcad::Document& document, const gp_Pnt& a, const gp_Pnt& b) {
  const auto body = document.body_shape("F2.b0");
  if (!body) {
    return {};
  }
  const auto on_line = [&](const gp_Pnt& p) {
    return std::abs(a.Distance(p) + p.Distance(b) - a.Distance(b)) < 1e-6;
  };
  for (TopExp_Explorer it(body->occt(), TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt from = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt to = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    if (from.Distance(to) > 1.0 && on_line(from) && on_line(to)) {
      const auto name = body->name_of_edge(edge);
      return name ? *name : std::string();
    }
  }
  return {};
}

// Boxes beside the block, a body each, as the features `first` to `last`.
std::string boxes(int first, int last) {
  std::string commands = "[";
  for (int i = first; i <= last; ++i) {
    commands += std::string(i > first ? "," : "") +
                R"({"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, )" +
                R"("corner": [)" + std::to_string(100 + 10 * (i % 20)) + ", " + std::to_string(10 * (i / 20)) +
                R"(], "length": 5, "width": 5, "height": 5, "operation": "new_body"}})";
  }
  return commands + "]";
}

// The design: a block of 60 x 40 x 20 mm, boxes, the block's upright edges
// and then the edges of its top and bottom rounded one feature after
// another, boxes up to the last feature.
rust::Box<mitcad::Document> design() {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  run(*document, boxes(3, kFirstFillet - 1));
  const gp_Pnt edges[kFillets][2] = {
      {gp_Pnt(60, 0, 0), gp_Pnt(60, 0, 20)}, {gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 20)},
      {gp_Pnt(0, 40, 0), gp_Pnt(0, 40, 20)}, {gp_Pnt(60, 40, 0), gp_Pnt(60, 40, 20)},
      {gp_Pnt(0, 0, 20), gp_Pnt(60, 0, 20)}, {gp_Pnt(0, 0, 0), gp_Pnt(60, 0, 0)}};
  int fillet = 0;
  for (const auto& [a, b] : edges) {
    const double before = block_volume(*document);
    const std::string name = edge_name(*document, a, b);
    CHECK(!name.empty());
    run(*document, R"({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0", "edges": [")" + name +
                       R"("], "radius": )" + (fillet++ < 4 ? "3" : "1") + "}}");
    CHECK(block_volume(*document) < before - 0.1);
  }
  run(*document, boxes(kFirstFillet + kFillets, kFeatures));
  return document;
}

struct Opened {
  std::optional<rust::Box<mitcad::Document>> document; // none: refused
  std::string answer;                                   // the recompute's, or its refusal
  bool failed_beside = false;                           // an allocation failed in other work meanwhile
};

// The design file read and computed as the window opens it, with the result
// store in `store` for the program's build `build`; with `beside`, an
// allocation fails in another thread's work once the first 50 features are
// computed, while more than 300 are left: the guard sees it in time.
Opened open_design(const fs::path& file, const fs::path& store, const std::string& build, bool beside) {
  Opened opened;
  rust::Box<mitcad::Document> document = mitcad::load_design(file.string());
  document->set_result_store(store.string(), build, kLabel);
  const rust::Box<mitcad::JobControl> job = mitcad::new_job_control();
  std::thread other;
  if (beside) {
    // (Longer than the guard takes to look several times.)
    job->set_test_delay(1);
    set_env(kFails, "other work");
    other = std::thread([&job, &opened] {
      const auto start = std::chrono::steady_clock::now();
      while (job->progress().evaluated < 50 && std::chrono::steady_clock::now() - start < std::chrono::seconds(60)) {
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
      }
      try {
        mitcad::geometry::run_operation("other work", [] {});
      } catch (const std::exception& error) {
        opened.failed_beside = contains(error.what(), "out of memory");
      }
    });
  }
  document->attach_job(*job);
  try {
    const mitcad::bridge::OpeningDesign of_open;
    opened.answer = std::string(document->command(R"({"cmd": "recompute"})"));
    opened.document.emplace(std::move(document));
  } catch (const rust::Error& error) {
    opened.answer = error.what();
  }
  if (other.joinable()) {
    other.join();
    set_env(kFails, "");
  }
  if (opened.document) {
    (*opened.document)->detach_job();
  }
  return opened;
}

// The design opened with every feature computed, as `built` has it.
void check_whole(const Opened& opened, const mitcad::Document& built) {
  CHECK(opened.document.has_value());
  if (!opened.document) {
    std::fprintf(stderr, "the open was refused: %s\n", opened.answer.c_str());
    return;
  }
  const mitcad::Document& document = **opened.document;
  CHECK(contains(opened.answer, "\"recomputed\":" + std::to_string(kFeatures)));
  CHECK(count(document, "timeline", R"("status":"error")") == 0);
  CHECK(count(document, "timeline", R"("status":"ok")") == count(built, "timeline", R"("status":"ok")"));
  CHECK(count(document, "bodies", "\"uid\"") == count(built, "bodies", "\"uid\""));
  CHECK(std::abs(block_volume(document) - block_volume(built)) < 1e-6);
}

// An IGES file whose read has an allocation fail that OCCT catches inside
// (it goes on without the face or the curve): the import is refused in words
// that do not blame the system's memory, and the design stays as it is.
void check_import_refused(const fs::path& dir) {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  const std::string file = (dir / "block.igs").generic_string();
  run(*document, R"({"cmd": "export", "path": ")" + file + R"("})");
  const int bodies = count(*document, "bodies", "\"uid\"");
  const std::string import = R"({"cmd": "import_file", "path": ")" + file + R"(", "wrap": false})";
  std::string refusal;
  set_env(kFails, "iges");
  try {
    document->command(import);
  } catch (const rust::Error& error) {
    refusal = error.what();
  }
  set_env(kFails, "");
  std::printf("import refused: %s\n", refusal.c_str());
  CHECK(contains(refusal, "the file could not be imported because the geometry kernel"));
  CHECK(contains(refusal, "The system is not short of memory"));
  CHECK(count(*document, "bodies", "\"uid\"") == bodies);
  run(*document, import);
  CHECK(count(*document, "bodies", "\"uid\"") == 2 * bodies);
}

// An allocation that fails in the test of which own plane a mirrored
// component is symmetric about, which leaves a plane open where the kernel
// fails: the mirror is refused instead of placing the copy by the plane it
// takes without an answer (W-1030), and is made once the memory is there.
void check_mirror_refused() {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  run(*document, R"({"cmd": "create_component", "name": "Part"})");
  run(*document, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [80, 0], "length": 5, )"
                 R"("width": 6, "height": 7, "operation": "new_body"}})");
  run(*document, R"({"cmd": "activate_component", "component": "C0"})");
  const int features = count(*document, "timeline", R"("status":"ok")");
  const std::string mirror = R"({"cmd": "add_feature", "def": {"type": "mirror", "objects": {"type": "components", )"
                             R"("occurrences": ["O1"]}, "plane": "yz"}})";
  std::string refusal;
  set_env(kFails, "symmetry test");
  try {
    document->command(mirror);
  } catch (const rust::Error& error) {
    refusal = error.what();
  }
  set_env(kFails, "");
  std::printf("mirror refused: %s\n", refusal.c_str());
  CHECK(contains(refusal, "the operation was stopped because the geometry kernel"));
  CHECK(contains(refusal, "The system is not short of memory"));
  CHECK(count(*document, "timeline", R"("status":"ok")") == features);
  run(*document, mirror);
  CHECK(count(*document, "timeline", R"("status":"ok")") == features + 1);
}

// The text of the JSON value after `"key":` in `json`, from `from` on; empty
// where there is none.
std::string json_value(const std::string& json, const std::string& key, std::size_t from = 0) {
  const std::string name = "\"" + key + "\":";
  std::size_t at = json.find(name, from);
  if (at == std::string::npos) {
    return {};
  }
  at += name.size();
  int depth = 0;
  bool quoted = false;
  for (std::size_t i = at; i < json.size(); ++i) {
    const char c = json[i];
    if (quoted) {
      if (c == '\\') {
        ++i;
      } else if (c == '"') {
        quoted = false;
      }
    } else if (c == '"') {
      quoted = true;
    } else if (c == '{' || c == '[') {
      ++depth;
    } else if (depth > 0 && (c == '}' || c == ']')) {
      --depth;
    } else if (depth == 0 && (c == ',' || c == '}' || c == ']')) {
      return json.substr(at, i - at);
    }
  }
  return {};
}

// An allocation that fails in the contact tests of an extrusion's preview that
// asks for its operation (Extrude's, and Press Pull's on a profile, which sends
// the same): the preview is refused instead of going on without what the test
// would have told, and once the memory is there it says Cut, as the tool, the
// block's own profile extruded again, starts inside the block (W-1032). No
// memory guard runs round a preview: the refusal is the kernel's own error.
void check_suggestion_refused() {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  const std::string feature(document->query(R"({"query": "feature", "uid": "F2"})"));
  const std::string preview =
      R"({"cmd": "add_feature", "auto_operation": true, "def": )" + json_value(feature, "def") + "}";
  std::string refusal;
  set_env(kFails, "tool contacts");
  try {
    document->preview(preview);
  } catch (const rust::Error& error) {
    refusal = error.what();
  }
  set_env(kFails, "");
  std::printf("preview refused: %s\n", refusal.c_str());
  CHECK(contains(refusal, "tool contacts: out of memory"));
  std::string previewed;
  try {
    previewed = std::string(document->preview(preview));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "the preview failed: %s\n", error.what());
  }
  const std::string suggested = json_value(previewed, "auto_operation");
  std::printf("preview suggests: %s\n", suggested.c_str());
  CHECK(json_value(suggested, "operation") == "\"cut\"");
  CHECK(contains(suggested, "F2.b0"));
}

struct Rounded {
  int solids = 0;
  int faces = 0;
  bool closed = false;
  bool valid = false;
  double volume = 0.0;
};

// The reported design up to its feature F58 and the body that one rounds.
// F55 to F58 round one body, an edge or chain each. In the clean-up after
// F58's rounding, the join of the faces on one surface, the kernel asked for
// 2^64 - 1 bytes (W-1024). `exchanged`: with the edges of F55 and F58 and
// those of F56 and F57 exchanged, an order in which that was not so.
std::optional<Rounded> rounded_by_f58(const fs::path& design, bool exchanged) {
  const std::string uids[] = {"F55", "F56", "F57", "F58"};
  rust::Box<mitcad::Document> document = mitcad::load_design(design.string());
  mitcad::Document& model = *document;
  const std::string timeline(model.query(R"({"query": "timeline"})"));
  int position = 0;
  std::set<std::string> before;
  for (std::size_t at = timeline.find("\"uid\":\"F"); at != std::string::npos; at = timeline.find("\"uid\":\"F", at + 1)) {
    const std::string uid = json_value(timeline, "uid", at);
    if (uid.find('.') == std::string::npos && before.insert(uid).second) {
      ++position;
    }
    if (uid == "\"F58\"") {
      break;
    }
  }
  std::vector<std::string> defs;
  std::vector<std::string> edges;
  for (const std::string& uid : uids) {
    const std::string feature(model.query(R"({"query": "feature", "uid": ")" + uid + R"("})"));
    defs.push_back(json_value(feature, "def"));
    edges.push_back(json_value(defs.back(), "edges"));
  }
  const bool found = before.count("\"F58\"") == 1 &&
                     std::none_of(edges.begin(), edges.end(), [](const std::string& list) { return list.empty(); });
  CHECK(found);
  if (!found) {
    return std::nullopt;
  }
  run(model, R"({"cmd": "set_marker", "position": )" + std::to_string(position) + "}");
  if (exchanged) {
    std::string commands;
    for (std::size_t i = 0; i < defs.size(); ++i) {
      std::string def = defs[i];
      def.replace(def.find(edges[i]), edges[i].size(), edges[defs.size() - 1 - i]);
      commands += (commands.empty() ? "[" : ", ") + (R"({"cmd": "edit_feature", "uid": ")" + uids[i]) +
                  R"(", "def": )" + def + "}";
    }
    run(model, commands + "]");
  }
  for (const std::string& uid : uids) {
    const std::string feature(model.query(R"({"query": "feature", "uid": ")" + uid + R"("})"));
    const std::string status = json_value(feature, "status");
    CHECK(status == "\"ok\"" || status == "\"warning\"");
  }
  std::string body = json_value(defs.back(), "body");
  body.erase(std::remove(body.begin(), body.end(), '"'), body.end());
  const auto shape = model.body_shape(body);
  CHECK(shape != nullptr);
  if (!shape) {
    return std::nullopt;
  }
  Rounded rounded;
  rounded.closed = true;
  for (TopExp_Explorer it(shape->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++rounded.solids;
  }
  for (TopExp_Explorer it(shape->occt(), TopAbs_SHELL); it.More(); it.Next()) {
    rounded.closed = rounded.closed && BRep_Tool::IsClosed(it.Current());
  }
  rounded.faces = shape->face_count();
  rounded.valid = BRepCheck_Analyzer(shape->occt(), true, true).IsValid();
  rounded.volume = mitcad::geometry::volume(*shape);
  std::printf("the reported design to F58%s: %d solids, closed %d, valid %d, %d faces, %.9g mm3\n",
              exchanged ? ", its roundings in another order" : "", rounded.solids, rounded.closed ? 1 : 0,
              rounded.valid ? 1 : 0, rounded.faces, rounded.volume);
  return rounded;
}

// F58's body is whole although its clean-up was given up (W-1024): one valid
// closed solid with the faces and the volume that another order gives.
void check_roundings_whole(const fs::path& design) {
  const std::optional<Rounded> as_reported = rounded_by_f58(design, false);
  const std::optional<Rounded> exchanged = rounded_by_f58(design, true);
  CHECK(as_reported.has_value() && exchanged.has_value());
  if (!as_reported || !exchanged) {
    return;
  }
  for (const Rounded& rounded : {*as_reported, *exchanged}) {
    CHECK(rounded.solids == 1);
    CHECK(rounded.closed);
    CHECK(rounded.valid);
  }
  CHECK(as_reported->faces == exchanged->faces);
  CHECK(std::abs(as_reported->volume - exchanged->volume) < 1e-6 * exchanged->volume);
}

// A feature of the timeline, as the query gives it.
struct Item {
  std::string uid;
  std::string name;
  std::string type;
  std::string status;
  std::string error; // the text for agents, which names what a failure is about
};

std::vector<Item> timeline(const mitcad::Document& document) {
  const std::string answer(document.query(R"({"query": "timeline"})"));
  mitcad_test::Json value;
  CHECK(mitcad_test::JsonReader(answer).read(value));
  std::vector<Item> items;
  if (const mitcad_test::Json* features = value.get("features")) {
    for (const mitcad_test::Json& feature : features->items) {
      items.push_back({feature.text_of("uid"), feature.text_of("name"), feature.text_of("type"),
                       feature.text_of("status"), feature.text_of("error")});
    }
  }
  return items;
}

// The features before `at` that its failure names as what it lacks: the one
// a missing body is from, one without a result, one a face or an edge is not
// there for. Empty when the failure says anything else.
std::vector<std::size_t> lacked(const std::vector<Item>& items, std::size_t at) {
  const std::string& error = items[at].error;
  std::vector<std::size_t> found;
  // (In the words for the whole design, and for one component of it.)
  static const std::regex body(
      R"(body (F[0-9]+)\.b[0-9]+(?: \(from .*\))? (?:does not exist|is not in .*) at this point of the timeline)");
  std::smatch match;
  if (std::regex_search(error, match, body)) {
    for (std::size_t i = 0; i < at; ++i) {
      if (items[i].uid == match[1].str()) {
        found.push_back(i);
      }
    }
    return found;
  }
  // (By its name: the longest that fits, and each feature that has it.)
  std::size_t longest = 0;
  for (std::size_t i = 0; i < at; ++i) {
    const std::string& name = items[i].name;
    if (name.empty() || name.size() < longest ||
        !(contains(" " + error, " " + name + " has no result") || contains(error, " because " + name + " failed"))) {
      continue;
    }
    if (name.size() > longest) {
      longest = name.size();
      found.clear();
    }
    found.push_back(i);
  }
  return found;
}

// A failure's text with the features' uids for their names, cut short.
std::string without_names(const std::vector<Item>& items, std::string text) {
  std::vector<const Item*> longest_first;
  for (const Item& item : items) {
    if (item.name.size() > 2) {
      longest_first.push_back(&item);
    }
  }
  std::stable_sort(longest_first.begin(), longest_first.end(),
                   [](const Item* a, const Item* b) { return a->name.size() > b->name.size(); });
  for (const Item* item : longest_first) {
    for (std::size_t at = text.find(item->name); at != std::string::npos;
         at = text.find(item->name, at + item->uid.size())) {
      text.replace(at, item->name.size(), item->uid);
    }
  }
  return text.substr(0, 240);
}

// The features before the cut at `at`, which found nothing to cut, whose body
// it cut when the design was whole: those whose faces meet the cut's in the
// edges that the next feature with such edges names. Empty for any other failure.
std::vector<std::size_t> cut_before(const mitcad::Document& document, const std::vector<Item>& items, std::size_t at) {
  if (items[at].error.rfind("No eligible components intersect the cut", 0) != 0) {
    return {};
  }
  const std::string& uid = items[at].uid;
  const std::regex edge(R"(E\{(?:(F[0-9]+):[^|}]*\|)" + uid + ":|" + uid + R"(:[^|}]*\|(F[0-9]+):))");
  for (std::size_t later = at + 1; later < items.size(); ++later) {
    const std::string feature(document.query(R"({"query": "feature", "uid": ")" + items[later].uid + R"("})"));
    const std::string def = json_value(feature, "def");
    std::set<std::string> makers;
    for (std::sregex_iterator it(def.begin(), def.end(), edge), end; it != end; ++it) {
      const std::string maker = (*it)[1].matched ? (*it)[1].str() : (*it)[2].str();
      if (maker != uid) {
        makers.insert(maker);
      }
    }
    std::vector<std::size_t> found;
    for (std::size_t i = 0; i < at; ++i) {
      if (makers.count(items[i].uid) == 1) {
        found.push_back(i);
      }
    }
    if (!found.empty()) {
      return found;
    }
  }
  return {};
}

// The failures that do not lead back to an imported body whose data the file
// lacks: each failure is that one itself, or lacks what a failed feature
// before it that leads back to one would have made (lacked, cut_before). Prints what it counted and every other failure.
int failures_of_their_own(const mitcad::Document& document, const std::vector<Item>& items) {
  std::vector<bool> led_back(items.size(), false);
  int roots = 0;
  int behind = 0;
  int own = 0;
  for (std::size_t i = 0; i < items.size(); ++i) {
    const Item& item = items[i];
    if (item.status != "error") {
      continue;
    }
    if (contains(item.error, ": its B-rep data ") && contains(item.error, " is missing from the project store")) {
      led_back[i] = true;
      ++roots;
      continue;
    }
    std::vector<std::size_t> before = lacked(items, i);
    if (before.empty()) {
      before = cut_before(document, items, i);
    }
    led_back[i] = !before.empty() && std::all_of(before.begin(), before.end(), [&](std::size_t k) {
      return items[k].status == "error" && led_back[k];
    });
    if (led_back[i]) {
      ++behind;
      continue;
    }
    ++own;
    std::string lacks;
    for (const std::size_t k : before) {
      lacks += " " + items[k].uid + " (" + items[k].status + ")";
    }
    std::fprintf(stderr, "a failure of its own: %s (%s), lacks%s: %s\n", item.uid.c_str(), item.type.c_str(),
                 lacks.empty() ? " nothing it names" : lacks.c_str(), without_names(items, item.error).c_str());
  }
  std::printf("failures: %d lack the data of an imported body, %d lack what one of those would have made, %d others\n",
              roots, behind, own);
  return own;
}

// The reported design itself, no results of it stored, opened under the memory
// guard: it opens, as the two allocations that fail in it are both in the join
// of faces on one surface (W-1024). The file lacks the data of many
// of its imported bodies, so features fail; each must fail for that alone,
// and the two roundings in which an allocation of the kernel's own fails are
// built. The log says whether one of its own operations ran out of memory
// (own_allocation_failed) and at which feature.
void check_reported(const fs::path& dir, const fs::path& design) {
  mitcad::guard_command_memory(0.0);
  const auto start = std::chrono::steady_clock::now();
  const Opened opened = open_design(design, dir / "store", "build after", false);
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  CHECK(opened.document.has_value());
  if (!opened.document) {
    std::fprintf(stderr, "the open was refused after %.1f s: %s\n", seconds, opened.answer.c_str());
    return;
  }
  const mitcad::Document& document = **opened.document;
  const std::vector<Item> items = timeline(document);
  int built = 0;
  int failed = 0;
  bool first = false;
  bool second = false;
  for (const Item& item : items) {
    const bool there = item.status == "ok" || item.status == "warning";
    built += there ? 1 : 0;
    failed += item.status == "error" ? 1 : 0;
    first = first || (there && item.uid == "F58");
    second = second || (there && item.uid == "F154");
  }
  const int bodies = count(document, "bodies", "\"uid\"");
  std::printf("the reported design: opened in %.1f s, %d features built, %d failed, %d bodies\n", seconds, built,
              failed, bodies);
  CHECK(failures_of_their_own(document, items) == 0);
  CHECK(failed > 0 || built > 300); // (A whole file: everything is built.)
  CHECK(first && second);
  CHECK(bodies > 0);
  check_roundings_whole(design);
}

std::string g_guard_line; // the memory guard's last line for the log

// An allocation that fails in other work while a join of faces runs there too,
// which holds the count that the guard looks at until after the command's end:
// the command goes on, and the guard's line in the log tells of it (W-1035).
void check_told_after_the_end() {
  rust::Box<mitcad::Document> document = mitcad::new_demo_document();
  bool failed_beside = false;
  mitcad::bridge::set_memory_refusal_log([](const std::string& line) { g_guard_line = line; });
  mitcad::geometry::detail::done_without_failed_allocation([&] {
    set_env(kFails, "other work");
    std::thread other([&failed_beside] {
      try {
        mitcad::geometry::run_operation("other work", [] {});
      } catch (const std::exception& error) {
        failed_beside = contains(error.what(), "out of memory");
      }
    });
    other.join();
    set_env(kFails, "");
    run(*document, boxes(3, 3));
  });
  mitcad::bridge::set_memory_refusal_log(nullptr);
  CHECK(failed_beside);
  std::printf("told after the end: %s\n", g_guard_line.c_str());
  CHECK(contains(g_guard_line, "MemoryGuard: went_on=[add_feature]"));
  CHECK(contains(g_guard_line, "failed_allocations=1 in other work"));
}

// Every case above on designs made here, the memory guard on: a failed
// allocation refuses the open or the command that it failed in or beside, also
// with ample memory; only with one in the join of faces the open goes on whole.
void checks(const fs::path& dir) {
  const fs::path file = dir / kLabel;
  const fs::path store = dir / "store";
  const rust::Box<mitcad::Document> built = design();
  CHECK(count(*built, "timeline", R"("status":"error")") == 0);
  CHECK(count(*built, "bodies", "\"uid\"") == kFeatures - 2 - kFillets + 1); // a body for each box, and the block
  built->save_design(file.string(), "auto");
  mitcad::guard_command_memory(0.0);
  check_import_refused(dir);
  check_mirror_refused();
  check_suggestion_refused();
  check_told_after_the_end();
  {
    // The build before the update: its results are stored.
    Opened before = open_design(file, store, "build before", false);
    check_whole(before, *built);
    if (before.document) {
      (*before.document)->persist_results(0.0);
    }
  }

  // Refused for an allocation that fails in other work beside it (W-1034).
  const Opened beside = open_design(file, store, "build after", true);
  CHECK(beside.failed_beside);
  CHECK(!beside.document.has_value());
  std::printf("refused for other work's: %s\n", beside.answer.c_str());
  CHECK(contains(beside.answer, "opening the design was stopped because the geometry kernel"));
  CHECK(contains(beside.answer, "The system is not short of memory"));

  // Alone (the design built stands for the window's untitled one).
  Opened opened = open_design(file, store, "build after", false);
  check_whole(opened, *built);
  if (!opened.document) {
    return;
  }

  // Refused for a fillet of its own; the design open beside stays.
  set_env(kFails, "fillet");
  const Opened refused = open_design(file, store, "build after", false);
  set_env(kFails, "");
  CHECK(!refused.document.has_value());
  std::printf("refused: %s\n", refused.answer.c_str());
  CHECK(contains(refused.answer, "opening the design was stopped because the geometry kernel"));
  CHECK(contains(refused.answer, "The system is not short of memory"));
  check_whole(opened, *built);

  // In the join of faces on one surface after a rounding, whose body stands
  // without it (W-1024): every feature is there.
  set_env(kFails, "face join");
  const Opened unjoined = open_design(file, store, "build after", false);
  set_env(kFails, "");
  check_whole(unjoined, *built);

  // In the check of a rounding's result, which takes a failure of the
  // kernel's for a clean result (W-1024): the open is refused as for one in the
  // rounding itself, as nothing took the failure out of the count (W-1030).
  set_env(kFails, "fillet check");
  const Opened unchecked = open_design(file, store, "build after", false);
  set_env(kFails, "");
  CHECK(!unchecked.document.has_value());
  std::printf("a rounding's check without memory: %s\n", unchecked.answer.c_str());
  CHECK(contains(unchecked.answer, "opening the design was stopped because the geometry kernel"));
  CHECK(contains(unchecked.answer, "The system is not short of memory"));
  check_whole(opened, *built);

  // Its history can be edited, and what is saved opens the same again, with
  // two designs open.
  mitcad::Document& edited = **opened.document;
  const double volume = block_volume(edited);
  CHECK(contains(run(edited, R"({"cmd": "set_parameter", "name": "d1", "value": 80})"), R"("error":null)"));
  CHECK(block_volume(edited) > volume + 10000.0);
  const fs::path again = dir / "edited.mitcad";
  edited.save_design(again.string(), "auto");
  const Opened reopened = open_design(again, store, "build after", false);
  check_whole(reopened, edited);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(open_failed_allocation) {
  if (argc < 2) {
    std::fprintf(stderr, "usage: open_failed_allocation <dir> [<design>]\n");
    return 2;
  }
  const fs::path dir = argv[1];
  std::error_code error;
  fs::remove_all(dir, error); // (No results of an earlier run.)
  fs::create_directories(dir, error);
  if (argc > 2) {
    check_reported(dir, argv[2]);
  } else {
    checks(dir);
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("open_failed_allocation passed\n");
  return 0;
}
