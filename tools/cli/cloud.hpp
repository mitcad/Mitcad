// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli cloud (cloud.cpp; mitcad#1957): MitCad Cloud's JSON commands,
// and the stand-in service the UI tests use.

#include <string>
#include <vector>

namespace mitcad::cli {

// The lines of mitcad-cli's usage for these commands.
extern const char* const kCloudUsage;

// `mitcad-cli cloud command <json>` and `mitcad-cli cloud test-server`
// (args[0] is "cloud"); the exit status.
int cloud(const std::vector<std::string>& args);

} // namespace mitcad::cli
