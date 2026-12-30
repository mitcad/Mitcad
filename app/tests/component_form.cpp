// SPDX-License-Identifier: MIT
// The forms of configurable designs where they are inserted (mitcad#2691,
// docs/parameter-forms.md places 2 and 3; library/ComponentForm,
// forms/ParameterForm's fx affordance): a synthetic cable box design with
// the options Length (a length) and Lid (a choice of 'flat' and 'hinged')
// and a per-occurrence Label (a text). Checks the form panel's fx button
// and bound field, the values of the form's commands as expressions, Edit
// Options' `form` query, what its edits change, the scope's and the
// per-occurrence options' commands, the per-occurrence fields under a
// heading of their own and the form area's least height, and Insert from
// Library's query and `parameters`. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "forms/FormData.hpp"
#include "forms/ParameterForm.hpp"
#include "library/ComponentForm.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineEdit>
#include <QList>
#include <QStringList>
#include <QToolButton>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "component_form.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// What the form does later (out of a control's own handling) done now.
void settle() {
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::processEvents();
  }
}

QString text(const QJsonValue& json) {
  if (json.isObject()) {
    return QString::fromUtf8(QJsonDocument(json.toObject()).toJson(QJsonDocument::Compact));
  }
  return QString::fromUtf8(QJsonDocument(json.toArray()).toJson(QJsonDocument::Compact));
}

QJsonObject field(const QString& name, const QString& type, const QString& unit, const QString& expression,
                  const QJsonValue& value, const QString& shown, bool option) {
  return QJsonObject{{QStringLiteral("name"), name},
                     {QStringLiteral("label"), QString()},
                     {QStringLiteral("help"), QString()},
                     {QStringLiteral("type"), type},
                     {QStringLiteral("unit"), unit},
                     {QStringLiteral("widget"), QStringLiteral("field")},
                     {QStringLiteral("expression"), expression},
                     {QStringLiteral("value"), value},
                     {QStringLiteral("text"), shown},
                     {QStringLiteral("formula"), QJsonValue(QJsonValue::Null)},
                     {QStringLiteral("overridden"), false},
                     {QStringLiteral("driven"), false},
                     {QStringLiteral("option"), option},
                     {QStringLiteral("restricted_by"), QJsonArray()},
                     {QStringLiteral("visible"), true}};
}

QJsonObject choice(const QString& value, const QString& label) {
  return QJsonObject{{QStringLiteral("value"), value},
                     {QStringLiteral("text"), value},
                     {QStringLiteral("expression"), QStringLiteral("'%1'").arg(value)},
                     {QStringLiteral("label"), label},
                     {QStringLiteral("picture"), QString()}};
}

// The cable box's form as the `form` query with `component` answers it.
QJsonObject cableBox(const QString& length) {
  QJsonObject lengthField = field(QStringLiteral("Length"), QStringLiteral("number"), QStringLiteral("mm"),
                                  length, 0.0, length, true);
  lengthField.insert(QStringLiteral("allowed"), QJsonObject{{QStringLiteral("min"), 80},
                                                            {QStringLiteral("max"), 200},
                                                            {QStringLiteral("step"), 10}});
  QJsonObject lid = field(QStringLiteral("Lid"), QStringLiteral("choice"), QStringLiteral("Text"),
                          QStringLiteral("'flat'"), QStringLiteral("flat"), QStringLiteral("flat"), true);
  lid.insert(QStringLiteral("widget"), QStringLiteral("dropdown"));
  lid.insert(QStringLiteral("allowed"), QJsonArray{choice(QStringLiteral("flat"), QStringLiteral("Flat lid")),
                                                   choice(QStringLiteral("hinged"), QStringLiteral("Hinged lid"))});
  QJsonObject label = field(QStringLiteral("Label"), QStringLiteral("text"), QStringLiteral("Text"),
                            QStringLiteral("'A1'"), QStringLiteral("A1"), QStringLiteral("A1"), false);
  label.insert(QStringLiteral("per_occurrence"), true);
  return QJsonObject{
      {QStringLiteral("fields"), QJsonArray{label}},
      {QStringLiteral("sections"),
       QJsonArray{QJsonObject{{QStringLiteral("group"), QStringLiteral("Size")},
                              {QStringLiteral("label"), QStringLiteral("Size")},
                              {QStringLiteral("help"), QString()},
                              {QStringLiteral("icon"), QString()},
                              {QStringLiteral("collapsed"), false},
                              {QStringLiteral("visible"), true},
                              {QStringLiteral("fields"), QJsonArray{lengthField, lid}},
                              {QStringLiteral("sections"), QJsonArray()}}}},
      {QStringLiteral("rows"), QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Standard")}},
                                          QJsonObject{{QStringLiteral("name"), QStringLiteral("Large")}}}},
      {QStringLiteral("row"), QStringLiteral("Standard")},
      {QStringLiteral("problems"), QJsonArray()}};
}

