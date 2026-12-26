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
// every value whole, a label longer than the card wrapped at its words),
// and a storage bin's form in the rooms of a look review
// (mitcad#5566: a tool card, a Docked card, the Configuration panel,
// Insert from Library and a wide dialog: no label elided with room left,
// no value cut, each section's rows laid out alike, none stacked in the
// wide dialog), and the bin's whole form with its Walls and Interior
// (mitcad#5610: Edit Options' Docked card with the fx and reset buttons,
// every label whole, wrapped at its words where its line is short
// (mitcad#6199), never elided, each check box's text whole; Insert from
// Library's details column growing with the dialog, and its form in the
// column of the look review's dialogs keeping Size on its lines, every row
// as high as it needs), that form under a card's own rows (mitcad#5731:
// the card's rows on their lines only in a column a shown row of the form
// uses, else stacked with the form's rows, ending where its stacked
// controls end), and on a wide Docked card (mitcad#5869, mitcad#6341:
// compact at 418 and 440 px, with and without the fx buttons, every row on
// its line, a long label or check box's text wrapped at its words there),
// and the narrow Docked Edit Options card's outputs (mitcad#5902: Inside
// height and Outside height, driven by a formula, whole beside their help
// marks), and the page the Form tab scrolls in (mitcad#6527,
// forms/FormPage: its scroll bar only while the form is higher than the
// view, the form's width the same with and without it), and edits held
// (mitcad#6708: the marks of the values not applied, what is typed and not
// sent, several edits refused together). On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "forms/FormData.hpp"
#include "forms/FormPage.hpp"
#include "forms/ParameterForm.hpp"
#include "framework/UiSizes.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <optional>

#include <QByteArray>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QEvent>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QObject>
#include <QScrollArea>
#include <QScrollBar>
#include <QSlider>
#include <QSpinBox>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionButton>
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

// Edits held (mitcad#6708): the sink gets the same `configure`; the form
// shown in the values held marks the fields that show another value than the
// design's, in words too, and nothing else of a row changes.
void editsHeld() {
  QVector<QJsonObject> sent;
  ParameterForm form([&sent](const QJsonObject& command) { sent << command; });
  form.setHolding(true);
  form.setForm(bracket(true, 2, true));
  form.resize(400, 300);
  auto* width = qobject_cast<QSpinBox*>(form.control(QStringLiteral("Width")));
  auto* diameter = qobject_cast<QLineEdit*>(form.control(QStringLiteral("Hole_D")));
  CHECK(width != nullptr && diameter != nullptr);
  if (width == nullptr || diameter == nullptr) {
    return;
  }
  const QString help = width->toolTip();
  width->stepBy(1);
  CHECK(sent.size() == 1 && sent.last() == configure(QStringLiteral("Width"), 3));
  // The owner's answer: the form with Width 3 and Holes off tried.
  form.setApplied(bracket(true, 2, true));
  form.setForm(bracket(false, 3, true));
  CHECK(form.control(QStringLiteral("Width")) == width && width->value() == 3);
  CHECK(width->toolTip() == QStringLiteral("Not applied: the design has 2\n") + help);
  CHECK(width->accessibleDescription() == QStringLiteral("Not applied: the design has 2"));
  QWidget* holes = form.control(QStringLiteral("Holes"));
  CHECK(holes != nullptr && holes->toolTip() == QStringLiteral("Not applied: the design has on"));
  QWidget* finish = form.control(QStringLiteral("Finish"));
  CHECK(finish != nullptr && finish->toolTip().isEmpty() && finish->accessibleDescription().isEmpty());
  CHECK(forms::formLog(form.form()).contains(QStringLiteral("Width = 3 (spin, not applied)")));
  // Several refused together are named together.
  const QJsonObject refused{
      {QStringLiteral("refused"), QJsonObject{{QStringLiteral("rule"), QStringLiteral("Narrow wall")},
                                              {QStringLiteral("message"), QString()},
                                              {QStringLiteral("text"), QStringLiteral("the rule Narrow wall")}}}};
  form.showResult(refused);
  CHECK(form.noticeText().startsWith(QStringLiteral("Width = 3 is refused: ")));
  form.noteSent(QJsonObject{
      {QStringLiteral("cmd"), QStringLiteral("configure")},
      {QStringLiteral("values"), QJsonObject{{QStringLiteral("Holes"), false}, {QStringLiteral("Width"), 3}}}});
  CHECK(form.noticeText().isEmpty());
  CHECK(sent.size() == 1); // the owner runs it itself
  form.showResult(refused);
  CHECK(form.noticeText().startsWith(QStringLiteral("The changes are refused: ")));
  // Typed and not sent yet: taken along, once, or dropped.
  CHECK(!form.typing());
  diameter->setText(QStringLiteral("7"));
  diameter->setModified(true);
  CHECK(form.typing());
  form.commitTyped();
  CHECK(sent.size() == 2 && sent.last() == configure(QStringLiteral("Hole_D"), QStringLiteral("7 mm")));
  CHECK(!form.typing());
  form.commitTyped();
  CHECK(sent.size() == 2);
  diameter->setText(QStringLiteral("8"));
  diameter->setModified(true);
  form.dropTyped();
  CHECK(!form.typing());
  // The design's own again: no marks.
  form.setApplied(QJsonObject());
  form.setForm(bracket(true, 2, true));
  CHECK(sent.size() == 2);
  CHECK(width->value() == 2 && width->toolTip() == help && width->accessibleDescription().isEmpty());
  CHECK(diameter->text() == QStringLiteral("5 mm"));
}

// Counts the layout requests delivered to any widget.
class LayoutRequests : public QObject {
public:
  int count = 0;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    count += event->type() == QEvent::LayoutRequest ? 1 : 0;
    return QObject::eventFilter(watched, event);
  }
};

