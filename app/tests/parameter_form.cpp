// SPDX-License-Identifier: MIT
// The form panel (forms/FormData, forms/ParameterForm; mitcad#2691,
// docs/parameter-forms.md) built from a synthetic `form` query of a shelf
// bracket: a Size section with Width (an integer, 1 to 8) and Finish (a
// choice with labels), a Holes section with Holes (a boolean) and Hole_D
// (a length shown only while Holes is on, overriding its formula). Checks
// the form read from the JSON and its log line, the controls by type and
// widget, the help, the reset button, a hidden field, the controls kept
// when the form is read again, the `configure` command each edit sends,
// the rows' drop-down and the notice; the layout (one label column for the
// whole form at every depth, one width for every control that a hidden
// field does not change, the reset button before the help mark, the
// form's width at most ParameterForm::kWidth at the left), the compact
// form of the Published Parameters card (the labels, the choices' labels
// and the widgets the form shows, a long label above its control) and a
// narrow tool card's (mitcad#2868: the label column at most 45 % of it,
// every value whole, a label longer than the card elided with its text
// in its tooltip), and a storage bin's form in the rooms of a look review
// (mitcad#5566: a tool card, a Docked card, the Configuration panel,
// Insert from Library and a wide dialog: no label elided with room left,
// no value cut, each section's rows laid out alike, none stacked in the
// wide dialog). On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "forms/FormData.hpp"
#include "forms/ParameterForm.hpp"
#include "framework/UiSizes.hpp"

#include <cstdio>
#include <optional>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QSlider>
#include <QSpinBox>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionComboBox>
#include <QStyleOptionFrame>
#include <QToolButton>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_form.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject field(const QString& name, const QString& type, const QString& unit, const QString& widget,
                  const QString& expression, const QJsonValue& value, const QString& text) {
  return QJsonObject{{QStringLiteral("name"), name},
                     {QStringLiteral("label"), QString()},
                     {QStringLiteral("help"), QString()},
                     {QStringLiteral("type"), type},
                     {QStringLiteral("unit"), unit},
                     {QStringLiteral("widget"), widget},
                     {QStringLiteral("expression"), expression},
                     {QStringLiteral("value"), value},
                     {QStringLiteral("text"), text},
                     {QStringLiteral("formula"), QJsonValue(QJsonValue::Null)},
                     {QStringLiteral("overridden"), false},
                     {QStringLiteral("driven"), false},
                     {QStringLiteral("option"), false},
                     {QStringLiteral("restricted_by"), QJsonArray()},
                     {QStringLiteral("visible"), true}};
}

QJsonObject choice(const QString& value, const QString& label) {
  return QJsonObject{{QStringLiteral("value"), value},
                     {QStringLiteral("text"), value},
                     {QStringLiteral("label"), label},
                     {QStringLiteral("picture"), QString()}};
}

QJsonObject section(const QString& group, const QString& help, const QJsonArray& fields) {
  return QJsonObject{{QStringLiteral("group"), group},       {QStringLiteral("label"), group},
                     {QStringLiteral("help"), help},         {QStringLiteral("icon"), QStringLiteral("parameters")},
                     {QStringLiteral("collapsed"), false},   {QStringLiteral("visible"), true},
                     {QStringLiteral("fields"), fields},     {QStringLiteral("sections"), QJsonArray()}};
}

// The shelf bracket's form, with Holes on or off.
QJsonObject bracket(bool holes, int width, bool overridden) {
  QJsonObject widthField = field(QStringLiteral("Width"), QStringLiteral("integer"), QString(),
                                 QStringLiteral("field"), QString::number(width), width, QString::number(width));
  widthField.insert(QStringLiteral("help"), QStringLiteral("In shelf modules"));
  widthField.insert(QStringLiteral("allowed"),
                    QJsonObject{{QStringLiteral("min"), 1}, {QStringLiteral("max"), 8}, {QStringLiteral("step"), 1}});
  QJsonObject finish = field(QStringLiteral("Finish"), QStringLiteral("choice"), QStringLiteral("Text"),
                             QStringLiteral("dropdown"), QStringLiteral("'Matte'"), QStringLiteral("Matte"),
                             QStringLiteral("Matte"));
  finish.insert(QStringLiteral("option"), true);
  finish.insert(QStringLiteral("allowed"), QJsonArray{choice(QStringLiteral("Matte"), QStringLiteral("Matte finish")),
                                                      choice(QStringLiteral("Gloss"), QStringLiteral("Gloss finish"))});
  QJsonObject holesField = field(QStringLiteral("Holes"), QStringLiteral("boolean"), QString(),
                                 QStringLiteral("checkbox"), holes ? QStringLiteral("1") : QStringLiteral("0"),
                                 holes ? 1 : 0, holes ? QStringLiteral("1") : QStringLiteral("0"));
  QJsonObject diameter = field(QStringLiteral("Hole_D"), QStringLiteral("number"), QStringLiteral("mm"),
                               QStringLiteral("field"), overridden ? QStringLiteral("5 mm")
                                                                   : QStringLiteral("if(Width > 4; 6 mm; 5 mm)"),
                               5.0, QStringLiteral("5 mm"));
  diameter.insert(QStringLiteral("formula"), QStringLiteral("if(Width > 4; 6 mm; 5 mm)"));
  diameter.insert(QStringLiteral("overridden"), overridden);
  diameter.insert(QStringLiteral("visible"), holes);
  return QJsonObject{{QStringLiteral("fields"), QJsonArray()},
                     {QStringLiteral("sections"),
                      QJsonArray{section(QStringLiteral("Size"), QStringLiteral("The bracket's size"),
                                         QJsonArray{widthField, finish}),
                                 section(QStringLiteral("Holes"), QString(), QJsonArray{holesField, diameter})}},
                     {QStringLiteral("rows"), QJsonArray()},
                     {QStringLiteral("row"), QJsonValue(QJsonValue::Null)},
                     {QStringLiteral("problems"), QJsonArray()}};
}

