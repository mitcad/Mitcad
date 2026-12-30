// SPDX-License-Identifier: MIT
// How Windows answers a commit beyond its commit limit while a page file can
// still grow (mitcad#7536, follow-up of mitcad#7468). The memory guard counts
// what the page files can grow to, less for a command that grows by
// MEMORY_FAST or more (core/model-base/src/monitor/memory_guard.rs), as
// published texts say that an allocation at the limit mostly waits for the
// growth but can fail. This test measures it.
//
// Each pass commits up to 88 % of the limit at once, then in steps of 64 MiB
// at the pass's rate until 512 MiB more than the limit the pass began with is
// committed: Windows begins to raise the limit at 90 %, so the passes with a
// rate show whether it keeps ahead of such growth and the one without a pause
// what an allocation meets that comes before the growth. A step that fails is
// tried again, the same size, for up to two seconds. The log has a line for
// each step and the limit before and after. The lines that start with
// `finding: ` give it in short, or why the test skipped itself: the runner
// prints the first ten of them, each up to 300 characters, in the run's
// output too (tools/testrun/README.md), so a pass has two at most.
//
// What Windows answers is the finding and fails nothing. The test fails when
// it does not give its own memory back.
//
// It harms nothing beside it: the memory is committed and never touched, so
// no page is used or written; every block is given back at the end of its
// pass, before anything is printed; the passes together go no further than
// 4 GiB past the first limit; and a step that would fit but leave less than
// 32 MiB of the limit is made larger, so that it fails or raises the limit
// instead of taking the last of what other programs allocate from. Windows
// only (tests/bundled/test_commit_past_limit_windows.cmake).

#include "bridge/memory.hpp"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
// GetPerformanceInfo and GetProcessMemoryInfo from kernel32, without linking
// psapi (as memory.cpp).
#ifndef PSAPI_VERSION
#define PSAPI_VERSION 2
#endif
#include <psapi.h>

#include <algorithm>
#include <chrono>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <optional>
#include <vector>

#include "bundled_test.hpp"
#include "mitcad_bridge/memory.h"

namespace {

using Clock = std::chrono::steady_clock;

constexpr std::uint64_t kMiB = std::uint64_t{1} << 20;
constexpr std::uint64_t kGiB = std::uint64_t{1} << 30;

constexpr std::uint64_t kStep = 64 * kMiB;
// What a step that fits leaves to the other programs.
constexpr std::uint64_t kLeave = 32 * kMiB;
// How far past the limit at its start a pass commits.
constexpr std::uint64_t kPast = 512 * kMiB;
// How far past the first limit all the passes together may go.
constexpr std::uint64_t kMostPast = 4 * kGiB;
// The growth the page files must have left (page_file_growth counts no more
// than their disk has free, less 1 GiB): twice what the passes may use.
constexpr std::uint64_t kNeededGrowth = 2 * kMostPast;
// Below Windows' own 90 %, at which it begins to raise the limit.
constexpr double kStartShare = 0.88;
// More in use than this before the test: the machine is not free for it.
constexpr double kBusyShare = 0.85;
// An allocation that took longer waited (one that fits takes microseconds).
constexpr double kAtOnceMs = 5.0;
constexpr std::size_t kMostSteps = 4096;
// (The 1 GiB a second pass takes 12 % of the limit in seconds and half a one:
// 20 s at a limit of 160 GiB.)
constexpr double kLongestPassMs = 20000.0;
// The waits before each new try of a step that failed.
constexpr DWORD kRetryWaitsMs[] = {0, 10, 20, 50, 100, 200, 500, 1000};

constexpr int kSkipped = 77;

double mib(std::uint64_t bytes) {
  return static_cast<double>(bytes) / static_cast<double>(kMiB);
}

double gib(std::uint64_t bytes) {
  return static_cast<double>(bytes) / static_cast<double>(kGiB);
}

double ms_since(Clock::time_point start) {
  return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

// The whole system's commit, and its physical memory: a virtual machine that
// is given more memory raises the limit too, without a page file.
struct SystemCommit {
  std::uint64_t total = 0;
  std::uint64_t limit = 0;
  std::uint64_t physical = 0;
};

std::optional<SystemCommit> system_commit() {
  PERFORMANCE_INFORMATION info{};
  info.cb = static_cast<DWORD>(sizeof info);
  if (GetPerformanceInfo(&info, static_cast<DWORD>(sizeof info)) == 0) {
    return std::nullopt;
  }
  const auto page = static_cast<std::uint64_t>(info.PageSize);
  SystemCommit out;
  out.total = static_cast<std::uint64_t>(info.CommitTotal) * page;
  out.limit = static_cast<std::uint64_t>(info.CommitLimit) * page;
  out.physical = static_cast<std::uint64_t>(info.PhysicalTotal) * page;
  return out;
}

void print_commit(const char* when, const SystemCommit& commit) {
  std::printf("  %s: committed %.2f GiB of a limit of %.2f GiB (memory %.2f GiB, page files %.2f GiB)\n", when,
              gib(commit.total), gib(commit.limit), gib(commit.physical),
              gib(commit.limit > commit.physical ? commit.limit - commit.physical : 0));
}

// The limit and what is left of it, quick enough to read at every step.
struct Left {
  std::uint64_t limit = 0;
  std::uint64_t left = 0;

  std::uint64_t total() const { return limit > left ? limit - left : 0; }
};

Left left_now() {
  MEMORYSTATUSEX status{};
  status.dwLength = static_cast<DWORD>(sizeof status);
  Left out;
  if (GlobalMemoryStatusEx(&status) != 0) {
    out.limit = static_cast<std::uint64_t>(status.ullTotalPageFile);
    out.left = static_cast<std::uint64_t>(status.ullAvailPageFile);
  }
  return out;
}

std::uint64_t own_committed() {
  PROCESS_MEMORY_COUNTERS_EX counters{};
  counters.cb = static_cast<DWORD>(sizeof counters);
  if (GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),
                           static_cast<DWORD>(sizeof counters)) == 0) {
    return 0;
  }
  return static_cast<std::uint64_t>(counters.PrivateUsage);
}

