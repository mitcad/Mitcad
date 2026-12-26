// SPDX-License-Identifier: MIT
// The memory guard of the imports that cannot give single items up, and of
// Locate Missing File, which the application runs beside its unsaved work
// (mitcad#6464): a file too large for the machine ended the process.
//
// Parts (one ctest each; the second argument is a directory for the
// files), each on a design with a box of the user's:
//   start: with a limit below what the process has in use, every one of
//     these imports and Locate Missing File is refused before it starts, in
//     words for a file, and the design is as it was.
//   half_way: the memory counts as low at a step inside the import
//     (MITCAD_TEST_IMPORT_MEMORY_LOW_AT): an assembly's import and Locate
//     Missing File are taken back as a whole, nothing of them left for
//     Redo, the missing file's component still marked. Redo offers the step
//     the user undid before them and brings it back (mitcad#6674). With
//     memory again Locate Missing File fills it. A missing assembly (.sldasm
//     and .iam) is also located with the memory low after its first component
//     is made, still empty (mitcad#6663).
//   array: in an array of commands with an import among them, the other
//     commands are refused by the guard as they are alone, and those it
//     never stops run.
//   layout: a layout part (sketches only) whose replay is not kept
//     (MITCAD_TEST_SLDPRT_LAYOUT_NOT_KEPT) leaves no step on Redo, and a
//     step the user undid before the import stays there (mitcad#6674).

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <system_error>

#include "bundled_test.hpp"
#include "mitcad_bridge/kernel/exchange.h"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_import_memory.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kFileNeedsMore = "the file could not be imported because it needs more memory than the system has left";

const char* const kBox =
    R"({"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, )"
    R"("corner": [0, 0], "length": 30, "width": 20, "height": 10, "operation": "new_body"}})";

// Sets a test's setting of the import; "" takes it away.
void set_test(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  if (*value == '\0') {
    unsetenv(name);
  } else {
    setenv(name, value, 1);
  }
#endif
}