QJsonObject configure(const QString& name, const QJsonValue& value) {
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("configure")},
                     {QStringLiteral("values"), QJsonObject{{name, value}}}};
}

void readsPerOccurrenceAndExpressions() {
  const forms::Form form = forms::readForm(cableBox(QStringLiteral("120 mm")));
  const forms::Field* length = form.field(QStringLiteral("Length"));
  const forms::Field* lid = form.field(QStringLiteral("Lid"));
  const forms::Field* label = form.field(QStringLiteral("Label"));
  CHECK(length != nullptr && lid != nullptr && label != nullptr);
  if (length == nullptr || lid == nullptr || label == nullptr) {
    return;
  }
  CHECK(label->perOccurrence && !length->perOccurrence);
  CHECK(lid->choices.size() == 2 && lid->choices.at(1).expression == QStringLiteral("'hinged'"));
  CHECK(forms::formLog(form) == QStringLiteral("row Standard; Label = A1 (text, per occurrence); "
                                               "[Size] Length = 120 mm (field), Lid = Flat lid (dropdown)"));
  // The form's values as the expressions a component keeps.
  CHECK(forms::parameterExpression(*lid, QStringLiteral("hinged")) == QJsonValue(QStringLiteral("'hinged'")));
  CHECK(forms::parameterExpression(*label, QStringLiteral("It's B")) == QJsonValue(QStringLiteral("'It''s B'")));
  CHECK(forms::parameterExpression(*length, QStringLiteral("150 mm")) == QJsonValue(QStringLiteral("150 mm")));
  CHECK(forms::parameterExpression(*length, QJsonValue(QJsonValue::Null)).isNull());
  forms::Field holes;
  holes.type = QStringLiteral("boolean");
  CHECK(forms::parameterExpression(holes, true) == QJsonValue(QStringLiteral("1")));
  CHECK(forms::parameterExpression(holes, false) == QJsonValue(QStringLiteral("0")));
  forms::Field count;
  count.type = QStringLiteral("integer");
  CHECK(forms::parameterExpression(count, 3.0) == QJsonValue(QStringLiteral("3")));
  CHECK(forms::quotedText(QStringLiteral("Oak")) == QStringLiteral("'Oak'"));
}

