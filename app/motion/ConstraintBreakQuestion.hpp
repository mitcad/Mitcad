// SPDX-License-Identifier: MIT
#pragma once

// Asking before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818, GitHub mitcad/Mitcad#1828;
// app/COMMANDS.md "Asking before moving components off assembly
// constraints"). The model refuses such a change while the window asks
// (`set_constraint_questions`) and keeps the rows for the
// `constraint_question` query; the window then asks once, a Question
// dialog naming each constraint set, row, type and moved component, Cancel
// the default. Continue sends the same change again inside
// `break_constraints`: one undo step with the constraints' usual warnings.

#include <QJsonObject>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// The question, from the `constraint_question` query's answer.
struct ConstraintBreakQuestion {
  // The rows asked about (0: nothing to ask).
  int rows = 0;
  // One line per row, its type by the name the Constraint panels' Type
  // list shows: "Constraint1, row 1 (Align): Second:1".
  QStringList lines;

  bool empty() const { return rows == 0; }
  // The dialog's title, its text, its informative text (the rows, then
  // what Continue does and that Undo takes it back) and the action's word.
  QString title() const;
  QString text() const;
  QString informativeText() const;
  QString continueButton() const;
};

ConstraintBreakQuestion constraintBreakQuestion(const QJsonObject& answer);

// The Question dialog: true for Continue; Cancel (the default and the
// Escape button) or closing it keeps nothing.
bool askConstraintBreak(QWidget* parent, const ConstraintBreakQuestion& question);

} // namespace mitcad
