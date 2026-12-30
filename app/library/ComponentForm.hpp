// SPDX-License-Identifier: MIT
#pragma once

// The form of a configurable design where it is inserted (mitcad#2691;
// docs/parameter-forms.md, "The form panel in the app", places 2 and 3;
// app/COMMANDS.md "Forms of inserted components"): the `form` queries the
// app asks, what the form panel's edits change in what a dialog keeps while
// it is open, and the commands its OK runs. Plain Qt Core and the form's
// data (forms/FormData), read by the unit test component_form.
//
// - Edit Options… of an inserted component (ComponentEdit): the source
//   design's form with the component's values (`form` with `component`),
//   the values tried there as the component's `parameters` (constants, and
//   formulas of the parent design's parameters that bind an option), the
//   row chosen as `config`, the occurrence for the per-occurrence options;
//   OK sends `set_component_parameters` with what changed (and its
//   `occurrence` when only this occurrence is to change) and
//   `set_occurrence_parameters` for the per-occurrence options.
// - Insert from Library (LibraryEdit): a library design's form before it
//   is inserted (`form` with `library` and `values`); Insert sends
//   `insert_component` with the values as `parameters` and the row they
//   match as `library.config`.

#include <functional>
#include <optional>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "../forms/FormData.hpp"

namespace mitcad::componentform {

// What Edit Options… keeps of an inserted component while it is open.
struct ComponentEdit {
  QString component;     // its uid
  QString occurrence;    // the occurrence it was opened on (its uid); empty: none
  int occurrences = 1;   // how many occurrences the component has
  bool onlyThis = false; // the scope chosen: only `occurrence` changes
  QString startConfig;   // the component's own row (`config`); empty: none
  QString config;        // another row chosen on the form; empty: its own
  // The component's option expressions as it keeps them, and as they are
  // now ({option: expression}; a formula of the parent design's parameters
  // binds the option). An option not in `now` takes its row's value.
  QJsonObject own;
  QJsonObject now;
  // The per-occurrence options' values edited here, as expressions (null:
  // back to the component's), and the form's per-occurrence fields.
  QJsonObject occurrenceValues;
  QStringList perOccurrence;
  // The form query names the occurrence (the form has per-occurrence
  // fields, whose values are the occurrence's).
  bool askOccurrence = false;
  // Modeled threads changed to this (mitcad#6716); none: as they are.
  std::optional<bool> modeledThreads;
};

// Whether a query's answer is a failure, and its message: the runners
// answer a refused query as {"error": {"message"}}. A form's own `error`
// (a text or null: why a component's source cannot be made with its
// values) is part of a form that was read, not a failure.
bool failed(const QJsonObject& answer);
QString failure(const QJsonObject& answer);

// The `form` query of the component with what is tried now: `parameters`
// (the expressions now, the per-occurrence values over them) once anything
// changed, `config` when another row is chosen, `occurrence` when asked.
QJsonObject formQuery(const ComponentEdit& edit);
// A command of the form panel taken into the edit: `configure` (each value
// as its field's constant expression, forms::parameterExpression; null
// drops it, so that the row's value holds) and `apply_configuration`
// (another row: the options take its values, but for the bound ones).
// False for any other command.
bool take(ComponentEdit& edit, const forms::Form& form, const QJsonObject& command);
// A closed table whose options choose the row (forms::RowChoice::Shown,
// mitcad#2691): the row the tried values chose becomes the row the
// component starts from (`config`, empty for its own), so that it takes
// that row's parameter columns, as Insert from Library inserts in the
// form's row (insertConfig). True when `config` changed: the form is to be
// read again.
bool followRow(ComponentEdit& edit, const forms::Form& form);
// The constants the design's rules moved (the form's `moves`) taken as the
// values tried, so that OK sends what the form shows: a command refuses
// values that no row of a closed table has together (mitcad#6281). A
// formula stays, and an option without a value of its own.
void takeMoves(ComponentEdit& edit, const QJsonObject& answer);
// A binding edited (the form's fx): a formula binds the option, a constant
// chooses it, empty drops its value (the row's holds).
void bind(ComponentEdit& edit, const QString& option, const QString& expression);
// The options bound now: those whose expression is a formula.
QHash<QString, QString> bindings(const ComponentEdit& edit);
// The forms::Form's per-occurrence fields, by name.
QStringList perOccurrenceFields(const forms::Form& form);
// The commands of what changed, to run as one undo step; empty when
// nothing did. `set_component_parameters` (`component`, `parameters`: the
// options whose expression changed, null for those dropped; `config` for
// another row; `modeled_threads` when that changed; `occurrence` when only
// this one of several changes), then
// `set_occurrence_parameters` (`occurrence`, `parameters`) for the
// per-occurrence options edited.
QJsonArray commands(const ComponentEdit& edit);
// "row Large, Length = 150 mm, Label = 'A1'" for the log, with " (only
// <occurrence>)" when only this occurrence changes; "no change".
QString summary(const ComponentEdit& edit);
// The scope's choices: "All 3 occurrences", and "Only Cable box:1" by the
// occurrence's name as its Browser row shows it ("Only this occurrence"
// without one).
QString allOccurrencesText(int count);
QString onlyThisOccurrenceText(const QString& occurrence = QString());
// The heading of the per-occurrence fields: "This occurrence (Cable
// box:1)"; "This occurrence" without a name.
QString thisOccurrenceText(const QString& occurrence);

// The form as Edit Options… shows it (mitcad#2691): the per-occurrence
// fields taken out of their sections and the fields of no group, in the
// form's order, into one section of their own at the end, its label
// `heading` (thisOccurrenceText) and its group occurrenceSectionGroup(),
// so that what changes in this occurrence only is named where it is; a
// section left without fields goes. As it is when no field is kept per
// occurrence or `heading` is empty.
QJsonObject withOccurrenceSection(const QJsonObject& answer, const QString& heading);
// That section's group, "(occurrence)": in brackets, apart from the
// names a design gives its parameter groups.
QString occurrenceSectionGroup();

// A form in a dialog's scroll area (Edit Options…): the rows it keeps in
// sight at the dialog's smallest size, the Row drop-down and three field
// rows (with a section's heading), never a field cut in half.
constexpr int kFormRowsInSight = 4;
// The scroll area's least height: those rows of `rowHeight`, the owner's
// `leadingRows` above them (Edit Options' Apply to) and a heading of
// `headingHeight`, or the whole form (`formHeight`) when it is lower.
int formAreaMinimumHeight(int formHeight, int rowHeight, int headingHeight, int leadingRows = 0);
// The same from the laid-out form, so that the area ends on a whole row:
// the height down to the bottom of the `rows`-th of the form's rows and
// `margin` under it, from the bottoms of its controls in the form (any
// order; bottoms within `tolerance` of each other are one row's, a field
// and its fx button), or `formHeight` when the form has fewer rows.
int wholeRowsHeight(QList<int> bottoms, int rows, int formHeight, int margin, int tolerance = 8);

// What Insert from Library keeps of a library design's form while it is
// shown.
struct LibraryEdit {
  // insert_component's `library` without `config`: {"id", "rev",
  // "component"} (and `url`, which the form query leaves out), and the
  // "standard" askForm names the size by.
  QJsonObject library;
  QString config;     // the row chosen on the form; empty: the default
  QJsonObject values; // the values tried, as `configure` takes them
};

// {"query": "form", "library": {id, rev, component, config?}, "values"}.
// With the form shown (`form`), the values go as the constant expressions
// of their fields, as insert_component's `parameters` take them
// (insertParameters): a choice's text quoted, so that the model does not
// read `double` as a parameter's name (mitcad#2778). Without it (the first
// query, before a form is known) they go as they are.
QJsonObject libraryFormQuery(const LibraryEdit& edit, const forms::Form* form = nullptr);
// libraryFormQuery's answer by `query`, its size named by the standard that
// `standardOf` gives for the row the values come to (mitcad#7833; empty: the
// row's first): asked again when that is another one than before.
QJsonObject askForm(LibraryEdit& edit, const forms::Form* form,
                    const std::function<QJsonObject(const QJsonObject&)>& query,
                    const std::function<QString(const QString& row)>& standardOf);
// `configure` (a value, null drops it) and `apply_configuration` (the row,
// its values: the values tried go). False for any other command.
bool take(LibraryEdit& edit, const QJsonObject& command);
// The values the design's rules moved taken as those tried, as for
// ComponentEdit (mitcad#6281).
void takeMoves(LibraryEdit& edit, const QJsonObject& answer);
// The options an edit of the form sets by hand (`set`) and gives back to
// the row (`reset`: a `configure` of null), mitcad#6920: those a `configure`
// names, and for another row (`apply_configuration`) the row itself
// (kRowByName, MountFrames.hpp) and every field whose value it changed.
struct ByHand {
  QStringList set;
  QStringList reset;
};
ByHand byHand(const QJsonObject& command, const forms::Form& before, const forms::Form& after);
// The size a hole chose (`mount_preview`'s `size`) taken as the form's: a
// closed table's row as the row chosen, and the options that set the size
// with their new values where they were tried, else (an open table) tried
// now; the other values stay. True when that changed the edit.
bool takeSize(LibraryEdit& edit, const forms::Form& form, const QJsonObject& size);
// insert_component's `parameters`: the values tried as constant expressions
// of their fields.
QJsonObject insertParameters(const LibraryEdit& edit, const forms::Form& form);
// The row insert_component names: the row the values match (the form's
// `row`), else the row chosen; empty for none.
QString insertConfig(const LibraryEdit& edit, const forms::Form& form);

} // namespace mitcad::componentform
