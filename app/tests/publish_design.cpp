// SPDX-License-Identifier: MIT
// Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, mitcad#2487), the parts in
// Qt Core: the core command the Start page's add card in its publish form
// sends (create_project with `design`, the license, no `source`), and an
// untitled design's line on the card, the notices after it and its staged
// file's name.
#include "UnitTests.hpp"
#include "cloud/MoveProject.hpp"
#include "cloud/SpaceData.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "publish_design.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void command() {
  // The card's Publish: a new project from the design's copy, its name
  // trimmed, the license of a public group, not private, no `source`.
  const QJsonObject sent = mitcad::spaces::publishDesignCommand(
      QStringLiteral("https://cloud.example.invalid"), QStringLiteral("root-1"), QStringLiteral(" Bench "),
      QStringLiteral("/home/ada/MitCad Cloud/Bench"), QStringLiteral("CC-BY-4.0"), false,
      QStringLiteral("/home/ada/Garden/parts/Bench.mitcad"), QStringLiteral("MitCad 0.70"));
  CHECK(sent.value(QStringLiteral("cmd")).toString() == QStringLiteral("create_project"));
  CHECK(sent.value(QStringLiteral("parent_id")).toString() == QStringLiteral("root-1"));
  CHECK(sent.value(QStringLiteral("name")).toString() == QStringLiteral("Bench"));
  CHECK(sent.value(QStringLiteral("design")).toString() == QStringLiteral("/home/ada/Garden/parts/Bench.mitcad"));
  CHECK(sent.value(QStringLiteral("licence")).toString() == QStringLiteral("CC-BY-4.0"));
  CHECK(sent.value(QStringLiteral("client")).toString() == QStringLiteral("MitCad 0.70"));
  CHECK(!sent.contains(QStringLiteral("source")));
  CHECK(!sent.contains(QStringLiteral("private")));
  // No instructions for AI assistants unless chosen (mitcad#5776).
  CHECK(!sent.contains(QStringLiteral("design_instructions")));
  CHECK(!sent.contains(QStringLiteral("project_instructions")));
  CHECK(!sent.contains(QStringLiteral("notebook")));
  // Chosen: the design's as a flag, the project's as the text previewed;
  // a false flag or an empty text sends nothing.
  const QJsonObject chosen = mitcad::spaces::publishDesignCommand(
      QStringLiteral("https://cloud.example.invalid"), QStringLiteral("root-1"), QStringLiteral("Bench"),
      QStringLiteral("/home/ada/MitCad Cloud/Bench"), QString(), false,
      QStringLiteral("/home/ada/Garden/parts/Bench.mitcad"), QString(),
      QJsonObject{{QStringLiteral("design_instructions"), true},
                  {QStringLiteral("notebook"), true},
                  {QStringLiteral("project_instructions"), QStringLiteral("Use metric sizes.")}});
  CHECK(chosen.value(QStringLiteral("design_instructions")).toBool());
  CHECK(chosen.value(QStringLiteral("notebook")).toBool());
  CHECK(chosen.value(QStringLiteral("project_instructions")).toString() == QStringLiteral("Use metric sizes."));
  const QJsonObject left = mitcad::spaces::publishDesignCommand(
      QStringLiteral("https://cloud.example.invalid"), QStringLiteral("root-1"), QStringLiteral("Bench"),
      QStringLiteral("/home/ada/MitCad Cloud/Bench"), QString(), false,
      QStringLiteral("/home/ada/Garden/parts/Bench.mitcad"), QString(),
      QJsonObject{{QStringLiteral("design_instructions"), false},
                  {QStringLiteral("project_instructions"), QString()}});
  CHECK(!left.contains(QStringLiteral("design_instructions")));
  CHECK(!left.contains(QStringLiteral("project_instructions")));
  // A private group's: no license, private.
  const QJsonObject hidden = mitcad::spaces::publishDesignCommand(
      QStringLiteral("https://cloud.example.invalid"), QStringLiteral("root-1"), QStringLiteral("Bench"),
      QStringLiteral("/tmp/Bench"), QString(), true, QStringLiteral("/tmp/Bench.mitcad"), QString());
  CHECK(!hidden.contains(QStringLiteral("licence")));
  CHECK(hidden.value(QStringLiteral("private")).toBool());
  CHECK(!hidden.contains(QStringLiteral("client")));
}

// An untitled design published (owner 26.11.2026): the card's line, the
// band's notices, and the staged file named after the project.
void untitled() {
  using namespace mitcad::moving;
  CHECK(publishSaveText() ==
        QStringLiteral("This design is saved in MitCad Cloud as a project of its own; every save of it goes there."));
  CHECK(savedText(QStringLiteral("Hook"), QStringLiteral("Example Machines"), false) ==
        QStringLiteral("“Hook” is saved in MitCad Cloud as a project of its own; every save goes there. In Example "
                       "Machines: private to the organization."));
  CHECK(savedGalleryText(QStringLiteral("Hook"), QStringLiteral("My public projects")) ==
        QStringLiteral("“Hook” is published in the Community gallery and saved in My public projects; every save goes "
                       "there."));
  CHECK(stagedDesignFileName(QStringLiteral("Hook")) == QStringLiteral("Hook.mitcad"));
  CHECK(stagedDesignFileName(QStringLiteral(" cable hook ")) == QStringLiteral("cable hook.mitcad"));
  CHECK(stagedDesignFileName(QStringLiteral("Hook.mitcad")) == QStringLiteral("Hook.mitcad"));
  CHECK(stagedDesignFileName(QStringLiteral("a/b:c?")) == QStringLiteral("a-b-c-.mitcad"));
  CHECK(stagedDesignFileName(QStringLiteral("Hook v2.")) == QStringLiteral("Hook v2.mitcad"));
  CHECK(stagedDesignFileName(QStringLiteral("  ")) == QStringLiteral("Design.mitcad"));
}

int publishDesignTests() {
  failures = 0;
  command();
  untitled();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(publishDesignTests);
