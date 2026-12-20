// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli's check right before it replaces a design file (mitcad#5703):
// a design open in a running MitCad has an owner file beside it
// (app/files/DesignOwner.hpp, mitcad#5170). The program passes this guard
// to the model at start (guard_design_writes, bridge/design_write_guard.hpp)
// and every design writer of the process asks it: run --save, convert,
// version show --save, version restore, the imports' --save, a script's
// save_as_single_body and the headless MCP server's document_save. A
// design in a project is checked against its edit lock by the model's side
// (core/ffi/src/write_guard.rs).
//
// The answer, as the owner file says it:
// - no owner file, or one whose MitCad is gone (a stale one): written; the
//   file is left as it is (the next MitCad that opens the design takes it);
// - one whose MitCad still runs, or one of another computer: refused,
//   unless --force (then written with a warning; the owner file stays,
//   and that MitCad asks before it saves over the change);
// - one that cannot be read, or is no plain file: refused, --force or not.
// A link to a design (a symbolic link, a Windows shortcut, a macOS alias)
// is checked for the file it leads to too. A refusal is the write's error;
// the program's exit status is then 6 (design_write_refused).

#include <memory>

#include <QString>

#include "bridge/design_write_guard.hpp"

namespace mitcad::cli {

// The guard mitcad-cli passes to guard_design_writes.
std::unique_ptr<mitcad::DesignWriteGuard> makeDesignWriteGuard();

// The command offers --force (the commands that write a design: run,
// convert, version, the imports), and whether it was given.
void offerForcedDesignWrites(bool force);

// Whether a design write of this run was refused (the exit status 6).
bool designWriteRefused();

// Why `design` must not be replaced now, or empty (`force`: a running
// owner is written over; `forceOffered`: the message names --force).
QString designWriteRefusal(const QString& design, bool force, bool forceOffered);

} // namespace mitcad::cli