// Committed blocks, never touched. The list has its room before the first
// one: at the limit the test allocates nothing else.
class Blocks {
public:
  Blocks() { blocks_.reserve(kMostSteps + 1); }
  ~Blocks() { release(); }
  Blocks(const Blocks&) = delete;
  Blocks& operator=(const Blocks&) = delete;

  // Windows' error, 0 when the block was committed.
  DWORD commit(std::uint64_t size) {
    void* const block =
        VirtualAlloc(nullptr, static_cast<SIZE_T>(size), MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    if (block == nullptr) {
      const DWORD error = GetLastError();
      return error != 0 ? error : ERROR_NOT_ENOUGH_MEMORY;
    }
    blocks_.push_back(block);
    return 0;
  }

  // Whether every block was given back.
  bool release() {
    bool all = true;
    for (void* const block : blocks_) {
      all = VirtualFree(block, 0, MEM_RELEASE) != 0 && all;
    }
    blocks_.clear();
    return all;
  }

private:
  std::vector<void*> blocks_;
};

struct Step {
  double at_ms = 0.0; // since the pass's first step
  std::uint64_t size = 0;
  Left before;
  double took_ms = 0.0;
  DWORD error = 0; // the first try's; 0: it came
  int tries = 1;
  bool came = false;
  double came_after_ms = 0.0; // since the first try, of one that failed
  std::uint64_t limit_after = 0;

