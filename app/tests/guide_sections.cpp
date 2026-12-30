// SPDX-License-Identifier: MIT
// A command panel's Help button (mitcad#4943): the anchor of a User Guide
// heading as GitHub makes it, the address the button opens (the English
// guide's chapter file at the section, mitcad#5699, or the guide's start in
// the interface language without one), the commands' sections by id and
// the build's chapter of each.

#include "UnitTests.hpp"
#include "commands/GuideSections.hpp"
#include "framework/UserGuide.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "guide_sections.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kEnglish = QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide.md");

} // namespace

int guideSectionsTests() {
  failures = 0;
  using mitcad::guideAnchor;
  // GitHub's anchors: lower case, spaces as '-', punctuation left out,
  // digits, '-' and '_' kept.
  CHECK(guideAnchor(QStringLiteral("Router Edge")) == QStringLiteral("router-edge"));
  CHECK(guideAnchor(QStringLiteral("Move/Copy and Align")) == QStringLiteral("movecopy-and-align"));
  CHECK(guideAnchor(QStringLiteral("3D Equation Curve")) == QStringLiteral("3d-equation-curve"));
  CHECK(guideAnchor(QStringLiteral("Inspect: Measure, Annotations and Section Analysis")) ==
        QStringLiteral("inspect-measure-annotations-and-section-analysis"));
  CHECK(guideAnchor(QStringLiteral("Draft: Parting Line")) == QStringLiteral("draft-parting-line"));
  CHECK(guideAnchor(QStringLiteral("T-Nut_Slot")) == QStringLiteral("t-nut_slot"));
  CHECK(guideAnchor(QString()).isEmpty());

  // The commands' sections by id; a command without one has none.
  CHECK(mitcad::guideSection(QStringLiteral("solid.router_edge")) == QStringLiteral("Router Edge"));
  CHECK(mitcad::guideSection(QStringLiteral("solid.rectangular_pattern")) == QStringLiteral("Patterns"));
  // External Flow's (mitcad#7164), for both of its commands.
  CHECK(mitcad::guideSection(QStringLiteral("simulate.wind")).startsWith(QStringLiteral("External Flow: ")));
  CHECK(mitcad::guideSection(QStringLiteral("simulate.airflow_results")) ==
        mitcad::guideSection(QStringLiteral("simulate.wind")));
  CHECK(mitcad::guideSection(QStringLiteral("solid.box")).isEmpty());
  CHECK(mitcad::guideSection(QString()).isEmpty());

  // The guide is one file per chapter (mitcad#5699): a chapter's address
  // is its file in docs/user-guide/ beside the start, at the same version.
  const QString chapters = QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide/");
  CHECK(mitcad::guideChapterUrl(kEnglish, QStringLiteral("modify-features.md")) ==
        chapters + QStringLiteral("modify-features.md"));
  CHECK(mitcad::guideChapterUrl(kEnglish, QString()) == kEnglish);
  const QString other = QStringLiteral("https://example.org/guide.html");
  CHECK(mitcad::guideChapterUrl(other, QStringLiteral("modify-features.md")) == other);

  // Help at a section: the English guide's chapter file with the section's
  // anchor, also in a language whose guide is translated (its headings are
  // its own).
  const QStringList korean{QStringLiteral("ko")};
  const QString modify = QStringLiteral("modify-features.md");
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("en"), QStringLiteral("Router Edge"), modify) ==
        chapters + QStringLiteral("modify-features.md#router-edge"));
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("ko"), QStringLiteral("Router Edge"), modify) ==
        chapters + QStringLiteral("modify-features.md#router-edge"));
  // Without a section, or with a heading no chapter has: the guide's start,
  // in the interface language as Help › User Guide opens it.
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("en"), QString(), modify) == kEnglish);
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("en"), QString(), QString()) == kEnglish);
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("en"), QStringLiteral("Router Edge"), QString()) ==
        kEnglish);
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("ko"), QString(), QString()) ==
        QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide.ko.md"));
  // Another address than the guide's start on GitHub: the anchor after it.
  CHECK(mitcad::guideSectionUrl(other, korean, QStringLiteral("en"), QStringLiteral("Router Edge"), QString()) ==
        other + QStringLiteral("#router-edge"));

  // The build's table of the chapters (docs/user-guide/*.md): every
  // section a command names is in a chapter file, so its Help button never
  // falls back to the guide's start.
  const QStringList headings = mitcad::guideSectionHeadings();
  CHECK(headings.contains(QStringLiteral("Router Edge")));
  CHECK(headings.size() > 50);
  for (const QString& heading : headings) {
    QString chapter = mitcad::guideChapter(heading);
    // An unfinished feature's chapter (mitcad#7998) is in a folder of its own.
    if (chapter.startsWith(QStringLiteral("experimental/"))) {
      chapter.remove(0, 13);
    }
    if (chapter.isEmpty() || !chapter.endsWith(QStringLiteral(".md")) || chapter.contains(QLatin1Char('/'))) {
      std::fprintf(stderr, "guide_sections.cpp: the section \"%s\" has no chapter file (\"%s\")\n",
                   heading.toUtf8().constData(), chapter.toUtf8().constData());
      ++failures;
    }
  }
  // The address of Router Edge's Help as the panel opens it.
  CHECK(mitcad::guideSectionUrl(kEnglish, QStringList(), QStringLiteral("en"), QStringLiteral("Router Edge"),
                                mitcad::guideChapter(QStringLiteral("Router Edge")))
            .startsWith(chapters));
  CHECK(mitcad::guideSectionUrl(kEnglish, QStringList(), QStringLiteral("en"), QStringLiteral("Router Edge"),
                                mitcad::guideChapter(QStringLiteral("Router Edge")))
            .endsWith(QStringLiteral(".md#router-edge")));
  // Headings no chapter has.
  CHECK(mitcad::guideChapter(QString()).isEmpty());
  CHECK(mitcad::guideChapter(QStringLiteral("A heading the guide does not have")).isEmpty());
  return failures;
}
MITCAD_UNIT_TEST(guideSectionsTests);
