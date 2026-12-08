// SPDX-License-Identifier: MIT
// The macOS update's filesystem transaction. Both directories already
// exist on one volume: RENAME_SWAP exchanges their names atomically.
#include "MacUpdateProcess.hpp"

#include <cerrno>
#include <charconv>
#include <cstdio>
#include <cstring>
#include <string>
#include <string_view>
#include <sys/stdio.h>
#include <vector>

namespace {

constexpr int bundleInUse = 3;

// Inspect executable paths, including worker processes and applications that
// predate the startup check. A neighbouring bundle with the same name is fine.
int bundleIdle(const std::string& bundle) {
  const int count = proc_listallpids(nullptr, 0);
  if (count <= 0) {
    return 1;
  }
  std::vector<pid_t> pids(static_cast<std::size_t>(count) + 32);
  const int found = proc_listallpids(
      pids.data(), static_cast<int>(pids.size() * sizeof(pid_t)));
  if (found <= 0 || static_cast<std::size_t>(found) >= pids.size()) {
    return 1;
  }
  const std::string prefix = bundle + '/';
  for (int index = 0; index < found; ++index) {
    char path[PROC_PIDPATHINFO_MAXSIZE]{};
    if (proc_pidpath(pids[static_cast<std::size_t>(index)], path,
                     sizeof(path)) > 0 &&
        std::string_view(path).substr(0, prefix.size()) == prefix) {
      return bundleInUse;
    }
  }
  return 0;
}

} // namespace

int main(int argc, char* argv[]) {
  if (argc == 3 && std::strcmp(argv[1], "--process-start") == 0) {
    const std::string_view text(argv[2]);
    const char* end = text.data() + text.size();
    pid_t pid = 0;
    const auto parsed = std::from_chars(text.data(), end, pid);
    if (parsed.ec != std::errc{} || parsed.ptr != end) {
      return 2;
    }
    const auto started = mitcad::macProcessStart(pid);
    if (!started) {
      return 1;
    }
    std::printf("%llu\n", static_cast<unsigned long long>(started));
    return 0;
  }
  if (argc == 3 && std::strcmp(argv[1], "--bundle-idle") == 0) {
    return bundleIdle(argv[2]);
  }
  if (argc != 4 || std::strcmp(argv[1], "--swap") != 0) {
    std::fputs(
        "usage: mitcad-updater --swap <installed bundle> <staged bundle>\n",
        stderr);
    return 2;
  }
  const int stagedIdle = bundleIdle(argv[3]);
  if (stagedIdle != 0) {
    return stagedIdle;
  }
  const int idle = bundleIdle(argv[2]);
  if (idle != 0) {
    return idle;
  }
  if (renamex_np(argv[2], argv[3], RENAME_SWAP) != 0) {
    std::fprintf(stderr, "Update: exchange error: %s\n", std::strerror(errno));
    return 1;
  }
  return 0;
}
