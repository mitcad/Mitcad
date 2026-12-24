// SPDX-License-Identifier: MIT
// The question before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818): its texts from the model's
// `constraint_question` answer (the reported case's two sets, one row, no
// rows), each row's type by the name the Type list shows, translated, never
// the stored key (mitcad#6202), and the message box with its buttons,
// Cancel the default and the Escape button, each answer and closing it.
#include "UnitTests.hpp"
#include "commands/ConstraintTypeChoice.hpp"
#include "motion/ConstraintBreakQuestion.hpp"

#include <cstdio>

#include <QApplication>
#include <QCoreApplication>
#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "constraint_break_question.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject row(const QString& set, int number, const QString& moved,
                const QString& type = QStringLiteral("align")) {
  return {{QStringLiteral("set"), QStringLiteral("F7")},
          {QStringLiteral("set_name"), set},
          {QStringLiteral("component"), QStringLiteral("C1")},
          {QStringLiteral("component_name"), QStringLiteral("Frame")},
          {QStringLiteral("row"), number},
          {QStringLiteral("type"), type},
          {QStringLiteral("by"), QStringLiteral("F9")},
          {QStringLiteral("by_name"), QStringLiteral("Move2")},
          {QStringLiteral("occurrences"), QJsonArray{moved}},
          {QStringLiteral("paths"), QJsonArray{QStringLiteral("O3")}}};
}

// The reported case: a Move across both sets' rows.
QJsonObject reported() {
  return {{QStringLiteral("ask"), true},
          {QStringLiteral("breaks"), QJsonArray{row(QStringLiteral("Constraint1"), 1, QStringLiteral("Second:1")),
                                                row(QStringLiteral("Constraint2"), 1, QStringLiteral("Second:1"))}},
          {QStringLiteral("message"),
           QStringLiteral("This change moves components off 2 rows of assembly constraints that hold now.")}};
}

void textTests() {
  const ConstraintBreakQuestion question = constraintBreakQuestion(reported());
  CHECK(!question.empty());
  CHECK(question.rows == 2);
  CHECK(question.lines == QStringList({QStringLiteral("Constraint1, row 1 (Align): Second:1"),
                                       QStringLiteral("Constraint2, row 1 (Align): Second:1")}));
  CHECK(question.title() == QStringLiteral("Assembly Constraints"));
  CHECK(question.text() ==
        QStringLiteral("This change moves components off 2 rows of assembly constraints that hold now."));
  CHECK(question.informativeText() ==
        QStringLiteral("Constraint1, row 1 (Align): Second:1\nConstraint2, row 1 (Align): Second:1\n\n"
                       "A constraint does not follow the moves after it: Continue keeps the components where this "
                       "change puts them, and the constraints warn in the timeline. Undo takes it back."));
  CHECK(question.continueButton() == QStringLiteral("&Continue"));
  // No ids or paths in what a person reads.
  for (const QString& text : {question.text(), question.informativeText()}) {
    CHECK(!text.contains(QStringLiteral("F7")) && !text.contains(QStringLiteral("F9")) &&
          !text.contains(QStringLiteral("O3")) && !text.contains(QStringLiteral("C1")));
  }

  // One row, a nested component by its path of names.
  const ConstraintBreakQuestion one = constraintBreakQuestion(
      {{QStringLiteral("ask"), true},
       {QStringLiteral("breaks"),
        QJsonArray{row(QStringLiteral("Constraint3"), 2, QStringLiteral("Frame:1/Second:1"))}}});
  CHECK(one.rows == 1);
  CHECK(one.lines == QStringList({QStringLiteral("Constraint3, row 2 (Align): Frame:1/Second:1")}));
  CHECK(one.text() == QStringLiteral("This change moves a component off an assembly constraint that holds now."));
  CHECK(one.informativeText().endsWith(QStringLiteral(
      "Continue keeps the component where this change puts it, and the constraint warns in the timeline. Undo "
      "takes it back.")));

  // Nothing asked: no question.
  CHECK(constraintBreakQuestion({{QStringLiteral("ask"), true}, {QStringLiteral("breaks"), QJsonArray{}}}).empty());
  CHECK(constraintBreakQuestion(QJsonObject()).empty());
}