QJsonObject configure(const QString& name, const QJsonValue& value) {
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("configure")},
                     {QStringLiteral("values"), QJsonObject{{name, value}}}};
}

QString text(const QJsonObject& json) { return QString::fromUtf8(QJsonDocument(json).toJson(QJsonDocument::Compact)); }

void readsTheForm() {
  const forms::Form form = forms::readForm(bracket(true, 2, true));
  CHECK(!form.isEmpty());
  CHECK(form.fields.isEmpty());
  CHECK(form.sections.size() == 2);
  const forms::Field* width = form.field(QStringLiteral("Width"));
  const forms::Field* finish = form.field(QStringLiteral("Finish"));
  const forms::Field* holes = form.field(QStringLiteral("Holes"));
  const forms::Field* diameter = form.field(QStringLiteral("Hole_D"));
  CHECK(width != nullptr && finish != nullptr && holes != nullptr && diameter != nullptr);
  if (width == nullptr || finish == nullptr || holes == nullptr || diameter == nullptr) {
    return;
  }
  CHECK(width->control() == forms::Control::Spin);
  CHECK(width->min && *width->min == 1.0 && width->max && *width->max == 8.0);
  CHECK(finish->control() == forms::Control::DropDown);
  CHECK(finish->choices.size() == 2 && finish->choiceIndex() == 0);
  CHECK(finish->choices.at(1).shown() == QStringLiteral("Gloss finish"));
  CHECK(holes->control() == forms::Control::CheckBox && holes->checked());
  CHECK(diameter->control() == forms::Control::Number);
  CHECK(diameter->shownLabel() == QStringLiteral("Hole D"));
  CHECK(diameter->overridden && diameter->formula == QStringLiteral("if(Width > 4; 6 mm; 5 mm)"));
  CHECK(diameter->number() == 5.0);
  CHECK(forms::formLog(form) == QStringLiteral("[Size] Width = 2 (spin), Finish = Matte finish (dropdown); "
                                               "[Holes] Holes = on (checkbox), Hole_D = 5 mm (field, overridden)"));
  CHECK(forms::formLog(forms::readForm(bracket(false, 2, false))) ==
        QStringLiteral("[Size] Width = 2 (spin), Finish = Matte finish (dropdown); "
                       "[Holes] Holes = off (checkbox), Hole_D = 5 mm (field, hidden)"));
  CHECK(forms::formLog(forms::readForm(QJsonObject())) == QStringLiteral("empty"));
  CHECK(forms::readForm(QJsonObject()).isEmpty());

  // What a typed value sends.
  CHECK(forms::typedValue(*diameter, QStringLiteral("6")) == QJsonValue(QStringLiteral("6 mm")));
  CHECK(forms::typedValue(*diameter, QStringLiteral("2,5")) == QJsonValue(QStringLiteral("2.5 mm")));
  CHECK(forms::typedValue(*diameter, QStringLiteral("0.5 cm")) == QJsonValue(QStringLiteral("0.5 cm")));
  CHECK(forms::typedValue(*width, QStringLiteral("3")) == QJsonValue(3.0));
  forms::Field label;
  label.type = QStringLiteral("text");
  CHECK(forms::typedValue(label, QStringLiteral("'Oak'")) == QJsonValue(QStringLiteral("Oak")));

  // A slider: 10 to 50 mm in steps of 5.
  forms::Field depth;
  depth.name = QStringLiteral("Depth");
  depth.type = QStringLiteral("number");
  depth.unit = QStringLiteral("mm");
  depth.widget = QStringLiteral("slider");
  depth.min = 10.0;
  depth.max = 50.0;
  depth.step = 5.0;
  CHECK(depth.control() == forms::Control::Slider);
  const std::optional<forms::SliderScale> scale = forms::sliderScale(depth);
  CHECK(scale && scale->positions == 8);
  if (scale) {
    CHECK(forms::sliderPosition(*scale, 20.0) == 2);
    CHECK(forms::sliderValue(depth, *scale, 2) == QJsonValue(QStringLiteral("20 mm")));
    CHECK(forms::sliderNumber(*scale, 99) == 50.0);
  }
  // Without a range a slider is a field.
  depth.max.reset();
  CHECK(depth.control() == forms::Control::Number);
}

