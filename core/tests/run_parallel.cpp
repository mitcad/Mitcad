// SPDX-License-Identifier: MIT
// Runs a list of commands, several at a time, each a child process under
// its own memory limit, and prints their output in the list's order
// (mitcad#70, parallel_runs.hpp). The FreeCAD corpus run
// (tools/cli/fcstd-corpus.cmake) runs its files with it.
//
//   mitcad_run_parallel [--jobs N] [--memory SIZE] [--file-timeout S] [--deadline S] <list>
//
// Each line of the list is a command: a label, the program and its
// arguments, separated by tabs. A command that does not exit with 0 adds
// "FAILED <label>: ..." after its output. Exits with 0 when every command
// did, with 3 when the deadline ended one or kept one from starting, else
// with 1 (2: it could not run them). With --deadline S (seconds from the
// start, those in which the commands waited for a processor not counted, at
// most 3 S on the wall clock: parallel_runs.hpp, DeadlineClock; mitcad#5073)
// the commands still running at S are ended and those not started are not
// started, each reported with a FAILED line that says so: a caller under a
// time limit of its own (the f3d.corpus_designs parts under their ctest
// TIMEOUT) still names every command.
//
//   mitcad_run_parallel --self-test     the ctest core.parallel_runs: runs
//                                       itself as children that print,
//                                       crash, hang and allocate too much

#include <algorithm>
#include <chrono>
#include <cmath>
#include <csignal>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <fstream>
#include <map>
#include <memory>
#include <new>
#include <string>
#include <thread>
#include <vector>

#include "parallel_runs.hpp"
#include "test_time_scale.hpp"

#ifdef __linux__
#include <sys/prctl.h>
#include <unistd.h>
#endif

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "run_parallel.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// The self test's children.
int test_child(const std::string& mode, const std::string& value) {
  if (mode == "print") {
    const int n = std::atoi(value.c_str());
    // The later ones end first.
    std::this_thread::sleep_for(std::chrono::milliseconds(50 * (6 - n)));
    std::printf("line %d\n", n);
    std::fprintf(stderr, "error %d\n", n);
    mitcad::runs::print_totals({{"n", n}, {"max:largest", n}});
    return 0;
  }
  if (mode == "crash") {
    std::printf("before the crash\n");
    std::fflush(stdout);
#ifdef _MSC_VER
    // No message box, no error report: the process just ends.
    _set_abort_behavior(0, _WRITE_ABORT_MSG | _CALL_REPORTFAULT);
    std::abort();
#else
    // Killed, not aborted: a signal that dumps core starts the system's
    // crash capture, which under WSL takes the whole WSL service down.
    std::raise(SIGKILL);
    return 3;
#endif
  }
#ifdef __linux__
  if (mode == "dumpable") {
    std::printf("dumpable %d\n", prctl(PR_GET_DUMPABLE, 0, 0, 0, 0));
    return 0;
  }
#endif
  if (mode == "sleep") {
    std::this_thread::sleep_for(std::chrono::seconds(std::atoi(value.c_str())));
    return 0;
  }
  if (mode == "alloc") {
    try {
      const std::size_t size = static_cast<std::size_t>(mitcad::runs::parse_size(value));
      std::unique_ptr<char[]> block(new char[size]);
      for (std::size_t i = 0; i < size; i += 4096) {
        block[i] = 1;
      }
      std::printf("allocated %d\n", block[size / 2]);
    } catch (const std::bad_alloc&) {
      std::printf("allocation failed\n");
    }
    return 0;
  }
  return 2;
}

