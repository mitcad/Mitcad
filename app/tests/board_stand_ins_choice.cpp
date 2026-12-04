// SPDX-License-Identifier: MIT
// Insert Board's and Board Options' stand-ins and parts left out of the
// bill of materials (mitcad#3193): a board's options without them (a board
// linked before they were asked for) read as stand-ins on and those parts
// off, and the insert_board and set_board_options commands carry both.
#include "UnitTests.hpp"
#include "files/BoardInsert.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "board_stand_ins_choice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void choiceTests() {
  // The defaults, and the options of a board linked before the choices.
  const mitcad::BoardChoice defaults;
  CHECK(defaults.standIns);
  CHECK(!defaults.bomExcluded);
  const mitcad::BoardChoice older = mitcad::boardChoiceOf(QJsonObject{{QStringLiteral("holes"), QStringLiteral("all")},
                                                                      {QStringLiteral("copper"), true},
                                                                      {QStringLiteral("silkscreen"), false}});
  CHECK(older.copper);
  CHECK(older.standIns);
  CHECK(!older.bomExcluded);
  const mitcad::BoardChoice chosen = mitcad::boardChoiceOf(
      QJsonObject{{QStringLiteral("stand_ins"), false}, {QStringLiteral("bom_excluded"), true}});
  CHECK(!chosen.standIns);
  CHECK(chosen.bomExcluded);
}

void commandTests() {
  mitcad::BoardChoice choice;
  choice.standIns = false;
  choice.bomExcluded = true;
  const QJsonObject insert = mitcad::boardCommand(QStringLiteral("/boards/board.kicad_pcb"), choice, QString());
  CHECK(insert.value(QStringLiteral("cmd")).toString() == QStringLiteral("insert_board"));
  CHECK(insert.value(QStringLiteral("stand_ins")).isBool());
  CHECK(!insert.value(QStringLiteral("stand_ins")).toBool(true));
  CHECK(insert.value(QStringLiteral("bom_excluded")).toBool());
  const QJsonObject options = mitcad::boardOptionsCommand(QStringLiteral("5"), choice, QStringLiteral("/designs"));
  CHECK(options.value(QStringLiteral("cmd")).toString() == QStringLiteral("set_board_options"));
  CHECK(!options.value(QStringLiteral("stand_ins")).toBool(true));
  CHECK(options.value(QStringLiteral("bom_excluded")).toBool());
  CHECK(options.value(QStringLiteral("base")).toString() == QStringLiteral("/designs"));
}

} // namespace

int boardStandInsChoiceTests() {
  choiceTests();
  commandTests();
  return failures;
}
MITCAD_UNIT_TEST(boardStandInsChoiceTests);