void buildsAndSends() {
  QVector<QJsonObject> sent;
  ParameterForm form([&sent](const QJsonObject& command) { sent << command; });
  form.setForm(bracket(true, 2, true));
  form.resize(400, 300);

  auto* width = qobject_cast<QSpinBox*>(form.control(QStringLiteral("Width")));
  auto* finish = qobject_cast<QComboBox*>(form.control(QStringLiteral("Finish")));
  auto* holes = qobject_cast<QCheckBox*>(form.control(QStringLiteral("Holes")));
  auto* diameter = qobject_cast<QLineEdit*>(form.control(QStringLiteral("Hole_D")));
  CHECK(width != nullptr && finish != nullptr && holes != nullptr && diameter != nullptr);
  if (width == nullptr || finish == nullptr || holes == nullptr || diameter == nullptr) {
    return;
  }
  CHECK(width->value() == 2 && width->minimum() == 1 && width->maximum() == 8);
  CHECK(finish->count() == 2 && finish->currentIndex() == 0 && finish->currentText() == QStringLiteral("Matte finish"));
  CHECK(holes->isChecked() && holes->text() == QStringLiteral("Holes"));
  CHECK(diameter->text() == QStringLiteral("5 mm") && !diameter->isReadOnly());
  // The sections and their help.
  CHECK(form.section(QStringLiteral("Size")) != nullptr && form.section(QStringLiteral("Holes")) != nullptr);
  auto* sizeHelp = form.findChild<QLabel*>(QStringLiteral("parameterFormSectionHelp_Size"));
  CHECK(sizeHelp != nullptr && sizeHelp->text() == QStringLiteral("The bracket's size") && sizeHelp->isVisibleTo(&form));
  // The help as the tooltip and a help mark; none without help.
  CHECK(width->toolTip() == QStringLiteral("In shelf modules"));
  CHECK(form.helpMark(QStringLiteral("Width"))->isVisibleTo(&form));
  CHECK(!form.helpMark(QStringLiteral("Finish"))->isVisibleTo(&form));
  // The reset button only on the overridden field.
  CHECK(form.resetButton(QStringLiteral("Hole_D"))->isVisibleTo(&form));
  CHECK(!form.resetButton(QStringLiteral("Width"))->isVisibleTo(&form));
  CHECK(form.fieldRow(QStringLiteral("Hole_D"))->isVisibleTo(&form));
  // No rows: no Row drop-down; no notice.
  CHECK(!form.rowChooser()->isVisibleTo(&form));
  CHECK(form.noticeText().isEmpty());

  // Each edit sends one `configure`.
  width->stepBy(1);
  CHECK(sent.size() == 1 && sent.last() == configure(QStringLiteral("Width"), 3));
  holes->click();
  CHECK(sent.size() == 2 && sent.last() == configure(QStringLiteral("Holes"), false));
  finish->setCurrentIndex(1);
  emit finish->activated(1);
  CHECK(sent.size() == 3 && sent.last() == configure(QStringLiteral("Finish"), QStringLiteral("Gloss")));
  diameter->setText(QStringLiteral("6"));
  diameter->setModified(true);
  emit diameter->editingFinished();
  CHECK(sent.size() == 4 && sent.last() == configure(QStringLiteral("Hole_D"), QStringLiteral("6 mm")));
  // Leaving the field again sends nothing more.
  emit diameter->editingFinished();
  CHECK(sent.size() == 4);
  static_cast<QToolButton*>(form.resetButton(QStringLiteral("Hole_D")))->click();
  CHECK(sent.size() == 5 && sent.last() == configure(QStringLiteral("Hole_D"), QJsonValue(QJsonValue::Null)));
  if (sent.size() == 5) {
    CHECK(text(sent.last()) == QStringLiteral("{\"cmd\":\"configure\",\"values\":{\"Hole_D\":null}}"));
  }

  // Read again with Holes off and the formula back: the same controls
  // with their new values, Hole_D hidden, no reset button.
  form.setForm(bracket(false, 3, false));
  CHECK(form.control(QStringLiteral("Width")) == width);
  CHECK(form.control(QStringLiteral("Holes")) == holes);
  CHECK(form.control(QStringLiteral("Hole_D")) == diameter);
  CHECK(width->value() == 3);
  CHECK(!holes->isChecked());
  CHECK(!form.fieldRow(QStringLiteral("Hole_D"))->isVisibleTo(&form));
  CHECK(!form.resetButton(QStringLiteral("Hole_D"))->isVisibleTo(&form));
  CHECK(sent.size() == 5); // reading the form sends nothing

  // A field driven by a formula is read-only, and made again for it.
  QJsonObject driven = bracket(true, 3, false);
  QJsonArray sections = driven.value(QStringLiteral("sections")).toArray();
  QJsonObject holesSection = sections.at(1).toObject();
  QJsonArray holesFields = holesSection.value(QStringLiteral("fields")).toArray();
  QJsonObject diameterField = holesFields.at(1).toObject();
  diameterField.insert(QStringLiteral("driven"), true);
  diameterField.insert(QStringLiteral("expression"), QStringLiteral("Width * 2 mm"));
  holesFields.replace(1, diameterField);
  holesSection.insert(QStringLiteral("fields"), holesFields);
  sections.replace(1, holesSection);
  driven.insert(QStringLiteral("sections"), sections);
  form.setForm(driven);
  auto* drivenEdit = qobject_cast<QLineEdit*>(form.control(QStringLiteral("Hole_D")));
  CHECK(drivenEdit != nullptr && drivenEdit->isReadOnly());
  if (drivenEdit != nullptr) {
    CHECK(drivenEdit->toolTip() == QStringLiteral("By formula: Width * 2 mm"));
  }
  CHECK(form.fieldRow(QStringLiteral("Hole_D"))->isVisibleTo(&form));

  // The rows as the Row drop-down; another row applies it.
  QJsonObject withRows = bracket(true, 3, false);
  withRows.insert(QStringLiteral("rows"),
                  QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Small")},
                                         {QStringLiteral("designation"), QStringLiteral("Bracket S")}},
                             QJsonObject{{QStringLiteral("name"), QStringLiteral("Large")},
                                         {QStringLiteral("designation"), QStringLiteral("Bracket L")}}});
  withRows.insert(QStringLiteral("row"), QStringLiteral("Small"));
  form.setForm(withRows);
  QComboBox* rows = form.rowChooser();
  CHECK(rows->isVisibleTo(&form) && rows->count() == 2 && rows->currentText() == QStringLiteral("Small"));
  const qsizetype before = sent.size();
  rows->setCurrentIndex(1);
  emit rows->activated(1);
  CHECK(sent.size() == before + 1 &&
        sent.last() == QJsonObject({{QStringLiteral("cmd"), QStringLiteral("apply_configuration")},
                                    {QStringLiteral("name"), QStringLiteral("Large")}}));
  // A combination of no row: the drop-down chooses none.
  withRows.insert(QStringLiteral("row"), QJsonValue(QJsonValue::Null));
  form.setForm(withRows);
  CHECK(rows->currentIndex() == -1);

  // The notice: the adjustments, a refusal, cleared by the next edit.
  form.showResult(QJsonObject{
      {QStringLiteral("moves"),
       QJsonArray{QJsonObject{{QStringLiteral("option"), QStringLiteral("Width")},
                              {QStringLiteral("from"), QStringLiteral("9")},
                              {QStringLiteral("to"), QStringLiteral("8")},
                              {QStringLiteral("rule"), QStringLiteral("Narrow wall")},
                              {QStringLiteral("text"), QString()}}}}});
  CHECK(form.noticeText() == QStringLiteral("Width 9 → 8: Narrow wall"));
  form.showRefusal(QStringLiteral("Width is refused: the rule Narrow wall"));
  CHECK(form.noticeText() == QStringLiteral("Width is refused: the rule Narrow wall"));
  width->stepBy(-1);
  CHECK(form.noticeText().isEmpty());

  // An empty form says so.
  form.setForm(QJsonObject());
  auto* empty = form.findChild<QLabel*>(QStringLiteral("parameterFormEmpty"));
  CHECK(empty != nullptr && empty->isVisibleTo(&form));
  CHECK(form.control(QStringLiteral("Width")) == nullptr);
}