int self_test(const std::string& self) {
  CHECK(mitcad::runs::parse_size("4G") == 4ull << 30);
  CHECK(mitcad::runs::parse_size("1500M") == 1500ull << 20);
  CHECK(mitcad::runs::parse_size("none") == 0);
  CHECK(mitcad::runs::format_size(3ull << 30) == "3G");
  bool threw = false;
  try {
    mitcad::runs::parse_size("4X");
  } catch (const std::exception&) {
    threw = true;
  }
  CHECK(threw);
  CHECK(mitcad::runs::default_jobs(1) >= 1);

  // The start order from the files' own profiles (mitcad#832): a known file
  // by its time, an unknown one by its weight at the known files' median
  // rate, or as the longest known when it has no weight.
  {
    const std::map<std::string, double> known{{"a", 10.0}, {"b", 40.0}};
    const std::vector<double> by_rate = mitcad::runs::start_order({"a", "b", "c"}, {100.0, 100.0, 300.0}, known);
    // Rates 0.1 and 0.4 s per unit: the median 0.25, so c is 75 s.
    CHECK(by_rate.size() == 3 && by_rate[0] == 10.0 && by_rate[1] == 40.0 && std::abs(by_rate[2] - 75.0) < 1e-9);
    CHECK((mitcad::runs::start_order({"a", "c"}, {}, known) == std::vector<double>{10.0, 10.0}));
    CHECK((mitcad::runs::start_order({"a", "c"}, {1.0, 2.0}, {}) == std::vector<double>{1.0, 2.0}));
    CHECK(mitcad::runs::start_order({}, {}, known).empty());
    const std::string table = "parallel-runs-files.tsv";
    {
      std::ofstream out(table, std::ios::binary);
      out << "x/one.f3d\t12.5\t1000\n" << "malformed\n" << "two\tsoon\t1\n" << "three\t3\r\n";
    }
    const std::map<std::string, double> read = mitcad::runs::read_file_times(table);
    CHECK(read.size() == 2 && read.count("x/one.f3d") == 1 && read.at("x/one.f3d") == 12.5);
    CHECK(read.count("three") == 1 && read.at("three") == 3.0);
    CHECK(mitcad::runs::read_file_times(table + ".missing").empty());
    // The peaks of the same table (the third field) for the memory gate.
    const std::map<std::string, std::uint64_t> peaks = mitcad::runs::read_file_peaks(table);
    CHECK(peaks.count("x/one.f3d") == 1 && peaks.at("x/one.f3d") == 1000);
    CHECK(peaks.count("three") == 0 && peaks.count("malformed") == 0);
  }

  // The memory gate of the budget from the free memory (mitcad#872): a
  // child beside others starts only while the memory available exceeds the
  // reserve by its expected peak; alone, or without a reserve or a reading,
  // it always starts.
  {
    const std::uint64_t gib = 1ull << 30;
    const std::uint64_t mib = 1ull << 20;
    using Room = mitcad::runs::MemoryRoom;
    CHECK(mitcad::runs::may_start(2, Room{20 * gib, 0}, 6 * gib, 3 * gib));
    // An agent's build took the memory: 8 GiB available, 6 reserved.
    CHECK(!mitcad::runs::may_start(2, Room{8 * gib, 0}, 6 * gib, 3 * gib));
    CHECK(!mitcad::runs::may_start(1, Room{5 * gib, 0}, 6 * gib, 1));
    CHECK(mitcad::runs::may_start(0, Room{1 * gib, 0}, 6 * gib, 3 * gib));
    CHECK(mitcad::runs::may_start(2, Room{8 * gib, 0}, 0, 3 * gib));
    CHECK(mitcad::runs::may_start(2, Room{0, 0}, 6 * gib, 3 * gib));
    // The test's own limit holds the peak without the reserve (mitcad#4837):
    // a cluster node's test scope of 4 GiB with 4076 MiB left takes a
    // second design of 2 GiB beside a node reserve of 2 GiB, the node
    // having 6 GiB free; not with less than its peak left in the scope,
    // nor with the node's free memory under the reserve and the peak.
    CHECK(mitcad::runs::may_start(1, Room{6 * gib, 4076 * mib}, 2 * gib, 2 * gib));
    CHECK(!mitcad::runs::may_start(1, Room{6 * gib, 1500 * mib}, 2 * gib, 2 * gib));
    CHECK(!mitcad::runs::may_start(1, Room{3 * gib, 4076 * mib}, 2 * gib, 2 * gib));
    CHECK(!mitcad::runs::may_start(1, Room{0, 1}, 2 * gib, 2 * gib));
    CHECK(mitcad::runs::may_start(1, Room{0, 4076 * mib}, 2 * gib, 2 * gib));
  }

  // A child's limit times the time scale of a slower machine, and the
  // factor kept for its failure's text (mitcad#2683); 1 without it.
  const mitcad::runs::Settings given = mitcad::runs::settings("1", "", "300");
  CHECK(given.time_scale == mitcad::test_time::factor());
  CHECK(given.timeout == 300.0 * mitcad::test_time::factor());

  // In the commands' order whatever order they end in, the heaviest
  // started first, the totals apart from the text, its lines ending in
  // "\n" on every platform (mitcad#73).
  mitcad::runs::Settings settings;
  settings.jobs = 3;
  std::vector<mitcad::runs::Command> commands;
  std::vector<double> weights;
  for (int i = 0; i < 6; ++i) {
    commands.push_back({self, "--test-child", "print", std::to_string(i)});
    weights.push_back(i);
  }
  std::vector<std::size_t> order;
  double sum = 0.0;
  double largest = 0.0;
  mitcad::runs::run_all(
      commands, settings,
      [&](std::size_t i, const mitcad::runs::Outcome& outcome) {
        order.push_back(i);
        std::string text;
        std::map<std::string, double> totals;
        CHECK(mitcad::runs::split_totals(outcome.output, text, totals));
        CHECK(contains(text, "line " + std::to_string(i) + "\n"));
        CHECK(contains(text, "error " + std::to_string(i) + "\n"));
        CHECK(!contains(text, "@@totals"));
        CHECK(outcome.failure.empty() && outcome.exit_code == 0);
        sum += totals["n"];
        largest = std::max(largest, totals["max:largest"]);
      },
      weights);
  CHECK((order == std::vector<std::size_t>{0, 1, 2, 3, 4, 5}));
  CHECK(sum == 15.0);
  CHECK(largest == 5.0);

  // Each child's row is in the record (MITCAD_CORPUS_RECORD) before its
  // result is reported (mitcad#4837): a test ended by its timeout after a
  // child keeps that child's time and peak for its profile.
  {
    const std::string record = "parallel-runs-record.tsv";
    std::ofstream(record, std::ios::binary | std::ios::trunc).close();
#ifdef _WIN32
    _putenv_s("MITCAD_CORPUS_RECORD", record.c_str());
#else
    setenv("MITCAD_CORPUS_RECORD", record.c_str(), 1);
#endif
    std::vector<std::string> keys;
    for (std::size_t i = 0; i < commands.size(); ++i) {
      keys.push_back("file-" + std::to_string(i));
    }
    const auto rows_of = [&record]() {
      std::ifstream in(record, std::ios::binary);
      std::vector<std::string> rows;
      std::string row;
      while (std::getline(in, row)) {
        rows.push_back(row);
      }
      return rows;
    };
    const auto row_of = [](const std::vector<std::string>& rows, const std::string& key) {
      const auto found = std::find_if(rows.begin(), rows.end(),
                                      [&key](const std::string& row) { return row.rfind(key + "\t", 0) == 0; });
      return found == rows.end() ? std::string() : *found;
    };
    std::vector<bool> recorded_before;
    mitcad::runs::run_all(
        commands, settings,
        [&](std::size_t i, const mitcad::runs::Outcome&) {
          const std::vector<std::string> rows = rows_of();
          recorded_before.push_back(rows.size() >= i + 1 && contains(row_of(rows, keys[i]), "\tok"));
        },
        weights, keys);
    CHECK(recorded_before.size() == commands.size());
    CHECK(std::all_of(recorded_before.begin(), recorded_before.end(), [](bool b) { return b; }));
    CHECK(rows_of().size() == commands.size());

    // A child that ends while one before it in the commands' order still
    // runs is recorded as it ends, not when its turn to be reported comes
    // (mitcad#4837): its row is in the record before the longer one ends.
    std::ofstream(record, std::ios::binary | std::ios::trunc).close();
    bool short_first = false;
    mitcad::runs::run_all(
        {{self, "--test-child", "sleep", "3"}, {self, "--test-child", "print", "1"}}, settings,
        [&](std::size_t i, const mitcad::runs::Outcome&) {
          const std::vector<std::string> rows = rows_of();
          if (i == 0) {
            short_first = rows.size() == 2 && rows[0].rfind("short\t", 0) == 0 && rows[1].rfind("long\t", 0) == 0;
          }
        },
        {2.0, 1.0}, {"long", "short"});
#ifdef _WIN32
    _putenv_s("MITCAD_CORPUS_RECORD", "");
#else
    unsetenv("MITCAD_CORPUS_RECORD");
#endif
    CHECK(short_first);
  }

  // A reserve larger than any machine's memory holds every child beside
  // another back: they run one at a time, and all of them (mitcad#872).
#ifdef _WIN32
  _putenv_s("MITCAD_CORPUS_RESERVE", "1000000G");
#else
  setenv("MITCAD_CORPUS_RESERVE", "1000000G", 1);
#endif
  std::size_t gated = 0;
  mitcad::runs::run_all(
      commands, settings,
      [&](std::size_t, const mitcad::runs::Outcome& outcome) {
        if (outcome.exit_code == 0) {
          ++gated;
        }
      },
      weights);
#ifdef _WIN32
  _putenv_s("MITCAD_CORPUS_RESERVE", "");
#else
  unsetenv("MITCAD_CORPUS_RESERVE");
#endif
  CHECK(gated == commands.size());

#ifdef __linux__
  // Never dumped (no_core_dumps), as the runner itself.
  std::string dumpable;
  mitcad::runs::run_all({{self, "--test-child", "dumpable", ""}}, settings,
                        [&](std::size_t, const mitcad::runs::Outcome& outcome) { dumpable = outcome.output; });
  const char* keep = std::getenv("MITCAD_CORE_DUMPS");
  CHECK(contains(dumpable, keep != nullptr && std::string(keep) == "1" ? "dumpable 1" : "dumpable 0"));
#endif

  // A crash, a hang over the time limit, too much memory and a program
  // that does not exist end only their own runs.
  // (The limit named with the factor it took, as settings() gives it on a
  // slower machine, mitcad#2683: 0.5 s times 2.)
  settings.timeout = 1.0;
  settings.time_scale = 2;
  settings.memory = 512ull << 20;
  commands = {{self, "--test-child", "crash", ""},
              {self, "--test-child", "sleep", "30"},
              {self, "--test-child", "alloc", "2G"},
              {self + "-missing"},
              {self, "--test-child", "print", "1"}};
  std::vector<mitcad::runs::Outcome> outcomes;
  const auto start = std::chrono::steady_clock::now();
  mitcad::runs::run_all(commands, settings,
                        [&](std::size_t, const mitcad::runs::Outcome& outcome) { outcomes.push_back(outcome); });
  const double all_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  CHECK(mitcad::test_time::within(all_seconds, 20.0, "the five runs"));
  CHECK(outcomes.size() == 5);
  if (outcomes.size() == 5) {
    std::string text;
    std::map<std::string, double> totals;
    CHECK(!mitcad::runs::split_totals(outcomes[0].output, text, totals));
    CHECK(contains(text, "before the crash"));
    CHECK(!mitcad::runs::describe_failure("f01", outcomes[0], false).empty());
    CHECK(contains(outcomes[1].failure,
                   "was ended after 1 s (--file-timeout: 0.5 s times the time scale 2 of MITCAD_TEST_TIME_SCALE)"));
#ifndef __APPLE__
    // macOS does not enforce RLIMIT_DATA.
    CHECK(contains(outcomes[2].output, "allocation failed"));
#endif
    CHECK(!outcomes[3].failure.empty() || outcomes[3].exit_code != 0);
    CHECK(mitcad::runs::split_totals(outcomes[4].output, text, totals) && totals["n"] == 1.0);
  }

  // The deadline's clock on a full machine (W-145), with made-up waits: 60 s
  // of a deadline of 60 s take 120 s where half of them were waited for a
  // processor; asleep nothing is waited, so it comes as on the wall clock;
  // three times the deadline is the end whatever was waited.
  {
    const auto comes_after = [](double waited) {
      mitcad::runs::DeadlineClock clock;
      int seconds = 0;
      while (!clock.over(60.0) && seconds < 1000) {
        clock.advance(1.0, waited);
        ++seconds;
      }
      return seconds;
    };
    CHECK(comes_after(0.0) == 60);
    CHECK(comes_after(0.5) == 120);
    CHECK(comes_after(0.75) == 180);
    CHECK(comes_after(5.0) == 180);
#ifdef __linux__
    // The waits are read from this process's threads and from the processes
    // it started (a design's import is a child of the design's script).
    const long self_id = static_cast<long>(getpid());
    const std::string own = "/proc/self/task/" + std::to_string(self_id);
    if (std::ifstream(own + "/schedstat").good() && std::ifstream(own + "/children").good()) {
      std::FILE* started = popen("exec sleep 1", "r");
      CHECK(started != nullptr);
      std::map<long, std::uint64_t> seen;
      CHECK(mitcad::runs::longest_wait({self_id}, seen) >= 0.0);
      CHECK(seen.count(self_id) == 1);
      CHECK(seen.size() >= 2);
      if (started != nullptr) {
        pclose(started);
      }
    }
#endif
  }

  // The run's deadline (mitcad#5073): the child still running is ended,
  // the one not started is not started, and both are reported with why.
  settings.jobs = 1;
  settings.timeout = 0.0;
  settings.time_scale = 1;
  settings.memory = 0;
  settings.deadline = 1.0;
  commands = {{self, "--test-child", "sleep", "30"}, {self, "--test-child", "print", "2"}};
  outcomes.clear();
  const auto deadline_start = std::chrono::steady_clock::now();
  mitcad::runs::run_all(commands, settings,
                        [&](std::size_t, const mitcad::runs::Outcome& outcome) { outcomes.push_back(outcome); });
  const double deadline_seconds =
      std::chrono::duration<double>(std::chrono::steady_clock::now() - deadline_start).count();
  CHECK(mitcad::test_time::within(deadline_seconds, 20.0, "the runs up to the deadline"));
  CHECK(outcomes.size() == 2);
  if (outcomes.size() == 2) {
    CHECK(contains(outcomes[0].failure, "was ended at the run's deadline"));
    CHECK(contains(outcomes[1].failure, "was not started"));
  }

  // The program's exit status tells a caller whether its deadline came
  // (W-627): 3 when it ended a command, 1 when a command failed by itself
  // before it.
  settings.deadline = 0.0;
  const auto status_of = [&](const std::string& mode, const std::string& value, const std::string& deadline) {
    const std::string list = "parallel-runs-deadline.txt";
    std::ofstream(list, std::ios::binary | std::ios::trunc)
        << "one\t" << self << "\t--test-child\t" << mode << "\t" << value << "\n";
    int status = -1;
    mitcad::runs::run_all({{self, "--deadline", deadline, list}}, settings,
                          [&](std::size_t, const mitcad::runs::Outcome& outcome) { status = outcome.exit_code; });
    return status;
  };
  CHECK(status_of("sleep", "30", "0.5") == 3);
  CHECK(status_of("crash", "", "600") == 1);
  if (failures == 0) {
    std::printf("mitcad_run_parallel: all checks passed\n");
  }
  return failures == 0 ? 0 : 1;
}

}  // namespace

