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
  // A link given its renamed file (mitcad#7826).
  CHECK(!mitcad::linkProblem(QStringLiteral("slide is linked to parts/rail.mitcad now")));
  // A feature of the linked design that could not be built is named in a
  // warning beside the line of the design taken (mitcad#6946).
  const QString unbuilt = QStringLiteral(
      "bracket: SheetContour1 in bracket could not be built: its lines are not joined end to end");
  const QList<mitcad::LinkLine> partly =
      mitcad::linkLines(QJsonArray{QStringLiteral("bracket is updated from bracket.mitcad"), unbuilt});
  CHECK(partly.size() == 2);
  if (partly.size() == 2) {
    CHECK(partly.at(0).level == mitcad::NoticeLevel::Information);
    CHECK(partly.at(1).text == unbuilt);
    CHECK(partly.at(1).level == mitcad::NoticeLevel::Warning);
  }
}

void unreadFileTests() {
  // A linked file not read (mitcad#7827): its path goes with its own line,
  // which carries the agents' detail in the answer.
  const QString gone = QStringLiteral("part: its file is not a design that can be read");
  const QString detailed = gone + QStringLiteral("\n[placed: {\"occurrence\":\"O3\"}]");
  const QString path = QStringLiteral("/work/part.mitcad");
  const QJsonArray unread{QJsonObject{{QStringLiteral("message"), detailed}, {QStringLiteral("path"), path}}};
  const QList<mitcad::LinkLine> lines = mitcad::linkLines(QJsonArray{dropped(), detailed}, unread);
  CHECK(lines.size() == 2);
  if (lines.size() == 2) {
    CHECK(lines.at(0).files.isEmpty());
    CHECK(lines.at(1).text == gone);
    CHECK(lines.at(1).files == QStringList{path});
  }
}

void replacedNameTests() {
  // Names of a file saved before it recorded them, taken from the linked
  // design (mitcad#7823): done, so information, with both names and the way
  // back; a value lost in the same reading is still a warning, also of a
  // joint whose name has the words.
  const QString renamed = QStringLiteral(
      "slide: Joint1 is now called Key slide, as in slide.mitcad; if you chose the old name in this design, rename "
      "it again");
  const QString lost = QStringLiteral(
      "slide:1: its own value of Pin is now called Bolt is dropped, as slide.mitcad no longer has the joint");
  const QList<mitcad::LinkLine> alone = mitcad::linkLines(QJsonArray{renamed});
  CHECK(alone.size() == 1);
  if (alone.size() == 1) {
    CHECK(alone.first().text == renamed);
    CHECK(alone.first().level == mitcad::NoticeLevel::Information);
  }
  const QList<mitcad::LinkLine> mixed = mitcad::linkLines(QJsonArray{renamed, lost});
  CHECK(mixed.size() == 2);
  if (mixed.size() == 2) {
    CHECK(mixed.at(0).level == mitcad::NoticeLevel::Information);
    CHECK(mixed.at(1).level == mitcad::NoticeLevel::Warning);
  }
}

void finishEditInPlaceTests() {
  // Finish Edit in Place's lines (mitcad#7205): the edit taken, and the
  // subassembly's file that takes it later, are no problem; a value lost
  // with it still is.
  const QList<mitcad::LinkLine> lines =
      mitcad::linkLines(QJsonArray{QStringLiteral("part takes the edits made in place"),
                                   QStringLiteral("sub.mitcad takes the change when it is next opened or updated"),
                                   dropped()});
  CHECK(lines.size() == 3);
  if (lines.size() == 3) {
    CHECK(lines.at(0).level == mitcad::NoticeLevel::Information);
    CHECK(lines.at(1).level == mitcad::NoticeLevel::Information);
    CHECK(lines.at(2).level == mitcad::NoticeLevel::Warning);
  }
}

} // namespace

int linkLinesTests() {
  commandAnswerTests();
  updateLinkTests();
  replacedNameTests();
  finishEditInPlaceTests();
  unreadFileTests();
  return failures;
}

MITCAD_UNIT_TEST(linkLinesTests);
