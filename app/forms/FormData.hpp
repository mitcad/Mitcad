// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::forms {

// A design's parameter form as data (docs/parameter-forms.md, "The `form`
// query"; mitcad#2691): what the model's `form` query answers, read into
// plain structs without any widget, and the commands an edit of the form
// sends. Plain Qt Core: the form panel (ParameterForm) builds its controls
// from it, and the unit test parameter_form reads it without a model.

// One of a choice's allowed values: `value` as `configure` takes it back
// (a text, or a number in mm or rad), `text` its value in its unit, and
// the form properties' `label` and `picture` for it.
struct Choice {
  QJsonValue value;
  QString text;
  QString label;
  QString picture;
  // The constant that chooses it ("'flat'", "40 mm"), as a parameter's
  // expression writes it; empty where the query gave none.
  QString expression;

  // What the form shows: the label, else the text.
  QString shown() const;
};

// What a field is shown as.
enum class Control {
  Number,   // a field of a number with its unit
  Spin,     // an integer's spin box
  Slider,   // a slider with its value's field beside it
  CheckBox, // a boolean
  DropDown, // a choice
  Pictures, // a choice shown as pictures
  Text,     // a text field
};

// A published parameter on the form.
struct Field {
  QString name;
  QString label;
  QString help;
  QString type;   // number, integer, boolean, choice, text
  QString unit;   // empty for a unitless one
  QString widget; // field, slider, checkbox, dropdown, pictures
  QString expression;
  QJsonValue value; // mm or rad, or the text
  QString text;     // the value in its unit ("40 mm")
  QString formula;  // the driven default's expression; empty without one
  bool overridden = false; // its expression is not its formula
  bool driven = false;     // a formula that is not its default: read-only
  bool option = false;     // an option of the configurations
  bool visible = true;
  // `allowed`: the choices, or a range in the field's unit.
  QVector<Choice> choices;
  std::optional<double> min;
  std::optional<double> max;
  std::optional<double> step;
  QString minText;
  QString maxText;
  QStringList restrictedBy;
  // The messages of the rule warnings whose condition names it
  // (mitcad#2691; all of them are also the form's `warnings`).
  QStringList warnings;
  // An option an inserted component keeps per occurrence (`per_occurrence`,
  // mitcad#2691: a label's text), not per component.
  bool perOccurrence = false;
  // Set by the form panel, not by the query (ParameterForm::setBindable,
  // setBindings): whether the field offers its fx button, and the
  // expression it is bound to (empty: not bound). A bound field shows the
  // expression instead of its control.
  bool bindable = false;
  QString binding;
  // Set by the form panel too (ParameterForm::setApplied, mitcad#6708): the
  // value shown is not applied to the design yet, and the design's own
  // value as the form shows it.
  bool unapplied = false;
  QString applied;

  // The label shown: `label`, else the name with `_` as spaces.
  QString shownLabel() const;
  Control control() const;
  // The value as a number in the field's unit: from its text, else its value.
  double number() const;
  // Whether a boolean is on.
  bool checked() const;
  // The choice the value is, -1 for none.
  int choiceIndex() const;
  // What the field's control is built from: a field whose shape is the
  // same keeps its control when the form is read again (only its value,
  // its visibility and its reset button change).
  QString shape() const;
};

// A parameter group on the form: a section with its own fields and its
// subsections.
struct Section {
  QString group; // the group's path
  QString label;
  QString help;
  QString icon;
  bool collapsed = false;
  bool visible = true;
  QVector<Field> fields;
  QVector<Section> sections;

  // The title shown: `label`, else the group's own name.
  QString shownLabel() const;
};

// A configuration row the values can be set to.
struct Row {
  QString name;
  QString designation;
};

// How the configuration's rows are offered (docs/ui-conventions.md,
// Configurations: Preset, Row; the owner, 29 November 2026): the form, the
// Configuration bar, Edit Options and Derived Component's panel alike.
enum class RowChoice {
  None,   // no rows: nothing
  Preset, // Only these rows off: a row is a preset that fills in the
          // options; the Preset chooser, Custom for a combination of none
  Row,    // Only these rows on, the options not choosing a row (a table
          // without options its rows choose, rows that share a
          // combination): the Row chooser, No row for none
  Shown,  // Only these rows on, the options choosing the row: no chooser,
          // the row shown read-only under the options
};
// The way for a table with or without rows, closed (Only these rows) or
// not, whose options choose its rows or not (the queries'
// `rows_by_options`).
RowChoice rowChoice(bool rows, bool closed, bool rowsByOptions);
// The chooser's label (Preset, Row), its tooltip and the text it shows for
// a combination of no row (Custom, No row); empty for None and Shown.
QString rowChooserLabel(RowChoice choice);
QString rowChooserTip(RowChoice choice);
QString noRowText(RowChoice choice);
// A row as Shown shows it: its designation, else its name; and the line's
// tooltip, which names the row.
QString shownRow(const QString& name, const QString& designation);
QString shownRowTip(const QString& name);
// For the logs: none, preset, row, shown.
QString rowChoiceName(RowChoice choice);