void fxAffordance() {
  QVector<QJsonObject> sent;
  QStringList edited;
  QStringList editors;
  ParameterForm form([&sent](const QJsonObject& command) { sent << command; });
  form.setBindable([](const forms::Field& field) { return field.option; });
  form.setBindingEditor([&editors](QLineEdit* edit, const forms::Field& field) {
    editors << QStringLiteral("%1: %2").arg(field.name, edit->text());
  });
  QObject::connect(&form, &ParameterForm::bindingEdited, &form,
                   [&edited](const QString& name, const QString& expression) {
                     edited << QStringLiteral("%1 = %2").arg(name, expression);
                   });
  form.resize(480, 360);
  form.setForm(cableBox(QStringLiteral("120 mm")));

  // An fx button on the options; the room kept, hidden, on the others.
  auto* lengthFx = qobject_cast<QToolButton*>(form.bindButton(QStringLiteral("Length")));
  auto* labelFx = qobject_cast<QToolButton*>(form.bindButton(QStringLiteral("Label")));
  CHECK(lengthFx != nullptr && labelFx != nullptr);
  if (lengthFx == nullptr || labelFx == nullptr) {
    return;
  }
  CHECK(lengthFx->isVisibleTo(&form) && !lengthFx->isChecked() && lengthFx->text() == QStringLiteral("fx"));
  CHECK(!labelFx->isVisibleTo(&form));
  CHECK(form.focusOrder().contains(lengthFx) && !form.focusOrder().contains(labelFx));
  // A form without the affordance has no fx buttons at all.
  ParameterForm plain([](const QJsonObject&) {});
  plain.setForm(cableBox(QStringLiteral("120 mm")));
  CHECK(plain.bindButton(QStringLiteral("Length")) == nullptr);

  // Bound: the expression in a field of the bound style, fx checked.
  form.setBindings({{QStringLiteral("Length"), QStringLiteral("Shelf_W - 20 mm")}});
  form.setForm(cableBox(QStringLiteral("Shelf_W - 20 mm")));
  auto* bound = qobject_cast<QLineEdit*>(form.control(QStringLiteral("Length")));
  CHECK(bound != nullptr);
  if (bound == nullptr) {
    return;
  }
  CHECK(bound->text() == QStringLiteral("Shelf_W - 20 mm"));
  CHECK(editors == QStringList{QStringLiteral("Length: Shelf_W - 20 mm")});
  lengthFx = qobject_cast<QToolButton*>(form.bindButton(QStringLiteral("Length")));
  CHECK(lengthFx != nullptr && lengthFx->isChecked());
  CHECK(forms::formLog(form.form()).contains(QStringLiteral("Length = Shelf_W - 20 mm (field, bound)")));
  // Its edit gives the new expression and sends no command.
  bound->setText(QStringLiteral("Shelf_W / 2"));
  bound->setModified(true);
  emit bound->editingFinished();
  CHECK(edited == QStringList{QStringLiteral("Length = Shelf_W / 2")});
  emit bound->editingFinished(); // given already: not again
  CHECK(edited.size() == 1);
  CHECK(sent.isEmpty());
  // fx on a bound field unbinds it.
  if (lengthFx != nullptr) {
    lengthFx->click();
  }
  CHECK(edited.size() == 2 && edited.last() == QStringLiteral("Length = "));

  // Unbound again: fx turns the field into a binding's field with its
  // value; left unchanged, the control comes back.
  form.setBindings({});
  form.setForm(cableBox(QStringLiteral("120 mm")));
  lengthFx = qobject_cast<QToolButton*>(form.bindButton(QStringLiteral("Length")));
  CHECK(lengthFx != nullptr && !lengthFx->isChecked());
  if (lengthFx != nullptr) {
    lengthFx->click();
  }
  settle();
  auto* starting = qobject_cast<QLineEdit*>(form.control(QStringLiteral("Length")));
  CHECK(starting != nullptr && starting->text() == QStringLiteral("120 mm"));
  CHECK(forms::formLog(form.form()).contains(QStringLiteral("Length = 120 mm (field, bound)")));
  if (starting != nullptr) {
    emit starting->editingFinished();
  }
  settle();
  CHECK(!forms::formLog(form.form()).contains(QStringLiteral("bound")));
  CHECK(edited.size() == 2);
  CHECK(sent.isEmpty());
}

// A form answer's `moves`: Length 150 mm and Lid hinged moved by a closed
// table to 120 mm and flat (mitcad#6281).
QJsonArray movedOptions() {
  return {QJsonObject{{QStringLiteral("option"), QStringLiteral("Length")},
                      {QStringLiteral("to_expression"), QStringLiteral("120 mm")}},
          QJsonObject{{QStringLiteral("option"), QStringLiteral("Lid")},
                      {QStringLiteral("to_expression"), QStringLiteral("'flat'")}}};
}