// Runs the posted layout requests until none is left. A changed row asks
// its section for a new layout, that its parent, and so on up to the
// window, and each request is delivered only in the pass after the one that
// posted it: a form with subsections needs a pass per level (mitcad#6199:
// after three passes the bin's form still had the height of its first
// layout, its rows squeezed into it, which the same form in the application
// has only until its event loop has run).
void settle() {
  constexpr int kMostPasses = 100;
  LayoutRequests requests;
  QCoreApplication::instance()->installEventFilter(&requests);
  int passes = 0;
  do {
    requests.count = 0;
    QCoreApplication::sendPostedEvents();
    QCoreApplication::processEvents();
    ++passes;
  } while (requests.count > 0 && passes < kMostPasses);
  QCoreApplication::instance()->removeEventFilter(&requests);
  CHECK(passes < kMostPasses);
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
// wrapped at its words, whole (mitcad#6199).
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
  // The long label above its control, on several lines, not elided.
  CHECK(topIn(finishLabel, &form) + finishLabel->height() <= topIn(finish, &form));
  CHECK(!finishLabel->toolTip().startsWith(longLabel));
  CHECK(finishLabel->height() >= 2 * finishLabel->fontMetrics().height());
  // A label whose one word is wider than the card cannot wrap: elided, its
  // whole text first in its tooltip.
  const QString longWord(60, QLatin1Char('M'));
  finishField.insert(QStringLiteral("label"), longWord);
  sizeFields.replace(1, finishField);
  size.insert(QStringLiteral("fields"), sizeFields);
  sections.replace(0, size);
  json.insert(QStringLiteral("sections"), sections);
  form.setForm(json);
  settle();
  const QLabel* wordLabel = form.fieldLabel(QStringLiteral("Finish"));
  CHECK(wordLabel != nullptr && wordLabel->toolTip().startsWith(longWord));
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

// mitcad#5610: the bin's whole form as the library's storage bin has it:
// binForm's Size and Base, and a Walls section (Stacking lip, a drop-down;
// Lip notches, a check box; Wall thickness and Floor thickness, lengths by
// a formula, Wall thickness overriding it) and an Interior section
// (Divider thickness by a formula, without help; Custom compartments, a
// check box; Compartments across and Compartments deep, integers; Scoop and
// Label shelf, check boxes). Every field but Inside height and Outside
// height is an option, as Edit Options binds them.
QJsonObject fullBinForm() {
  const auto withLabel = [](QJsonObject json, const QString& label, const QString& help) {
    json.insert(QStringLiteral("label"), label);
    json.insert(QStringLiteral("help"), help);
    return json;
  };
  const auto check = [&withLabel](const QString& name, const QString& label) {
    return withLabel(field(name, QStringLiteral("boolean"), QString(), QStringLiteral("checkbox"), QStringLiteral("0"),
                           0, QStringLiteral("0")),
                     label, QStringLiteral("On or off"));
  };
  const auto byFormula = [&withLabel](const QString& name, const QString& label, const QString& help,
                                      const QString& text, double value, bool overridden) {
    QJsonObject json = withLabel(
        field(name, QStringLiteral("number"), QStringLiteral("mm"), QStringLiteral("field"), text, value, text), label,
        help);
    json.insert(QStringLiteral("formula"), QStringLiteral("Divider"));
    json.insert(QStringLiteral("overridden"), overridden);
    return json;
  };
  const auto spin = [&withLabel](const QString& name, const QString& label) {
    QJsonObject json = withLabel(field(name, QStringLiteral("integer"), QString(), QStringLiteral("field"),
                                       QStringLiteral("1"), 1, QStringLiteral("1")),
                                 label, QStringLiteral("How many"));
    json.insert(QStringLiteral("allowed"),
                QJsonObject{{QStringLiteral("min"), 1}, {QStringLiteral("max"), 8}, {QStringLiteral("step"), 1}});
    return json;
  };
  QJsonObject lip = withLabel(field(QStringLiteral("Lip"), QStringLiteral("choice"), QStringLiteral("Text"),
                                    QStringLiteral("dropdown"), QStringLiteral("'standard'"),
                                    QStringLiteral("standard"), QStringLiteral("standard")),
                              QStringLiteral("Stacking lip"), QStringLiteral("The lip on the top"));
  lip.insert(QStringLiteral("allowed"), QJsonArray{choice(QStringLiteral("standard"), QStringLiteral("Standard")),
                                                   choice(QStringLiteral("reduced"), QStringLiteral("Flat top")),
                                                   choice(QStringLiteral("none"), QStringLiteral("None"))});
  const QJsonObject walls =
      section(QStringLiteral("Walls"), QString(),
              QJsonArray{lip, check(QStringLiteral("Lip_Notches"), QStringLiteral("Lip notches")),
                         byFormula(QStringLiteral("Wall_Thickness"), QStringLiteral("Wall thickness"),
                                   QStringLiteral("By formula from the height"), QStringLiteral("0.95 mm"), 0.95, true),
                         byFormula(QStringLiteral("Floor_Thickness"), QStringLiteral("Floor thickness"),
                                   QStringLiteral("Above the feet"), QStringLiteral("1.2 mm"), 1.2, false)});
  const QJsonObject interior =
      section(QStringLiteral("Interior"), QStringLiteral("Compartments, scoop and label shelf."),
              QJsonArray{byFormula(QStringLiteral("Divider_Thickness"), QStringLiteral("Divider thickness"), QString(),
                                   QStringLiteral("1.2 mm"), 1.2, false),
                         check(QStringLiteral("Custom_Compartments"), QStringLiteral("Custom compartments")),
                         spin(QStringLiteral("Dividers_X"), QStringLiteral("Compartments across")),
                         spin(QStringLiteral("Dividers_Y"), QStringLiteral("Compartments deep")),
                         check(QStringLiteral("Scoop"), QStringLiteral("Scoop")),
                         check(QStringLiteral("Label"), QStringLiteral("Label shelf"))});
  QJsonObject json = binForm();
  QJsonArray top = json.value(QStringLiteral("sections")).toArray();
  QJsonObject bin = top.at(0).toObject();
  QJsonArray subsections = bin.value(QStringLiteral("sections")).toArray();
  subsections.append(walls);
  subsections.append(interior);
  // Every field an option but the heights, which the design drives.
  for (qsizetype i = 0; i < subsections.size(); ++i) {
    QJsonObject sub = subsections.at(i).toObject();
    QJsonArray fields = sub.value(QStringLiteral("fields")).toArray();
    for (qsizetype j = 0; j < fields.size(); ++j) {
      QJsonObject entry = fields.at(j).toObject();
      const QString name = entry.value(QStringLiteral("name")).toString();
      entry.insert(QStringLiteral("option"),
                   name != QStringLiteral("Inside_height") && name != QStringLiteral("Outside_height"));
      fields.replace(j, entry);
    }
    sub.insert(QStringLiteral("fields"), fields);
    subsections.replace(i, sub);
  }
  bin.insert(QStringLiteral("sections"), subsections);
  top.replace(0, bin);
  json.insert(QStringLiteral("sections"), top);
  return json;
}

// A label's text whole where it is painted, on one line or wrapped at its
// words (mitcad#6199), less the room of a rule warning's icon at its end,
// and the label as high as its lines. Empty where whole, else the measures
// that show why not (for the message).
QString labelShownWhole(const QLabel* label) {
  const int room = label->width() - (uiIconSize(16) + 4);
  const QRect wrapped = label->fontMetrics().boundingRect(QRect(0, 0, std::max(1, room), 1 << 16), Qt::TextWordWrap,
                                                          label->text());
  if (wrapped.width() <= room && wrapped.height() <= label->height()) {
    return {};
  }
  return QStringLiteral("label %1x%2 (hint %3x%4, visible %5), text room %6, text %7 wide, wrapped %8x%9")
      .arg(label->width())
      .arg(label->height())
      .arg(label->sizeHint().width())
      .arg(label->sizeHint().height())
      .arg(label->isVisible() ? 1 : 0)
      .arg(room)
      .arg(label->fontMetrics().horizontalAdvance(label->text()))
      .arg(wrapped.width())
      .arg(wrapped.height());
}

// A check box's text whole: on one line in its room, or wrapped at its
// words under itself (mitcad#5610), never cut, and the check box as high
// as its lines. Empty where whole, else the measures that show why not.
QString checkShownWhole(const QCheckBox* check) {
  QStyleOptionButton option;
  option.initFrom(check);
  option.text = check->text();
  const QRect contents = check->style()->subElementRect(QStyle::SE_CheckBoxContents, &option, check);
  const QRect wrapped = check->fontMetrics().boundingRect(QRect(0, 0, std::max(1, contents.width()), 1 << 16),
                                                          Qt::TextWordWrap, check->text());
  if (wrapped.width() <= contents.width() && wrapped.height() <= check->height()) {
    return {};
  }
  return QStringLiteral("check box %1x%2 (hint %3x%4, visible %5), contents %6,%7 %8x%9, text %10 wide, wrapped %11x%12")
      .arg(check->width())
      .arg(check->height())
      .arg(check->sizeHint().width())
      .arg(check->sizeHint().height())
      .arg(check->isVisible() ? 1 : 0)
      .arg(contents.x())
      .arg(contents.y())
      .arg(contents.width())
      .arg(contents.height())
      .arg(check->fontMetrics().horizontalAdvance(check->text()))
      .arg(wrapped.width())
      .arg(wrapped.height());
}

// The checks of a form laid out in a room (`room` for the messages): every
// label of `names` whole and not elided, every value whole, every check
// box's text whole, and the layout's log without an elided label or a cut
// value (the look script's Done-when, mitcad#5610), and every row as high
// as it needs: the labels and check boxes as their text, the controls their
// least height (mitcad#6199).
void wholeIn(const char* room, ParameterForm& form, const QStringList& names) {
  const auto checkIn = [room](bool condition, const QString& what, int line) {
    if (!condition) {
      std::fprintf(stderr, "parameter_form.cpp:%d: in %s: %s\n", line, room, qPrintable(what));
      ++failures;
    }
  };
  for (const QString& name : names) {
    QWidget* control = form.control(name);
    checkIn(control != nullptr, name + QStringLiteral(" has a control"), __LINE__);
    if (control == nullptr) {
      continue;
    }
    checkIn(control->height() >= control->minimumSizeHint().height(),
            QStringLiteral("%1's control %2 high, at least %3")
                .arg(name)
                .arg(control->height())
                .arg(control->minimumSizeHint().height()),
            __LINE__);
    if (const auto* box = qobject_cast<QCheckBox*>(control); box != nullptr) {
      const QString gap = checkShownWhole(box);
      checkIn(gap.isEmpty(), name + QStringLiteral("'s check box text whole: ") + gap, __LINE__);
      continue;
    }
    QLabel* label = form.fieldLabel(name);
    checkIn(label != nullptr, name + QStringLiteral(" has a label"), __LINE__);
    if (label == nullptr) {
      continue;
    }
    const QString gap = labelShownWhole(label);
    checkIn(gap.isEmpty(), name + QStringLiteral("'s label whole: ") + gap, __LINE__);
    checkIn(!label->toolTip().startsWith(label->text()), name + QStringLiteral("'s label not elided"), __LINE__);
    checkIn(valueWhole(control), name + QStringLiteral("'s value whole"), __LINE__);
  }
  const QString log = form.layoutText();
  checkIn(!log.isEmpty(), QStringLiteral("the layout logged"), __LINE__);
  checkIn(!log.contains(QStringLiteral("label elided")), QStringLiteral("no label elided: ") + log, __LINE__);
  checkIn(!log.contains(QStringLiteral("value cut")), QStringLiteral("no value cut: ") + log, __LINE__);
}

const QStringList& binFields() {
  static const QStringList names{
      QStringLiteral("Width"),          QStringLiteral("Depth"),          QStringLiteral("Height"),
      QStringLiteral("Inside_height"),  QStringLiteral("Outside_height"), QStringLiteral("Base"),
      QStringLiteral("Holes"),          QStringLiteral("Half_grid"),      QStringLiteral("Lip"),
      QStringLiteral("Lip_Notches"),    QStringLiteral("Wall_Thickness"), QStringLiteral("Floor_Thickness"),
      QStringLiteral("Divider_Thickness"), QStringLiteral("Custom_Compartments"), QStringLiteral("Dividers_X"),
      QStringLiteral("Dividers_Y"),     QStringLiteral("Scoop"),          QStringLiteral("Label")};
  return names;
}

// mitcad#5610: Edit Options as a Docked card, compact, the fx buttons on
// the options and Wall thickness's reset button shown: 256 px, and the
// 238 px its form has beside the card's scroll bar in the look review's
// narrow window (mitcad#6199: "Compartments a…" and a cut "Custom
// compartments" there). The labels above their controls are whole: Inside
// height (no fx, no reset) on one line, before its help mark where that is
// on its line (with the room of the buttons it never shows); the longer
// ones wrapped at their words, the row's buttons on their first line; none
// elided; the check boxes' texts whole; no value cut.
void editOptionsCard(int across) {
  ParameterForm form([](const QJsonObject&) {});
  form.setCompact(true);
  form.setBindable([](const forms::Field& field) { return field.option; });
  form.resize(across, 2400);
  form.setForm(fullBinForm());
  form.show();
  form.relayout();
  settle();
  wholeIn("Edit Options' Docked card", form, binFields());
  QWidget* reset = form.resetButton(QStringLiteral("Wall_Thickness"));
  CHECK(reset != nullptr && reset->isVisibleTo(&form));
  // Inside height's label on one line, as the Floating card and Place
  // Component's Docked card show it.
  QLabel* inside = form.fieldLabel(QStringLiteral("Inside_height"));
  QWidget* insideHelp = form.helpMark(QStringLiteral("Inside_height"));
  CHECK(inside != nullptr && insideHelp != nullptr);
  if (inside != nullptr && insideHelp != nullptr) {
    CHECK(labelWhole(inside));
    CHECK(inside->sizeHint().height() < 2 * inside->fontMetrics().lineSpacing());
    // Where its buttons are on its line (above the control with it), the
    // label ends before its help mark; alone on its line above the control
    // (the buttons beside the control), it may take the line.
    const bool sharesLine = topIn(inside, &form) < topIn(insideHelp, &form) + insideHelp->height() &&
                            topIn(insideHelp, &form) < topIn(inside, &form) + inside->height();
    if (sharesLine && leftIn(inside, &form) + inside->width() > leftIn(insideHelp, &form)) {
      std::fprintf(stderr,
                   "parameter_form.cpp:%d: Inside height's label at %d,%d %dx%d reaches past its help mark at "
                   "%d,%d %dx%d on its line\n",
                   __LINE__, leftIn(inside, &form), topIn(inside, &form), inside->width(), inside->height(),
                   leftIn(insideHelp, &form), topIn(insideHelp, &form), insideHelp->width(), insideHelp->height());
      ++failures;
    }
  }
  // The help marks of the rows with their buttons above stay in one column.
  QWidget* wallHelp = form.helpMark(QStringLiteral("Wall_Thickness"));
  QWidget* acrossHelp = form.helpMark(QStringLiteral("Dividers_X"));
  CHECK(wallHelp != nullptr && acrossHelp != nullptr && insideHelp != nullptr);
  if (wallHelp != nullptr && acrossHelp != nullptr && insideHelp != nullptr) {
    CHECK(leftIn(wallHelp, &form) == leftIn(insideHelp, &form));
    CHECK(leftIn(acrossHelp, &form) == leftIn(insideHelp, &form));
  }
  // A wrapped label has its row's help mark and fx button on its first
  // line, one center line for both.
  const QLabel* wrapped = form.fieldLabel(QStringLiteral("Dividers_X"));
  const QWidget* wrappedFx = form.findChild<QWidget*>(QStringLiteral("parameterFormBind_Dividers_X"));
  CHECK(wrapped != nullptr && wrappedFx != nullptr);
  if (wrapped != nullptr && wrappedFx != nullptr && acrossHelp != nullptr) {
    const int fxCenter = topIn(wrappedFx, &form) + wrappedFx->height() / 2;
    const int helpCenter = topIn(acrossHelp, &form) + acrossHelp->height() / 2;
    CHECK(std::abs(fxCenter - helpCenter) <= 1);
    if (wrapped->height() >= 2 * wrapped->fontMetrics().height()) {
      CHECK(helpCenter < topIn(wrapped, &form) + wrapped->height() / 2);
    }
  }
  // Place Component's Docked card at the same width, without fx.
  ParameterForm placing([](const QJsonObject&) {});
  placing.setCompact(true);
  placing.resize(across, 2400);
  placing.setForm(fullBinForm());
  placing.show();
  placing.relayout();
  settle();
  wholeIn("Place Component's Docked card", placing, binFields());
}

// mitcad#5610: Insert from Library's width. Its details column, which holds
// the form, grows with the dialog (ParameterForm::columnBeside; the look
// review's narrow 991 px and wide 1100 px dialogs, the results at least
// 560 px); and the form in either dialog's column keeps Size on its lines,
// every label and value whole (before, the form had about 320 px and
// every group stacked).
void libraryWidth() {
  // The splits of the two dialogs (their margins and the handle off).
  constexpr int kNarrowSplit = 991 - 2 * 11 - 6;
  constexpr int kWideSplit = 1100 - 2 * 11 - 6;
  constexpr int kLeast = 340;
  constexpr int kExtra = 14 + 2 * 9;
  constexpr int kResultsLeast = 560;
  const int narrow = ParameterForm::columnBeside(kNarrowSplit, kLeast, kExtra, kResultsLeast);
  const int wide = ParameterForm::columnBeside(kWideSplit, kLeast, kExtra, kResultsLeast);
  CHECK(narrow >= kLeast && kNarrowSplit - narrow >= kResultsLeast);
  CHECK(wide >= kLeast && kWideSplit - wide >= kResultsLeast);
  // The wide dialog's extra room reaches the form, at least a third of it.
  CHECK(wide - narrow >= (1100 - 991) / 3);
  // A very wide dialog gives the column no more than the form uses.
  CHECK(ParameterForm::columnBeside(3000, kLeast, kExtra, kResultsLeast) == ParameterForm::kWidth + kExtra);
  // A dialog at its least keeps the column's least.
  CHECK(ParameterForm::columnBeside(kLeast + kResultsLeast - 40, kLeast, kExtra, kResultsLeast) == kLeast);

  const QStringList size{QStringLiteral("Width"), QStringLiteral("Depth"), QStringLiteral("Height"),
                         QStringLiteral("Inside_height"), QStringLiteral("Outside_height")};
  for (const int width : {narrow - kExtra, wide - kExtra}) {
    const QByteArray room = QStringLiteral("Insert from Library's form at %1 px").arg(width).toUtf8();
    // In a scroll area that fits the form to its width, as the dialog's
    // details page holds it.
    QScrollArea area;
    area.setFrameShape(QFrame::NoFrame);
    area.setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    area.setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    area.setWidgetResizable(true);
    auto* owned = new ParameterForm([](const QJsonObject&) {});
    ParameterForm& form = *owned;
    auto* holder = new QWidget;
    auto* holderLayout = new QHBoxLayout(holder);
    holderLayout->setContentsMargins(0, 0, 0, 0);
    form.addLeadingRow(QStringLiteral("Version"), holder);
    auto* versions = new QComboBox;
    versions->addItem(QStringLiteral("v1.0.0 (b055aba)"));
    holderLayout->addWidget(versions);
    area.setWidget(owned);
    area.resize(width, 600);
    form.setForm(fullBinForm());
    area.show();
    form.relayout();
    settle();
    CHECK(form.width() == width);
    // Every text whole and every row as high as it needs, the form higher
    // than the area, which scrolls it.
    wholeIn(room.constData(), form, binFields());
    CHECK(form.height() > area.viewport()->height());
    for (const QString& name : size) {
      QLabel* label = form.fieldLabel(name);
      QWidget* control = form.control(name);
      CHECK(label != nullptr && control != nullptr);
      if (label != nullptr && control != nullptr) {
        // On its line: the label before its control, at one height.
        if (leftIn(label, &form) + label->width() > leftIn(control, &form)) {
          std::fprintf(stderr, "parameter_form.cpp:%d: in %s: %s stacked\n", __LINE__, room.constData(),
                       qPrintable(name));
          ++failures;
        }
      }
    }
  }
}

// Where the bin's form shows its rows (mitcad#5731): the controls of the
// shown, labelled rows on their lines (their left and right edges in the
// form) and of those with their labels above (their right edges); the
// rows' drop-down counts with them, on its line where it is right of the
// form's left (a stacked row at depth 0 starts there).
struct ShownColumns {
  QVector<int> lineStarts;
  QVector<int> lineEnds;
  QVector<int> stackedEnds;
};

ShownColumns shownColumns(ParameterForm& form) {
  ShownColumns shown;
  for (const QString& name : binFields()) {
    QWidget* control = form.control(name);
    QLabel* label = form.fieldLabel(name);
    if (control == nullptr || label == nullptr || label->text().isEmpty() || qobject_cast<QCheckBox*>(control) != nullptr ||
        !control->isVisibleTo(&form)) {
      continue;
    }
    const int left = leftIn(control, &form);
    if (topIn(label, &form) + label->height() <= topIn(control, &form)) {
      shown.stackedEnds << left + control->width();
    } else {
      shown.lineStarts << left;
      shown.lineEnds << left + control->width();
    }
  }
  QComboBox* rows = form.rowChooser();
  if (rows != nullptr && rows->isVisibleTo(&form)) {
    const int left = leftIn(rows, &form);
    if (left > 0) {
      shown.lineStarts << left;
      shown.lineEnds << left + rows->width();
    } else {
      shown.stackedEnds << left + rows->width();
    }
  }
  return shown;
}

// The bin's whole form (with its rows' drop-down or without) as an options
// form under a card's own rows, whose labels need `outerStart` and whose
// widest field `outerNeed` (ParameterForm::setOuterRows), in a room of
// `width`: the card's rows on their lines only in a column that a shown row
// of the form uses, its controls starting there; under their labels where
// the form's rows all are, ending where the form's stacked controls end.
// `expectInLine`: whether the card's rows are to be on their lines, where
// the room decides it (else either, the columns checked as laid out);
// `allStacked`: every shown row of the form is to be stacked in the room.
void ownerRowsIn(const char* room, int width, bool compact, bool bindable, bool rows, int outerStart, int outerNeed,
                 std::optional<bool> expectInLine, bool allStacked) {
  ParameterForm form([](const QJsonObject&) {});
  form.setCompact(compact);
  if (bindable) {
    form.setBindable([](const forms::Field& field) { return field.option; });
  }
  QJsonObject json = fullBinForm();
  if (!rows) {
    json.insert(QStringLiteral("rows"), QJsonArray());
    json.insert(QStringLiteral("row"), QJsonValue(QJsonValue::Null));
  }
  form.setOuterRows(outerStart, outerNeed);
  form.resize(width, 2400);
  form.setForm(json);
  form.show();
  form.relayout();
  settle();
  const ShownColumns shown = shownColumns(form);
  const auto fail = [room, &form, &shown](const QString& what, int line) {
    std::fprintf(stderr,
                 "parameter_form.cpp:%d: in %s: %s (controls from %d to %d, the card's rows %s; %d rows on their "
                 "lines, %d stacked)\n",
                 line, room, qPrintable(what), form.controlsStart(), form.controlsEnd(),
                 form.outerInLine() ? "on their lines" : "stacked", static_cast<int>(shown.lineStarts.size()),
                 static_cast<int>(shown.stackedEnds.size()));
    ++failures;
  };
  const auto near = [](int a, int b) { return std::abs(a - b) <= 1; };
  if (allStacked && (!shown.lineStarts.isEmpty() || shown.stackedEnds.isEmpty())) {
    fail(QStringLiteral("not every shown row of the form stacked"), __LINE__);
  }
  if (expectInLine && *expectInLine != form.outerInLine()) {
    fail(*expectInLine ? QStringLiteral("the card's rows not on their lines")
                       : QStringLiteral("the card's rows on their lines"),
         __LINE__);
  }
  if (form.controlsEnd() < 0) {
    fail(QStringLiteral("no controls' end at the form's width"), __LINE__);
  }
  // Never a column that no shown row of the form uses.
  if (shown.lineStarts.isEmpty() != (form.controlsStart() < 0)) {
    fail(QStringLiteral("a controls' start reported with no row on its line, or none with one"), __LINE__);
  }
  if (form.outerInLine() && form.controlsStart() < 0) {
    fail(QStringLiteral("the card's rows on their lines without the form's column"), __LINE__);
  }
  for (const int start : std::as_const(shown.lineStarts)) {
    if (!near(start, form.controlsStart())) {
      fail(QStringLiteral("a control on its line starting at %1").arg(start), __LINE__);
    }
  }
  // The card's fields end where the form's controls of its layout end:
  // those on their lines, or those stacked.
  // (Stacked with every row of the form on its line, where the card's
  // fields have not the room there: the form's controls' end.)
  const QVector<int>& ends = form.outerInLine() || shown.stackedEnds.isEmpty() ? shown.lineEnds : shown.stackedEnds;
  for (const int end : ends) {
    if (!near(end, form.controlsEnd())) {
      fail(QStringLiteral("a control of the card's layout ending at %1").arg(end), __LINE__);
    }
  }
}

// mitcad#5731: Place Component's and Edit Options' cards with the bin's
// whole form, whose sections are stacked at a card's width (the look
// review's 256 px Docked and 262 px Floating cards): the card's own rows
// (Place On, Mount Frame, Rotate, Offset: labels of about 90 px, fields of
// about 100 px) never line up with a column no row of the form uses; in a
// room where every row of the form is stacked, they are stacked too; with
// room for every row, they are on their lines in the form's column, and
// stacked where their fields have not the room there.
void ownerRowsWithTheForm() {
  ownerRowsIn("a narrow card, every row stacked", 180, true, true, false, 98, 100, false, true);
  ownerRowsIn("Edit Options' Docked card", 256, true, true, true, 98, 100, std::nullopt, false);
  ownerRowsIn("Place Component's Docked card", 256, true, false, true, 98, 100, std::nullopt, false);
  ownerRowsIn("a Floating card", 262, true, true, true, 98, 100, std::nullopt, false);
  ownerRowsIn("a Floating card without rows", 262, true, true, false, 98, 100, std::nullopt, false);
  ownerRowsIn("a wide room", 520, false, false, true, 98, 100, true, false);
  ownerRowsIn("a wide room, the card's fields too wide", 520, false, false, true, 98, 1000, false, false);
}

// mitcad#6893: where the form's rows are stacked, a check box's row is one
// line: the box carries its label's text, with no empty label's line above
// it.
void stackedCheckBoxes() {
  ParameterForm form([](const QJsonObject&) {});
  form.setCompact(true);
  form.resize(180, 2400);
  form.setForm(fullBinForm());
  form.show();
  form.relayout();
  settle();
  int boxes = 0;
  for (const QString& name : binFields()) {
    const auto* box = qobject_cast<const QCheckBox*>(form.control(name));
    if (box == nullptr || !box->isVisibleTo(&form)) {
      continue;
    }
    ++boxes;
    const QLabel* label = form.fieldLabel(name);
    CHECK(!box->text().isEmpty());
    CHECK(label != nullptr && !label->isVisibleTo(&form));
    CHECK(topIn(box, box->parentWidget()) < box->fontMetrics().height());
  }
  CHECK(boxes > 0);
}

// The bin's whole form with its Base section as the library's bin has it
// (mitcad#6341): the longest choice of Holes "Magnets and screws", and the
// check box "Holes in the corners only", hidden while Holes is None, whose
// room counts all the same; and the bin's own presets (mitcad#6592), the
// values shown of none of them (Custom).
QJsonObject libraryBinForm() {
  QJsonObject json = fullBinForm();
  QJsonArray top = json.value(QStringLiteral("sections")).toArray();
  QJsonObject bin = top.at(0).toObject();
  QJsonArray subsections = bin.value(QStringLiteral("sections")).toArray();
  QJsonObject base = subsections.at(1).toObject();
  QJsonArray fields = base.value(QStringLiteral("fields")).toArray();
  QJsonObject holes = fields.at(1).toObject();
  holes.insert(QStringLiteral("allowed"),
               QJsonArray{choice(QStringLiteral("None"), QStringLiteral("None")),
                          choice(QStringLiteral("Magnet"), QStringLiteral("Magnets")),
                          choice(QStringLiteral("Screw"), QStringLiteral("Screws")),
                          choice(QStringLiteral("Both"), QStringLiteral("Magnets and screws"))});
  fields.replace(1, holes);
  QJsonObject corners = field(QStringLiteral("Corners_Only"), QStringLiteral("boolean"), QString(),
                              QStringLiteral("checkbox"), QStringLiteral("0"), 0, QStringLiteral("0"));
  corners.insert(QStringLiteral("label"), QStringLiteral("Holes in the corners only"));
  corners.insert(QStringLiteral("help"), QStringLiteral("Holes only in the four outer corners"));
  corners.insert(QStringLiteral("option"), true);
  corners.insert(QStringLiteral("visible"), false);
  fields.append(corners);
  base.insert(QStringLiteral("fields"), fields);
  subsections.replace(1, base);
  bin.insert(QStringLiteral("sections"), subsections);
  top.replace(0, bin);
  json.insert(QStringLiteral("sections"), top);
  QJsonArray rows;
  for (const QString& name :
       {QStringLiteral("1x1x3"), QStringLiteral("1x1 Small Parts"), QStringLiteral("2x1x6 Dividers"),
        QStringLiteral("1x2x3 Half Grid Magnets"), QStringLiteral("2x3x6 Magnets"), QStringLiteral("3x2x6 Notched")}) {
    rows.append(QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("designation"), QString()}});
  }
  json.insert(QStringLiteral("rows"), rows);
  json.insert(QStringLiteral("row"), QJsonValue(QJsonValue::Null));
  return json;
}

