// SPDX-License-Identifier: MIT
#include "bridge/memory.hpp"

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
// GetProcessMemoryInfo from kernel32 (K32GetProcessMemoryInfo), without
// linking psapi.
#ifndef PSAPI_VERSION
#define PSAPI_VERSION 2
#endif
#include <psapi.h>
#elif defined(__APPLE__)
#include <mach/mach.h>
#include <sys/sysctl.h>
#else
#include <sys/resource.h>
#include <unistd.h>

#if defined(__GLIBC__)
#include <malloc.h>
#endif
#endif

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

#include "mitcad/geometry/guard.hpp"
#include "mitcad_bridge/memory.h"

namespace mitcad::bridge {

namespace {

// The tightest limit so far: the one the process has used the largest
// share of.
struct Tightest {
  MemoryUse out{};

  void consider(std::uint64_t used, std::uint64_t limit, const std::string& kind) {
    if (limit == 0) {
      return;
    }
    const long double share = static_cast<long double>(used) / static_cast<long double>(limit);
    const long double best =
        out.limit == 0 ? -1.0L : static_cast<long double>(out.used) / static_cast<long double>(out.limit);
    if (share > best) {
      out.used = used;
      out.limit = limit;
      out.limit_kind = rust::String(kind);
    }
  }
};

// A size in MiB, or in GiB from 1 GiB on (as memory.rs's `size`).
std::string size_text(std::uint64_t bytes) {
  const double mib = static_cast<double>(bytes) / static_cast<double>(1u << 20);
  char text[32];
  if (mib < 1024.0) {
    std::snprintf(text, sizeof text, "%.0f MiB", mib);
  } else {
    std::snprintf(text, sizeof text, "%.1f GiB", mib / 1024.0);
  }
  return text;
}

// The page cache of a cgroup (memory.stat's active_file and inactive_file).
std::uint64_t cgroup_page_cache(const std::string& dir) {
  std::ifstream stat(dir + "/memory.stat");
  std::string key;
  std::uint64_t value = 0;
  std::uint64_t cache = 0;
  while (stat >> key >> value) {
    if (key == "active_file" || key == "inactive_file") {
      cache += value;
    }
  }
  return cache;
}

#if !defined(_WIN32) && !defined(__APPLE__)
// A field of /proc/self/status or /proc/meminfo in bytes ("VmData:",
// "MemAvailable:", given in kB); 0 when it is missing.
std::uint64_t proc_field(const char* file, const std::string& name) {
  std::ifstream in(file);
  std::string key;
  std::string rest;
  while (in >> key) {
    if (key == name) {
      std::uint64_t value = 0;
      std::string unit;
      in >> value >> unit;
      return unit == "kB" ? value * 1024 : value;
    }
    std::getline(in, rest);
  }
  return 0;
}

// The soft limit of a resource in bytes; 0 without one.
std::uint64_t soft_limit(int resource) {
  rlimit limit{};
  if (getrlimit(resource, &limit) != 0 || limit.rlim_cur == RLIM_INFINITY) {
    return 0;
  }
  return static_cast<std::uint64_t>(limit.rlim_cur);
}

// The memory the C library's allocator holds free for the process to use
// again: freed memory it has not returned to the system (after a large
// operation most of it), which counts as mapped and often as resident.
// Walking the allocator's arenas takes their locks, so it is asked only
// when the process is near a limit.
std::uint64_t allocator_free() {
#if defined(__GLIBC__) && (__GLIBC__ > 2 || (__GLIBC__ == 2 && __GLIBC_MINOR__ >= 33))
  return static_cast<std::uint64_t>(mallinfo2().fordblks);
#else
  return 0;
#endif
}

// The share of a limit beyond which allocator_free is asked.
constexpr double kNearLimit = 0.6;

// `used` less the allocator's free memory when that is near the limit.
std::uint64_t in_use(std::uint64_t used, std::uint64_t limit, std::uint64_t& spare) {
  if (limit == 0 || static_cast<double>(used) < kNearLimit * static_cast<double>(limit)) {
    return used;
  }
  if (spare == UINT64_MAX) {
    spare = allocator_free();
  }
  return used > spare ? used - spare : 0;
}
#endif

constexpr std::uint64_t kMiB = std::uint64_t{1} << 20;
constexpr std::uint64_t kGiB = std::uint64_t{1} << 30;

// A line of the registry's PagingFiles: the volume's letter (or '?', every
// volume) and the maximum in bytes, 0 when the system manages the size.
struct PageFileSetting {
  wchar_t volume = L'?';
  std::uint64_t maximum = 0;
};

wchar_t upper_letter(wchar_t letter) {
  return letter >= L'a' && letter <= L'z' ? static_cast<wchar_t>(letter - L'a' + L'A') : letter;
}

std::optional<PageFileSetting> page_file_setting(std::wstring line) {
  // The sizes stand last; a path can have spaces of its own.
  std::vector<std::uint64_t> sizes; // the last one first
  while (sizes.size() < 2) {
    const std::size_t space = line.find_last_of(L' ');
    if (space == std::wstring::npos) {
      break;
    }
    const std::wstring word = line.substr(space + 1);
    // (At most 12 digits: more MB than any disk has, and no overflow.)
    if (word.empty() || word.size() > 12 || word.find_first_not_of(L"0123456789") != std::wstring::npos) {
      break;
    }
    std::uint64_t megabytes = 0;
    for (const wchar_t digit : word) {
      megabytes = megabytes * 10 + static_cast<std::uint64_t>(digit - L'0');
    }
    sizes.push_back(megabytes);
    line.resize(space);
  }
  const std::size_t colon = line.find(L':');
  if (colon == std::wstring::npos || colon == 0) {
    return std::nullopt;
  }
  PageFileSetting setting;
  setting.volume = upper_letter(line[colon - 1]);
  setting.maximum = sizes.empty() ? 0 : sizes.front() * kMiB;
  return setting;
}

std::atomic<MemoryRefusalLog> refusal_log{nullptr};

// How many opens of a design run on this thread, one inside another.
int& opening_designs() {
  thread_local int count = 0;
  return count;
}

#if defined(_WIN32)
// The lines of the registry's PagingFiles; none when it cannot be read.
std::optional<std::vector<std::wstring>> page_file_settings() {
  const wchar_t* const key = L"SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management";
  DWORD bytes = 0;
  if (RegGetValueW(HKEY_LOCAL_MACHINE, key, L"PagingFiles", RRF_RT_REG_MULTI_SZ, nullptr, nullptr, &bytes) !=
      ERROR_SUCCESS) {
    return std::nullopt;
  }
  std::vector<wchar_t> text(bytes / sizeof(wchar_t) + 2, L'\0');
  bytes = static_cast<DWORD>(text.size() * sizeof(wchar_t));
  if (RegGetValueW(HKEY_LOCAL_MACHINE, key, L"PagingFiles", RRF_RT_REG_MULTI_SZ, nullptr, text.data(), &bytes) !=
      ERROR_SUCCESS) {
    return std::nullopt;
  }
  std::vector<std::wstring> lines;
  std::wstring line;
  for (const wchar_t letter : text) {
    if (letter != L'\0') {
      line.push_back(letter);
    } else if (!line.empty()) {
      lines.push_back(line);
      line.clear();
    }
  }
  return lines;
}

// The page files in use, as EnumPageFilesW names them; `known` turns false
// at one whose volume cannot be read.
struct PageFiles {
  std::uint64_t page = 0; // the size of a page
  bool known = true;
  std::vector<PageFile> files;
};

BOOL CALLBACK add_page_file(LPVOID context, PENUM_PAGE_FILE_INFORMATION info, LPCWSTR name) {
  PageFiles& found = *static_cast<PageFiles*>(context);
  const std::wstring path = name != nullptr ? name : L"";
  const std::size_t colon = path.find(L":\\");
  if (info == nullptr || colon == std::wstring::npos || colon == 0) {
    found.known = false;
    return FALSE;
  }
  PageFile file;
  file.volume = upper_letter(path[colon - 1]);
  file.size = static_cast<std::uint64_t>(info->TotalSize) * found.page;
  const std::wstring root = std::wstring(1, file.volume) + L":\\";
  ULARGE_INTEGER total{};
  ULARGE_INTEGER unused{};
  if (GetDiskFreeSpaceExW(root.c_str(), nullptr, &total, &unused) == 0) {
    found.known = false;
    return FALSE;
  }
  file.volume_size = static_cast<std::uint64_t>(total.QuadPart);
  file.volume_free = static_cast<std::uint64_t>(unused.QuadPart);
  found.files.push_back(file);
  return TRUE;
}

// What the process can still commit, of which `available` now.
CommitRoom system_commit_room(std::uint64_t available) {
  PERFORMANCE_INFORMATION system{};
  system.cb = static_cast<DWORD>(sizeof system);
  if (GetPerformanceInfo(&system, static_cast<DWORD>(sizeof system)) == 0) {
    return commit_room(available, 0, 0, std::nullopt);
  }
  PageFiles found;
  found.page = static_cast<std::uint64_t>(system.PageSize);
  std::optional<std::uint64_t> growth;
  if (EnumPageFilesW(add_page_file, &found) != 0 && found.known) {
    growth = page_file_growth(page_file_settings(), found.files,
                              static_cast<std::uint64_t>(system.PhysicalTotal) * found.page);
  }
  return commit_room(available, static_cast<std::uint64_t>(system.CommitTotal) * found.page,
                     static_cast<std::uint64_t>(system.CommitLimit) * found.page, growth);
}
#endif

} // namespace

std::optional<std::uint64_t> page_file_growth(const std::optional<std::vector<std::wstring>>& settings,
                                              const std::vector<PageFile>& files, std::uint64_t physical) {
  if (!settings) {
    return std::nullopt;
  }
  std::uint64_t growth = 0;
  for (const PageFile& file : files) {
    std::optional<PageFileSetting> its;
    for (const std::wstring& line : *settings) {
      const std::optional<PageFileSetting> setting = page_file_setting(line);
      if (setting && setting->volume == upper_letter(file.volume)) {
        its = setting;
        break;
      }
      if (setting && setting->volume == L'?' && !its) {
        its = setting;
      }
    }
    if (!its) {
      continue;
    }
    // Microsoft's "How to determine the appropriate page file size for
    // 64-bit versions of Windows": a system-managed page file's maximum.
    const std::uint64_t maximum =
        its->maximum != 0 ? its->maximum : std::min(std::max(3 * physical, 4 * kGiB), file.volume_size / 8);
    const std::uint64_t disk = file.volume_free > kGiB ? file.volume_free - kGiB : 0;
    growth += std::min(maximum > file.size ? maximum - file.size : 0, disk);
  }
  return growth;
}

// How a commit beyond the current limit behaves (mitcad#7468). Microsoft
// gives no promise that it succeeds: Windows raises a page file once more
// than 90 % of the limit is committed ("Introduction to page files"), an
// allocation that meets the limit makes it try to grow the page file, and
// "if expansion of the page file or the attempt to free memory do not allow
// the allocation to complete, the allocation fails" (the ntdebugging blog's
// "Commitment Failures, Not Just a Failed Love Story"). So the allocation
// mostly waits for the growth, but it can fail while the page file could
// still grow; Mozilla saw that in Firefox ("Improving Firefox stability
// with this one weird trick", 2022), where the same allocation tried again
// a moment later succeeded. A failed allocation in Rust ends the process,
// so the guard keeps room for what a command takes meanwhile: one that
// grows by 4 GiB a second or more is stopped when the next 0.1 s of it
// (0.4 GiB and up) would not fit in what is left of the *current* limit
// (memory_guard.rs's MEMORY_FAST); slower growth is left to Windows, which
// has begun to extend the file at 90 %. All this is from the published
// texts, not measured: the Windows ctest core.commit_past_limit_windows
// (mitcad#7536) commits past the limit at several rates, below MEMORY_FAST
// and without a pause, and the `finding: ` lines it leaves in the run's
// output say what waited, what failed and what came when tried again.
CommitRoom commit_room(std::uint64_t available, std::uint64_t total, std::uint64_t limit,
                       std::optional<std::uint64_t> growth) {
  // The two readings are a moment apart: a process that can have nearly all
  // the system has left is held by nothing else.
  constexpr std::uint64_t kApart = 256 * kMiB;
  CommitRoom room;
  room.left = available;
  room.now = limit;
  if (limit == 0 || !growth) {
    return room;
  }
  room.most = limit + *growth;
  const std::uint64_t system_left = limit > total ? limit - total : 0;
  if (available + kApart >= system_left) {
    room.left = available + *growth;
  }
  return room;
}

void set_memory_refusal_log(MemoryRefusalLog log) { refusal_log.store(log); }

void log_memory_refusal(rust::Str line) {
  const std::string text(line);
  if (const MemoryRefusalLog log = refusal_log.load(); log != nullptr) {
    log(text);
  } else {
    std::fprintf(stderr, "%s\n", text.c_str());
  }
}

void begin_opening_design() { ++opening_designs(); }
void end_opening_design() { --opening_designs(); }
bool opening_design() { return opening_designs() > 0; }

// A cgroup v2 memory limit the process runs under (mitcad#885): beyond it
// the kernel kills a process of the cgroup rather than refuse memory (a
// job's or a service's scope, systemd's MemoryMax, a container's memory
// limit, did so to an import that measured only the memory the system had
// left). A limit above the process's own cgroup is shared with every
// process under it (mitcad#1339): in a slice of 36 GiB that other jobs
// filled, imports of a few GiB each gave items up at "33.5 GiB of 36.0 GiB"
// although they were not the ones growing. At the limit the kernel takes
// back page cache and then kills the process with the most memory, so the
// usage counts as the process's own only while it holds at least half of
// it; below that others' memory counts only up to as much as its own (its
// resident memory against half the limit), and an import that does grow
// past that share still gives items up.
CgroupMemory cgroup_pressure(std::uint64_t used, std::uint64_t limit, std::uint64_t resident, bool own_cgroup) {
  CgroupMemory out;
  if (limit == 0) {
    return out;
  }
  const std::string which = own_cgroup ? "its own cgroup's" : "a parent cgroup's";
  // (At least half: twice the resident memory is the usage or more.)
  if (resident >= used - used / 2) {
    out.used = used;
    out.limit = limit;
    out.kind = which + " memory limit, mostly the process's own memory";
    return out;
  }
  out.used = resident;
  out.limit = limit / 2;
  out.kind = "half of " + which + " memory limit of " + size_text(limit) + ", shared with other processes using " +
             size_text(used - resident);
  return out;
}

CgroupMemory cgroup_memory(const std::string& root, const std::string& proc_cgroup, std::uint64_t resident) {
  CgroupMemory out;
  std::istringstream groups(proc_cgroup);
  std::string line;
  while (std::getline(groups, line)) {
    if (line.rfind("0::", 0) != 0) {
      continue;
    }
    std::string group = line.substr(3);
    bool own = true;
    for (;;) {
      const std::string dir = root + group;
      std::string max;
      std::ifstream(dir + "/memory.max") >> max;
      if (!max.empty() && max != "max") {
        std::uint64_t current = 0;
        std::ifstream(dir + "/memory.current") >> current;
        const std::uint64_t limit = std::strtoull(max.c_str(), nullptr, 10);
        // What the cgroup uses less the page cache, which the kernel
        // reclaims under the limit (as the test runner counts it,
        // mitcad#872).
        const std::uint64_t cache = cgroup_page_cache(dir);
        const std::uint64_t used = current > cache ? current - cache : 0;
        const CgroupMemory here = cgroup_pressure(used, limit, resident, own);
        // The one with the largest share.
        const auto share = [](const CgroupMemory& m) {
          return m.limit == 0 ? -1.0L : static_cast<long double>(m.used) / static_cast<long double>(m.limit);
        };
        if (share(here) > share(out)) {
          out = here;
        }
      }
      own = false;
      const std::size_t slash = group.find_last_of('/');
      if (slash == std::string::npos || group.size() <= 1) {
        break;
      }
      group.resize(slash == 0 ? 1 : slash);
      if (group == "/") {
        break;
      }
    }
  }
  return out;
}

void release_free_memory() {
#if defined(__GLIBC__)
  // Returns the free pages of every arena, not only the top of the main
  // one as free() does by itself.
  malloc_trim(0);
#endif
}

std::uint64_t failed_allocations_so_far() {
  return static_cast<std::uint64_t>(geometry::failed_allocations_so_far());
}

MemoryUse memory_use() {
  Tightest tightest;
#if defined(_WIN32)
  PROCESS_MEMORY_COUNTERS_EX counters{};
  counters.cb = static_cast<DWORD>(sizeof counters);
  std::uint64_t committed = 0;
  if (GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&counters),
                           static_cast<DWORD>(sizeof counters)) != 0) {
    tightest.out.resident = static_cast<std::uint64_t>(counters.WorkingSetSize);
    committed = static_cast<std::uint64_t>(counters.PrivateUsage);
  }
  // A job's limit of the process's committed memory.
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION job{};
  if (QueryInformationJobObject(nullptr, JobObjectExtendedLimitInformation, &job, static_cast<DWORD>(sizeof job),
                                nullptr) != 0 &&
      (job.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_PROCESS_MEMORY) != 0) {
    tightest.consider(committed, static_cast<std::uint64_t>(job.ProcessMemoryLimit), "job memory limit");
  }
  // The commit the system can still give, its page files grown
  // (commit_room): allocations fail beyond it.
  MEMORYSTATUSEX status{};
  status.dwLength = static_cast<DWORD>(sizeof status);
  if (GlobalMemoryStatusEx(&status) != 0) {
    const auto available = static_cast<std::uint64_t>(status.ullAvailPageFile);
    const CommitRoom room = system_commit_room(available);
    tightest.consider(committed, committed + room.left, "memory the system can commit");
    tightest.out.committed = committed;
    tightest.out.commit_left = available;
    tightest.out.commit_limit = room.now;
    tightest.out.commit_limit_most = room.most;
  }