struct Form {
  QVector<Field> fields; // published parameters of no group
  QVector<Section> sections;
  QVector<Row> rows;
  QString row; // the row the values match, empty for none
  bool closed = false;        // Only these rows
  bool rowsByOptions = false; // the options' values choose the row
  QStringList problems;
  // The messages of the rules' warnings (`warn`, mitcad#2691): the values
  // are allowed, but worth a warning.
  QStringList warnings;

  // No field at all, in no section.
  bool isEmpty() const;
  // A field by its name, null when the form has none.
  const Field* field(const QString& name) const;
  // A row by its name, null for none.
  const Row* findRow(const QString& name) const;
  // How its rows are offered (above).
  RowChoice rowChoice() const;
};

Form readForm(const QJsonObject& form);

// The designation of the row the form's values choose as a tool card shows
// it (mitcad#6920: Place Component, Edit Options): empty for a row without
// one, whose bare name says nothing there, and for one a field of the form
// shows already.
QString cardDesignation(const Form& form);
// Whether a tool card's form shows a designation itself (mitcad#7050), so
// that the card adds no line of its own with it: in the row under the
// fields, in a field, or as the name of the row its chooser shows.
bool cardShowsDesignation(const Form& form, const QString& designation);

// The commands an edit sends: `configure` with one value, `null` to put a
// driven default's formula back, `apply_configuration` for a row.
QJsonObject configureCommand(const QString& name, const QJsonValue& value);
QJsonObject resetCommand(const QString& name);
QJsonObject applyRowCommand(const QString& row);

// A value of the form's commands (a `configure` value: a text, a number in
// mm or rad or unitless, a boolean, a number's text with its unit) as the
// constant expression an inserted component's `parameters` keep
// (mitcad#2691, places 2 and 3 of docs/parameter-forms.md): a choice's own
// expression, a text quoted ('Oak', a quote doubled), a boolean 1 or 0, a
// number as the form writes it, anything else (a number with its unit, a
// formula) as it is; null stays null (the value reset).
QJsonValue parameterExpression(const Field& field, const QJsonValue& value);
// A text as an expression's quoted text: 'Oak', 'It''s'.
QString quotedText(const QString& text);

// What a typed value sends: a text as typed; a bare number gets the
// field's unit and a decimal point ("40" is "40 mm", "2,5" is "2.5 mm"),
// a unitless one is sent as a number; anything else as typed.
QJsonValue typedValue(const Field& field, const QString& typed);

// A slider's scale: its positions from the minimum in steps (the field's
// step, else a thousand positions; an integer's in steps of 1).
struct SliderScale {
  int positions = 0;
  double min = 0.0;
  double max = 0.0;
  double increment = 0.0;
};
std::optional<SliderScale> sliderScale(const Field& field);
int sliderPosition(const SliderScale& scale, double number);
double sliderNumber(const SliderScale& scale, int position);
// The value a slider's position sends: an integer as a number, a number
// with its unit ("45 mm"), a unitless number as a number.
QJsonValue sliderValue(const Field& field, const SliderScale& scale, int position);
// A number as the form writes it ("45", "2.5").
QString numberText(double number);

// The form as one log line for UI tests: "[Size] Width = 2 (spin), Finish
// = Matte (dropdown); [Holes] Holes = on (checkbox), Hole_D = 5 mm (field,
// hidden)", by the fields' names, with "row Standard; " first when the
// design has rows, the published parameters of no group before the
// sections, "by formula", "overridden", "per occurrence", "bound" and "not
// applied" among a field's marks (a bound field's value is its expression) and
// ", collapsed" or ", hidden" after a section's path; "empty" without
// fields.
QString formLog(const Form& form);
// A message as a sentence where the form shows it (docs/ui-conventions.md,
// Text style rule 5): its first letter in capitals and a period at its end
// unless it ends in one ("a wall this thin may break" is "A wall this thin
// may break."). The message itself, as the rule writes it, stays in the
// logs and the `form` query.
QString sentence(const QString& message);
// A control's name for the log: field, spin, slider, checkbox, dropdown,
// pictures, text.
QString controlName(Control control);

} // namespace mitcad::forms
