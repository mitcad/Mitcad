// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli pack (mitcad#3493, pack.cpp): Export Drawing Pack without a
// window. A plan (JSON) names the project, the folder, the prefix and the
// stamp, and per design the rows and kinds to export; the designs are read
// as File › Project › Export Drawing Pack… reads them (app/files/
// DrawingPack.hpp) and their files written by the same commands.

#include <string>
#include <vector>

namespace mitcad::cli {

extern const char* const kPackUsage;

// `mitcad-cli pack <plan.json> [--json]`; the exit status.
int pack(const std::vector<std::string>& args);

} // namespace mitcad::cli