void editOptionsCommands() {
  const forms::Form form = forms::readForm(cableBox(QStringLiteral("120 mm")));
  componentform::ComponentEdit edit;
  edit.component = QStringLiteral("C3");
  edit.occurrence = QStringLiteral("O7");
  edit.occurrences = 3;
  edit.startConfig = QStringLiteral("Standard");
  edit.own = {{QStringLiteral("Length"), QStringLiteral("120 mm")}, {QStringLiteral("Lid"), QStringLiteral("'flat'")}};
  edit.now = edit.own;
  edit.perOccurrence = componentform::perOccurrenceFields(form);
  CHECK(edit.perOccurrence == QStringList{QStringLiteral("Label")});

  // The component's own values while nothing is tried.
  CHECK(text(componentform::formQuery(edit)) == QStringLiteral(R"({"component":"C3","query":"form"})"));
  CHECK(componentform::commands(edit).isEmpty());
  CHECK(componentform::summary(edit) == QStringLiteral("no change"));

  // Values tried: the query takes them as the component's parameters.
  CHECK(componentform::take(edit, form, configure(QStringLiteral("Length"), QStringLiteral("150 mm"))));
  CHECK(componentform::take(edit, form, configure(QStringLiteral("Lid"), QStringLiteral("hinged"))));
  CHECK(text(componentform::formQuery(edit)) ==
        QStringLiteral(R"({"component":"C3","parameters":{"Length":"150 mm","Lid":"'hinged'"},"query":"form"})"));
  CHECK(text(componentform::commands(edit)) ==
        QStringLiteral(R"([{"cmd":"set_component_parameters","component":"C3",)"
                       R"("parameters":{"Length":"150 mm","Lid":"'hinged'"}}])"));
  CHECK(componentform::summary(edit) == QStringLiteral("Length = 150 mm, Lid = 'hinged'"));

  // Only this occurrence of three: `occurrence` with the same values.
  edit.onlyThis = true;
  CHECK(text(componentform::commands(edit)) ==
        QStringLiteral(R"([{"cmd":"set_component_parameters","component":"C3","occurrence":"O7",)"
                       R"("parameters":{"Length":"150 mm","Lid":"'hinged'"}}])"));
  CHECK(componentform::summary(edit) == QStringLiteral("Length = 150 mm, Lid = 'hinged' (only O7)"));
  edit.occurrences = 1; // one occurrence: no scope
  CHECK(!componentform::commands(edit).at(0).toObject().contains(QStringLiteral("occurrence")));
  edit.occurrences = 3;
  edit.onlyThis = false;

  // A per-occurrence value: its own command, after the component's.
  CHECK(componentform::take(edit, form, configure(QStringLiteral("Label"), QStringLiteral("B2"))));
  const QJsonArray both = componentform::commands(edit);
  CHECK(both.size() == 2);
  CHECK(text(both.at(1)) == QStringLiteral(R"({"cmd":"set_occurrence_parameters","occurrence":"O7",)"
                                            R"("parameters":{"Label":"'B2'"}})"));
  CHECK(!both.at(0).toObject().value(QStringLiteral("parameters")).toObject().contains(QStringLiteral("Label")));
  // The query names the occurrence when asked, with the tried label.
  edit.askOccurrence = true;
  const QJsonObject asked = componentform::formQuery(edit);
  CHECK(asked.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O7"));
  CHECK(asked.value(QStringLiteral("parameters")).toObject().value(QStringLiteral("Label")).toString() ==
        QStringLiteral("'B2'"));

  // Bound to the parent's parameters by fx: a formula; a constant there
  // chooses the value; empty drops it, so that the row's holds.
  componentform::bind(edit, QStringLiteral("Length"), QStringLiteral("Shelf_W - 2 * Wall"));
  CHECK(componentform::bindings(edit) ==
        (QHash<QString, QString>{{QStringLiteral("Length"), QStringLiteral("Shelf_W - 2 * Wall")}}));
  componentform::bind(edit, QStringLiteral("Lid"), QStringLiteral("'flat'"));
  CHECK(!componentform::bindings(edit).contains(QStringLiteral("Lid")));
  CHECK(text(componentform::commands(edit).at(0)) ==
        QStringLiteral(R"({"cmd":"set_component_parameters","component":"C3",)"
                       R"("parameters":{"Length":"Shelf_W - 2 * Wall"}})"));

  // Another row: its values, but for the bound option; the constants
  // dropped (null).
  CHECK(componentform::take(edit, form,
                            QJsonObject{{QStringLiteral("cmd"), QStringLiteral("apply_configuration")},
                                        {QStringLiteral("name"), QStringLiteral("Large")}}));
  CHECK(edit.config == QStringLiteral("Large"));
  CHECK(text(componentform::commands(edit).at(0)) ==
        QStringLiteral(R"({"cmd":"set_component_parameters","component":"C3","config":"Large",)"
                       R"("parameters":{"Length":"Shelf_W - 2 * Wall","Lid":null}})"));
  CHECK(componentform::formQuery(edit).value(QStringLiteral("config")).toString() == QStringLiteral("Large"));
  // Its own row again: its own values, the binding kept.
  CHECK(componentform::take(edit, form,
                            QJsonObject{{QStringLiteral("cmd"), QStringLiteral("apply_configuration")},
                                        {QStringLiteral("name"), QStringLiteral("Standard")}}));
  CHECK(edit.config.isEmpty());
  CHECK(edit.now.value(QStringLiteral("Lid")).toString() == QStringLiteral("'flat'"));
  CHECK(edit.now.value(QStringLiteral("Length")).toString() == QStringLiteral("Shelf_W - 2 * Wall"));
  // A reset drops the value.
  CHECK(componentform::take(edit, form, configure(QStringLiteral("Length"), QJsonValue(QJsonValue::Null))));
  CHECK(componentform::commands(edit).at(0).toObject().value(QStringLiteral("parameters")).toObject().value(
            QStringLiteral("Length")) == QJsonValue(QJsonValue::Null));
  // The constants the rules moved are the ones tried, a formula stays
  // (mitcad#6281).
  componentform::ComponentEdit moved;
  moved.now = {{QStringLiteral("Length"), QStringLiteral("Shelf_W - 2 * Wall")},
               {QStringLiteral("Lid"), QStringLiteral("'hinged'")}};
  componentform::takeMoves(moved, QJsonObject{{QStringLiteral("moves"), movedOptions()}});
  CHECK(text(moved.now) == QStringLiteral(R"({"Length":"Shelf_W - 2 * Wall","Lid":"'flat'"})"));
  // Another command is not the form's.
  CHECK(!componentform::take(edit, form, QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_parameter")}}));

  CHECK(componentform::allOccurrencesText(3) == QStringLiteral("All 3 occurrences"));
  // Only the occurrence by its name as its Browser row shows it.
  CHECK(componentform::onlyThisOccurrenceText(QStringLiteral("Cable box:1")) == QStringLiteral("Only Cable box:1"));
  CHECK(componentform::onlyThisOccurrenceText() == QStringLiteral("Only this occurrence"));
}

// Edit Options' per-occurrence fields under a heading of their own that
// names the occurrence, the sections they leave empty gone; the form's
// scroll area keeps the Row drop-down and three field rows in sight.
void occurrenceSection() {
  const QString heading = componentform::thisOccurrenceText(QStringLiteral("Cable box:1"));
  CHECK(heading == QStringLiteral("This occurrence (Cable box:1)"));
  CHECK(componentform::thisOccurrenceText(QString()) == QStringLiteral("This occurrence"));
  const QJsonObject answer = cableBox(QStringLiteral("120 mm"));
  // Label, a field of no group, goes to the section at the end.
  const forms::Form form = forms::readForm(componentform::withOccurrenceSection(answer, heading));
  CHECK(form.fields.isEmpty() && form.sections.size() == 2);
  if (form.sections.size() == 2) {
    CHECK(form.sections.at(0).group == QStringLiteral("Size") && form.sections.at(0).fields.size() == 2);
    CHECK(form.sections.at(1).group == componentform::occurrenceSectionGroup());
    CHECK(form.sections.at(1).shownLabel() == heading && form.sections.at(1).visible);
    CHECK(form.sections.at(1).fields.size() == 1 &&
          form.sections.at(1).fields.at(0).name == QStringLiteral("Label"));
  }
  CHECK(componentform::perOccurrenceFields(form) == QStringList{QStringLiteral("Label")});
  CHECK(form.row == QStringLiteral("Standard") && form.rows.size() == 2);
  // Without a heading (no occurrence), or without per-occurrence fields,
  // the form as it is.
  CHECK(componentform::withOccurrenceSection(answer, QString()) == answer);
  QJsonObject plain = answer;
  plain.insert(QStringLiteral("fields"), QJsonArray());
  CHECK(componentform::withOccurrenceSection(plain, heading) == plain);
  // Label in a section of its own (Marking): that section goes, the
  // others keep their order.
  QJsonObject marked = answer;
  QJsonArray sections = answer.value(QStringLiteral("sections")).toArray();
  QJsonObject marking = sections.at(0).toObject();
  marking.insert(QStringLiteral("group"), QStringLiteral("Marking"));
  marking.insert(QStringLiteral("label"), QStringLiteral("Marking"));
  marking.insert(QStringLiteral("fields"), answer.value(QStringLiteral("fields")).toArray());
  sections.append(marking);
  marked.insert(QStringLiteral("sections"), sections);
  marked.insert(QStringLiteral("fields"), QJsonArray());
  const forms::Form moved = forms::readForm(componentform::withOccurrenceSection(marked, heading));
  CHECK(forms::formLog(moved) == QStringLiteral("row Standard; [Size] Length = 120 mm (field), Lid = Flat lid "
                                                "(dropdown); [(occurrence)] Label = A1 (text, per occurrence)"));
  // The form panel shows it as a section.
  ParameterForm panel([](const QJsonObject&) {});
  panel.setForm(componentform::withOccurrenceSection(marked, heading));
  CHECK(panel.section(componentform::occurrenceSectionGroup()) != nullptr);
  CHECK(panel.section(QStringLiteral("Marking")) == nullptr);
  CHECK(panel.control(QStringLiteral("Label")) != nullptr);

  // The least height: four rows (the Row drop-down and three fields) and a
  // heading; a lower form whole.
  CHECK(componentform::kFormRowsInSight == 4);
  CHECK(componentform::formAreaMinimumHeight(1000, 32, 20) == 4 * 32 + 20);
  CHECK(componentform::formAreaMinimumHeight(90, 32, 20) == 90);
  // With the scope's row above them (Apply to), one row more.
  CHECK(componentform::formAreaMinimumHeight(1000, 32, 20, 1) == 5 * 32 + 20);
  // From the laid-out rows: the scope (two choices one under the other),
  // the Row drop-down, then Length and Lid with their fx buttons a little
  // higher, a heading, Label: five rows end at Label's bottom, whole.
  const QList<int> bottoms{60, 98, 160, 157, 198, 195, 270};
  CHECK(componentform::wholeRowsHeight(bottoms, 5, 1000, 4) == 274);
  CHECK(componentform::wholeRowsHeight(bottoms, 4, 1000, 4) == 202);
  // Fewer rows than asked, or a lower form: the whole form.
  CHECK(componentform::wholeRowsHeight(bottoms, 6, 300, 4) == 300);
  CHECK(componentform::wholeRowsHeight(bottoms, 5, 250, 4) == 250);
}

void insertFromLibrary() {
  componentform::LibraryEdit edit;
  edit.library = {{QStringLiteral("id"), QStringLiteral("test-forms")},
                  {QStringLiteral("url"), QStringLiteral("/somewhere/test-forms")},
                  {QStringLiteral("rev"), QStringLiteral("abc123")},
                  {QStringLiteral("component"), QStringLiteral("cable-box")}};
  CHECK(text(componentform::libraryFormQuery(edit)) ==
        QStringLiteral(R"({"library":{"component":"cable-box","id":"test-forms","rev":"abc123"},)"
                       R"("query":"form","values":{}})"));
  CHECK(componentform::take(edit, configure(QStringLiteral("Length"), QStringLiteral("150 mm"))));
  CHECK(componentform::take(edit, configure(QStringLiteral("Lid"), QStringLiteral("hinged"))));
  CHECK(text(componentform::libraryFormQuery(edit).value(QStringLiteral("values"))) ==
        QStringLiteral(R"({"Length":"150 mm","Lid":"hinged"})"));
  forms::Form form = forms::readForm(cableBox(QStringLiteral("150 mm")));
  CHECK(text(componentform::insertParameters(edit, form)) == QStringLiteral(R"({"Length":"150 mm","Lid":"'hinged'"})"));
  // With the form shown, the query's values are those constants too: the
  // model reads them as expressions, a choice's text quoted (mitcad#2778).
  CHECK(text(componentform::libraryFormQuery(edit, &form).value(QStringLiteral("values"))) ==
        QStringLiteral(R"({"Length":"150 mm","Lid":"'hinged'"})"));
  // The row the values match, else the one chosen.
  CHECK(componentform::insertConfig(edit, form) == QStringLiteral("Standard"));
  form.row.clear();
  CHECK(componentform::insertConfig(edit, form).isEmpty());
  CHECK(componentform::take(edit, QJsonObject{{QStringLiteral("cmd"), QStringLiteral("apply_configuration")},
                                              {QStringLiteral("name"), QStringLiteral("Large")}}));
  CHECK(edit.values.isEmpty() && edit.config == QStringLiteral("Large"));
  CHECK(componentform::insertConfig(edit, form) == QStringLiteral("Large"));
  CHECK(componentform::libraryFormQuery(edit).value(QStringLiteral("library")).toObject().value(
            QStringLiteral("config")) == QJsonValue(QStringLiteral("Large")));
  // The size named by a standard of its row (mitcad#7833): the form is asked
  // for again with it, and only once when it stays or there is none.
  QStringList asked;
  const auto answer = [&asked](const QJsonObject& query) {
    asked << query.value(QStringLiteral("library")).toObject().value(QStringLiteral("standard")).toString();
    return cableBox(QStringLiteral("150 mm"));
  };
  componentform::LibraryEdit named = edit;
  const auto jis = [](const QString& row) {
    return row == QStringLiteral("Standard") ? QStringLiteral("JIS 1") : QString();
  };
  componentform::askForm(named, nullptr, answer, jis);
  componentform::askForm(named, nullptr, answer, jis);
  CHECK(asked == (QStringList{QString(), QStringLiteral("JIS 1"), QStringLiteral("JIS 1")}));
  asked.clear();
  componentform::askForm(named, nullptr, answer, [](const QString&) { return QString(); });
  CHECK(asked == (QStringList{QStringLiteral("JIS 1"), QString()}));
  // A form read has its own `error` (null, or a text): no failure; a
  // refused query is {"error": {"message"}}.
  CHECK(!componentform::failed(QJsonObject{{QStringLiteral("error"), QJsonValue(QJsonValue::Null)}}));
  CHECK(!componentform::failed(QJsonObject{{QStringLiteral("error"), QStringLiteral("the rule Wide box")}}));
  const QJsonObject refused{
      {QStringLiteral("error"), QJsonObject{{QStringLiteral("message"), QStringLiteral("no such library")}}}};
  CHECK(componentform::failed(refused) && componentform::failure(refused) == QStringLiteral("no such library"));
  // The values the rules moved are the ones tried, so that Insert sends
  // what the form shows (mitcad#6281): a text as the form's, a number with
  // its unit; an option not tried stays its row's.
  componentform::LibraryEdit moved;
  moved.values = {{QStringLiteral("Length"), QStringLiteral("150 mm")},
                  {QStringLiteral("Lid"), QStringLiteral("hinged")}};
  QJsonObject after = cableBox(QStringLiteral("120 mm"));
  after.insert(QStringLiteral("moves"), movedOptions());
  componentform::takeMoves(moved, after);
  CHECK(text(moved.values) == QStringLiteral(R"({"Length":"120 mm","Lid":"flat"})"));
  CHECK(text(componentform::insertParameters(moved, forms::readForm(after))) ==
        QStringLiteral(R"({"Length":"120 mm","Lid":"'flat'"})"));
  moved.values = QJsonObject{{QStringLiteral("Lid"), QStringLiteral("flat")}};
  componentform::takeMoves(moved, after);
  CHECK(!moved.values.contains(QStringLiteral("Length")));
  // A reset drops a value tried.
  CHECK(componentform::take(edit, configure(QStringLiteral("Length"), QStringLiteral("90 mm"))));
  CHECK(componentform::take(edit, configure(QStringLiteral("Length"), QJsonValue(QJsonValue::Null))));
  CHECK(edit.values.isEmpty());
}

} // namespace

int componentFormTests() {
  failures = 0;
  readsPerOccurrenceAndExpressions();
  fxAffordance();
  editOptionsCommands();
  occurrenceSection();
  insertFromLibrary();
  return failures;
}
MITCAD_UNIT_TEST(componentFormTests);
