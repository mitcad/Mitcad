// SPDX-License-Identifier: MIT
#pragma once

#include <cstdint>
#include <libproc.h>
#include <sys/proc_info.h>

namespace mitcad {

// A PID alone can refer to a different process after the updater exits.
inline std::uint64_t macProcessStart(pid_t pid) {
  proc_bsdinfo info{};
  if (pid <= 0 || proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, sizeof(info)) !=
                      sizeof(info)) {
    return 0;
  }
  return info.pbi_start_tvsec * 1000000ULL + info.pbi_start_tvusec;
}

} // namespace mitcad
