// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli ai-content (ai-content.cpp; mitcad#6100): what AI assistants
// may read of a design, listed, shown, approved and revoked at a terminal,
// for a computer without the application's window.

#include <string>
#include <vector>

namespace mitcad::cli {

// The lines of mitcad-cli's usage for it.
std::string aiContentUsage();

// `mitcad-cli ai-content <file.mitcad> [show|approve|revoke ITEM]`
// (args[0] is "ai-content"); the exit status.
int aiContent(const std::vector<std::string>& args);

} // namespace mitcad::cli