// The width at which a drop-down shows its longest choice whole: the text,
// 1 px in from each side of the style's room for it, and what the style
// keeps beside that room.
int longestChoiceRoom(const QComboBox* combo) {
  QStyleOptionComboBox option;
  option.initFrom(combo);
  option.editable = combo->isEditable();
  option.frame = combo->hasFrame();
  const QRect text = combo->style()->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, combo);
  int longest = 0;
  for (int i = 0; i < combo->count(); ++i) {
    longest = std::max(longest, combo->fontMetrics().horizontalAdvance(combo->itemText(i)));
  }
  return longest + 2 + combo->width() - text.width();
}

// The narrowest label column that holds a field's label wrapped as far as
// its words allow: from the form's left, with the text's 2 px and the room
// of a rule warning's icon after it.
int narrowestColumn(const QLabel* label, const QWidget* form) {
  const auto wrappedWidth = [label](int room) {
    return label->fontMetrics().boundingRect(QRect(0, 0, room, 1 << 16), Qt::TextWordWrap, label->text()).width();
  };
  int room = 1;
  while (wrappedWidth(room) > room) {
    ++room;
  }
  return leftIn(label, form) + room + 2 + uiIconSize(16) + 4;
}

// mitcad#5869, mitcad#6341: the bin's whole form, compact, on a wide Docked
// card, in a scroll area as the panel holds it: the 418 px a Command panel
// of 480 px gives it, and 440 px; as Place Component shows it (no fx
// buttons) and as Edit Options does (the fx buttons on the options). Every
// labelled row is on its line, its control at the form's one column and
// ending where every other does, with a label column wider than a narrow
// card's 120 px; no label elided and no value cut: a label or a check box's
// text too long for its room wraps at its words, the row's control and
// buttons on its first line. One row may stand under its label
// (mitcad#6592): Preset, only where its longest choice has no room beside
// the narrowest column the fields' wrapped labels need (at 418 px with the
// fx buttons "1x2x3 Half Grid Magnets" needs 177 px, and "Compartments"
// leaves 156). The narrow cards keep the compact column, the long labels
// of Interior above their controls.
void wideDockedCard() {
  constexpr int kCompactColumn = 120;
  const QStringList labelled{
      QStringLiteral("Width"),          QStringLiteral("Depth"),           QStringLiteral("Height"),
      QStringLiteral("Inside_height"),  QStringLiteral("Outside_height"),  QStringLiteral("Base"),
      QStringLiteral("Holes"),          QStringLiteral("Lip"),             QStringLiteral("Wall_Thickness"),
      QStringLiteral("Floor_Thickness"), QStringLiteral("Divider_Thickness"), QStringLiteral("Dividers_X"),
      QStringLiteral("Dividers_Y")};
  for (const int width : {418, 440}) {
    for (const bool bindable : {false, true}) {
      const QByteArray room = QStringLiteral("%1 wide Docked card at %2 px")
                                  .arg(bindable ? QStringLiteral("Edit Options'") : QStringLiteral("Place Component's"))
                                  .arg(width)
                                  .toUtf8();
      QScrollArea area;
      area.setFrameShape(QFrame::NoFrame);
      area.setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
      area.setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
      area.setWidgetResizable(true);
      auto* owned = new ParameterForm([](const QJsonObject&) {});
      ParameterForm& form = *owned;
      form.setCompact(true);
      if (bindable) {
        form.setBindable([](const forms::Field& field) { return field.option; });
      }
      area.setWidget(owned);
      area.resize(width, 600);
      form.setForm(libraryBinForm());
      area.show();
      form.relayout();
      settle();
      const auto fail = [&room, &form](const QString& what, int line) {
        std::fprintf(stderr,
                     "parameter_form.cpp:%d: in %s: %s (form %d px, label column %d, controls from %d to %d)\n", line,
                     room.constData(), qPrintable(what), form.width(), form.labelColumn(), form.controlsStart(),
                     form.controlsEnd());
        ++failures;
      };
      if (form.width() != width) {
        fail(QStringLiteral("the form not at the card's width"), __LINE__);
      }
      // Every text whole and every row as high as it needs.
      wholeIn(room.constData(), form, binFields());
      if (form.labelColumn() <= kCompactColumn) {
        fail(QStringLiteral("the narrow card's column"), __LINE__);
      }
      // The look's Done-when: no row of the form logged as stacked, but
      // Preset where it has no room (below).
      bool presetStacked = false;
      const QStringList logged = form.layoutText().split(QLatin1Char('\n'));
      for (const QString& entry : logged) {
        if (entry.endsWith(QStringLiteral(" Preset label stacked, value whole"))) {
          presetStacked = true;
        } else if (entry.contains(QStringLiteral("label stacked"))) {
          fail(QStringLiteral("a row stacked: ") + entry, __LINE__);
        }
      }
      QComboBox* presets = form.rowChooser();
      if (!presets->isVisibleTo(&form) || presets->count() != 6) {
        fail(QStringLiteral("not the bin's six presets"), __LINE__);
      }
      if (!valueWhole(presets)) {
        fail(QStringLiteral("a preset's name cut"), __LINE__);
      }
      const int presetsLeft = leftIn(presets, &form);
      if (std::abs(presetsLeft - (presetStacked ? 0 : form.controlsStart())) > 1 ||
          std::abs(presetsLeft + presets->width() - form.controlsEnd()) > 1) {
        fail(QStringLiteral("Preset's control from %1 to %2").arg(presetsLeft).arg(presetsLeft + presets->width()),
             __LINE__);
      }
      if (presetStacked) {
        int column = 0;
        QString widest;
        for (const QString& name : labelled) {
          const QLabel* label = form.fieldLabel(name);
          const int least = label != nullptr ? narrowestColumn(label, &form) : 0;
          if (least > column) {
            column = least;
            widest = name;
          }
        }
        // 8 px between the column and the controls.
        const int left = form.controlsEnd() - 8 - column;
        const int need = longestChoiceRoom(presets);
        if (need <= left) {
          fail(QStringLiteral("Preset stacked with room on its line: %1 px needed, %2 px past the %3 px of %4's label")
                   .arg(need)
                   .arg(left)
                   .arg(column)
                   .arg(widest),
               __LINE__);
        }
      }
      const auto centre = [&form](const QWidget* widget) { return topIn(widget, &form) + widget->height() / 2; };
      for (const QString& name : labelled) {
        const QLabel* label = form.fieldLabel(name);
        const QWidget* control = form.control(name);
        const QWidget* help = form.helpMark(name);
        if (label == nullptr || control == nullptr || help == nullptr) {
          fail(name + QStringLiteral(" without its label, control or help mark"), __LINE__);
          continue;
        }
        // On its line: the label before its control, the control at the
        // form's column and ending where the form's controls do.
        if (leftIn(label, &form) + label->width() > leftIn(control, &form)) {
          fail(name + QStringLiteral(" stacked"), __LINE__);
          continue;
        }
        const int left = leftIn(control, &form);
        if (std::abs(left - form.controlsStart()) > 1 || std::abs(left + control->width() - form.controlsEnd()) > 1) {
          fail(QStringLiteral("%1's control from %2 to %3, not in the form's column")
                   .arg(name)
                   .arg(left)
                   .arg(left + control->width()),
               __LINE__);
        }
        // Its help mark on the control's center line, and both on the first
        // line of a label wrapped beside them.
        if (help->isVisibleTo(&form) && std::abs(centre(help) - centre(control)) > 1) {
          fail(name + QStringLiteral("'s help mark not on its control's line"), __LINE__);
        }
        const int lineHeight = label->fontMetrics().height();
        if (label->height() >= 2 * lineHeight && centre(control) >= topIn(label, &form) + label->height() / 2) {
          fail(name + QStringLiteral("'s control not on its wrapped label's first line"), __LINE__);
        }
      }
      // A check box's text wrapped beside its buttons has them on its first
      // line too.
      const QWidget* custom = form.control(QStringLiteral("Custom_Compartments"));
      const QWidget* customHelp = form.helpMark(QStringLiteral("Custom_Compartments"));
      if (custom == nullptr || customHelp == nullptr) {
        fail(QStringLiteral("no check box Custom compartments"), __LINE__);
      } else if (custom->height() >= 2 * custom->fontMetrics().height() &&
                 centre(customHelp) >= topIn(custom, &form) + custom->height() / 2) {
        fail(QStringLiteral("Custom compartments' help mark not on its text's first line"), __LINE__);
      }
    }
  }
  // The narrow cards (256 to 300 px Docked, 262 px Floating) keep the
  // compact column, Interior's long labels above their controls.
  for (const int width : {256, 262, 300}) {
    ParameterForm narrow([](const QJsonObject&) {});
    narrow.setCompact(true);
    narrow.setBindable([](const forms::Field& field) { return field.option; });
    narrow.resize(width, 2400);
    narrow.setForm(libraryBinForm());
    narrow.show();
    narrow.relayout();
    settle();
    CHECK(narrow.labelColumn() <= kCompactColumn);
    CHECK(narrow.layoutText().contains(QStringLiteral(" Dividers_X label stacked")));
  }
}

