// SPDX-License-Identifier: MIT
#pragma once

#include <cstdint>
#include <libproc.h>
#include <string>
#include <sys/proc_info.h>
#include <unistd.h>

namespace mitcad {

// A PID alone can refer to a different process after the updater exits.
inline std::uint64_t macProcessStart(pid_t pid, uid_t* uid = nullptr) {
  proc_bsdinfo info{};
  if (pid <= 0 || proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, sizeof(info)) !=
                      sizeof(info)) {
    return 0;
  }
  if (uid) {
    *uid = info.pbi_uid;
  }
  return info.pbi_start_tvsec * 1000000ULL + info.pbi_start_tvusec;
}

// Darwin notify protects the user.uid namespace by effective UID. Including
// the start time prevents an update request from reaching a reused PID.
inline std::string macBridgeQuitName(pid_t pid, std::uint64_t started) {
  return "user.uid." + std::to_string(geteuid()) + ".org.mitcad.bridge-quit." +
         std::to_string(pid) + '.' + std::to_string(started);
}

// Only the desktop MCP bridge publishes this state after it has subscribed.
inline constexpr std::uint64_t macBridgeQuitReady = 1;

} // namespace mitcad
