// SPDX-License-Identifier: MIT
// A command panel's Help button (mitcad#4943): the anchor of a User Guide
// heading as GitHub makes it, the address the button opens (the English
// guide at the section, or the guide's start in the interface language
// without one) and the commands' sections by id.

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
  CHECK(mitcad::guideSection(QStringLiteral("solid.box")).isEmpty());
  CHECK(mitcad::guideSection(QString()).isEmpty());

  // Help at a section: the English guide with the section's anchor, also
  // in a language whose guide is translated (its headings are its own).
  const QStringList korean{QStringLiteral("ko")};
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("en"), QStringLiteral("Router Edge")) ==
        kEnglish + QStringLiteral("#router-edge"));
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("ko"), QStringLiteral("Router Edge")) ==
        kEnglish + QStringLiteral("#router-edge"));
  // Without a section: the guide's start, in the interface language as
  // Help › User Guide opens it.
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("en"), QString()) == kEnglish);
  CHECK(mitcad::guideSectionUrl(kEnglish, korean, QStringLiteral("ko"), QString()) ==
        QStringLiteral("https://github.com/mitcad/Mitcad/blob/v0.91.0/docs/user-guide.ko.md"));
  return failures;
}
MITCAD_UNIT_TEST(guideSectionsTests);
