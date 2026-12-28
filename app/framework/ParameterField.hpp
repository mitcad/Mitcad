// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <vector>

#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>

#include "ParameterSuggest.hpp"
#include "ValueStep.hpp"

class QAction;
class QEvent;
class QFocusEvent;
class QKeyEvent;
class QLabel;
class QLineEdit;
class QPoint;
class QTreeWidget;
class QTreeWidgetItem;
class QWidget;

class QMenu;

namespace mitcad {

// What expression fields ask of the window whose design they edit
// (mitcad#567, mitcad#568): its parameters now, and a new user parameter.
// The main window gives one (setParameterSource); a field asks the one of
// its window, or of the window its dialog belongs to, each time, so that
// what it offers follows the design and the document shown.
struct ParameterSource {
  // The `parameters` query's answer; throws when the model cannot answer
  // now (a job computes it).
  std::function<QJsonArray()> parameters;
  // Runs `add_parameter` or the formula editor's `set_parameter` as the table does in the
  // window's mode (its own undo step; outside an open panel's undo range);
  // false with the model's reason in `error` when the model refuses it.
  std::function<bool(const QJsonObject& command, QString* error)> addParameter;
  // The document's length unit ("mm"), for a new length parameter.
  std::function<QString()> lengthUnit;
  // Read-only formula assistance and expression evaluation in this design.
  std::function<QJsonObject(const QJsonObject&)> query = {};
  // Why an existing parameter's limits are held by an open command, if any.
  std::function<QString(const QJsonObject&)> limitProblem = {};
};

void setParameterSource(QWidget* window, ParameterSource source);
// The source of the window the widget is in, or of the window that window
// belongs to; null when none has one.
const ParameterSource* parameterSourceOf(const QWidget* widget);

// The fx icon of a field's fx button, "fx" in the field's text colour, for
// another field's own fx (mitcad#3861: the Browser's rename editor).
QIcon formulaFieldIcon(const QWidget& field);

// A command panel's value field losing the keyboard: a long expression
// shows from its start again (mitcad#656), and the caret it had is
// returned, for a name picked from the view to go there. Not when the
// field's own context menu or a drop-down's popup takes the keyboard
// (Qt::PopupFocusReason): the field keeps its caret and selection, which
// the menu's Copy and Insert Parameter… act on (mitcad#756); nor when only
// its window loses the keyboard (Qt::ActiveWindowFocusReason): -1 then.
int leaveValueField(QLineEdit* edit, const QFocusEvent& event);

// What a field is, for its suggestions.
struct ParameterFieldOptions {
  ParameterKind kind = ParameterKind::Length;
  bool anyKind = false; // a parameter table's expression: any kind
  QString own;          // the field's own parameter, if it has one
  QString sketch;       // the sketch the field is in
  // What the field sets, for the log and Add User Parameter's editor
  // ("Extrude distance", "sketch dimension").
  QString label;
  // The field takes `name = expression` for its own parameter
  // (mitcad#231): the list offers it and says how (mitcad#568).
  bool naming = false;
  // The field's own parameter is offered too, as kept as a user parameter
  // (mitcad#1535): a sketch dimension's value that uses its own parameter
  // keeps that parameter as a user parameter (reference/core.md, Values), so the
  // parameters that use it are no cycle there either. A command panel's
  // value field too (a feature's value, mitcad#1536); the list's words name
  // a dimension where `sketch` is set, else the field.
  bool keepOwn = false;
  // Remove Name (mitcad#1577): while the field's text starts with a
  // `name =`, the browser and the right-click menu offer to take it off,
  // leaving the value; the field's owner then gives the parameter its
  // automatic name back as it takes the text (a sketch dimension whose
  // parameter has a name given to it). Backspace with the value empty and
  // the caret after the `name = ` takes the whole `name = ` off at once,
  // and the field's tooltip says so while a name shows (mitcad#1614).
  bool removeName = false;
  // The list offers Add User Parameter... (not where a dialog would end
  // the editing, as in a table's cell).
  bool create = true;
  // Up and Down, and the mouse wheel while the field has the keyboard, step
  // a plain value with the list closed (mitcad#1254, ValueStep.hpp): the
  // command panel's value fields and the sketch's value fields. The new
  // text goes in as typed (textEdited: the preview follows); an expression
  // is left as it is. Not in the parameter table's cells, whose Up and Down
  // move between the rows.
  bool steps = false;
  // The smallest value a step goes to (a pattern's quantity: 1).
  ValueStepLimit stepLimit;
  // The fx button opens Edit Formula through the field's owner with the
  // field's text as it is now, instead of listing the parameters
  // (mitcad#2179): Edit Parameters' Expression cells on every row, the
  // empty row's too, which end their editing first, and Add User
  // Parameter's Expression field (mitcad#2290). Such a field's fx never
  // opens the list; typing a name still lists the parameters that match
  // it (only once something is typed), and the right-click menu keeps
  // Insert Parameter….
  std::function<void(const QString& text)> formula;
  // An equation curve's formula (mitcad#2237): the name of its variable
  // (`x`, `t`), which Edit Formula gives its `formula_help` queries so that
  // the name is no unknown one and the value is the formula's at 1.
  QString variable;
  // What that variable is (mitcad#2264): `length` or `angle` (its value at
  // 1 then 1 in the design's length or angle unit); empty or `none`: a
  // plain number.
  QString variableUnit;
  // The curve's own units, in which the formula is read instead of the
  // design's (mitcad#6908): `formula_help`'s `expression_units`; empty: the
  // design's.
  QJsonObject expressionUnits;
  // More actions at the end of the right-click menu (D16: a panel's Make
  // Default and Back to Built-in Default); added to the menu shown, each
  // with its own triggered connection.
  std::function<void(QMenu* menu)> extendMenu;
  // A single click on a parameter's row in the Parameters window puts its
  // name in while this field is the keyboard's place in its window
  // (mitcad#4577, GitHub mitcad/Mitcad#1593; insertFromParameterRow): the
  // sketch's drawing fields and its dimension value editor.
  bool rowInsert = false;
};

// The parameter suggestions of an expression field (mitcad#567): typing
// part of a name lists the parameters that match it (user parameters
// first, then the model's, each with its value in its unit and its
// comment); the fx button in the field lists them all, to be searched by
// name or comment by typing on. Up and Down move in the list, Enter or a
// click puts the reference in place of the name typed (or at the cursor),
// never the value, and does not confirm the command; Esc closes the list
// and only the list. A choice the field cannot take (a parameter of
// another kind as the whole expression, one that would make a cycle)
// says why instead. With the list closed the field's keys are its own;
// in a field that steps (ParameterFieldOptions::steps, mitcad#1254) Up and
// Down then step a plain value, and the tooltip says how.
//
// The list also offers what mitcad#568 asks for: `name = …` names the
// field's own parameter (a hint and an action that writes the form), and
// Add User Parameter... makes an independent user parameter in a
// small editor (its name prefilled with the name typed) and puts its
// reference in. The field's right-click menu has the same actions, and
// Where Used… (mitcad#3112, WhereUsedDialog.hpp): the uses in the design of
// the parameters the value refers to and of the field's own parameter.
//
// Tables (mitcad#667): typing offers the design's tables with the
// parameters (choosing one puts `Screws.` in), and after `Screws.` the
// list offers the table's columns.
//
// The list is a child of the field's window, takes no keyboard focus and
// leaves the field's focus where it is (a table cell's editor stays open,
// a panel's field is not committed). Logged for UI tests (app/COMMANDS.md).
//
// Linked parameters (mitcad#5898): a driven dimension of a linked
// projection's row shows the linked design's parameter it measures after
// its local name ("d1  from Tube_Diameter", the list's
// kSuggestionSourceRole on the name's column), the sentence in its tooltip;
// choosing it puts the local name in. A reference of one in the text names
// it in the tooltip of the part under the pointer or selected.
constexpr int kSuggestionSourceRole = Qt::UserRole + 3;

class ParameterField : public QObject {
  Q_OBJECT

public:
  // Suggestions for the field, which owns them.
  static ParameterField* attach(QLineEdit* edit, ParameterFieldOptions options);
  // The suggestions of a field, if it has them.
  static ParameterField* of(const QLineEdit* edit);
  ~ParameterField() override;

