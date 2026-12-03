// SPDX-License-Identifier: MIT
// File › Project (mitcad#2628): the submenu's title names the current
// project and its kind (Local, Git, MitCad Cloud), "Project" with none, an
// "&" of the name kept as text; Sync's choice per kind: a Git project's
// sync, a MitCad Cloud project's newer versions and uploads while MitCad
// Cloud is on, nothing (with a reason in words) for a Local project, a
// folder without versions or no project; Open in Browser's page.
#include "UnitTests.hpp"
#include "files/ProjectMenu.hpp"
#include "files/ProjectStorage.hpp"

#include <cstdio>

#include <QString>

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

void titleTests() {
  CHECK(projectmenu::title(Kind::None, QString()) == QStringLiteral("&Project"));
  CHECK(projectmenu::title(Kind::None, QStringLiteral("Garden")) == QStringLiteral("&Project"));
  CHECK(projectmenu::title(Kind::MitCadCloud, QStringLiteral("Garden")) ==
        QStringLiteral("&Project: Garden (MitCad Cloud)"));
  CHECK(projectmenu::title(Kind::Cloud, QStringLiteral("Bracket")) == QStringLiteral("&Project: Bracket (Git)"));
  CHECK(projectmenu::title(Kind::Local, QStringLiteral("Rama")) == QStringLiteral("&Project: Rama (Local)"));
  // A Local repository with remotes it follows none of is a Git project
  // still to be set up; a folder without versions says so, as the project
  // indicator and the Projects panel do (one kind name, mitcad#2634).
  CHECK(projectmenu::title(Kind::Local, QStringLiteral("Rama"), true) == QStringLiteral("&Project: Rama (Git)"));
  CHECK(projectmenu::title(Kind::NoHistory, QStringLiteral("Notes")) ==
        QStringLiteral("&Project: Notes (No versions)"));
  for (const Kind kind : {Kind::Local, Kind::Cloud, Kind::MitCadCloud, Kind::NoHistory}) {
    for (const bool remotes : {false, true}) {
      CHECK(projectmenu::title(kind, QStringLiteral("P"), remotes) ==
            QStringLiteral("&Project: P (%1)").arg(mitcad::projectKindName(kind, remotes)));
    }
  }
  // An "&" of the name is shown, not an underline; "%1" in it is text.
  CHECK(projectmenu::title(Kind::Local, QStringLiteral("Nuts & Bolts")) ==
        QStringLiteral("&Project: Nuts && Bolts (Local)"));
  CHECK(projectmenu::title(Kind::Local, QStringLiteral("A %1 %2")) == QStringLiteral("&Project: A %1 %2 (Local)"));
}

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
  titleTests();
  syncTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(projectMenuTests);