// The line of one row of the type with the stored key `type`.
QString lineOf(const QString& type) {
  const ConstraintBreakQuestion question = constraintBreakQuestion(
      {{QStringLiteral("ask"), true},
       {QStringLiteral("breaks"),
        QJsonArray{row(QStringLiteral("Constraint1"), 1, QStringLiteral("Second:1"), type)}}});
  return question.lines.join(QLatin1Char('\n'));
}

// Each of the six types by the name the Type list shows, in English and in
// Finnish (mitcad#6202).
void typeTests() {
  const struct {
    const char* key;
    const char* name;
  } types[] = {{"align", "Align"},     {"angle", "Angle"},   {"center", "Center"},
               {"tangent", "Tangent"}, {"insert", "Insert"}, {"insert_axis", "Insert (Axis)"}};
  // The Type list's own table has these six and no other.
  CHECK(cmd::constraintTypes().size() == 6);
  for (const auto& type : types) {
    CHECK(lineOf(QString::fromLatin1(type.key)) ==
          QStringLiteral("Constraint1, row 1 (%1): Second:1").arg(QString::fromLatin1(type.name)));
  }

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  QTranslator finnish;
  CHECK(finnish.load(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR)).filePath(QStringLiteral("mitcad_fi.qm"))));
  CHECK(QCoreApplication::installTranslator(&finnish));
  for (const auto& type : types) {
    // The catalogue's own text, not a literal here (the public tree
    // carries English only).
    const QString shown = QCoreApplication::translate("Choice", type.name);
    CHECK(shown != QString::fromLatin1(type.name));
    const QString line = lineOf(QString::fromLatin1(type.key));
    CHECK(line.contains(QStringLiteral("(%1)").arg(shown)));
    CHECK(!line.contains(QStringLiteral("(%1)").arg(QString::fromLatin1(type.name))));
    CHECK(!line.contains(QStringLiteral("(%1)").arg(QString::fromLatin1(type.key))));
  }
  QCoreApplication::removeTranslator(&finnish);
#endif
}

// The message box: its texts, Cancel the default and the Escape button, and
// the answers.
void dialogTests() {
  const ConstraintBreakQuestion question = constraintBreakQuestion(reported());
  enum class Answer { Continue, Cancel, Escape, Close };
  const auto answerWith = [&question](Answer answer) {
    bool seen = false;
    QTimer::singleShot(0, [&seen, &question, answer] {
      auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
      CHECK(box != nullptr);
      if (box == nullptr) {
        return;
      }
      seen = true;
      CHECK(box->objectName() == QStringLiteral("constraintBreakQuestion"));
#ifndef Q_OS_MACOS
      CHECK(box->windowTitle() == QStringLiteral("Assembly Constraints"));
#endif
      CHECK(box->icon() == QMessageBox::Question);
      CHECK(box->text() == question.text());
      CHECK(box->informativeText() == question.informativeText());
      QPushButton* keep = nullptr;
      for (QAbstractButton* button : box->buttons()) {
        if (button->text() == QStringLiteral("&Continue")) {
          keep = qobject_cast<QPushButton*>(button);
        }
      }
      auto* cancel = qobject_cast<QPushButton*>(box->button(QMessageBox::Cancel));
      CHECK(keep != nullptr && cancel != nullptr);
      CHECK(box->buttons().size() == 2);
      CHECK(box->defaultButton() == cancel);
      CHECK(box->escapeButton() == cancel);
      switch (answer) {
      case Answer::Continue:
        if (keep != nullptr) {
          keep->click();
        }
        break;
      case Answer::Cancel:
        if (cancel != nullptr) {
          cancel->click();
        }
        break;
      case Answer::Escape:
        // What Escape presses.
        if (QAbstractButton* escape = box->escapeButton()) {
          escape->click();
        }
        break;
      case Answer::Close:
        box->reject();
        break;
      }
      if (box->isVisible()) {
        box->reject();
      }
    });
    const bool kept = askConstraintBreak(nullptr, question);
    CHECK(seen);
    return kept;
  };
  CHECK(answerWith(Answer::Continue));
  CHECK(!answerWith(Answer::Cancel));
  CHECK(!answerWith(Answer::Escape));
  CHECK(!answerWith(Answer::Close));
}

} // namespace

int constraintBreakQuestionTests() {
  failures = 0;
  textTests();
  typeTests();
  dialogTests();
  return failures;
}
MITCAD_UNIT_TEST(constraintBreakQuestionTests);
