// SPDX-License-Identifier: MIT
// File › Project (mitcad#2628): Sync's choice per kind: a Git project's sync,
// a MitCad Cloud project's newer versions and uploads while MitCad Cloud is
// on, nothing (with a reason in words) for a Local project, a folder without
// versions or no project; Open in Browser's page.
#include "UnitTests.hpp"
#include "files/ProjectMenu.hpp"
#include "files/ProjectStorage.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_menu.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ProjectState;
namespace projectmenu = mitcad::projectmenu;
using Kind = ProjectState::Kind;
using Way = projectmenu::SyncWay;

void syncTests() {
  for (const bool on : {false, true}) {
    CHECK(projectmenu::syncWay(Kind::Cloud, on) == Way::Git);
    CHECK(projectmenu::syncRefusal(Kind::Cloud, on).isEmpty());
    CHECK(projectmenu::syncWay(Kind::Local, on) == Way::None);
    CHECK(projectmenu::syncWay(Kind::NoHistory, on) == Way::None);
    CHECK(projectmenu::syncWay(Kind::None, on) == Way::None);
    CHECK(!projectmenu::syncRefusal(Kind::Local, on).isEmpty());
    CHECK(!projectmenu::syncRefusal(Kind::None, on).isEmpty());
    CHECK(projectmenu::hasWebPage(Kind::Cloud, on));
    CHECK(!projectmenu::hasWebPage(Kind::Local, on));
    CHECK(!projectmenu::hasWebPage(Kind::None, on));
  }
  // MitCad Cloud: only while it is on.
  CHECK(projectmenu::syncWay(Kind::MitCadCloud, true) == Way::MitCadCloud);
  CHECK(projectmenu::syncRefusal(Kind::MitCadCloud, true).isEmpty());
  CHECK(projectmenu::syncWay(Kind::MitCadCloud, false) == Way::None);
  CHECK(!projectmenu::syncRefusal(Kind::MitCadCloud, false).isEmpty());
  CHECK(projectmenu::hasWebPage(Kind::MitCadCloud, true));
  CHECK(!projectmenu::hasWebPage(Kind::MitCadCloud, false));
}

int projectMenuTests() {
  failures = 0;
  syncTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(projectMenuTests);
