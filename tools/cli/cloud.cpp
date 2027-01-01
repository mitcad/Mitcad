// SPDX-License-Identifier: MIT
// mitcad-cli cloud (mitcad#1957): MitCad Cloud's JSON commands with the
// client the application uses (core/cloud, through the bridge), and the
// in-process stand-in for the service that the UI tests start.
#include "cloud.hpp"
#include "cloud-library-views.hpp"

#include <cstdint>
#include <iostream>
#include <string>

#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace mitcad::cli {

const char* const kCloudUsage = R"(  mitcad-cli cloud command <json>
      Runs a MitCad Cloud command (core/model-api/src/reference/documents.md, "MitCad
      Cloud") and prints its JSON answer; exit status 1 when the answer has
      an error. A sign-in lives as long as the process: use "resume" with a
      refresh token first, in the same JSON array of commands
      ([{"cmd": "resume", ...}, {"cmd": "browse", ...}] runs them in order).
      "library_submit" with "make_views": true makes the 3D views of the
      library's components here and sends them with it.
  mitcad-cli cloud test-server [--port N] [--address-file FILE] [--scenario journeys|troubles|feedback|community|groups|groups-pro|activity|links|instructions|sync]
      For tests only: serves a stand-in for the MitCad Cloud service on
      127.0.0.1 (two accounts, an organization with a project, a file shared
      alone), approving browser sign-ins at once; prints its address (and
      writes it to FILE) and serves until it is ended. /fake/... drives it
      (core/cloud/src/fake); --scenario journeys or troubles adds the other
      account's and the service's reactions of the shared UI scripts
      (tools/ui-scripts/cloud-mitcad*.mitcad-ui); --scenario feedback a known
      public issue and the team's reply to each new one; --scenario community
      a third account's five publications in the community's gallery
      (tools/ui-scripts/feedback-cloud.mitcad-ui); --scenario groups folders
      and projects in the first account's own space, on the free plan
      (tools/ui-scripts/start-groups.mitcad-ui), groups-pro the same on Pro
      with a private project; --scenario activity the first account's
      activity on its own things, three of six entries unread; --scenario
      links the community's with a second version of a design the first
      account edits and a tutorial course (tools/ui-scripts/cloud-links.mitcad-ui,
      cloud-tutorial-links.mitcad-ui); --scenario instructions projects with
      instructions for AI assistants (tools/ui-scripts/
      agent-content-cloud.mitcad-ui); --scenario sync the first account's
      settings profiles, one of its organization's with a locked setting
      (tools/ui-scripts/settings-sync.mitcad-ui), sync-second the same for a
      computer that takes one of them
      (tools/ui-scripts/settings-sync-second.mitcad-ui).
)";

namespace {

bool failed(const std::string& answer) { return answer.find("\"error\":null") == std::string::npos; }

// One command's answer; a library's 3D views made on the way when it asks
// for them (mitcad#8141).
std::string answer_of(const std::string& json, const mitcad::SyncControl& control) {
  if (makes_library_views(json)) {
    return submit_with_library_views(json, control);
  }
  return std::string(mitcad::cloud_command(json, control));
}

int run_commands(const std::string& json) {
  const rust::Box<mitcad::SyncControl> control = mitcad::new_sync_control();
  // An array runs its commands in order in this one process (a sign-in
  // resumed, then the commands that need it): split at the top level.
  std::size_t first = json.find_first_not_of(" \t\r\n");
  if (first == std::string::npos || json[first] != '[') {
    const std::string answer = answer_of(json, *control);
    std::cout << answer << "\n" << std::flush;
    return failed(answer) ? 1 : 0;
  }
  int status = 0;
  int depth = 0;
  bool in_string = false;
  bool escaped = false;
  std::size_t start = std::string::npos;
  for (std::size_t i = first + 1; i < json.size(); ++i) {
    const char c = json[i];
    if (in_string) {
      if (escaped) {
        escaped = false;
      } else if (c == '\\') {
        escaped = true;
      } else if (c == '"') {
        in_string = false;
      }
      continue;
    }
    if (c == '"') {
      in_string = true;
    } else if (c == '{') {
      if (depth == 0) {
        start = i;
      }
      ++depth;
    } else if (c == '}') {
      --depth;
      if (depth == 0 && start != std::string::npos) {
        const std::string answer = answer_of(json.substr(start, i - start + 1), *control);
        std::cout << answer << "\n" << std::flush;
        if (failed(answer)) {
          status = 1;
        }
        start = std::string::npos;
      }
    }
  }
  return status;
}

} // namespace

int cloud(const std::vector<std::string>& args) {
  if (args.size() == 3 && args[1] == "command") {
    return run_commands(args[2]);
  }
  if (args.size() >= 2 && args[1] == "test-server") {
    std::uint16_t port = 0;
    std::string address_file;
    std::string scenario;
    for (std::size_t i = 2; i < args.size(); ++i) {
      if (args[i] == "--port" && i + 1 < args.size()) {
        const unsigned long value = std::stoul(args[++i]);
        if (value > 65535) {
          std::cerr << "mitcad-cli: --port takes 0 to 65535\n";
          return 2;
        }
        port = static_cast<std::uint16_t>(value);
      } else if (args[i] == "--address-file" && i + 1 < args.size()) {
        address_file = args[++i];
      } else if (args[i] == "--scenario" && i + 1 < args.size()) {
        scenario = args[++i];
      } else {
        std::cerr << "mitcad-cli: unexpected argument '" << args[i] << "'\n" << kCloudUsage;
        return 2;
      }
    }
    std::cout.flush();
    mitcad::cloud_test_server(port, address_file, scenario);
    return 0;
  }
  std::cerr << "mitcad-cli: cloud needs 'command <json>' or 'test-server'\n" << kCloudUsage;
  return 2;
}

} // namespace mitcad::cli