  bool past_limit() const { return size > before.left; }
  bool waited() const { return error == 0 && took_ms >= kAtOnceMs; }
};

// Waits until `due`: asleep while it is far, as a sleep can last a tick of
// the system's timer (16 ms) longer than asked.
void wait_until(Clock::time_point due) {
  while (Clock::now() < due) {
    if (due - Clock::now() > std::chrono::milliseconds(20)) {
      Sleep(1);
    } else {
      SwitchToThread();
    }
  }
}

Step take_step(Blocks& blocks, const Left& before, Clock::time_point pass_start) {
  Step step;
  step.at_ms = ms_since(pass_start);
  step.before = before;
  step.size = before.left >= kStep && before.left < kStep + kLeave ? kStep + kLeave : kStep;
  const Clock::time_point start = Clock::now();
  step.error = blocks.commit(step.size);
  step.took_ms = ms_since(start);
  step.came = step.error == 0;
  if (!step.came) {
    for (const DWORD wait : kRetryWaitsMs) {
      Sleep(wait);
      ++step.tries;
      if (blocks.commit(step.size) == 0) {
        step.came = true;
        step.came_after_ms = ms_since(start);
        break;
      }
    }
  }
  step.limit_after = left_now().limit;
  return step;
}

void print_step(std::size_t number, const Step& step) {
  std::printf("    step %zu at %.0f ms: %.0f MiB with %.0f MiB left of %.2f GiB%s: ", number, step.at_ms,
              mib(step.size), mib(step.before.left), gib(step.before.limit),
              step.past_limit() ? " (past the limit)" : "");
  if (step.error == 0) {
    std::printf("%s, %.3f ms", step.waited() ? "waited" : "at once", step.took_ms);
  } else {
    std::printf("failed after %.3f ms (error %lu)", step.took_ms, static_cast<unsigned long>(step.error));
    if (step.came) {
      std::printf(", came at try %d, %.0f ms after the first", step.tries, step.came_after_ms);
    } else {
      std::printf(", and at each of %d more tries", step.tries - 1);
    }
  }
  if (step.limit_after != step.before.limit) {
    std::printf("; the limit is now %.2f GiB", gib(step.limit_after));
  }
  std::printf("\n");
}

void print_summary(const char* pass, const std::vector<Step>& steps, const SystemCommit& before,
                   std::uint64_t limit_after, bool cut_short) {
  int past = 0;
  int waited = 0;
  int failed = 0;
  int came_later = 0;
  double longest_wait = 0.0;
  double longest_retry = 0.0;
  const Step* first_failed = nullptr;
  for (const Step& step : steps) {
    if (step.error != 0 && first_failed == nullptr) {
      first_failed = &step;
    }
    past += step.past_limit() ? 1 : 0;
    waited += step.waited() ? 1 : 0;
    failed += step.error != 0 ? 1 : 0;
    came_later += step.error != 0 && step.came ? 1 : 0;
    longest_wait = std::max(longest_wait, step.waited() ? step.took_ms : 0.0);
    longest_retry = std::max(longest_retry, step.came_after_ms);
  }
  std::printf("  finding: %s: %zu steps, %d past the limit of their moment; %d waited (the longest %.0f ms), %d "
              "failed, of which %d came when tried again (the longest after %.0f ms); the limit went from %.2f to "
              "%.2f GiB%s\n",
              pass, steps.size(), past, waited, longest_wait, failed, came_later, longest_retry, gib(before.limit),
              gib(limit_after), cut_short ? "; ended by its time" : "");
  if (first_failed != nullptr) {
    std::printf("  finding: %s: the first that failed was %.0f MiB with %.0f MiB left of %.2f GiB, %.0f ms after the "
                "pass's first step (error %lu)\n",
                pass, mib(first_failed->size), mib(first_failed->before.left), gib(first_failed->before.limit),
                first_failed->at_ms, static_cast<unsigned long>(first_failed->error));
  }
}

// One pass at `rate` bytes a second (0: without a pause); whether the test's
// own part of it was right.
bool run_pass(std::uint64_t rate, std::uint64_t first_limit) {
  char pass[48] = "without a pause";
  if (rate != 0) {
    std::snprintf(pass, sizeof pass, "at %.1f GiB a second", gib(rate));
  }
  std::printf("Pass %s\n", pass);
  const std::optional<SystemCommit> before = system_commit();
  if (!before) {
    std::printf("  finding: %s: not made, the system's commit cannot be read\n", pass);
    return true;
  }
  print_commit("before", *before);
  if (before->limit + kPast > first_limit + kMostPast) {
    std::printf("  finding: %s: not made, the limit has grown by %.2f GiB in the passes before, as far as this test "
                "goes\n",
                pass, gib(before->limit - first_limit));
    return true;
  }
  std::fflush(stdout);

  // Nothing is printed and nothing else allocated until the blocks are back.
  std::vector<Step> steps;
  steps.reserve(kMostSteps);
  Blocks blocks;
  const std::uint64_t own_before = own_committed();
  const auto start_total = static_cast<std::uint64_t>(kStartShare * static_cast<double>(before->limit));
  const std::uint64_t filler = start_total > before->total ? start_total - before->total : 0;
  const Clock::time_point filler_start = Clock::now();
  const DWORD filler_error = filler > 0 ? blocks.commit(filler) : 0;
  const double filler_ms = ms_since(filler_start);

  const Clock::time_point start = Clock::now();
  Clock::time_point due = start;
  while (filler_error == 0 && steps.size() < kMostSteps && ms_since(start) < kLongestPassMs) {
    wait_until(due);
    const Left now = left_now();
    if (now.limit == 0 || now.total() >= before->limit + kPast) {
      break;
    }
    // (From this step on, not from the pass's start: after a wait the steps
    // go on at the rate and do not catch up.)
    const Clock::time_point step_start = Clock::now();
    steps.push_back(take_step(blocks, now, start));
    if (!steps.back().came) {
      break;
    }
    if (rate > 0) {
      due = step_start + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(
                             static_cast<double>(steps.back().size) / static_cast<double>(rate)));
    }
  }
  const bool cut_short = ms_since(start) >= kLongestPassMs;
  const std::uint64_t limit_after = left_now().limit;
  const bool released = blocks.release();
  const std::uint64_t own_after = own_committed();

