// SPDX-License-Identifier: MIT
// A configuration rule that warns without refusing (mitcad#2691,
// docs/configurations.md "Rules"): the rule editor's warn block (its JSON
// `{"warn": message}`, its palette entry among the Actions and its text
// line `then warn: <message>`, read and printed back as they were) and
// the form panel's warning notice under the fields, on a cable box whose
// thin wall is allowed with a warning. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "configurations/RuleBlocks.hpp"
#include "forms/FormData.hpp"
#include "forms/ParameterForm.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLayout>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "rule_warnings.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kThin = QStringLiteral("a wall this thin may break when the box is opened");

QJsonObject thinWallRule() {
  return QJsonObject{{QStringLiteral("name"), QStringLiteral("Thin wall")},
                     {QStringLiteral("when"), QStringLiteral("Thickness < 1 mm")},
                     {QStringLiteral("then"), QJsonArray{QJsonObject{{QStringLiteral("warn"), kThin}}}}};
}

// The warn block: read from the rule's JSON and written back as it was,
// shown and read as text, and made from the palette.
void ruleBlockTests() {
  using namespace mitcad::rules;
  const QJsonObject original = thinWallRule();
  const Rule rule = ruleFromJson(original);
  CHECK(rule.then.size() == 1);
  if (rule.then.size() != 1) {
    return;
  }
  CHECK(rule.then.front().kind == BlockKind::Warn);
  CHECK(rule.then.front().message == kThin);
  CHECK(isComplete(rule));
  CHECK(ruleToJson(rule) == original);
  CHECK(actionText(rule.then.front()) == QStringLiteral("warn: %1").arg(kThin));
  const QStringList lines = ruleText(rule);
  CHECK(lines == QStringList({QStringLiteral("when Thickness < 1 mm"), QStringLiteral("then warn: %1").arg(kThin)}));

  // The text read over the rule itself changes nothing; read afresh, it
  // is a warn block with the message, printed as the same lines.
  const QString text = lines.join(QLatin1Char('\n'));
  Rule same;
  TextProblem problem;
  CHECK(ruleFromText(text, rule, {}, &same, &problem));
  CHECK(ruleToJson(same) == original);
  Rule base;
  base.name = QStringLiteral("Thin wall");
  Rule fresh;
  CHECK(ruleFromText(text, base, {}, &fresh, &problem));
  CHECK(fresh.then.size() == 1 && fresh.then.front().kind == BlockKind::Warn &&
        fresh.then.front().message == kThin);
  CHECK(ruleText(fresh) == lines);
  CHECK(ruleToJson(fresh).value(QStringLiteral("then")) ==
        QJsonValue(QJsonArray{QJsonObject{{QStringLiteral("warn"), kThin}}}));
  // Written without its colon it reads the same.
  Rule plain;
  CHECK(ruleFromText(QStringLiteral("when Thickness < 1 mm\nthen warn %1").arg(kThin), base, {}, &plain, &problem));
  CHECK(plain.then.size() == 1 && plain.then.front().kind == BlockKind::Warn &&
        plain.then.front().message == kThin);
  // In an else too.
  Rule otherwise;
  CHECK(ruleFromText(QStringLiteral("when Thickness >= 1 mm\nthen nothing\nelse warn: %1").arg(kThin), base, {},
                     &otherwise, &problem));
  CHECK(otherwise.hasElse && otherwise.otherwise.size() == 1 &&
        otherwise.otherwise.front().kind == BlockKind::Warn);

  // An action, listed under the palette's own Warnings heading (apart from
  // the actions that take values away), with a tooltip of its own.
  CHECK(isAction(BlockKind::Warn) && !isValue(BlockKind::Warn));
  CHECK(groupOf(BlockKind::Warn) == QStringLiteral("Actions"));
  CHECK(kindLabel(BlockKind::Warn) == QStringLiteral("warn"));
  bool listed = false;
  for (const PaletteEntry& entry : paletteEntries()) {
    if (entry.id == QStringLiteral("warn")) {
      listed = entry.group == QStringLiteral("Warnings") && entry.label == QStringLiteral("warn") &&
               !entry.tip.isEmpty();
    }
  }
  CHECK(listed);
  Block made = newBlock(QStringLiteral("warn"));
  CHECK(made.kind == BlockKind::Warn && made.message.isEmpty() && isComplete(made));
  made.message = kThin;
  Rule built;
  built.name = QStringLiteral("Thin wall");
  built.hasWhen = true;
  built.when = parseExpression(QStringLiteral("Thickness < 1 mm"));
  built.then.push_back(made);
  CHECK(ruleToJson(built) == original);
}

QJsonObject thicknessField(const QJsonArray& warnings) {
  return QJsonObject{{QStringLiteral("name"), QStringLiteral("Thickness")},
                     {QStringLiteral("label"), QString()},
                     {QStringLiteral("help"), QString()},
                     {QStringLiteral("type"), QStringLiteral("number")},
                     {QStringLiteral("unit"), QStringLiteral("mm")},
                     {QStringLiteral("widget"), QStringLiteral("field")},
                     {QStringLiteral("expression"), QStringLiteral("0.8 mm")},
                     {QStringLiteral("value"), 0.8},
                     {QStringLiteral("text"), QStringLiteral("0.8 mm")},
                     {QStringLiteral("formula"), QJsonValue(QJsonValue::Null)},
                     {QStringLiteral("overridden"), false},
                     {QStringLiteral("driven"), false},
                     {QStringLiteral("option"), true},
                     {QStringLiteral("allowed"), QJsonObject{{QStringLiteral("min"), 0.4},
                                                             {QStringLiteral("max"), 3.0},
                                                             {QStringLiteral("step"), QJsonValue(QJsonValue::Null)}}},
                     {QStringLiteral("restricted_by"), QJsonArray()},
                     {QStringLiteral("visible"), true},
                     {QStringLiteral("warnings"), warnings}};
}