int main(int argc, char** argv) {
  mitcad::runs::no_core_dumps();
  std::vector<std::string> args(argv + 1, argv + argc);
  try {
    if (args.size() == 3 && args[0] == "--test-child") {
      return test_child(args[1], args[2]);
    }
    if (args.size() == 1 && args[0] == "--self-test") {
      return self_test(mitcad::runs::executable_path(argv[0]));
    }
    std::string jobs;
    std::string memory;
    std::string timeout;
    mitcad::runs::take_options(args, jobs, memory, timeout);
    // --deadline S (mitcad#5073): this program's own, not the corpus tests'.
    double deadline = 0.0;
    for (std::size_t i = 0; i + 1 < args.size(); ++i) {
      if (args[i] == "--deadline") {
        char* end = nullptr;
        deadline = std::strtod(args[i + 1].c_str(), &end);
        if (end == args[i + 1].c_str() || *end != '\0' || !(deadline >= 0.0)) {
          std::fprintf(stderr, "mitcad_run_parallel: invalid --deadline: %s\n", args[i + 1].c_str());
          return 2;
        }
        args.erase(args.begin() + static_cast<std::ptrdiff_t>(i), args.begin() + static_cast<std::ptrdiff_t>(i) + 2);
        break;
      }
    }
    if (args.size() != 1) {
      std::fprintf(stderr,
                   "usage: mitcad_run_parallel [--jobs N] [--memory SIZE] [--file-timeout S] [--deadline S] <list>\n");
      return 2;
    }
    std::ifstream list(args[0]);
    if (!list) {
      std::fprintf(stderr, "mitcad_run_parallel: cannot read %s\n", args[0].c_str());
      return 2;
    }
    std::vector<std::string> labels;
    std::vector<mitcad::runs::Command> commands;
    std::string line;
    while (std::getline(list, line)) {
      if (!line.empty() && line.back() == '\r') {
        line.pop_back();
      }
      if (line.empty()) {
        continue;
      }
      std::vector<std::string> fields;
      std::size_t at = 0;
      for (;;) {
        const std::size_t tab = line.find('\t', at);
        fields.push_back(line.substr(at, tab == std::string::npos ? std::string::npos : tab - at));
        if (tab == std::string::npos) {
          break;
        }
        at = tab + 1;
      }
      labels.push_back(fields.front());
      commands.emplace_back(fields.begin() + 1, fields.end());
    }
    int failed = 0;
    bool deadline_came = false;
    mitcad::runs::Settings settings = mitcad::runs::settings(jobs, memory, timeout);
    settings.deadline = deadline;
    mitcad::runs::run_all(commands, settings,
                          [&](std::size_t i, const mitcad::runs::Outcome& outcome) {
                            std::fputs(outcome.output.c_str(), stdout);
                            deadline_came = deadline_came || outcome.at_deadline;
                            if (!outcome.failure.empty() || outcome.exit_code != 0) {
                              ++failed;
                              const std::string why =
                                  outcome.failure.empty() ? "exited with status " + std::to_string(outcome.exit_code)
                                                          : outcome.failure;
                              std::printf("FAILED %s: the child process %s\n", labels[i].c_str(), why.c_str());
                            }
                            std::fflush(stdout);
                          },
                          {}, labels);
    return deadline_came ? 3 : failed == 0 ? 0 : 1;
  } catch (const std::exception& e) {
    std::fprintf(stderr, "mitcad_run_parallel: %s\n", e.what());
    return 2;
  }
}
