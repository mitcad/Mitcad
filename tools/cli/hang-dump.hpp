// SPDX-License-Identifier: MIT
#pragma once

// The hidden command `mitcad-cli write-hang-dump <process id>` (Windows,
// mitcad#6553): the minidump of a MitCad that does not answer, written from
// outside it. MitCad starts it (app/framework/HangDumpHelper.hpp, which
// says how the two talk); it is no command for people, so the help does not
// list it.

#include <string>
#include <vector>

namespace mitcad::cli {

// Reads the dump's path from the standard input and writes the dump: 0, or
// 1 with the reason on the standard output, 2 for wrong arguments.
int write_hang_dump(const std::vector<std::string>& args);

} // namespace mitcad::cli