// mitcad#5902: Edit Options as the narrow Docked card of the look run (a
// Command panel of 256 to 300 px; the stacked fields at the second depth
// about 190 px wide), compact, under the card's own rows, the fx buttons on
// the options as Edit Options offers them (an option of the component, not
// kept per occurrence, not driven). Inside height and Outside height are the
// design's outputs: driven by a formula, no option, so they never show a
// reset or an fx button, only their help mark. Their labels above their
// controls take the room of those two buttons: whole on one line, never
// elided, ending before the help mark where it is on their line; no value
// of the form cut.
void narrowDockedOutputs() {
  const QStringList outputs{QStringLiteral("Inside_height"), QStringLiteral("Outside_height")};
  // The bin's whole form with its heights driven by a formula, as the
  // library's bin answers the form query.
  QJsonObject json = fullBinForm();
  QJsonArray top = json.value(QStringLiteral("sections")).toArray();
  QJsonObject bin = top.at(0).toObject();
  QJsonArray subsections = bin.value(QStringLiteral("sections")).toArray();
  for (qsizetype i = 0; i < subsections.size(); ++i) {
    QJsonObject sub = subsections.at(i).toObject();
    QJsonArray fields = sub.value(QStringLiteral("fields")).toArray();
    for (qsizetype j = 0; j < fields.size(); ++j) {
      QJsonObject entry = fields.at(j).toObject();
      if (outputs.contains(entry.value(QStringLiteral("name")).toString())) {
        entry.insert(QStringLiteral("formula"), QStringLiteral("Total_H - Floor_Z"));
        entry.insert(QStringLiteral("driven"), true);
        entry.insert(QStringLiteral("option"), false);
        fields.replace(j, entry);
      }
    }
    sub.insert(QStringLiteral("fields"), fields);
    subsections.replace(i, sub);
  }
  bin.insert(QStringLiteral("sections"), subsections);
  top.replace(0, bin);
  json.insert(QStringLiteral("sections"), top);

  for (const int width : {238, 256}) {
    const QString room = QStringLiteral("Edit Options' narrow Docked card at %1 px").arg(width);
    const auto checkIn = [&room](bool condition, const QString& what, int line) {
      if (!condition) {
        std::fprintf(stderr, "parameter_form.cpp:%d: in %s: %s\n", line, qPrintable(room), qPrintable(what));
        ++failures;
      }
    };
    ParameterForm form([](const QJsonObject&) {});
    form.setCompact(true);
    form.setBindable(
        [](const forms::Field& field) { return field.option && !field.perOccurrence && !field.driven; });
    form.setOuterRows(98, 100);
    form.resize(width, 2400);
    form.setForm(json);
    form.show();
    form.relayout();
    settle();
    const QString log = form.layoutText();
    checkIn(!log.isEmpty(), QStringLiteral("the layout logged"), __LINE__);
    checkIn(!log.contains(QStringLiteral("value cut")), QStringLiteral("no value cut: ") + log, __LINE__);
    for (const QString& name : outputs) {
      checkIn(!log.contains(QStringLiteral("layout: %1 label elided").arg(name)),
              name + QStringLiteral("'s label not elided in the log: ") + log, __LINE__);
      QLabel* label = form.fieldLabel(name);
      QWidget* control = form.control(name);
      QWidget* help = form.helpMark(name);
      checkIn(label != nullptr && control != nullptr && help != nullptr,
              name + QStringLiteral(" has a label, a control and a help mark"), __LINE__);
      if (label == nullptr || control == nullptr || help == nullptr) {
        continue;
      }
      checkIn(labelWhole(label),
              name + QStringLiteral("'s label whole (%1 px for a text of %2 px)")
                         .arg(label->width())
                         .arg(label->fontMetrics().horizontalAdvance(label->text())),
              __LINE__);
      checkIn(!label->toolTip().startsWith(label->text()), name + QStringLiteral("'s label not elided"), __LINE__);
      checkIn(label->sizeHint().height() < 2 * label->fontMetrics().lineSpacing(),
              name + QStringLiteral("'s label on one line"), __LINE__);
      checkIn(valueWhole(control), name + QStringLiteral("'s value whole"), __LINE__);
      // No reset and no fx button on an output; its help mark shown.
      const QWidget* reset = form.resetButton(name);
      const QWidget* fx = form.bindButton(name);
      checkIn(reset == nullptr || !reset->isVisibleTo(&form), name + QStringLiteral(" shows no reset button"),
              __LINE__);
      checkIn(fx == nullptr || !fx->isVisibleTo(&form), name + QStringLiteral(" shows no fx button"), __LINE__);
      checkIn(help->isVisibleTo(&form), name + QStringLiteral("'s help mark shown"), __LINE__);
      // Where the help mark is on the label's line (the buttons above the
      // control), the label ends before it.
      const bool sharesLine = topIn(label, &form) < topIn(help, &form) + help->height() &&
                              topIn(help, &form) < topIn(label, &form) + label->height();
      checkIn(!sharesLine || leftIn(label, &form) + label->width() <= leftIn(help, &form),
              name + QStringLiteral("'s label reaches past its help mark"), __LINE__);
    }
  }
}

