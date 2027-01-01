// SPDX-License-Identifier: MIT
// Corpus runs in parallel (mitcad#70): each file in a child process of its
// own, several at a time, each under its own memory limit, the results
// collected in the order of the files.
//
// A corpus test (test_f3d_import, test_brep_import, test_exchange and
// mitcad_run_parallel for the FreeCAD corpus) starts itself again per file
// with an option naming the file. The child prints the file's lines as the
// sequential run does and then its share of the totals as "totals lines"
// (print_totals); the parent prints each child's text in the files' order
// and adds up the totals. A child that crashes, runs out of its memory or
// over its time ends only its own file: it is reported, and counted as
// failed, with whatever it printed.
//
// --jobs N (MITCAD_CORPUS_JOBS) sets how many children run at once; 1 keeps
// the sequential run in one process. The default is the cores / 4, bounded
// by the memory available (MemAvailable and the cgroup's memory.max on
// Linux, the free physical memory on Windows) / the limit per child.
// --memory SIZE (MITCAD_CORPUS_MEMORY, e.g. 3G, 1500M; "none") is that
// limit on the memory a child commits: RLIMIT_DATA on Linux (its private
// writable memory: heap, thread stacks; not the address space it only
// reserves, which is many times larger), inherited by the child's own
// children; a job object's process memory limit on Windows (committed
// memory). macOS does not enforce it. A child over it fails to allocate
// (its file fails), or hangs in a thread that did: --file-timeout S
// (MITCAD_CORPUS_TIMEOUT, default 3600; 0: none) ends a child that runs
// longer, times the time scale of a slower machine (MITCAD_TEST_TIME_SCALE,
// mitcad#2683).
#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <map>
#include <string>
#include <vector>

namespace mitcad::runs {

// A program and its arguments.
using Command = std::vector<std::string>;

struct Settings {
  int jobs = 1;
  std::uint64_t memory = 0;  // bytes per child, 0: no limit
  double timeout = 0.0;      // seconds per child, 0: none
  // The factor of MITCAD_TEST_TIME_SCALE that `timeout` took (settings()
  // applies it; 1 for settings made by hand): named with the limit in a
  // child's failure, "was ended after 900 s (--file-timeout: 300 s times
  // the time scale 3 of MITCAD_TEST_TIME_SCALE)".
  int time_scale = 1;
  // Seconds from the run's start after which run_all starts no more
  // children and ends every one still running (mitcad#5073); each is
  // reported as usual, with why it did not finish. 0: none. Not scaled by
  // MITCAD_TEST_TIME_SCALE: it is the caller's own limit. The time the
  // children wait for a processor does not count (DeadlineClock).
  double deadline = 0.0;
};

// How a child ended.
struct Outcome {
  std::string output;   // its standard output and error, together, with
                        // "\r\n" as "\n" (Windows' text mode writes "\r\n")
  int exit_code = -1;   // when it exited
  std::string failure;  // empty when it exited by itself, else why not
                        // ("crashed (signal 11)", "was ended after 60 s", ...)
  std::uint64_t peak_memory = 0;  // bytes: its largest resident set (POSIX,
                                  // with its children), committed memory
                                  // (Windows); 0 when unknown
  double seconds = 0.0;
  bool at_deadline = false;  // ended, or not started, because the run's
                             // deadline came (Settings::deadline)
};

// The default limit per child.
constexpr std::uint64_t kDefaultMemory = 4ull << 30;
constexpr double kDefaultTimeout = 3600.0;

// The clock of a run's deadline (Settings::deadline, W-145). On a machine
// with more work than processors the children take longer without doing more:
// the time in which one of their threads waited for a processor does not
// count. Children that hang asleep wait for none, so the deadline ends them
// as the wall clock would; whatever they waited, kDeadlineMost times the
// deadline on the wall clock is the end (the test runner bounds a test's own
// limit alike, tools/testrun/src/limit.rs).
constexpr double kDeadlineMost = 3.0;
class DeadlineClock {
 public:
  // `seconds` more on the wall clock, of which the children `waited`.
  void advance(double seconds, double waited);
  bool over(double deadline) const { return counted_ >= deadline || wall_ >= kDeadlineMost * deadline; }
  double wall() const { return wall_; }

