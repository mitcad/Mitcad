// SPDX-License-Identifier: MIT
#pragma once

// C++ half of core/ffi-kernel/src/memory.rs: the process's memory against the
// limits it runs under (mitcad#80).

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include "rust/cxx.h"

namespace mitcad::bridge {

// Shared with Rust; defined in the generated mitcad_bridge/memory.h.
struct MemoryUse;

// The process's memory measured against the tightest of its limits: an
// address-space or data limit (Linux), a job's memory limit or the commit
// the system can still give, its page files grown (Windows, commit_room),
// or the memory the system has left
// (Linux: available and free swap; macOS: the physical memory), or a
// cgroup v2 memory limit (Linux, as cgroup_memory counts it).
MemoryUse memory_use();

// How many allocations inside the geometry kernel have failed so far, also
// while a join of faces runs whose own may be taken out again
// (geometry::failed_allocations_so_far): for the log only.
std::uint64_t failed_allocations_so_far();

// Gives the memory the C library's allocator holds free back to the system
// (glibc: the free pages of every arena; elsewhere nothing), mitcad#885.
void release_free_memory();

// A cgroup's memory limit as the memory guard counts it (mitcad#885,
// mitcad#1339): `used` against `limit` in bytes (limit 0: none), and whose
// memory it is (`kind`, for the report).
struct CgroupMemory {
  std::uint64_t used = 0;
  std::uint64_t limit = 0;
  std::string kind;
};

// The decision for one cgroup with a limit (`limit`), what it uses less its
// page cache (`used`) and the process's resident memory (`resident`);
// `own_cgroup` when it is the process's own cgroup rather than one above it.
// While the process holds at least half of the usage, the usage counts
// against the limit (its own memory); otherwise others' memory counts only
// up to as much as the process's own: its resident memory against half the
// limit (mitcad#1339: a slice full of other jobs made imports give items
// up). Pure, on every platform.
CgroupMemory cgroup_pressure(std::uint64_t used, std::uint64_t limit, std::uint64_t resident, bool own_cgroup);

// The tightest cgroup limit (the largest share, cgroup_pressure) of the
// process's cgroup v2 and those above it: `proc_cgroup` is the text of
// /proc/self/cgroup (its `0::<path>` line), `root` where the hierarchy is
// mounted (/sys/fs/cgroup), each cgroup's memory.max, memory.current and
// memory.stat read under it. Reads only the files it names, so a test can
// give it a tree of its own on any platform; memory_use calls it on Linux.
CgroupMemory cgroup_memory(const std::string& root, const std::string& proc_cgroup, std::uint64_t resident);

// Windows' commit limit with its page files grown (mitcad#7468). The limit
// is the physical memory and the page files as large as they are now; while
// a page file can grow, Windows raises it, so what is left of it now is not
// what the process can still have (a small design's open was refused at
// 128.8 GB of 130.2 GB committed, with a page file that could grow by
// another 55 GB). Pure, on every platform, so that a test gives the figures.

// A page file as it is now: the letter of its volume (upper case), its
// size, and its volume's size and free space, in bytes.
struct PageFile {
  wchar_t volume = L'?';
  std::uint64_t size = 0;
  std::uint64_t volume_size = 0;
  std::uint64_t volume_free = 0;
};

// How many bytes `files` can still grow by together, from Windows' setting
// (`settings`: the lines of the registry's PagingFiles, "C:\pagefile.sys
// <initial MB> <maximum MB>"; 0 0 or no sizes: managed by the system; the
// volume "?": every volume without a line of its own) and the physical
// memory. A system-managed file grows up to three times the physical memory
// or 4 GB, whichever is larger, but no more than an eighth of its volume.
// No file grows into the last 1 GiB of its disk. A file the setting does
// not name grows by nothing. None when the setting cannot be read.
std::optional<std::uint64_t> page_file_growth(const std::optional<std::vector<std::wstring>>& settings,
                                              const std::vector<PageFile>& files, std::uint64_t physical);

// What the process can still commit (`left`, what the guard measures
// against), and the system's commit limit: as it is `now` (0: not known)
// and with the page files grown (`most`; 0 when that is not known).
struct CommitRoom {
  std::uint64_t left = 0;
  std::uint64_t now = 0;
  std::uint64_t most = 0;
};

// `available`: what the process can commit now; `total` of `limit` is
// committed in the whole system (limit 0: not known); `growth` as
// page_file_growth gives it. While something else keeps the process below
// what the system has left (a job's limit), a page file's growth gives it
// nothing, and `left` is `available`, as without a known growth.
CommitRoom commit_room(std::uint64_t available, std::uint64_t total, std::uint64_t limit,
                       std::optional<std::uint64_t> growth);

// Where the memory guard of model commands writes the figures of a refusal
// (mitcad#7468): the application gives its log; without one, stderr. Called
// on the thread that ran the command.
using MemoryRefusalLog = void (*)(const std::string& line);
void set_memory_refusal_log(MemoryRefusalLog log);
void log_memory_refusal(rust::Str line);

// While one lives, the commands this thread gives open a design: a refusal
// of the memory guard says so (GuardedWork::Open, mitcad#7468). Rust has
// its own over the same count (memory.rs).
void begin_opening_design();
void end_opening_design();
class OpeningDesign {
public:
  OpeningDesign() { begin_opening_design(); }
  ~OpeningDesign() { end_opening_design(); }
  OpeningDesign(const OpeningDesign&) = delete;
  OpeningDesign& operator=(const OpeningDesign&) = delete;
};
bool opening_design();

} // namespace mitcad::bridge