  void setOwnParameter(const QString& name);
  // ParameterFieldOptions::keepOwn (mitcad#1535).
  void setKeepOwn(bool keep) { m_options.keepOwn = keep; }
  void setLabel(const QString& label);
  // ParameterFieldOptions::stepLimit, where it follows the command's other
  // inputs (InputDef::stepAboveMinimumWhen, mitcad#3850).
  void setStepLimit(const ValueStepLimit& limit) {
    m_options.stepLimit = limit;
    updateStepButtons(); // their tooltip says the value's own steps
  }
  // Native editors use the same current kind, naming and creation rules.
  const ParameterFieldOptions& options() const { return m_options; }
  // A native editor owns its suggestions/menu while retaining the hidden
  // shared value presenter and modal tools. Qt fields default to enabled.
  bool popupEnabled() const { return m_popupEnabled; }
  void setPopupEnabled(bool enabled);
  bool isOpen() const;
  // The fx button: every parameter, to be searched.
  void openBrowser();
  // What the fx button does (also Edit Parameters' Edit Formula… button
  // while an Expression cell is edited, mitcad#2290): Edit Formula through
  // the field's owner where ParameterFieldOptions::formula is set, else
  // openBrowser, a plain value ("0 mm", after a `name =` too) selected
  // first so that the choice replaces it (mitcad#7365); a selection made
  // already and an expression's caret stay.
  void activateFx();
  void openCreateEditor();
  void openFormulaEditor();
  // Reads the design's parameters again (the last ones read while a job
  // computes the model), as the list does when it opens: what a name
  // typed is taken against, also by startNaming (mitcad#815: the AppKit
  // field's tools run without the list).
  void refreshParameters();
  void startNaming();
  // Remove Name (ParameterFieldOptions::removeName, mitcad#1577): the
  // leading `name =` taken off the text, which goes in as typed; false
  // when the text has none.
  bool removeName();
  // The tooltip's line while the text shows a name the field can take off
  // (mitcad#1614): that Backspace on an empty value removes the name.
  static QString removeNameHint();
  // Whether Backspace took the field's `name = ` off (backspaceName,
  // mitcad#1614) and no name shows again since (the field's undo brings it
  // back): the field's owner then reads what was typed as the value of the
  // parameter that loses its name, not as a parameter to switch to.
  bool nameRemovedByBackspace() const { return m_nameBackspaced; }
  void close(const QString& why = QString());

