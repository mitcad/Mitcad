// SPDX-License-Identifier: MIT
#pragma once

// The check right before a design file is replaced (mitcad#5703,
// core/model/src/file/write_guard.rs): mitcad-cli passes one to
// guard_design_writes at start, and every design writer of the process
// asks it then (the saves, save_as_single_body, version restore, the
// headless MCP server's document_save). The application passes none: its
// windows hold the owner file themselves (app/files/DesignOwner.hpp).

#include "rust/cxx.h"

namespace mitcad {

class DesignWriteGuard {
public:
  DesignWriteGuard() = default;
  DesignWriteGuard(const DesignWriteGuard&) = delete;
  DesignWriteGuard& operator=(const DesignWriteGuard&) = delete;
  virtual ~DesignWriteGuard() = default;

  // Empty when the design file at `path` (UTF-8, as given) may be
  // replaced; else why not, for people: the destination and what to do.
  // `projectRefusal`: why the design's edit lock in its project refuses
  // the write (core/vcs, ProjectRepo::edit_lock_refusal), empty when it
  // does not; a guard returns it as its own answer. Any thread; never
  // throws.
  virtual rust::String check(rust::Str path, rust::Str projectRefusal) const = 0;
};

} // namespace mitcad