// Lets the posted layout requests run.
void settle() {
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::processEvents();
  }
}

int leftIn(const QWidget* widget, const QWidget* form) { return widget->mapTo(form, QPoint(0, 0)).x(); }
int topIn(const QWidget* widget, const QWidget* form) { return widget->mapTo(form, QPoint(0, 0)).y(); }

// The bracket with a field of no group too (Shelf_count, depth 0) and a
// long label on Hole_D (depth 1).
QJsonObject bracketWithTop(bool holes) {
  QJsonObject json = bracket(holes, 2, true);
  json.insert(QStringLiteral("fields"),
              QJsonArray{field(QStringLiteral("Shelf_count"), QStringLiteral("integer"), QString(),
                               QStringLiteral("field"), QStringLiteral("3"), 3, QStringLiteral("3"))});
  QJsonArray sections = json.value(QStringLiteral("sections")).toArray();
  QJsonObject holesSection = sections.at(1).toObject();
  QJsonArray holesFields = holesSection.value(QStringLiteral("fields")).toArray();
  QJsonObject diameter = holesFields.at(1).toObject();
  diameter.insert(QStringLiteral("label"), QStringLiteral("Mounting hole diameter"));
  holesFields.replace(1, diameter);
  holesSection.insert(QStringLiteral("fields"), holesFields);
  sections.replace(1, holesSection);
  json.insert(QStringLiteral("sections"), sections);
  return json;
}

