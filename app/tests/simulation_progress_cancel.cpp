// SPDX-License-Identifier: MIT
// A solve's progress line with Cancel beside it (mitcad#6426): it is no
// question waiting for its answer, so the work's next progress line and its
// "Canceling …" line take its place, while a hint or a cleared status line
// still does not; a message with another button still waits (mitcad#1416),
// and that button still does what it says (MessageCenter).
#include "UnitTests.hpp"
#include "framework/MessageBand.hpp"
#include "framework/MessageButton.hpp"
#include "framework/MessageLog.hpp"
#include "framework/NoticeLevel.hpp"

#include <cstdio>

#include <QDate>
#include <QDateTime>
#include <QString>
#include <QTime>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "simulation_progress_cancel.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QDateTime at(int second) { return QDateTime(QDate(2026, 12, 1), QTime(12, 0, 0).addSecs(second)); }

void progressWithCancelTests() {
  MessageLog log;
  const QString cancel = QStringLiteral("Cancel");
  CHECK(log.add(QStringLiteral("Solving Static1: meshing"), NoticeLevel::Progress, QString(), at(0), cancel));
  CHECK(log.full()->action == cancel);
  // A hint or a cleared status line does not take it away.
  CHECK(!log.add(QStringLiteral("Select a face"), NoticeLevel::Hint, QString(), at(1)));
  CHECK(!log.add(QString(), NoticeLevel::Hint, QString(), at(2)));
  CHECK(log.full()->text == QStringLiteral("Solving Static1: meshing"));
  // The next stage's line does, with its Cancel.
  CHECK(log.add(QStringLiteral("Solving Static1: solving"), NoticeLevel::Progress, QString(), at(3), cancel));
  CHECK(log.full()->text == QStringLiteral("Solving Static1: solving"));
  CHECK(log.full()->action == cancel);
  // So does "Canceling …", which has no button.
  CHECK(log.add(QStringLiteral("Canceling the solve of Static1…"), NoticeLevel::Progress, QString(), at(4)));
  CHECK(log.full()->text == QStringLiteral("Canceling the solve of Static1…"));
  CHECK(log.full()->action.isEmpty());
  // The end message replaces it.
  CHECK(log.add(QStringLiteral("Solve of Static1 canceled."), NoticeLevel::Information, QString(), at(5)));
  CHECK(log.full()->level == NoticeLevel::Information);

  // A message with another button still waits for its answer.
  MessageLog waiting;
  CHECK(waiting.add(QStringLiteral("part.mitcad changed"), NoticeLevel::Information, QString(), at(0),
                    QStringLiteral("Update")));
  CHECK(!waiting.add(QStringLiteral("Solving Static1: meshing"), NoticeLevel::Progress, QString(), at(1), cancel));
  CHECK(waiting.full()->action == QStringLiteral("Update"));
}

// A question with its buttons on show while a solve's progress with Cancel
// comes: the band keeps the question, and its buttons run its own actions.
void waitingButtonTests() {
  const QString question = QStringLiteral("part.mitcad changed");
  const QString solving = QStringLiteral("Solving Static1: meshing");
  const QString cancel = QStringLiteral("Cancel");
  int updated = 0;
  int edited = 0;
  int canceled = 0;
  const auto ask = [&](MessageCenter& messages) {
    messages.postAction(question, NoticeLevel::Information, QStringLiteral("Update"), [&updated] { ++updated; },
                        QString(), QStringLiteral("Reads the file again"),
                        MessageButton{QStringLiteral("Edit in Place"), [&edited] { ++edited; }, QString()});
  };
  const auto progress = [&](MessageCenter& messages) {
    messages.postAction(solving, NoticeLevel::Progress, cancel, [&canceled] { ++canceled; }, QString(),
                        QStringLiteral("Stops the solve"));
  };

  MessageCenter center;
  ask(center);
  progress(center);
  CHECK(center.log().full() != nullptr);
  CHECK(center.log().full() != nullptr && center.log().full()->text == question);
  CHECK(center.actionTooltip(question) == QStringLiteral("Reads the file again"));
  CHECK(center.leadAction(question) == QStringLiteral("Edit in Place"));
  center.runAction();
  CHECK(updated == 1);
  CHECK(canceled == 0);
  CHECK(center.log().full() == nullptr);

  // The work's next line is shown now, with its own button.
  progress(center);
  CHECK(center.log().full() != nullptr && center.log().full()->text == solving);
  CHECK(center.leadAction(solving).isEmpty());
  center.runAction();
  CHECK(canceled == 1);
  CHECK(updated == 1);

  // The second button too.
  MessageCenter second;
  ask(second);
  progress(second);
  second.runLeadAction();
  CHECK(edited == 1);
  CHECK(canceled == 1);
}

} // namespace

int simulationProgressCancelTests() {
  failures = 0;
  progressWithCancelTests();
  waitingButtonTests();
  return failures;
}
MITCAD_UNIT_TEST(simulationProgressCancelTests);
