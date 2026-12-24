// SPDX-License-Identifier: MIT
#include "ConstraintBreakQuestion.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QMessageBox>
#include <QPushButton>

#include "../commands/ConstraintTypeChoice.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Language.hpp"

namespace mitcad {

ConstraintBreakQuestion constraintBreakQuestion(const QJsonObject& answer) {
  ConstraintBreakQuestion question;
  for (const QJsonValue& value : answer.value(QStringLiteral("breaks")).toArray()) {
    const QJsonObject row = value.toObject();
    QStringList moved;
    for (const QJsonValue& name : row.value(QStringLiteral("occurrences")).toArray()) {
      moved << name.toString();
    }
    // The set by its name, the row by its number and type, the components
    // it would move by their names, as the Timeline and the Browser show
    // them. The query gives the type's stored key; the person reads the
    // name the Type list shows (mitcad#6202).
    const QString type = choiceText(constraintTypeLabel(row.value(QStringLiteral("type")).toString()));
    question.lines << QCoreApplication::translate("ConstraintBreak", "%1, row %2 (%3): %4")
                          .arg(row.value(QStringLiteral("set_name")).toString())
                          .arg(row.value(QStringLiteral("row")).toInt())
                          .arg(type, moved.join(QStringLiteral(", ")));
    ++question.rows;
  }
  return question;
}

QString ConstraintBreakQuestion::title() const {
  return QCoreApplication::translate("ConstraintBreak", "Assembly Constraints");
}

QString ConstraintBreakQuestion::text() const {
  return rows == 1 ? QCoreApplication::translate(
                         "ConstraintBreak", "This change moves a component off an assembly constraint that holds now.")
                   : QCoreApplication::translate(
                         "ConstraintBreak",
                         "This change moves components off %1 rows of assembly constraints that hold now.")
                         .arg(rows);
}

QString ConstraintBreakQuestion::informativeText() const {
  const QString list = lines.join(QLatin1Char('\n'));
  const QString what =
      rows == 1 ? QCoreApplication::translate("ConstraintBreak",
                                              "A constraint does not follow the moves after it: Continue keeps the "
                                              "component where this change puts it, and the constraint warns in the "
                                              "timeline. Undo takes it back.")
                : QCoreApplication::translate("ConstraintBreak",
                                              "A constraint does not follow the moves after it: Continue keeps the "
                                              "components where this change puts them, and the constraints warn in "
                                              "the timeline. Undo takes it back.");
  return QStringLiteral("%1\n\n%2").arg(list, what);
}

QString ConstraintBreakQuestion::continueButton() const {
  return QCoreApplication::translate("ConstraintBreak", "&Continue");
}

bool askConstraintBreak(QWidget* parent, const ConstraintBreakQuestion& question) {
  QMessageBox box(QMessageBox::Question, question.title(), question.text(), QMessageBox::NoButton, parent);
  box.setObjectName(QStringLiteral("constraintBreakQuestion"));
  box.setInformativeText(question.informativeText());
  QPushButton* keep = box.addButton(question.continueButton(), QMessageBox::AcceptRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  // Cancel is the default: Enter keeps nothing, Continue is explicit.
  box.setDefaultButton(cancel);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  return box.clickedButton() == keep;
}

} // namespace mitcad