void laysOut() {
  ParameterForm form([](const QJsonObject&) {});
  form.resize(500, 400);
  form.setForm(bracketWithTop(true));
  form.show();
  settle();
  QWidget* count = form.control(QStringLiteral("Shelf_count"));
  QWidget* width = form.control(QStringLiteral("Width"));
  QWidget* finish = form.control(QStringLiteral("Finish"));
  QWidget* diameter = form.control(QStringLiteral("Hole_D"));
  CHECK(count != nullptr && width != nullptr && finish != nullptr && diameter != nullptr);
  if (count == nullptr || width == nullptr || finish == nullptr || diameter == nullptr) {
    return;
  }
  // One label column for the whole form: the controls of no group and of
  // the sections start at one x and end at one x.
  const int left = leftIn(count, &form);
  CHECK(left > 0);
  CHECK(leftIn(width, &form) == left && leftIn(finish, &form) == left && leftIn(diameter, &form) == left);
  const int right = left + count->width();
  CHECK(leftIn(width, &form) + width->width() == right);
  CHECK(leftIn(finish, &form) + finish->width() == right);
  CHECK(leftIn(diameter, &form) + diameter->width() == right);
  // A section's label is narrower by its row's indentation: the column
  // ends at one x.
  QLabel* countLabel = form.fieldLabel(QStringLiteral("Shelf_count"));
  QLabel* diameterLabel = form.fieldLabel(QStringLiteral("Hole_D"));
  CHECK(countLabel != nullptr && diameterLabel != nullptr);
  if (countLabel != nullptr && diameterLabel != nullptr) {
    CHECK(leftIn(diameterLabel, &form) > leftIn(countLabel, &form));
    CHECK(leftIn(diameterLabel, &form) + diameterLabel->width() == leftIn(countLabel, &form) + countLabel->width());
  }
  // A section's rows start under its heading's icon, past the arrow.
  QWidget* toggle = form.findChild<QWidget*>(QStringLiteral("parameterFormSectionToggle_Holes"));
  CHECK(toggle != nullptr && diameterLabel != nullptr);
  if (toggle != nullptr && diameterLabel != nullptr) {
    CHECK(leftIn(diameterLabel, &form) > leftIn(toggle, &form) + toggle->width() - 1);
  }
  // The reset button right after its control, then the help mark.
  QWidget* reset = form.resetButton(QStringLiteral("Hole_D"));
  QWidget* help = form.helpMark(QStringLiteral("Hole_D"));
  CHECK(reset->isVisibleTo(&form));
  CHECK(leftIn(reset, &form) >= right && leftIn(help, &form) > leftIn(reset, &form));

  // Hole_D hidden: no other control moves or changes its width, and the
  // label column stays (its long label still counts).
  const int column = form.labelColumn();
  const int widthWidth = width->width();
  const int finishWidth = finish->width();
  form.setForm(bracketWithTop(false));
  settle();
  CHECK(!form.fieldRow(QStringLiteral("Hole_D"))->isVisibleTo(&form));
  CHECK(form.labelColumn() == column);
  CHECK(width->width() == widthWidth && finish->width() == finishWidth);
  CHECK(leftIn(width, &form) == left && leftIn(finish, &form) == left);

  // In a wide room the form keeps its width at the left.
  form.resize(1200, 400);
  settle();
  QWidget* page = form.findChild<QWidget*>(QStringLiteral("parameterFormPage"));
  CHECK(page != nullptr);
  if (page != nullptr) {
    CHECK(page->width() == ParameterForm::kWidth && leftIn(page, &form) == 0);
  }
  CHECK(leftIn(width, &form) == left);
}

// The owner's leading row and the Row drop-down: their labels in the
// form's label column, their controls ending where the fields' controls
// end (the buttons' columns after them), with and without the fx column.
void leadingRows() {
  for (const bool bindable : {false, true}) {
    ParameterForm form([](const QJsonObject&) {});
    if (bindable) {
      form.setBindable([](const forms::Field& field) { return field.name == QStringLiteral("Width"); });
    }
    auto* version = new QComboBox;
    version->addItem(QStringLiteral("2.0"));
    QWidget* leading = form.addLeadingRow(QStringLiteral("Version"), version);
    CHECK(leading != nullptr && version->parentWidget() == leading);
    QJsonObject json = bracketWithTop(true);
    json.insert(QStringLiteral("rows"), QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Small")},
                                                               {QStringLiteral("designation"), QString()}}});
    json.insert(QStringLiteral("row"), QStringLiteral("Small"));
    form.resize(500, 400);
    form.setForm(json);
    form.show();
    settle();
    QWidget* count = form.control(QStringLiteral("Shelf_count"));
    QComboBox* rows = form.rowChooser();
    CHECK(count != nullptr && rows->isVisibleTo(&form));
    if (count == nullptr) {
      continue;
    }
    const int left = leftIn(count, &form);
    const int right = left + count->width();
    CHECK(leftIn(version, &form) == left && leftIn(version, &form) + version->width() == right);
    CHECK(leftIn(rows, &form) == left && leftIn(rows, &form) + rows->width() == right);
    // First in the keyboard's order.
    CHECK(!form.focusOrder().isEmpty() && form.focusOrder().first() == version);
    // Its label on the control's first line: at the row's top, one line
    // high.
    const auto* label = leading->findChild<QLabel*>();
    CHECK(label != nullptr && label->buddy() == version);
    if (label != nullptr) {
      CHECK(label->y() == 0 && label->height() == version->minimumSizeHint().height());
    }
  }
}

