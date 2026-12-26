// SPDX-License-Identifier: MIT
// The macOS update's filesystem transaction. Both directories already
// exist on one volume: RENAME_SWAP exchanges their names atomically.
#include "MacUpdateProcess.hpp"

#include <cerrno>
#include <charconv>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <notify.h>
#include <string>
#include <string_view>
#include <sys/stat.h>
#include <sys/stdio.h>
#include <vector>

namespace {

constexpr int bundleInUse = 3;
constexpr std::string_view bridgeExecutable = "Contents/MacOS/mitcad-cli";
constexpr std::string_view thumbnailExecutable =
    "Contents/PlugIns/MitCadThumbnails.appex/Contents/MacOS/MitCadThumbnails";
constexpr std::string_view bridgeLabel = "MCP bridges of AI assistant sessions";

std::string processPath(pid_t pid) {
  char path[PROC_PIDPATHINFO_MAXSIZE]{};
  return proc_pidpath(pid, path, sizeof(path)) > 0 ? path : "";
}

bool askBridgeToQuit(pid_t pid, std::uint64_t started, bool ask) {
  if (!started) {
    return false;
  }
  const std::string name = mitcad::macBridgeQuitName(pid, started);
  int token = -1;
  if (notify_register_check(name.c_str(), &token) != NOTIFY_STATUS_OK) {
    return false;
  }
  std::uint64_t state = 0;
  const bool bridge = notify_get_state(token, &state) == NOTIFY_STATUS_OK && state == mitcad::macBridgeQuitReady;
  if (bridge && ask) {
    notify_post(name.c_str());
  }
  notify_cancel(token);
  return bridge;
}

std::string describeProcess(pid_t pid, const std::string& path, std::string_view relative, bool ask) {
  if (relative == bridgeExecutable || relative == thumbnailExecutable) {
    uid_t uid = 0;
    const auto started = mitcad::macProcessStart(pid, &uid);
    if (started && uid == geteuid() && processPath(pid) == path &&
        mitcad::macProcessStart(pid, &uid) == started && uid == geteuid()) {
      if (relative == bridgeExecutable && askBridgeToQuit(pid, started, ask)) {
        return std::string(bridgeLabel);
      }
      if (relative == thumbnailExecutable && ask) {
        // Quick Look starts its extension again on demand. Check its
        // executable and lifetime before asking the current one to quit.
        kill(pid, SIGTERM);
      }
    }
    if (relative == thumbnailExecutable) {
      return "Quick Look thumbnail extension (MitCadThumbnails)";
    }
  }
  if (relative == "Contents/MacOS/mitcad") {
    return "MitCad";
  }
  if (relative == "Contents/MacOS/mitcad-render") {
    return "Render worker (mitcad-render)";
  }
  std::string name(relative.substr(relative.find_last_of('/') + 1));
  for (char& byte : name) {
    // Keep an unexpected executable name on one line in the update log.
    const unsigned char value = static_cast<unsigned char>(byte);
    if (value < 32 || value == 127) {
      byte = '?';
    }
  }
  return name;
}

// Inspect executable paths, including worker processes and applications that
// predate the startup check. A neighbouring bundle with the same name is fine.
int bundleStatus(const std::string& bundle, bool ask = false, std::string* description = nullptr) {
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
  char resolved[PROC_PIDPATHINFO_MAXSIZE]{};
  const std::string prefix = (realpath(bundle.c_str(), resolved) ? std::string(resolved) : bundle) + '/';
  std::map<std::string, int> programs;
  for (int index = 0; index < found; ++index) {
    const pid_t pid = pids[static_cast<std::size_t>(index)];
    const std::string path = processPath(pid);
    if (path.compare(0, prefix.size(), prefix) != 0) {
      continue;
    }
    if (!description) {
      return bundleInUse;
    }
    ++programs[describeProcess(pid, path, std::string_view(path).substr(prefix.size()), ask)];
  }
  if (programs.empty()) {
    return 0;
  }
  for (const auto& [label, processes] : programs) {
    if (!description->empty()) {
      *description += ", ";
    }
    if (label == bridgeLabel) {
      *description += processes == 1 ? "MCP bridge of an AI assistant session (mitcad-cli)"
                                     : label + " (mitcad-cli, " + std::to_string(processes) + " processes)";
    } else {
      *description += label;
      if (processes > 1) {
        *description += " (" + std::to_string(processes) + " processes)";
      }
    }
  }
  return bundleInUse;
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
    return bundleStatus(argv[2]);
  }
  const bool installing = argc == 4 && std::strcmp(argv[1], "--install-swap") == 0;
  if (argc != 4 || (!installing && std::strcmp(argv[1], "--swap") != 0)) {
    std::fputs(
        "usage: mitcad-updater --swap|--install-swap <installed bundle> <staged bundle>\n",
        stderr);
    return 2;
  }
  if (installing) {
    struct stat target{};
    struct stat staged{};
    if (lstat(argv[2], &target) != 0 || !S_ISDIR(target.st_mode) ||
        lstat(argv[3], &staged) != 0 || !S_ISDIR(staged.st_mode)) {
      return 1;
    }
  }
  std::string description;
  auto* details = installing ? &description : nullptr;
  const int stagedIdle = bundleStatus(argv[3], false, details);
  if (stagedIdle != 0) {
    if (stagedIdle == bundleInUse && installing) {
      std::printf("staged bundle: %s\n", description.c_str());
    }
    return stagedIdle;
  }
  const int idle = bundleStatus(argv[2], installing, details);
  if (idle != 0) {
    if (idle == bundleInUse && installing) {
      std::puts(description.c_str());
    }
    return idle;
  }
  if (renamex_np(argv[2], argv[3], RENAME_SWAP) != 0) {
    std::fprintf(stderr, "Update: exchange error: %s\n", std::strerror(errno));
    return 1;
  }
  return 0;
}