#elif defined(__APPLE__)
  task_vm_info_data_t info{};
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  std::uint64_t footprint = 0;
  if (task_info(mach_task_self(), TASK_VM_INFO, reinterpret_cast<task_info_t>(&info), &count) == KERN_SUCCESS) {
    tightest.out.resident = static_cast<std::uint64_t>(info.resident_size);
    footprint = static_cast<std::uint64_t>(info.phys_footprint);
  }
  std::uint64_t physical = 0;
  std::size_t size = sizeof physical;
  if (sysctlbyname("hw.memsize", &physical, &size, nullptr, 0) == 0) {
    tightest.consider(footprint, physical, "physical memory");
  }
#else
  const std::uint64_t page = static_cast<std::uint64_t>(sysconf(_SC_PAGESIZE));
  std::uint64_t pages = 0;
  std::uint64_t resident_pages = 0;
  std::ifstream("/proc/self/statm") >> pages >> resident_pages;
  const std::uint64_t resident = resident_pages * page;
  tightest.out.resident = resident;
  // Memory the allocator holds free is used again before any more is
  // mapped (asked for once, near a limit).
  std::uint64_t spare = UINT64_MAX;
  // ulimit -v: every mapping counts, reserved address space too (thread
  // stacks, the allocator's arenas).
  const std::uint64_t address_limit = soft_limit(RLIMIT_AS);
  tightest.consider(in_use(pages * page, address_limit, spare), address_limit, "address-space limit");
  const std::uint64_t data_limit = soft_limit(RLIMIT_DATA);
  tightest.consider(in_use(proc_field("/proc/self/status", "VmData:"), data_limit, spare), data_limit,
                    "data limit");
  // The memory the system has left: Linux overcommits, so beyond it a
  // process is killed rather than refused memory. Against it and a cgroup's
  // limit the resident memory counts as it is: the allocator's free memory
  // that is resident counts too (a thread's arena does not lend it to the
  // others, so the process grew past it, mitcad#885), and the memory guard
  // gives it back to the system (release_free_memory).
  const std::uint64_t left = proc_field("/proc/meminfo", "MemAvailable:") + proc_field("/proc/meminfo", "SwapFree:");
  if (left > 0) {
    tightest.consider(resident, resident + left, "memory the system has left");
  }
  std::ostringstream proc_cgroup;
  std::ifstream self_cgroup("/proc/self/cgroup");
  if (self_cgroup) {
    proc_cgroup << self_cgroup.rdbuf();
  }
  const CgroupMemory group = cgroup_memory("/sys/fs/cgroup", proc_cgroup.str(), resident);
  tightest.consider(group.used, group.limit, group.kind);
#endif
  tightest.out.failed_allocations = static_cast<std::uint64_t>(geometry::failed_allocations());
  return tightest.out;
}

} // namespace mitcad::bridge
