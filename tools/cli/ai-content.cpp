// SPDX-License-Identifier: MIT
// The command itself is Rust's (core/mcp/src/agent_content_cli.rs, the
// design read by core/ffi/src/agent_content.rs).
#include "ai-content.hpp"

#include <cstddef>
#include <iostream>
#include <utility>

#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace mitcad::cli {

std::string aiContentUsage() { return std::string(mitcad::agent_content_usage()); }

int aiContent(const std::vector<std::string>& args) {
  rust::Vec<rust::String> rest;
  for (std::size_t i = 1; i < args.size(); ++i) {
    rest.push_back(rust::String(args[i]));
  }
  std::cout.flush();
  return mitcad::agent_content_command(std::move(rest));
}

} // namespace mitcad::cli
