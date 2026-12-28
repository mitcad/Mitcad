// SPDX-License-Identifier: MIT
// Asking before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818, GitHub mitcad/Mitcad#1828;
// app/COMMANDS.md "Asking before moving components off assembly
// constraints"; motion/ConstraintBreakQuestion.hpp for the dialog).
//
// - The window asks: the model is told so (`set_constraint_questions`), as
//   it is told the Mode, and again for a design read since
//   (followMovementCeiling).
// - Every change the window runs passes runCommand: when the model refuses
//   one because it would move components off rows that hold now, the
//   window reads the rows (`constraint_question`) and asks once, a
//   Question dialog naming each set, row, type and moved component, Cancel
//   the default. Cancel, Escape or closing it keeps nothing: the command
//   counts as cancelled (no error in the band; a command panel stays open
//   with its preview). Continue sends the same command again inside
//   `break_constraints`: kept as one undo step, the constraints warning as
//   before. The Mode and the design policies refuse first: the question
//   never lets through what they refuse.
// - An agent's request (MCP) is not interactive: it is kept without asking,
//   as before, the constraints warning in the timeline.
#include "MainWindow.hpp"

#include <exception>

#include <QJsonObject>
#include <QtLogging>

#include "framework/Json.hpp"
#include "mcp/LogNames.hpp"
#include "motion/ConstraintBreakQuestion.hpp"

namespace mitcad {

void MainWindow::tellConstraintQuestions() {
  try {
    command({{QStringLiteral("cmd"), QStringLiteral("set_constraint_questions")}, {QStringLiteral("ask"), true}});
    qDebug().noquote() << QStringLiteral("Constraint questions: on");
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Constraint questions: the model was not told: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
}

MainWindow::ConstraintAnswer MainWindow::answerConstraintQuestion(const QJsonObject& cmd, QJsonObject& answer,
                                                                  QString& error) {
  if (cmd.value(QStringLiteral("cmd")).toString() == QStringLiteral("break_constraints")) {
    return ConstraintAnswer::NotAsked;
  }
  QJsonObject asked;
  try {
    asked = queryObject({{QStringLiteral("query"), QStringLiteral("constraint_question")}});
  } catch (const std::exception&) {
    return ConstraintAnswer::NotAsked; // the refusal is then said as it is
  }
  const ConstraintBreakQuestion question = constraintBreakQuestion(asked);
  if (question.empty()) {
    return ConstraintAnswer::NotAsked;
  }
  // "Constraint question: Constraint1, row 1 (Align): Second:1", for the
  // UI tests.
  for (const QString& line : question.lines) {
    qInfo().noquote() << QStringLiteral("Constraint question: %1").arg(line);
  }
  bool keep = true;
  if (m_mcpRequestActive) {
    qInfo().noquote() << QStringLiteral("Constraint question: an agent's change, kept without asking");
  } else {
    keep = askConstraintBreak(this, question);
  }
  if (!keep) {
    qInfo().noquote() << QStringLiteral("Constraint question: Cancel, nothing kept");
    return ConstraintAnswer::Declined;
  }
  qInfo().noquote() << QStringLiteral("Constraint question: Continue");
  try {
    answer = command({{QStringLiteral("cmd"), QStringLiteral("break_constraints")}, {QStringLiteral("command"), cmd}});
  } catch (const std::exception& e) {
    error = errorText(e);
    m_lastModelError = modelText(e);
    return ConstraintAnswer::Failed;
  }
  return ConstraintAnswer::Continued;
}

} // namespace mitcad
