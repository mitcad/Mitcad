// SPDX-License-Identifier: MIT
// The lines of linked designs read again (mitcad#4253): the answers of Edit
// Options (`set_component_parameters`) and of a parameter edit
// (`set_parameter`) that dropped a placement's own value of a joint give
// it as `link_messages`, which the main window shows as a warning, as it
// shows the same line of Update Link's `messages`; an answer without them
// shows nothing, and a line's agents' detail stays out of its words.
#include "UnitTests.hpp"
#include "files/LinkLines.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "link_lines.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString dropped() {
  return QStringLiteral("slide:1: its own value of Joint1 is dropped, as slide.mitcad no longer has the joint");
}

void commandAnswerTests() {
  // Edit Options switched to a row without the joint.
  const QJsonObject options{{QStringLiteral("component"), QStringLiteral("C3")},
                            {QStringLiteral("refused"), QJsonValue()},
                            {QStringLiteral("recomputed"), 4},
                            {QStringLiteral("link_messages"), QJsonArray{dropped()}}};
  const QList<mitcad::LinkLine> byOptions = mitcad::commandLinkLines(options);
  CHECK(byOptions.size() == 1);
  if (byOptions.size() == 1) {
    CHECK(byOptions.first().text == dropped());
    CHECK(byOptions.first().level == mitcad::NoticeLevel::Warning);
  }
  // The bound parameter moved to that row: the same line, the same level.
  const QJsonObject parameter{{QStringLiteral("recomputed"), 6},
                              {QStringLiteral("link_messages"), QJsonArray{dropped()}}};
  const QList<mitcad::LinkLine> byParameter = mitcad::commandLinkLines(parameter);
  CHECK(byParameter.size() == 1);
  if (byParameter.size() == 1 && byOptions.size() == 1) {
    CHECK(byParameter.first().text == byOptions.first().text);
    CHECK(byParameter.first().level == byOptions.first().level);
  }
  // Nothing dropped: no line, and Update Link's own `messages` are not a
  // command's lines (Update Link shows them itself).
  CHECK(mitcad::commandLinkLines(QJsonObject{{QStringLiteral("recomputed"), 0}}).isEmpty());
  CHECK(mitcad::commandLinkLines(QJsonObject{{QStringLiteral("messages"), QJsonArray{dropped()}}}).isEmpty());
  CHECK(mitcad::commandLinkLines(QJsonObject{{QStringLiteral("link_messages"), QJsonArray{QString()}}}).isEmpty());
}

void updateLinkTests() {
  // Update Link's lines: the same dropped value a warning, a file taken
  // information.
  const QJsonArray messages{QStringLiteral("slide is updated from slide.mitcad"), dropped()};
  const QList<mitcad::LinkLine> lines = mitcad::linkLines(messages);
  CHECK(lines.size() == 2);
  if (lines.size() == 2) {
    CHECK(lines.at(0).level == mitcad::NoticeLevel::Information);
    CHECK(lines.at(1).text == dropped());
    CHECK(lines.at(1).level == mitcad::NoticeLevel::Warning);
  }
  // The agents' detail after a line's words stays in the log (mitcad#3920).
  const QString placed = dropped() + QStringLiteral("\n[placed: {\"occurrence\":\"O3\"}]");
  const QList<mitcad::LinkLine> words = mitcad::linkLines(QJsonArray{placed});
  CHECK(words.size() == 1);
  if (words.size() == 1) {
    CHECK(words.first().text == dropped());
  }
  CHECK(mitcad::linkProblem(dropped()));
  CHECK(!mitcad::linkProblem(QStringLiteral("slide is up to date")));
}

} // namespace

int linkLinesTests() {
  commandAnswerTests();
  updateLinkTests();
  return failures;
}

MITCAD_UNIT_TEST(linkLinesTests);