// The Published Parameters card's rows: the form's, compact.
void compactForm() {
  ParameterForm form([](const QJsonObject&) {});
  form.setCompact(true);
  form.setLogName(QStringLiteral("Favorite parameters"));
  form.resize(360, 400);
  form.setForm(bracketWithTop(true));
  form.show();
  settle();
  CHECK(form.compact());
  // Labels, not names.
  CHECK(form.fieldLabel(QStringLiteral("Hole_D")) != nullptr &&
        form.fieldLabel(QStringLiteral("Hole_D"))->text() == QStringLiteral("Mounting hole diameter"));
  CHECK(form.fieldLabel(QStringLiteral("Shelf_count")) != nullptr &&
        form.fieldLabel(QStringLiteral("Shelf_count"))->text() == QStringLiteral("Shelf count"));
  // The choices' labels, not the values as expressions.
  auto* finish = qobject_cast<QComboBox*>(form.control(QStringLiteral("Finish")));
  CHECK(finish != nullptr && finish->currentText() == QStringLiteral("Matte finish"));
  // The widgets the form shows: a check box for a boolean, a spin box for
  // an integer field, no slider of its own.
  auto* holes = qobject_cast<QCheckBox*>(form.control(QStringLiteral("Holes")));
  CHECK(holes != nullptr && holes->isChecked());
  CHECK(qobject_cast<QSpinBox*>(form.control(QStringLiteral("Width"))) != nullptr);
  CHECK(form.findChild<QSlider*>() == nullptr);
  // A narrower label column; the label too long for it above its control,
  // whole (mitcad#2868), the other controls still in one column.
  CHECK(form.labelColumn() <= 120);
  QLabel* diameterLabel = form.fieldLabel(QStringLiteral("Hole_D"));
  QWidget* count = form.control(QStringLiteral("Shelf_count"));
  QWidget* width = form.control(QStringLiteral("Width"));
  QWidget* diameter = form.control(QStringLiteral("Hole_D"));
  CHECK(diameterLabel != nullptr && count != nullptr && width != nullptr && diameter != nullptr);
  if (diameterLabel == nullptr || count == nullptr || width == nullptr || diameter == nullptr) {
    return;
  }
  CHECK(leftIn(count, &form) == leftIn(width, &form));
  CHECK(topIn(diameterLabel, &form) + diameterLabel->height() <= topIn(diameter, &form));
  CHECK(leftIn(diameterLabel, &form) == leftIn(diameter, &form));
  CHECK(diameterLabel->width() >= diameterLabel->fontMetrics().horizontalAdvance(diameterLabel->text()));
  CHECK(!diameterLabel->toolTip().startsWith(diameterLabel->text()));
}

// A tool card's width (mitcad#2868: Place Component's card, 264 px): the
// label column at most 45 % of it, the short labels on their lines; every
// value whole (the spin box's number with its arrows, the drop-down's
// longest choice); a label longer than the card itself above its control,
// elided, its whole text first in its tooltip.
void narrowCard() {
  ParameterForm form([](const QJsonObject&) {});
  form.setCompact(true);
  QJsonObject json = bracketWithTop(true);
  QJsonArray sections = json.value(QStringLiteral("sections")).toArray();
  QJsonObject size = sections.at(0).toObject();
  QJsonArray sizeFields = size.value(QStringLiteral("fields")).toArray();
  QJsonObject finishField = sizeFields.at(1).toObject();
  const QString longLabel =
      QStringLiteral("The finish of every surface of the shelf bracket that shows, inside and outside alike");
  finishField.insert(QStringLiteral("label"), longLabel);
  sizeFields.replace(1, finishField);
  size.insert(QStringLiteral("fields"), sizeFields);
  sections.replace(0, size);
  json.insert(QStringLiteral("sections"), sections);
  form.resize(264, 400);
  form.setForm(json);
  form.show();
  settle();
  CHECK(form.labelColumn() <= static_cast<int>(264 * 0.45));
  auto* width = qobject_cast<QSpinBox*>(form.control(QStringLiteral("Width")));
  auto* count = qobject_cast<QSpinBox*>(form.control(QStringLiteral("Shelf_count")));
  auto* finish = qobject_cast<QComboBox*>(form.control(QStringLiteral("Finish")));
  QLabel* widthLabel = form.fieldLabel(QStringLiteral("Width"));
  QLabel* finishLabel = form.fieldLabel(QStringLiteral("Finish"));
  QLabel* countLabel = form.fieldLabel(QStringLiteral("Shelf_count"));
  CHECK(width != nullptr && count != nullptr && finish != nullptr && widthLabel != nullptr && finishLabel != nullptr &&
        countLabel != nullptr);
  if (width == nullptr || count == nullptr || finish == nullptr || widthLabel == nullptr || finishLabel == nullptr ||
      countLabel == nullptr) {
    return;
  }
  // The short label of no group on its line, whole.
  CHECK(leftIn(countLabel, &form) < leftIn(count, &form));
  CHECK(!countLabel->toolTip().startsWith(countLabel->text()));
  // The Size section laid out as one (mitcad#5566): Finish's label goes
  // above its control, and so does Width's, whole.
  CHECK(topIn(widthLabel, &form) + widthLabel->height() <= topIn(width, &form));
  CHECK(leftIn(widthLabel, &form) == leftIn(width, &form));
  CHECK(!widthLabel->toolTip().startsWith(widthLabel->text()));
  // The spin box as wide as its number and arrows want; the drop-down
  // wider than its longest choice.
  CHECK(width->width() >= width->sizeHint().width());
  CHECK(finish->width() >= finish->fontMetrics().horizontalAdvance(QStringLiteral("Gloss finish")) + 16);
  // The long label above its control, elided, its text in its tooltip.
  CHECK(topIn(finishLabel, &form) + finishLabel->height() <= topIn(finish, &form));
  CHECK(finishLabel->toolTip().startsWith(longLabel));
}