  // A parameter's row clicked in the Parameters window (mitcad#4577,
  // ParameterFieldOptions::rowInsert): its name put in as the fx list puts
  // a choice in, at the caret the field kept or in place of its selection
  // (a `name =` before the value stays), with the list's checks first: a
  // parameter of another kind as the whole value, one that uses the
  // field's own parameter (a cycle), the field's own parameter, a driven
  // dimension's of the same sketch. A longer expression's units are the
  // field's own check's, as when it is typed. Returns why the field cannot
  // take it, the field left as it was; empty when the name went in and
  // the field has the keyboard of its window again (logged `Parameter row
  // inserted <name> into <label>: <text>` or `Parameter row <name>
  // refused for <label>: <why>`).
  QString insertFromParameterRow(const QString& name);

  // Stepping a value (mitcad#1254, ValueStep.hpp), the rules every field
  // that steps follows, also the AppKit frontend's value fields
  // (mitcad#1350: NativeForms.mm, NativeInlineEditor.mm):
  // - Up or Down with `modifiers`: the step, signed (Down negative), and
  //   its name for the log in `name` ("Up", "Shift+Up", "Alt+Down" for
  //   Option on macOS); 0 for another key or modifiers that do not step
  //   (the key is the field's or a shortcut's as before).
  static double keyStep(int key, Qt::KeyboardModifiers modifiers, QString* name = nullptr);
  // - The wheel's turn `angle` (Qt's angle delta: 1/8 degree, 120 a notch;
  //   a touchpad's smaller turns add up in `pending`) with `modifiers`: the
  //   step it makes now, 0 while the turns add up to less than a notch;
  //   nothing when the modifiers do not step or nothing turned (the wheel is
  //   the panel's, which scrolls, or the view's).
  static std::optional<double> wheelStep(int angle, Qt::KeyboardModifiers modifiers, int& pending);
  // - The text `before` of a field with `options` stepped by `by` in the
  //   unit it shows, `apply`d (the new text goes in as typed) and logged
  //   with what stepped it ("Value field Extrude Distance: Shift+Up stepped
  //   10 mm to 20 mm"); an expression, a parameter's name or a value at its
  //   minimum is left as it is, logged why, and false is returned. `within`
  //   is a widget of the window whose parameter source has the design's
  //   length unit, which a bare length is in (null: millimetres).
  static bool stepText(const QString& before, const ParameterFieldOptions& options, double by, const QString& how,
                       const QWidget* within, const std::function<void(const QString&)>& apply);
  // - A field's tooltip with the line on how its value steps.
  static QString stepTooltip(const QString& tooltip, const ValueStepLimit& limit = {});
  // A native editor that stands in for this field's hidden presenter has
  // the keyboard (the sketch's AppKit inline editors, mitcad#1350): its Up
  // and Down, and the wheel over it, step the presenter's value as the
  // field's own would. True when the field took the key or the wheel.
  bool nativeStepKey(int key, Qt::KeyboardModifiers modifiers);
  bool nativeStepWheel(int angle, Qt::KeyboardModifiers modifiers);

