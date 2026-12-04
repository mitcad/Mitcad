// SPDX-License-Identifier: MIT
// A linked board read again without a copper or silkscreen layer that
// could not be built (mitcad#3161): the log's warning per layer of
// update_link's and update_links' answers (each board with its name and
// keys) and of set_board_options' (the one board's keys), none when no
// layer is left out, and the words the status bar adds, as Insert Board's
// hint says them (mitcad#3009).
#include "UnitTests.hpp"
#include "files/BoardInsert.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "board_layers_left_out.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void updateLinkTests() {
  // update_link with one board that left out its top copper.
  const QJsonObject board{{QStringLiteral("component"), 4},
                          {QStringLiteral("name"), QStringLiteral("Controller board")},
                          {QStringLiteral("layers"), QJsonArray{QStringLiteral("copper_top")}}};
  const QJsonObject result{{QStringLiteral("updated"), QJsonArray{4}},
                           {QStringLiteral("messages"), QJsonArray{}},
                           {QStringLiteral("layers_left_out"), QJsonArray{board}}};
  const QStringList lines = mitcad::linkedBoardLayersLeftOutLines(result);
  CHECK(lines.size() == 1);
  if (lines.size() == 1) {
    CHECK(lines.first().contains(QStringLiteral("Controller board")));
    CHECK(lines.first().contains(QStringLiteral("copper_top")));
    CHECK(lines.first().contains(QStringLiteral("left out")));
  }
  // Two boards, three layers: a line each.
  const QJsonObject other{
      {QStringLiteral("component"), 7},
      {QStringLiteral("name"), QStringLiteral("Display board")},
      {QStringLiteral("layers"), QJsonArray{QStringLiteral("silkscreen_top"), QStringLiteral("silkscreen_bottom")}}};
  const QJsonObject both{{QStringLiteral("layers_left_out"), QJsonArray{board, other}}};
  const QStringList three = mitcad::linkedBoardLayersLeftOutLines(both);
  CHECK(three.size() == 3);
  if (three.size() == 3) {
    CHECK(three.at(1).contains(QStringLiteral("Display board")));
    CHECK(three.at(2).contains(QStringLiteral("silkscreen_bottom")));
  }
  // Nothing left out: no line (an older model's answer without the key too).
  CHECK(mitcad::linkedBoardLayersLeftOutLines(
            QJsonObject{{QStringLiteral("layers_left_out"), QJsonArray{}}, {QStringLiteral("messages"), QJsonArray{}}})
            .isEmpty());
  CHECK(mitcad::linkedBoardLayersLeftOutLines(QJsonObject{{QStringLiteral("messages"), QJsonArray{}}}).isEmpty());
}

void boardOptionsTests() {
  // set_board_options: the keys of the one board, named by the caller.
  const QJsonObject result{{QStringLiteral("component"), 4},
                           {QStringLiteral("changed"), true},
                           {QStringLiteral("layers_left_out"), QJsonArray{QStringLiteral("silkscreen_bottom")}}};
  const QStringList lines = mitcad::linkedBoardLayersLeftOutLines(result, QStringLiteral("Controller board"));
  CHECK(lines.size() == 1);
  if (lines.size() == 1) {
    CHECK(lines.first().contains(QStringLiteral("Controller board")));
    CHECK(lines.first().contains(QStringLiteral("silkscreen_bottom")));
  }
}

void wordsTests() {
  // The status bar's words name the side and the layer, no keys.
  const QString one = mitcad::boardLayersLeftOutText(QJsonArray{QStringLiteral("copper_top")});
  CHECK(one.contains(QStringLiteral("the top copper")));
  CHECK(!one.contains(QStringLiteral("copper_top")));
  CHECK(one.contains(QStringLiteral("left out")));
  const QString two =
      mitcad::boardLayersLeftOutText(QJsonArray{QStringLiteral("copper_bottom"), QStringLiteral("silkscreen_top")});
  CHECK(two.contains(QStringLiteral("the bottom copper, the top silkscreen")));
  // The solder mask's artwork (mitcad#3192).
  const QString mask = mitcad::boardLayersLeftOutText(QJsonArray{QStringLiteral("mask_bottom")});
  CHECK(mask.contains(QStringLiteral("the artwork on the bottom solder mask")));
  CHECK(!mask.contains(QStringLiteral("mask_bottom")));
  CHECK(mitcad::boardLayersLeftOutText(QJsonArray{}).isEmpty());
  // Insert Board's hint still says them (mitcad#3009).
  const QJsonObject inserted{{QStringLiteral("components"), QJsonArray{}},
                             {QStringLiteral("boxes"), 0},
                             {QStringLiteral("layers_left_out"), QJsonArray{QStringLiteral("silkscreen_bottom")}}};
  CHECK(mitcad::boardInsertedHint(QStringLiteral("/boards/board.kicad_pcb"), inserted)
            .contains(QStringLiteral("the bottom silkscreen")));
  const QJsonObject whole{{QStringLiteral("components"), QJsonArray{}},
                          {QStringLiteral("boxes"), 0},
                          {QStringLiteral("layers_left_out"), QJsonArray{}}};
  CHECK(!mitcad::boardInsertedHint(QStringLiteral("/boards/board.kicad_pcb"), whole)
             .contains(QStringLiteral("left out")));
}

} // namespace

int boardLayersLeftOutTests() {
  updateLinkTests();
  boardOptionsTests();
  wordsTests();
  return failures;
}
MITCAD_UNIT_TEST(boardLayersLeftOutTests);