// mitcad#5566: a storage bin's form as a look review showed it, a Bin
// section with a Size subsection (Width, Depth and Height, integers of 1 to
// 10; Inside height and Outside height, lengths) and a Base subsection
// (Base and Holes, drop-downs, the longest choice "None (open socket)";
// Half grid, a check box), and three rows.
QJsonObject binForm() {
  const auto spin = [](const QString& name, int value) {
    QJsonObject json = field(name, QStringLiteral("integer"), QString(), QStringLiteral("field"), QString::number(value),
                             value, QString::number(value));
    json.insert(QStringLiteral("help"), QStringLiteral("In grid units"));
    json.insert(QStringLiteral("allowed"),
                QJsonObject{{QStringLiteral("min"), 1}, {QStringLiteral("max"), 10}, {QStringLiteral("step"), 1}});
    return json;
  };
  const auto length = [](const QString& name, const QString& text, double value) {
    QJsonObject json =
        field(name, QStringLiteral("number"), QStringLiteral("mm"), QStringLiteral("field"), text, value, text);
    json.insert(QStringLiteral("help"), QStringLiteral("Measured from the floor"));
    return json;
  };
  const auto dropDown = [](const QString& name, const QString& value, const QJsonArray& choices) {
    QJsonObject json = field(name, QStringLiteral("choice"), QStringLiteral("Text"), QStringLiteral("dropdown"),
                             QStringLiteral("'%1'").arg(value), value, value);
    json.insert(QStringLiteral("help"), QStringLiteral("How the bin stands"));
    json.insert(QStringLiteral("allowed"), choices);
    return json;
  };
  QJsonObject halfGrid = field(QStringLiteral("Half_grid"), QStringLiteral("boolean"), QString(),
                               QStringLiteral("checkbox"), QStringLiteral("0"), 0, QStringLiteral("0"));
  const QJsonObject size =
      section(QStringLiteral("Size"), QString(),
              QJsonArray{spin(QStringLiteral("Width"), 1), spin(QStringLiteral("Depth"), 1),
                         spin(QStringLiteral("Height"), 4),
                         length(QStringLiteral("Inside_height"), QStringLiteral("22.05 mm"), 22.05),
                         length(QStringLiteral("Outside_height"), QStringLiteral("32.4 mm"), 32.4)});
  const QJsonObject base = section(
      QStringLiteral("Base"), QStringLiteral("How the bin stands on a baseplate."),
      QJsonArray{dropDown(QStringLiteral("Base"), QStringLiteral("Feet"),
                          QJsonArray{choice(QStringLiteral("Feet"), QStringLiteral("Feet")),
                                     choice(QStringLiteral("Flat"), QStringLiteral("Flat"))}),
                 dropDown(QStringLiteral("Holes"), QStringLiteral("None"),
                          QJsonArray{choice(QStringLiteral("None"), QStringLiteral("None (open socket)")),
                                     choice(QStringLiteral("Magnet"), QStringLiteral("Magnet holes")),
                                     choice(QStringLiteral("Screw"), QStringLiteral("Screw holes"))}),
                 halfGrid});
  QJsonObject bin = section(QStringLiteral("Bin"), QStringLiteral("A bin of a storage system."), QJsonArray());
  bin.insert(QStringLiteral("sections"), QJsonArray{size, base});
  QJsonArray rows;
  for (const QString& name : {QStringLiteral("1x1x3"), QStringLiteral("1x1x4"), QStringLiteral("2x2x6")}) {
    rows.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("designation"), QString()}});
  }
  return QJsonObject{{QStringLiteral("fields"), QJsonArray()},
                     {QStringLiteral("sections"), QJsonArray{bin}},
                     {QStringLiteral("rows"), rows},
                     {QStringLiteral("row"), QStringLiteral("1x1x4")},
                     {QStringLiteral("problems"), QJsonArray()}};
}

// A label's text whole where it is painted: its width less the room of a
// rule warning's icon at its end (the form keeps it for every label).
bool labelWhole(const QLabel* label) {
  return label->width() - (uiIconSize(16) + 4) >= label->fontMetrics().horizontalAdvance(label->text());
}

// A control's value whole: a spin box's numbers with its arrows, every
// choice of a drop-down in its text's room, a field's text in its room, a
// check box with its text.
bool valueWhole(QWidget* control) {
  if (const auto* spin = qobject_cast<QSpinBox*>(control); spin != nullptr) {
    return spin->width() >= spin->minimumSizeHint().width();
  }
  if (const auto* combo = qobject_cast<QComboBox*>(control); combo != nullptr) {
    QStyleOptionComboBox option;
    option.initFrom(combo);
    option.editable = combo->isEditable();
    option.frame = combo->hasFrame();
    const QRect text = combo->style()->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, combo);
    for (int i = 0; i < combo->count(); ++i) {
      // The style draws the text 1 px in from each side of its room.
      if (text.width() - 2 < combo->fontMetrics().horizontalAdvance(combo->itemText(i))) {
        return false;
      }
    }
    return true;
  }
  if (const auto* edit = qobject_cast<QLineEdit*>(control); edit != nullptr) {
    QStyleOptionFrame option;
    option.initFrom(edit);
    option.lineWidth = edit->hasFrame() ? edit->style()->pixelMetric(QStyle::PM_DefaultFrameWidth, &option, edit) : 0;
    const QRect text = edit->style()->subElementRect(QStyle::SE_LineEditContents, &option, edit);
    // Qt's 2 px margin on each side of a field's text.
    return text.width() - 4 >= edit->fontMetrics().horizontalAdvance(edit->text());
  }
  if (const auto* check = qobject_cast<QCheckBox*>(control); check != nullptr) {
    return check->width() >= check->sizeHint().width();
  }
  return true;
}