  // Step buttons (mitcad#2327): a field that steps shows a small up and
  // down arrow pair inside it at its right end, after its fx and any mark
  // (a line edit's trailing button, in the field's height). A click on a
  // button gives the field the keyboard and steps as Up or Down with the
  // modifiers held (Shift ×10, the fine modifier ×0.1), a press held
  // repeats after the platform's spin box delay; the buttons show disabled
  // while the text is not a plain value (valueSteppable). Logged `Step
  // buttons <label> up at x,y` and `... down at x,y` (the main window's
  // coordinates) as the field shows and moves, `... off: <text>` and
  // `... on` as they turn disabled and enabled, and each step as the keys'
  // are ("Value field Extrude Distance: Shift+Up button stepped 20 mm to
  // 30 mm", "... Down button held stepped ...").
  // The buttons while the field steps; null otherwise.
  QWidget* stepButtons() const;
  // The middle of the up (`up`) or the down button, in the buttons' own
  // coordinates.
  static QPoint stepButtonCentre(const QWidget* buttons, bool up);
  // The width the buttons take from a field's text: a line edit's
  // trailing button and the margin before it, as QLineEdit places them. A
  // narrow field (a slider's, one beside a reference, a sketch tool's) is
  // that much wider where it steps.
  static int stepButtonsRoom(const QWidget* field);
  // A click on a step button (`held`: a repeat while it is held): the
  // field takes the keyboard and its value steps up or down.
  void stepButton(bool up, Qt::KeyboardModifiers modifiers, bool held);
  // A held step button that stopped repeating because the press no longer
  // belongs to it (mitcad#2873): logged "Value field <label>: Up button
  // held stopped: <why>".
  void stepButtonStopped(bool up, const QString& why) const;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  enum class Mode { Closed, Typing, Browsing };