// The step of an import at which the memory counts as low; "" for none.
void low_at(const char* step) {
  set_test("MITCAD_TEST_IMPORT_MEMORY_LOW_AT", step);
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

std::string import_command(const std::string& name, const fs::path& file) {
  return R"({"cmd": ")" + name + R"(", "path": )" + json_path(file) + "}";
}

// Locate Missing File of the file `saved`: the test assembly's part that is
// not there, or another.
std::string locate_command(const fs::path& file, const std::string& saved = "Gone.sldprt") {
  return R"({"cmd": "locate_missing_file", "saved": ")" + saved + R"(", "path": )" + json_path(file) + "}";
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

// The command's refusal, which says `text`.
void refused(mitcad::Document& document, const std::string& json, const std::string& text) {
  std::printf("refused: %s\n", json.c_str());
  try {
    const std::string answer(document.command(json));
    std::fprintf(stderr, "not refused: %s\n", json.c_str());
    ++failures;
  } catch (const rust::Error& error) {
    const std::string said = error.what();
    if (said.find(text) == std::string::npos) {
      std::fprintf(stderr, "refused in other words: %s\n  %s\n  '%s' expected\n", json.c_str(), said.c_str(),
                   text.c_str());
      ++failures;
    }
  }
}

// `"key":value` of a compact JSON text up to the next comma or bracket.
std::string field(const std::string& json, const std::string& key) {
  const std::string pattern = "\"" + key + "\":";
  const std::size_t at = json.find(pattern);
  CHECK(at != std::string::npos);
  if (at == std::string::npos) {
    return {};
  }
  const std::size_t from = at + pattern.size();
  return json.substr(from, json.find_first_of(",}]", from) - from);
}

// The document's `key`, as the `document` query gives it.
std::string about(const mitcad::Document& document, const std::string& key) {
  return field(std::string(document.query(R"({"query": "document"})")), key);
}

// What an import would change: the components with their occurrences and
// missing files, the number of undo steps and what Redo would bring back
// (its label, and the revision that tells one step from another).
std::string state(const mitcad::Document& document) {
  return std::string(document.query(R"({"query": "components"})")) + "\nundo " + about(document, "undo_depth") +
         ", redo " + about(document, "redo") + " " + about(document, "redo_revision");
}

// A design with a box and the imported test assembly, whose part
// Gone.sldprt is not there.
rust::Box<mitcad::Document> design(const fs::path& dir) {
  mitcad::sldprt_write_test_files(dir.generic_string());
  rust::Box<mitcad::Document> document = mitcad::new_document();
  run(*document, kBox);
  run(*document, import_command("import_sldprt", dir / "Top.SLDASM"));
  CHECK(state(*document).find("Gone.sldprt") != std::string::npos);
  return document;
}

void start(const fs::path& dir) {
  rust::Box<mitcad::Document> document = design(dir);
  const std::string before = state(*document);
  mitcad::guard_command_memory(1.0);
  refused(*document, locate_command(dir / "Block.SLDPRT"), kFileNeedsMore);
  // (Refused before it is read, a file need not be there.)
  for (const char* const file : {"import_sldprt Top.SLDASM", "import_sldprt Block.SLDPRT", "import_xt Cube.x_t",
                                 "import_par Top.asm", "import_par Block.par",
                                 "import_dwg drawing.dwg", "import_3dm model.3dm", "import_fcstd document.FCStd",
                                 "import_solidcraft design.solidcraft", "import_iam assembly.iam"}) {
    const std::string text = file;
    const std::size_t space = text.find(' ');
    refused(*document, import_command(text.substr(0, space), dir / text.substr(space + 1)), kFileNeedsMore);
  }
  CHECK(state(*document) == before);
}

// The missing assembly `saved` of the design that `import` brings in, located
// as `chosen` with the memory low once its first component is made: at step 2,
// in that component, still empty (the step back over it evaluates nothing, so
// the cancelled monitor does not stop it), and at step 3, after its bodies.
// With memory again it is filled, `placed` occurrences.
void assembly_half_way(const std::string& import, const std::string& saved, const fs::path& chosen,
                       const std::string& placed) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  run(*document, kBox);
  run(*document, import);
  const std::string before = state(*document);
  CHECK(before.find(saved) != std::string::npos);
  CHECK(before.find(", redo null") != std::string::npos);
  for (const char* const step : {"2", "3"}) {
    low_at(step);
    refused(*document, locate_command(chosen, saved), kFileNeedsMore);
    const std::string after = state(*document);
    if (after != before) {
      std::fprintf(stderr, "low at step %s of %s:\n%s\nbefore it:\n%s\n", step, saved.c_str(), after.c_str(),
                   before.c_str());
    }
    CHECK(after == before);
  }
  low_at("");
  const std::string located = run(*document, locate_command(chosen, saved));
  CHECK(field(located, "placed") == placed);
  CHECK(state(*document).find(saved) == std::string::npos);
}

void half_way(const fs::path& dir) {
  rust::Box<mitcad::Document> document = design(dir);
  // The user adds a box and undoes it: Redo offers it.
  run(*document, kBox);
  const std::string with_box = about(*document, "revision");
  run(*document, R"({"cmd": "undo"})");
  CHECK(about(*document, "redo_revision") == with_box);
  const std::string before = state(*document);
  // Into the second of the assembly's parts.
  low_at("4");
  refused(*document, import_command("import_sldprt", dir / "Top.SLDASM"), kFileNeedsMore);
  CHECK(state(*document) == before);
  // At the part's body, and when it is built.
  for (const char* const step : {"1", "2"}) {
    low_at(step);
    refused(*document, locate_command(dir / "Block.SLDPRT"), kFileNeedsMore);
    CHECK(state(*document) == before);
  }
  low_at("");
  // Redo brings the user's step back.
  run(*document, R"({"cmd": "redo"})");
  CHECK(about(*document, "revision") == with_box);
  CHECK(about(*document, "redo") == "null");
  const std::string located = run(*document, locate_command(dir / "Block.SLDPRT"));
  CHECK(field(located, "bodies") == "1");
  CHECK(state(*document).find("Gone.sldprt") == std::string::npos);

  // The sub-assembly of one part.
  assembly_half_way(import_command("import_sldprt", dir / "Lacking.SLDASM"), "Lost.SLDASM", dir / "Sub.SLDASM", "1");
  // An assembly whose first occurrence is an assembly of one part, its
  // second that part.
  const fs::path project = dir / "iam";
  mitcad::bridge::ipt_write_test_assembly(project.generic_string());
  assembly_half_way(import_command("import_iam", project / "locate.iam"), "absent.iam",
                    project / "nested" / "level-39.iam", "3");

  // An .asm assembly's component that is not there (mitcad#6766).
  const fs::path par = dir / "par";
  mitcad::par_write_test_files(par.generic_string());
  document = mitcad::new_document();
  run(*document, kBox);
  const std::string box_only = state(*document);
  low_at("4");
  refused(*document, import_command("import_par", par / "Top.asm"), kFileNeedsMore);
  CHECK(state(*document) == box_only);
  low_at("");
  run(*document, import_command("import_par", par / "Top.asm"));
  const std::string missing = state(*document);
  CHECK(missing.find("Gone.par") != std::string::npos);
  for (const char* const step : {"1", "2"}) {
    low_at(step);
    refused(*document, locate_command(par / "Block.par", "Gone.par"), kFileNeedsMore);
    CHECK(state(*document) == missing);
  }
  low_at("");
  refused(*document, locate_command(par / "Whole.asm", "Gone.par"),
          "the missing file is a component, but the chosen file is not one");
  const std::string filled = run(*document, locate_command(par / "Block.par", "Gone.par"));
  CHECK(field(filled, "bodies") == "1");
  CHECK(state(*document).find("Gone.par") == std::string::npos);
}

void array(const fs::path& dir) {
  rust::Box<mitcad::Document> document = design(dir);
  const std::string before = state(*document);
  const std::string import = import_command("import_sldprt", dir / "Block.SLDPRT");
  mitcad::guard_command_memory(1.0);
  refused(*document, std::string("[") + kBox + ", " + import + "]", "commands[0]: the operation ran out of memory");
  refused(*document, R"([{"cmd": "clear_cache"}, )" + import + "]", std::string("commands[1]: ") + kFileNeedsMore);
  CHECK(state(*document) == before);
}

void layout(const fs::path& dir) {
  mitcad::sldprt_write_test_files(dir.generic_string());
  const std::string import = import_command("import_sldprt", dir / "Outline.sldprt");
  const char* const not_kept = "MITCAD_TEST_SLDPRT_LAYOUT_NOT_KEPT";
  const std::string kept = R"("replayed":true)";
  rust::Box<mitcad::Document> document = mitcad::new_document();
  const std::string empty = state(*document);
  set_test(not_kept, "1");
  CHECK(run(*document, import).find(kept) == std::string::npos);
  CHECK(about(*document, "redo") == "null");
  CHECK(state(*document) == empty);
  // The same part's replay, kept: it made the steps taken back above.
  set_test(not_kept, "");
  CHECK(run(*document, import).find(kept) != std::string::npos);
  CHECK(about(*document, "undo_depth") == "1");
  CHECK(about(*document, "features") == "1");
  // Undone by the user, it stays on Redo over an import that brings
  // nothing in.
  run(*document, R"({"cmd": "undo"})");
  const std::string undone = state(*document);
  CHECK(about(*document, "redo") != "null");
  set_test(not_kept, "1");
  CHECK(run(*document, import).find(kept) == std::string::npos);
  CHECK(state(*document) == undone);
  set_test(not_kept, "");
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(import_memory) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (argc < 3 || (part != "start" && part != "half_way" && part != "array" && part != "layout")) {
    std::fprintf(stderr, "usage: import_memory start|half_way|array|layout <dir>\n");
    return 2;
  }
  const fs::path dir = argv[2];
  std::error_code error;
  fs::create_directories(dir, error);
  if (part == "start") {
    start(dir);
  } else if (part == "half_way") {
    half_way(dir);
  } else if (part == "layout") {
    layout(dir);
  } else {
    array(dir);
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("import_memory %s passed\n", part.c_str());
  return 0;
}