  if (filler_error != 0) {
    std::printf("  finding: %s: the first %.2f GiB, up to %.0f %% of the limit, failed after %.3f ms (error %lu)\n",
                pass, gib(filler), 100.0 * kStartShare, filler_ms, static_cast<unsigned long>(filler_error));
  } else {
    std::printf("  the first %.2f GiB, up to %.0f %% of the limit, came after %.3f ms\n", gib(filler),
                100.0 * kStartShare, filler_ms);
  }
  for (std::size_t i = 0; i < steps.size(); ++i) {
    print_step(i + 1, steps[i]);
  }
  print_summary(pass, steps, *before, limit_after, cut_short);
  if (const std::optional<SystemCommit> after = system_commit()) {
    print_commit("after giving it back", *after);
  }
  std::fflush(stdout);

  bool right = true;
  if (!released) {
    std::fprintf(stderr, "test_commit_past_limit_windows.cpp: check failed: a block could not be given back\n");
    right = false;
  }
  if (own_after > own_before + kStep) {
    std::fprintf(stderr,
                 "test_commit_past_limit_windows.cpp: check failed: the test holds %.0f MiB after giving its blocks "
                 "back, %.0f MiB before them\n",
                 mib(own_after), mib(own_before));
    right = false;
  }
  return right;
}

int skip(const char* why) {
  std::printf("finding: not measured, the test skipped itself: %s\n", why);
  return kSkipped;
}

} // namespace

MITCAD_BUNDLED_TEST(commit_past_limit_windows) {
  const std::optional<SystemCommit> first = system_commit();
  const mitcad::bridge::MemoryUse use = mitcad::bridge::memory_use();
  if (!first || use.commit_limit == 0) {
    return skip("the system's commit limit cannot be read");
  }
  print_commit("at the start", *first);
  if (use.commit_limit_most == 0) {
    return skip("how far the page files can grow cannot be read");
  }
  const std::uint64_t growth =
      use.commit_limit_most > use.commit_limit ? use.commit_limit_most - use.commit_limit : 0;
  std::printf("  finding: at the start %.2f GiB of a limit of %.2f GiB were committed (memory %.2f GiB); the page "
              "files can grow by %.2f GiB, to a limit of %.2f GiB\n",
              gib(first->total), gib(first->limit), gib(first->physical), gib(growth), gib(use.commit_limit_most));
  if (growth == 0) {
    return skip("no page file can grow: there is none, each is at its maximum size, or its disk is full");
  }
  if (growth < kNeededGrowth) {
    return skip("the page files can grow by less than the 8 GiB this test wants to be safe: their maximum size is "
                "near, or their disk has too little room");
  }
  if (static_cast<double>(first->total) > kBusyShare * static_cast<double>(first->limit)) {
    return skip("more than 85 % of the limit is in use by other programs");
  }
  if (use.commit_left + 256 * kMiB < first->limit - first->total) {
    return skip("the process may commit less than the system has left (a job's memory limit)");
  }

  bool right = true;
  // Just below MEMORY_FAST first, which the guard leaves to Windows, then
  // without a pause; the slower ones say where the limit is when that fails.
  // (In this order, as kMostPast can end the test before its last pass.)
  for (const std::uint64_t rate : {7 * kGiB / 2, std::uint64_t{0}, 2 * kGiB, kGiB}) {
    right = run_pass(rate, first->limit) && right;
    // Windows ends the growth it began before the next pass reads the limit.
    Sleep(1000);
  }
  if (const std::optional<SystemCommit> last = system_commit()) {
    print_commit("at the end", *last);
  }
  return right ? 0 : 1;
}