// The Form tab's page (mitcad#6527): its scroll bar hidden while the form
// fits and shown while it is higher than the view, as the window's height
// or the form's fields change; the form as wide with the bar as without it,
// in a narrow and a wide window.
void formPage() {
  for (const int width : {420, 720, 1580}) {
    auto* form = new ParameterForm([](const QJsonObject&) {});
    FormPage page(form);
    const QScrollBar* bar = page.verticalScrollBar();
    form->setForm(fullBinForm());
    page.resize(width, 2000);
    page.show();
    settle();
    CHECK(page.neededHeight() <= page.viewport()->height());
    CHECK(!bar->isVisible());
    CHECK(page.scrollBarText().startsWith(QStringLiteral("hidden: ")));
    const int formWidth = form->width();
    CHECK(formWidth > 0 && formWidth <= width - bar->sizeHint().width());

    // A lower window: the form no longer fits.
    page.resize(width, 200);
    settle();
    CHECK(page.neededHeight() > page.viewport()->height());
    CHECK(bar->isVisible() && bar->maximum() > 0);
    CHECK(page.scrollBarText().startsWith(QStringLiteral("shown: ")));
    CHECK(form->width() == formWidth);

    // Just high enough: no bar; one pixel less brings it.
    const int needed = page.neededHeight();
    page.resize(width, needed);
    settle();
    CHECK(!bar->isVisible());
    CHECK(form->width() == formWidth);
    page.resize(width, needed - 1);
    settle();
    CHECK(bar->isVisible());
    CHECK(form->width() == formWidth);

    // The same window with fewer fields, then with all of them again.
    form->setForm(bracket(false, 3, false));
    settle();
    CHECK(page.neededHeight() < needed);
    CHECK(!bar->isVisible());
    CHECK(form->width() == formWidth);
    form->setForm(fullBinForm());
    settle();
    CHECK(bar->isVisible());
    CHECK(form->width() == formWidth);
  }
}

} // namespace

int parameterFormTests() {
  failures = 0;
  editsHeld();
  readsTheForm();
  buildsAndSends();
  laysOut();
  leadingRows();
  compactForm();
  narrowCard();
  roomsOfTheForm();
  editOptionsCard(256);
  editOptionsCard(238);
  libraryWidth();
  ownerRowsWithTheForm();
  stackedCheckBoxes();
  wideDockedCard();
  narrowDockedOutputs();
  formPage();
  return failures;
}
MITCAD_UNIT_TEST(parameterFormTests);
