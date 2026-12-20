// SPDX-License-Identifier: MIT
// Recover of a damaged DXF or DWG file (mitcad#5229): the status line's
// words of an import answer's `recovered` count the entities read, each
// repair and Audit's fixes, and name no line, handle or place; the log line
// gives the model's summary; Recover takes .dxf and .dwg files only, and a
// file marked for Recover is taken once. The model's side is tested in
// core/model-tests/api/src/drafting_recover_5229_tests.rs.
#include "UnitTests.hpp"
#include "drawings/DraftRecoverReport.hpp"

#include <QJsonArray>
#include <QJsonObject>

#include <cstdio>

namespace {

QJsonObject repair(const char* kind, int count, const char* text) {
  return QJsonObject{{QStringLiteral("kind"), QString::fromLatin1(kind)},
                     {QStringLiteral("count"), count},
                     {QStringLiteral("text"), QString::fromLatin1(text)}};
}

} // namespace

int draftRecoverReportTests() {
  using namespace mitcad::drawings;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_recover_report: %s\n", message);
      ++failures;
    }
  };

  check(isDraftRecoverable(QStringLiteral("plan.dxf")) && isDraftRecoverable(QStringLiteral("PLAN.DWG")),
        ".dxf and .dwg files are recovered");
  check(!isDraftRecoverable(QStringLiteral("plan.svg")) && !isDraftRecoverable(QStringLiteral("plan.mitcad")),
        "no other file is");

  // Marked once, taken once.
  check(!takeDraftRecover(QStringLiteral("cut.dxf")), "an unmarked file is not recovered");
  markDraftRecover(QStringLiteral("cut.dxf"));
  check(takeDraftRecover(QStringLiteral("cut.dxf")), "a marked file is recovered");
  check(!takeDraftRecover(QStringLiteral("cut.dxf")), "the mark is taken once");

  // A cut file: its repairs and Audit's fixes in words.
  const QJsonObject recovered{
      {QStringLiteral("entities"), 2},
      {QStringLiteral("repairs"), QJsonArray{repair("sections_closed", 1, "1 section closed where it broke off"),
                                             repair("end_made", 1, "the missing end of the file made"),
                                             repair("a_new_kind", 3, "3 things mended")}},
      {QStringLiteral("summary"), QStringLiteral("Recovered 2 entities: 1 section closed where it broke off.")},
      {QStringLiteral("details"), QJsonArray{QStringLiteral("line 14: the section ENTITIES broke off: closed")}},
      {QStringLiteral("audit"), QJsonObject{{QStringLiteral("count"), 1}, {QStringLiteral("fixed"), true}}}};
  const QString message = draftRecoverMessage(QStringLiteral("cut.dxf"), recovered);
  check(message.startsWith(QStringLiteral("Recovered 2 entit")) && message.contains(QStringLiteral("cut.dxf")),
        "the entities read are counted");
  check(message.contains(QStringLiteral("1 section")) && message.contains(QStringLiteral("closed where")),
        "a repair is said with its count");
  check(message.contains(QStringLiteral("the missing end of the file made")), "a repair without a count is said");
  check(message.contains(QStringLiteral("3 things mended")), "a kind the app does not know keeps the model's words");
  check(message.contains(QStringLiteral("Audit found and fixed 1 defect")), "Audit's fixes are counted");
  check(!message.contains(QStringLiteral("line 14")) && !message.contains(QStringLiteral("ENTITIES")),
        "where the faults were is not said");

  // A whole file: nothing found damaged.
  const QJsonObject whole{{QStringLiteral("entities"), 5}, {QStringLiteral("repairs"), QJsonArray()},
                          {QStringLiteral("audit"), QJsonObject{{QStringLiteral("count"), 0}}}};
  const QString nothing = draftRecoverMessage(QStringLiteral("whole.dxf"), whole);
  check(nothing.contains(QStringLiteral("nothing was found damaged")) &&
            nothing.contains(QStringLiteral("Audit found no defects.")),
        "a whole file says nothing was damaged");

  // The log line, for the UI tests.
  check(draftRecoverLog(QStringLiteral("cut.dxf"), recovered) ==
            QStringLiteral("Recovered cut.dxf: Recovered 2 entities: 1 section closed where it broke off."),
        "the log line gives the model's summary");
  return failures;
}
MITCAD_UNIT_TEST(draftRecoverReportTests);