  // The text, caret and selection a choice goes into.
  struct Anchor {
    QString text;
    int caret = 0;
    int selection = -1; // none
    int selectionLength = 0;
  };

  ParameterField(QLineEdit* edit, ParameterFieldOptions options);

  // The parameters as the window's design has them now (the last ones
  // when it cannot answer).
  void fetch();
  void textEdited();
  void caretMoved();
  void open(Mode mode);
  // Fills the list for the filter; false when there is nothing worth
  // showing while typing (no match and nothing to offer, or exactly the
  // one name typed).
  bool fill();
  void place();
  void logPlaces();
  void move(int step);
  void activate(QTreeWidgetItem* item);
  void showProblem(QTreeWidgetItem* item);
  void insert(const QString& name, const QString& how, const Anchor& where);
  void showMenu(const QPoint& at);
  void updateIcon();
  void updateFxTip(); // what fx does: the list, or Edit Formula (mitcad#2179)
  // The value stepped by `by` in the unit it shows (mitcad#1254), logged
  // with what stepped it ("Up", "Shift+Up", "wheel").
  void stepValue(double by, const QString& how);
  void logFx();
  void updateAssistance();
  // The sentence naming the linked parameter a reference of the formula
  // measures (mitcad#5898), when the `formula_help` answer `help` for
  // `expression` inspects exactly one parameter name that has a linked
  // source; empty otherwise. The design's parameters are read as they are
  // now (a source renamed by Update Link shows its new name).
  QString inspectedSource(const QString& expression, const QJsonObject& help) const;
  SuggestContext context() const;
  // As the field is now while typing; as it was when the browser opened
  // while it is open.
  Anchor anchor() const;
  // The name typed at the caret that no parameter has and that can name
  // one, for Add User Parameter... and `name = …`; empty otherwise.
  QString typedName(const Anchor& where) const;
  // Whether the typed name is the field's leading word, before any `=`:
  // what `name = …` would name.
  bool leadingName(const Anchor& where) const;
  QWidget* topWindow() const;

  QLineEdit* m_edit;
  ParameterFieldOptions m_options;
  QAction* m_fx = nullptr;
  QPointer<QWidget> m_popup;
  QTreeWidget* m_list = nullptr;
  QLabel* m_search = nullptr;
  QLabel* m_footer = nullptr;
  Mode m_mode = Mode::Closed;
  bool m_popupEnabled = true;
  QString m_filter;  // typing: the name before the caret; browsing: the search
  Anchor m_anchor;   // where the browser opened
  std::vector<SuggestedParameter> m_parameters;
  QJsonArray m_functions;
  // The design's tables (mitcad#667): their names are offered with the
  // parameters, a table's columns after `Table.` (m_columnsOf, empty
  // while names are offered).
  std::vector<SuggestedTable> m_tables;
  QString m_columnsOf;
  bool fillColumns();
  // Backspace on an empty value after a `name = ` (mitcad#1614): the
  // whole `name = ` off, with the field's undo; false when the key is the
  // field's own (a value or a selection left, the caret elsewhere).
  bool backspaceName(const QKeyEvent& key);
  bool m_nameBackspaced = false;
  bool m_inserting = false;
  int m_wheel = 0; // the wheel's turn not yet a step (1/8 degree units)
  // The step buttons (mitcad#2327): a trailing action of the field, the
  // first one, so that they are its rightmost; shown while it steps.
  QAction* m_stepAction = nullptr;
  QPointer<QWidget> m_stepWidget;
  // Shown, and enabled for the text the field has (logged as it changes).
  void updateStepButtons();
  int m_stepsEnabled = -1; // -1 not yet known
  void logStepPlaces();
  bool m_stepPlacesQueued = false;
  QString m_loggedStepPlaces;
  QString m_logged;
  QString m_loggedPlaces;
  QString m_loggedFx;
};

} // namespace mitcad