 private:
  double counted_ = 0.0;
  double wall_ = 0.0;
};

// How long, in seconds, the thread that waited longest for a processor has
// waited since the last call, over all threads of `processes` and of the
// processes they started; `seen` keeps each thread's wait between the calls.
// The longest and not the sum: threads that wait at the same time delay the
// run once. Linux (/proc/<pid>/task/<tid>/schedstat); elsewhere 0, so that
// the deadline is the wall clock's.
double longest_wait(const std::vector<long>& processes, std::map<long, std::uint64_t>& seen);

// The settings from the options (empty when not given), else the
// environment, else the defaults; throws on malformed values.
Settings settings(const std::string& jobs, const std::string& memory, const std::string& timeout);

// Takes --jobs N, --memory SIZE and --file-timeout S out of `args` (the
// values into the strings, unchanged when absent).
void take_options(std::vector<std::string>& args, std::string& jobs, std::string& memory, std::string& timeout);

// "4G", "1500M", "800K" or bytes; "none" or "0" is 0. Throws when malformed.
std::uint64_t parse_size(const std::string& text);
std::string format_size(std::uint64_t bytes);

// The memory this process may still use (bytes; 0 when unknown).
std::uint64_t available_memory();

// The memory available to this process (bytes), in two parts
// (mitcad#4837). `shared`: what the machine has free (MemAvailable on
// Linux), less where a cgroup above this process's own is nearer its
// limit (a check's slice, the jobs' slice: memory shared with other work);
// 0 when unknown. `own`: what this process's own cgroup still allows
// (memory.max less its working set: the scope a test runner gives each
// test, which holds this test alone); 0 when it has no limit (or outside
// Linux), at least 1 when it has one. available_memory() is the smaller.
struct MemoryRoom {
  std::uint64_t shared = 0;
  std::uint64_t own = 0;
};
MemoryRoom memory_room();
int processor_count();
// min(cores / 4, available memory / memory per child), at least 1.
int default_jobs(std::uint64_t memory);

// This program's path (argv0 as a fallback).
std::string executable_path(const char* argv0);

// Runs every command, up to settings.jobs at a time, each a child process
// whose standard output and error go into one pipe, and calls done(i,
// outcome) for each in the commands' order on the calling thread, as soon
// as it and every one before it have ended. With `weights` (one per
// command), the heaviest start first. At the end a line on standard error
// tells how many ran at once, their memory limit, the largest peak memory
// and the longest time of a child.
//
// With `keys` (one per command: the file it imports, a stable name), the
// files' own profiles order the start (mitcad#832): MITCAD_CORPUS_FILES
// names a table of the files' last times (a line each: key, seconds, peak
// bytes, tab-separated; the test runner writes it from its profiles), and
// the longest files start first (start_order). Each child's time and peak
// are appended to the table MITCAD_CORPUS_RECORD names (key, seconds, peak
// bytes, "ok" or "failed"), which the runner adds to its profiles: each
// row as its child ends (at the latest before done() is called for it),
// also one that ends while a child before it in the commands' order still
// runs, so that a test ended by its timeout keeps the rows of the
// children that finished (mitcad#4837). With MITCAD_CORPUS_RESERVE (bytes or a size) a child beside
// others starts only when may_start allows it, its expected peak the
// table's (else the limit per child); a child held back is named on
// standard error when it starts to wait and when it starts.
void run_all(const std::vector<Command>& commands, const Settings& settings,
             const std::function<void(std::size_t, const Outcome&)>& done, const std::vector<double>& weights = {},
             const std::vector<std::string>& keys = {});

// A table of MITCAD_CORPUS_FILES: each key's seconds (empty when the file
// cannot be read; malformed lines are left out).
std::map<std::string, double> read_file_times(const std::string& path);
// The same table's peak bytes (the third field) per key.
std::map<std::string, std::uint64_t> read_file_peaks(const std::string& path);

// Whether a child may start now under the reserve MITCAD_CORPUS_RESERVE
// (mitcad#872, set by the test runner's budget from the free memory): with
// none running it always may (so that the run goes on); otherwise the
// shared memory available now must exceed the reserve by the child's
// expected peak, and the test's own limit (room.own, where it has one)
// must still hold that peak, without the reserve: the reserve keeps memory
// for the machine and the other work beside the test, which its own
// scope does not hold (mitcad#4837: on a cluster node, whose test scopes
// are 4 GiB for a test without a history, the reserve of 2 GiB taken from
// the scope's own room held every second design back). A reserve of 0
// holds nothing back, an unknown shared memory (0) only the own limit.
// run_all asks it before each start beside others and waits for a child
// to end or the memory to come free (another job, an agent's build, may
// take it during the run).
bool may_start(int running, const MemoryRoom& room, std::uint64_t reserve, std::uint64_t expected);

// What orders the start of the commands, the largest first: a command's
// file's own seconds where `known` has its key; else its weight times the
// median seconds per weight of the known files with a weight; else the
// longest known time, so that a file without a profile starts among the
// first. Without keys or known times: the weights as given.
std::vector<double> start_order(const std::vector<std::string>& keys, const std::vector<double>& weights,
                                const std::map<std::string, double>& known);

// A file's size as its weight (0 when it cannot be read).
double file_weight(const std::string& path);

// The child's side: prints its totals after its text (flushing stdout).
void print_totals(const std::map<std::string, double>& totals);

// Makes this process one that is never dumped on Linux (PR_SET_DUMPABLE
// 0), unless MITCAD_CORE_DUMPS=1: a child that runs out of its memory
// limit aborts, and a system that captures core dumps through a pipe in
// core_pattern (WSL's crash capture, which RLIMIT_CORE does not stop)
// writes gigabytes for it and takes WSL down. execve makes a process
// dumpable again, so each program calls it itself (the runner, the
// corpus tests that start themselves per file, mitcad-cli). Elsewhere it
// does nothing.
void no_core_dumps();

// The parent's side: the child's text without the totals lines, and the
// totals added to `totals` (keys "max:..." keep the largest value instead);
// false when the child printed none (it did not finish).
bool split_totals(const std::string& output, std::string& text, std::map<std::string, double>& totals);

// The child's text and why it did not finish, as a line naming `id`, or
// nothing when it did.
std::string describe_failure(const std::string& id, const Outcome& outcome, bool finished);

}  // namespace mitcad::runs
