// SPDX-License-Identifier: MIT
// Publish Design to MitCad Cloud… (mitcad#2470, mitcad#2480, mitcad#2487), the parts in
// Qt Core: the Start page's add card in its publish form (its title after
// the design, its Name the design's own, its line that a copy becomes a
// project of its own while the design here stays as it is, and its line
// that this happens at once, with no review, unlike Submit to Community
// Library, mitcad#2777), where the copy
// goes for people from the card's group and folder, the core command it
// sends (create_project with `design`, the license, no `source`) and the
// notice after it; no id or path in the words beyond the design's and the
// project's names and the group and folder chosen.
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

void names() {
  using namespace mitcad::moving;
  CHECK(designName(QStringLiteral("/home/ada/Garden/parts/Bench.mitcad")) == QStringLiteral("Bench"));
  CHECK(designName(QStringLiteral("C:/Users/ada/Garden/bench v2.MITCAD")) == QStringLiteral("bench v2"));
  CHECK(designName(QStringLiteral("hook.mitcad")) == QStringLiteral("hook"));
}

void card() {
  using namespace mitcad::moving;
  CHECK(publishTitleText(QStringLiteral("Bench")) == QStringLiteral("Publish “Bench” to MitCad Cloud"));
  CHECK(publishCopyText() ==
        QStringLiteral("A copy of this design becomes a project of its own; the design here stays as it is."));
  // How it differs from Submit to Community Library (mitcad#2777): at once,
  // with no review; in words, one line.
  CHECK(publishReviewText() == QStringLiteral("The project is made at once, with no review; Submit to Community "
                                              "Library sends a library to review first."));
  CHECK(!publishReviewText().contains(QLatin1Char('\n')));
  // The parts of MitCad's libraries for subscribers (mitcad#6093): named,
  // five at most, with their own licence.
  CHECK(licensedPartsText({}).isEmpty());
  CHECK(licensedPartsText({QStringLiteral("ISO 2338 M10x20")}) ==
        QStringLiteral("This part keeps its own license, the MitCad Part Library Licence: ISO 2338 M10x20. The "
                       "project's license does not cover it."));
  const QString many = licensedPartsText({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"),
                                          QStringLiteral("d"), QStringLiteral("e"), QStringLiteral("f"),
                                          QStringLiteral("g")});
  CHECK(many.contains(QStringLiteral("a, b, c, d, e and 2 more. The project's license does not cover them.")));
  // Where it goes: the group alone at its top, else the group and folder.
  CHECK(placeText(QStringLiteral("My public projects"), QString()) == QStringLiteral("My public projects"));
  CHECK(placeText(QStringLiteral("My public projects"), QStringLiteral("Garden")) ==
        QStringLiteral("My public projects › Garden"));
  CHECK(placeText(QStringLiteral("Example Machines"), QStringLiteral("Jigs › Clamps")) ==
        QStringLiteral("Example Machines › Jigs › Clamps"));
}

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
  // Chosen: the design's as a flag, the project's as the text previewed;
  // a false flag or an empty text sends nothing.
  const QJsonObject chosen = mitcad::spaces::publishDesignCommand(
      QStringLiteral("https://cloud.example.invalid"), QStringLiteral("root-1"), QStringLiteral("Bench"),
      QStringLiteral("/home/ada/MitCad Cloud/Bench"), QString(), false,
      QStringLiteral("/home/ada/Garden/parts/Bench.mitcad"), QString(),
      QJsonObject{{QStringLiteral("design_instructions"), true},
                  {QStringLiteral("project_instructions"), QStringLiteral("Use metric sizes.")}});
  CHECK(chosen.value(QStringLiteral("design_instructions")).toBool());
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

void notice() {
  using namespace mitcad::moving;
  const QString published = publishedText(QStringLiteral("Bench"), QStringLiteral("My public projects › Garden"), true);
  CHECK(published == QStringLiteral("A copy of “Bench” is in MitCad Cloud as a project of its own. In My public "
                                    "projects › Garden as a draft: public from its first save; Publish lists it in "
                                    "the gallery."));
  CHECK(publishedText(QStringLiteral("Bench"), QStringLiteral("Example Machines"), false) ==
        QStringLiteral("A copy of “Bench” is in MitCad Cloud as a project of its own. In Example Machines: private "
                       "to the organization."));
  // Words only: no path of the design and no id.
  CHECK(!published.contains(QLatin1Char('/')));
  CHECK(!published.contains(QStringLiteral(".mitcad")));
}

// Published in one go (mitcad#2487): the band once the copy is in the
// gallery, the status bar's words when its publication was refused after
// the project was made, and the publication's page for View on the Web.
void gallery() {
  using namespace mitcad::moving;
  CHECK(galleryText(QStringLiteral("Bench"), QStringLiteral("My public projects › Garden")) ==
        QStringLiteral("A copy of “Bench” is published in the Community gallery as a project of its own, kept in My "
                       "public projects › Garden."));
  CHECK(!galleryText(QStringLiteral("Bench"), QStringLiteral("My public projects")).contains(QStringLiteral("draft")));
  // A refusal's own full stop is not doubled; the way to try again named.
  const QString refused = notPublishedText(QStringLiteral("Bench"), QStringLiteral("A publication needs a category."));
  CHECK(refused == QStringLiteral("“Bench” is in MitCad Cloud as a draft but could not be published: A publication "
                                  "needs a category. Publish… on its card on the Start page tries again."));
  CHECK(!refused.contains(QStringLiteral("..")));
  CHECK(publicationPage(QStringLiteral("p7")) == QStringLiteral("/m/p7"));
  CHECK(publicationPage(QString()).isEmpty());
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
  names();
  card();
  command();
  notice();
  gallery();
  untitled();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(publishDesignTests);