// The bin's form in a room of `width`: every label whole, every value
// whole, the rows of each section laid out alike (their labels all on
// their lines or all above), and none above where `noneAbove`.
void binFormIn(const char* room, int width, bool compact, bool bindable, bool version, bool noneAbove) {
  ParameterForm form([](const QJsonObject&) {});
  form.setCompact(compact);
  if (bindable) {
    form.setBindable([](const forms::Field&) { return true; });
  }
  QComboBox* versions = nullptr;
  if (version) {
    // Insert from Library's Version: in a holder, as the dialog moves it.
    auto* holder = new QWidget;
    auto* holderLayout = new QHBoxLayout(holder);
    holderLayout->setContentsMargins(0, 0, 0, 0);
    form.addLeadingRow(QStringLiteral("Version"), holder);
    versions = new QComboBox;
    versions->addItem(QStringLiteral("v1.0.0 (d4951ff)"));
    versions->addItem(QStringLiteral("v0.9.0 (1a2b3c4)"));
    holderLayout->addWidget(versions);
  }
  form.resize(width, 1200);
  form.setForm(binForm());
  form.show();
  form.relayout();
  settle();
  const auto checkIn = [room](bool condition, const QString& what, int line) {
    if (!condition) {
      std::fprintf(stderr, "parameter_form.cpp:%d: in %s: %s\n", line, room, qPrintable(what));
      ++failures;
    }
  };
  const auto above = [&form](const QLabel* label, const QWidget* control) {
    return topIn(label, &form) + label->height() <= topIn(control, &form);
  };
  const QStringList size{QStringLiteral("Width"), QStringLiteral("Depth"), QStringLiteral("Height"),
                         QStringLiteral("Inside_height"), QStringLiteral("Outside_height")};
  const QStringList base{QStringLiteral("Base"), QStringLiteral("Holes")};
  for (const QStringList& group : {size, base}) {
    std::optional<bool> stacked;
    for (const QString& name : group) {
      QLabel* label = form.fieldLabel(name);
      QWidget* control = form.control(name);
      checkIn(label != nullptr && control != nullptr, name + QStringLiteral(" has a label and a control"), __LINE__);
      if (label == nullptr || control == nullptr) {
        continue;
      }
      checkIn(labelWhole(label), name + QStringLiteral("'s label whole"), __LINE__);
      checkIn(!label->toolTip().startsWith(label->text()), name + QStringLiteral("'s label not elided"), __LINE__);
      checkIn(valueWhole(control), name + QStringLiteral("'s value whole"), __LINE__);
      const bool isAbove = above(label, control);
      if (!isAbove) {
        checkIn(leftIn(label, &form) + label->width() <= leftIn(control, &form),
                name + QStringLiteral("'s label before its control"), __LINE__);
      }
      checkIn(!stacked || *stacked == isAbove, name + QStringLiteral(" laid out as its section's other rows"), __LINE__);
      stacked = isAbove;
      checkIn(!noneAbove || !isAbove, name + QStringLiteral("'s label on its line"), __LINE__);
    }
  }
  QWidget* halfGrid = form.control(QStringLiteral("Half_grid"));
  checkIn(halfGrid != nullptr && valueWhole(halfGrid), QStringLiteral("Half grid's check box whole"), __LINE__);
  // The rows' drop-down and the Version drop-down show their values whole.
  QComboBox* rows = form.rowChooser();
  checkIn(rows->isVisibleTo(&form) && rows->currentText() == QStringLiteral("1x1x4"),
          QStringLiteral("the rows' drop-down shown"), __LINE__);
  checkIn(valueWhole(rows), QStringLiteral("the rows' drop-down's value whole"), __LINE__);
  if (versions != nullptr) {
    checkIn(valueWhole(versions), QStringLiteral("Version's value whole"), __LINE__);
  }
}

// mitcad#5566: the form's layout in the rooms of the look review: a tool
// card (Edit Options, Floating, with the fx buttons), Place Component's
// Docked card, the Configuration panel, Insert from Library's dialog, and a
// dialog with room for every label and control, where no row stacks.
void roomsOfTheForm() {
  binFormIn("a tool card", 264, true, true, false, false);
  binFormIn("a Docked card", 244, true, false, false, false);
  binFormIn("the Configuration panel", 228, true, false, false, false);
  binFormIn("Insert from Library", 320, false, false, true, false);
  binFormIn("a wide dialog", 520, false, false, true, true);
}

} // namespace

int parameterFormTests() {
  failures = 0;
  readsTheForm();
  buildsAndSends();
  laysOut();
  leadingRows();
  compactForm();
  narrowCard();
  roomsOfTheForm();
  return failures;
}
MITCAD_UNIT_TEST(parameterFormTests);
