// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli import, import-f3d, import-fcstd, import-ipt and import-rvt (import.cpp),
// and what mitcad-cli's other commands share with them: the arguments, JSON
// text, and opening and saving design files. The import corpus tests run
// these commands; tools/check-all.sh runs the corpus again when this code
// changes, not when main.cpp does.

#include <chrono>
#include <ostream>
#include <string>
#include <utility>
#include <vector>

#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace mitcad::cli {

// The problem and mitcad-cli's usage on standard error; the exit status 2
// (main.cpp).
int usage(const std::string& problem);

// A JSON string literal.
std::string json_string(const std::string& text);

bool is_number(const std::string& text);

// The number after "key": in compact JSON, or -1.
long long json_count(const std::string& json, const std::string& key);

// Command line: positional arguments, `--name value` options and flags.
struct Arguments {
  std::vector<std::string> positional;
  std::vector<std::pair<std::string, std::string>> options;

  const std::string* option(const std::string& name) const {
    for (const auto& [key, value] : options) {
      if (key == name) {
        return &value;
      }
    }
    return nullptr;
  }
  bool flag(const std::string& name) const { return option(name) != nullptr; }
};

// Splits the arguments after the mode; options not in `with_value` or
// `flags` are an error.
bool parse_arguments(const std::vector<std::string>& args, const std::vector<std::string>& with_value,
                     const std::vector<std::string>& flags, Arguments& out, std::string& problem);

// One stage of a command, timed (mitcad#6112): with MITCAD_LOG_TIMING on
// (not `0`), a line on standard error when it ends, "Timing run <stage>:
// 48.12 ms, processor 61.30 ms", beside the model's "Timing evaluate"
// lines, which the stages that evaluate features hold. An open's stages are
// `read`, `links`, `recompute` and `connectors`; `run` has `script`,
// `query <file>` for each query and `save` besides, and `info` and `run`
// have `report`. The processor time is that of all the
// process's threads during the stage ("processor none" on a system without
// that clock), so that a timing test tells the stage's work from its waits
// for a processor (mitcad#7559).
class RunStage {
public:
  explicit RunStage(std::string name);
  ~RunStage();
  RunStage(const RunStage&) = delete;
  RunStage& operator=(const RunStage&) = delete;

private:
  std::string m_name;
  // The process's processor time (ms) as the stage began; negative without
  // the clock or when no line is asked for.
  double m_processor;
  std::chrono::steady_clock::time_point m_start;
};

// The result store (P7d): with a folder, opening takes results from it
// and writes those that took at least min_ms to evaluate; those of the
// linked designs it reads again too (mitcad#6131).
struct StoreOptions {
  std::string dir;
  double min_ms = 100.0;
};

// Opens a design file, follows its links and recomputes it; with a store,
// its line goes to `log`. BUILD connectors of the first rule are placed by
// the current one in the opened document (build_upgrade, mitcad#1115); a
// refused upgrade is a warning on stderr and the design opens as loaded.
// With follow_links false (run and info --keep-links, mitcad#4331) the
// linked components stay as the file saved them: nothing is read from
// their files.
rust::Box<mitcad::Document> open_document(const std::string& path, const StoreOptions& store = {},
                                          std::ostream* log = nullptr, bool follow_links = true);

// A warning on stderr when saving the document to `path` drops top-level
// fields a newer MitCad wrote and this one did not read (mitcad#1132): the
// file they were read from. The command line saves without asking.
void warn_dropped_fields(const mitcad::Document& document, const std::string& path);

// Writes the design file whole or not at all: version 3 in a project
// (P12a; the B-rep data in the project's store), else a single file, after
// warn_dropped_fields. A design without a preview is computed and gets one
// drawn by the model's software renderer, the bodies it shows from the
// isometric view (mitcad#5009); one with a preview keeps it; when none can
// be drawn, a warning on stderr. `format` is save_design's ("auto",
// "single", "project"). Returns the text written. Throws rust::Error when
// it cannot be written.
std::string save_document(mitcad::Document& document, const std::string& path, const std::string& format = "auto");

// `mitcad-cli import ...` (args[0] is the mode, as for the others); the exit
// status.
int import(const std::vector<std::string>& args);
int import_f3d(const std::vector<std::string>& args);
int import_fcstd(const std::vector<std::string>& args);
int import_ipt(const std::vector<std::string>& args);
int import_iam(const std::vector<std::string>& args);
int import_ifc(const std::vector<std::string>& args);
int import_rvt(const std::vector<std::string>& args);
int import_solidcraft(const std::vector<std::string>& args);
int import_dwg(const std::vector<std::string>& args);
int import_3dm(const std::vector<std::string>& args);
// The .serp import's test file (mitcad#1870): the reader's sample scene
// around B-reps OCCT wrote; --case newer writes a newer format version.
int serp_test_file(const std::vector<std::string>& args);
// A .sldprt part's bodies or a .sldasm assembly's components (mitcad#2929);
// --write-test writes the reader's test files into a folder.
int import_sldprt(const std::vector<std::string>& args);
// An XT file's bodies or its assembly's components, the text form (.x_t)
// or neutral binary (.x_b) (mitcad#5979); --write-test writes the import's
// test files into a folder.
int import_xt(const std::vector<std::string>& args);
// A .par or .psm component's bodies or an .asm assembly's components
// (mitcad#6766); --write-test writes the import's test files into a folder.
int import_par(const std::vector<std::string>& args);

} // namespace mitcad::cli