// The cable box's form as the `form` query gives it, warned or not.
QJsonObject cableBoxForm(bool thin) {
  const QJsonArray fieldWarnings = thin ? QJsonArray{kThin} : QJsonArray();
  QJsonArray warnings;
  if (thin) {
    warnings << QJsonObject{{QStringLiteral("rule"), QStringLiteral("Thin wall")},
                            {QStringLiteral("message"), kThin},
                            {QStringLiteral("text"), QStringLiteral("the rule Thin wall: %1").arg(kThin)},
                            {QStringLiteral("parameters"), QJsonArray{QStringLiteral("Thickness")}}};
  }
  return QJsonObject{{QStringLiteral("fields"), QJsonArray{thicknessField(fieldWarnings)}},
                     {QStringLiteral("sections"), QJsonArray()},
                     {QStringLiteral("rows"), QJsonArray()},
                     {QStringLiteral("row"), QJsonValue(QJsonValue::Null)},
                     {QStringLiteral("problems"), QJsonArray()},
                     {QStringLiteral("warnings"), warnings}};
}

// The form panel shows the warnings under the fields as a Warning notice,
// apart from the problems and from the last edit's notice.
void formWarningTests() {
  const forms::Form data = forms::readForm(cableBoxForm(true));
  CHECK(data.warnings == QStringList{kThin});
  CHECK(data.problems.isEmpty());
  const forms::Field* thickness = data.field(QStringLiteral("Thickness"));
  CHECK(thickness != nullptr && thickness->warnings == QStringList{kThin});
  CHECK(forms::readForm(cableBoxForm(false)).warnings.isEmpty());

  ParameterForm form([](const QJsonObject&) {});
  form.resize(400, 300);
  form.setForm(cableBoxForm(true));
  auto* notice = form.findChild<QLabel*>(QStringLiteral("parameterFormWarnings"));
  auto* problems = form.findChild<QLabel*>(QStringLiteral("parameterFormProblems"));
  CHECK(notice != nullptr && problems != nullptr);
  if (notice == nullptr || problems == nullptr) {
    return;
  }
  CHECK(notice->isVisibleTo(&form));
  CHECK(form.warningText() == kThin);
  // The level's word with the message as a sentence (Text style rule 5):
  // capitalized, with its period; the rule's own text in the log.
  CHECK(forms::sentence(kThin) == QStringLiteral("A wall this thin may break when the box is opened."));
  CHECK(forms::sentence(QStringLiteral("Too thin!")) == QStringLiteral("Too thin!"));
  CHECK(forms::sentence(QStringLiteral("  ")).isEmpty());
  CHECK(notice->text().contains(QStringLiteral("Warning:")) && notice->text().contains(forms::sentence(kThin)));
  CHECK(!problems->isVisibleTo(&form));
  CHECK(form.noticeText().isEmpty());
  // Under the fields: after the fields of no group and the sections.
  CHECK(form.fieldRow(QStringLiteral("Thickness")) != nullptr);
  auto* fields = form.findChild<QWidget*>(QStringLiteral("parameterFormFields"));
  auto* sections = form.findChild<QWidget*>(QStringLiteral("parameterFormSections"));
  auto* page = form.findChild<QWidget*>(QStringLiteral("parameterFormPage"));
  CHECK(fields != nullptr && sections != nullptr && page != nullptr && page->layout() != nullptr);
  if (fields != nullptr && sections != nullptr && page != nullptr && page->layout() != nullptr) {
    CHECK(page->layout()->indexOf(notice) > page->layout()->indexOf(fields));
    CHECK(page->layout()->indexOf(notice) > page->layout()->indexOf(sections));
  }
  // The field the warning is about is marked: its label carries the
  // warning's icon and the message (docs/ui-conventions.md, "A parameter
  // form"), and so does its control's tooltip.
  QLabel* label = form.fieldLabel(QStringLiteral("Thickness"));
  QWidget* control = form.control(QStringLiteral("Thickness"));
  CHECK(label != nullptr && control != nullptr);
  const int column = form.labelColumn();
  if (label != nullptr && control != nullptr) {
    CHECK(label->toolTip().contains(forms::sentence(kThin)) && label->toolTip().contains(QStringLiteral("Warning:")));
    CHECK(control->toolTip().contains(forms::sentence(kThin)));
  }
  // Gone with the warning; the label column stays as it was.
  form.setForm(cableBoxForm(false));
  CHECK(!notice->isVisibleTo(&form));
  CHECK(form.warningText().isEmpty());
  CHECK(form.labelColumn() == column);
  if (label != nullptr && control != nullptr) {
    CHECK(!label->toolTip().contains(forms::sentence(kThin)));
    CHECK(control->toolTip().isEmpty());
  }
}

} // namespace

int ruleWarningTests() {
  failures = 0;
  ruleBlockTests();
  formWarningTests();
  return failures;
}
MITCAD_UNIT_TEST(ruleWarningTests);
