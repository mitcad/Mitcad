// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QHash>
#include <QJsonObject>
#include <QPointer>
#include <QString>
#include <QWidget>

#include "FormData.hpp"

class QComboBox;
class QLabel;
class QLineEdit;
class QResizeEvent;
class QShowEvent;
class QToolButton;
class QVBoxLayout;

namespace mitcad {

namespace forms {
class FieldRow;
class LabelledRow;
class SectionBox;

// The fx button (docs/ui-conventions.md, "A parameter form"): a flat button
// with "fx" in bold italic, as the command panel's fx toggle; the form's
// fields and Form Properties' formula fields use it.
QToolButton* fxButton(QWidget* parent = nullptr);
} // namespace forms

// The form panel (docs/parameter-forms.md, "The form panel in the app";
// mitcad#2691; app/COMMANDS.md "Parameter forms"): a design's form built
// from the model's `form` query, for whoever uses the design. It takes the
// query's JSON and a sink for the commands its edits make, and nothing of
// the window, so that Edit Parameters' Form tab, an inserted component's
// options and Insert from Library can each show it.
//
// - The configuration's rows, when the design has them (docs/ui-conventions.md,
//   Configurations; the owner, 29 November 2026; forms::RowChoice): an
//   open table's as the Preset drop-down at the top (`apply_configuration`,
//   Custom for a combination of no preset); a closed table's (Only these
//   rows) not at all where its options choose the row (`rows_by_options`):
//   that row is shown read-only under the fields instead, its designation
//   or else its name; else as the Row drop-down (No row for none). Under
//   the drop-down the notice of the last edit: the values adjusted to
//   allowed ones (information) or the refusal (an error); the form's
//   `problems` as a warning.
// - A section per parameter group (a flat heading with its folding arrow,
//   its icon and its label, its help under it; collapsed as the group
//   starts, then as the user leaves it), its subgroups as sections inside.
// - A row per field: its label, a control by its `widget` (a number's
//   field with its unit, an integer's spin box, a slider with the value's
//   field beside it, a check box, a drop-down of the choices' labels, the
//   choices' pictures), the reset button while the value overrides its
//   formula, the fx button of a bindable form (below) and a small help
//   mark, the help also as the tooltip. A field driven by a formula is
//   shown read-only; a hidden field or section takes no room.
// - One label column for the whole form (mitcad#2691): as wide as the
//   longest label of any row, hidden ones too, at most 220 px (120 in the
//   compact form), in a narrow form at most 45 % of its width, so that every
//   control starts at one x and ends at one x whatever the section's depth
//   (a section's rows are indented under its heading's icon and title,
//   their labels that much narrower). The controls take the room between
//   the label column and the buttons: one width for every control, which a
//   field hidden or shown never changes. The form is at most kWidth (560
//   px) wide, at the left of the room it is given (the rows' drop-down
//   too), whatever the owner's layout.
// - A narrow form (mitcad#2868: a 264 px tool card): a row whose label is
//   longer than the column may be goes with its label above its control,
//   and so does a row whose control would not show its value whole in the
//   room past the column (a field its text, a spin box its number and
//   arrows, a drop-down its longest choice); the column is then only as
//   wide as the labels left on their lines need, and the control of a row
//   with its label above takes the row's whole width. A control's room
//   counts its least width (64 px) too. The rows of a group are laid out
//   alike (mitcad#5566): the leading rows with the rows' drop-down, the
//   fields of no group, each section's own fields. The column takes its
//   whole most first (a room with space for every label and control
//   stacks nothing), its 45 % share instead where that keeps more rows on
//   their lines, each column measured with the labels of the groups it
//   keeps on their lines (mitcad#5610). When a stacked row's value does not
//   show whole beside the row's buttons, every stacked row has its buttons
//   on its label's line, its control across the row's whole width; there
//   the buttons the row never shows (a reset button without a formula, an
//   fx button it does not offer, a help mark without help) give their room
//   to the label (a check box, which has none above it, takes it
//   itself), up to the first one it may show (mitcad#5610). No value
//   is elided: a check box's text wraps at its words under itself where
//   its control's room is short (mitcad#5610). A label above its control
//   that is longer than its line (less the buttons drawn beside it) wraps
//   at its words, the buttons on its first line (mitcad#6199); it is
//   elided only where one of its words is wider than that, with its whole
//   text first in its tooltip. The same for the rows' drop-down (Preset)
//   and the owner's leading rows.
// - A field that a rule's warning is about (its `warnings`) shows the
//   warning's icon at the end of its label, the messages as the label's
//   and the control's tooltip; the label column does not change for it.
// - Under the fields, the form's `warnings` (the rules' `warn` actions,
//   mitcad#2691) as one Warning notice, a line per message: the values
//   are allowed, so it is no refusal and no problem of the form.
// - An edit sends one `configure` command with the field's value: a field
//   on Enter or when it loses the keyboard (Esc puts the value back), a
//   slider when its handle is released or a key moves it, a check box, a
//   choice or a spin box's arrow at once; the reset button sends `null`.
//
// The fx affordance (optional, mitcad#2691: an inserted component's options
// bound to its parent design's parameters, docs/parameter-forms.md places 2
// and 3): with setBindable, the fields it accepts get a flat fx button after
// their control (the other rows keep its room, so that the controls line
// up). A bound field (setBindings) shows its expression in a field of the
// bound style (BoundText on BoundFill) instead of its control, its fx button
// checked; its edit (Enter, or leaving it) gives the new expression, empty
// unbinds. The fx button of an unbound field turns it into that field with
// its value, for a formula to be typed (left unchanged, the control comes
// back); of a bound one, it unbinds. Neither sends a command: the owner gets
// bindingEdited, keeps the expression and gives the bindings and the form
// again.
//
// setForm reads the form again and changes only what changed: a field
// whose shape (its control, label, help, choices, range) is the same keeps
// its control and gets its new value, so nothing flickers and the keyboard
// stays where it is; a field being typed in keeps the text typed.
//
// Edits held (mitcad#6708; setHolding, Edit Parameters' Form tab with
// Update on each change off): an edit's command still goes to the sink, which
// holds it instead of running it (forms/HeldEdits), and is logged as held.
// The owner gives the form with the values tried and, by setApplied, the
// design's own form: a field that shows another value than the design has
// is marked as not applied, with a dot of the accent color at the end of
// its label (on the warning's icon where a rule warns too) and *Not
// applied: the design has …* first in the label's and the control's
// tooltip. The label column does not change for it.
//
// The compact form (setCompact, the Published Parameters card): rows 4 px
// apart and a label column of at most 120 px, for a narrow card; at 400 px
// and wider (a wide Docked card) the full column's 220 px (mitcad#5869),
// and a label or a check box's text too long for its room there wraps at
// its words on its line in place of the row stacking (mitcad#6341).
//
// Logged for UI tests (the "Parameter form" of each line is setLogName's
// name): "Parameter form: <formLog>" when the form shown
// changes, "Parameter form sent: <command>" for each command, "Parameter
// form held: <name> = <expression>" for one held instead (setHolding),
// "Parameter form notice: <text>", "Parameter form warnings: <messages>" when the
// warnings shown change, "Parameter form rows: preset Preset|row Row|shown
// <the row shown>|none" when the rows' way changes, "Parameter form section <group> expanded|collapsed"
// and, from logPlaces, "Parameter form <name> at x,y" (a field's control),
// "Parameter form layout: <name> label whole|stacked|elided, value
// whole|cut" for each shown row (a field's name, the rows' drop-down's and
// a leading row's label) when the layout changes (label whole: on its line
// in the label column; stacked: above its control; value cut: the control
// narrower than its value), "Parameter form <name> reset at x,y",
// "Parameter form <name> fx at x,y",
// "Parameter form <name> slider handle at x,y" and "Parameter form section
// <group> at x,y" (its heading's arrow); "Parameter form <name> at the
// handle: <value>" while a slider's handle is dragged; the fx
// affordance's "Parameter form binding started: <name>", "Parameter form
// bound: <name> = <expression>" and "Parameter form unbound: <name>".
class ParameterForm : public QWidget {
  Q_OBJECT

public:
  // Called with each command an edit makes; the owner runs it (later, out
  // of the control's own handling) and gives the form again.
  using Sink = std::function<void(const QJsonObject& command)>;

  // The form's width at most (docs/ui-conventions.md, "A parameter form").
  static constexpr int kWidth = 560;
  // The share of a dialog's width a column holding the form takes beside
  // the dialog's other part (columnBeside).
  static constexpr double kColumnShare = 0.45;
  // The width of a dialog's column that holds the form beside the dialog's
  // other part (Insert from Library's details beside its results,
  // mitcad#5610: the column stayed at its least width in a wide dialog):
  // kColumnShare of `across` (the room of both), at most what the form
  // uses (kWidth and `extra`, the column's scroll bar and margins), the
  // other part keeping at least `besideLeast`, and at least `least`.
  static int columnBeside(int across, int least, int extra, int besideLeast);

  explicit ParameterForm(Sink sink, QWidget* parent = nullptr);
  ~ParameterForm() override;
  // The sink forgotten, for an owner that goes before the form: a field left
  // as its window closes still commits.
  void detach() { m_sink = nullptr; }

  // The compact form of the Published Parameters card (above); before
  // setForm.
  void setCompact(bool compact);
  bool compact() const { return m_compact; }
  // On a tool card (Place Component, Edit Options; mitcad#6920) the row the
  // options chose is shown by its designation alone, and only when no field
  // shows that (forms::cardDesignation); never by its bare name. Before
  // setForm.
  void setDesignationOnly(bool on) { m_designationOnly = on; }
  // The name its log lines start with ("Parameter form" by default), so
  // that two forms in one window log apart.
  void setLogName(const QString& name);
  // A leading row of the owner's at the top of the form, above the Row
  // drop-down and the fields (Insert from Library's Version): its label in
  // the form's one label column, its control in the controls' column, so
  // that the owner measures nothing to line it up. The rows come in the
  // order added; the form takes `control` over (the label is its buddy)
  // and returns the row, which the owner may hide; its control comes
  // first in focusOrder(). A control higher than its minimum (choices one
  // under the other) has the label on its first line: the label at the
  // row's top, as high as the control's minimumSizeHint.
  QWidget* addLeadingRow(const QString& label, QWidget* control);
  // Lays the rows out again at the form's width, for a leading row whose
  // control changed what it shows (its drop-down's choices, mitcad#5566);
  // a drop-down given as the control itself does it by itself.
  void relayout();

  // The `form` query's answer.
  void setForm(const QJsonObject& form);
  const forms::Form& form() const { return m_form; }
  // What an empty form says (where to publish parameters).
  void setEmptyText(const QString& text);
  // Where a choice's picture given as a relative path is (the design's
  // folder); a picture that is no file there is an icon of the app.
  void setPictureFolder(const QString& folder);

  // What the last command did: its result's `moves` as information, its
  // `refused` as an error; `refusal` is the model's reason in words when
  // it refused the command itself. Empty clears the notice.
  void showResult(const QJsonObject& result);
  void showRefusal(const QString& refusal);
  void clearNotice();

  // Edits held (above): whether the sink holds the edits' `configure`
  // commands, for the log.
  void setHolding(bool holding) { m_holding = holding; }
  // The design's own `form` answer while the form given shows values it
  // does not have yet, for their marks at the next setForm; empty when it
  // shows the design's own.
  void setApplied(const QJsonObject& design);
  // Sends what is typed in a field and not sent yet, as Enter would; the
  // sink gets it before this returns.
  void commitTyped();
  // Forgets it instead: the next setForm shows the form's value there.
  void dropTyped();
  // Whether there is any.
  bool typing() const;
  // A command the owner runs for the form itself (the held edits' one
  // `configure`): logged as sent, the notice cleared, and what a refusal
  // names (showResult).
  void noteSent(const QJsonObject& command);
  QString noticeText() const;
  // The rules' warnings shown under the fields, a line per message; empty
  // for none.
  QString warningText() const;

  // For the owner's menus, its logs and tests: a field's control, its row,
  // its reset button, a section's box (null for none).
  QWidget* control(const QString& name) const;
  QWidget* fieldRow(const QString& name) const;
  QWidget* resetButton(const QString& name) const;
  QWidget* helpMark(const QString& name) const;
  QWidget* section(const QString& group) const;
  QWidget* bindButton(const QString& name) const;
  // A field's label (its warning's icon at its end), null for none.
  QLabel* fieldLabel(const QString& name) const;
  // The label column's width at depth 0 (the fields of no group).
  int labelColumn() const { return m_labelColumn; }
  // The owner's rows outside the form that line up with it (mitcad#5567:
  // a tool card's own inputs above its options form): `controlsStart`, the
  // x from the form's left where their controls need to start at least
  // (their widest label and their spacing), and `controlsNeed`, the least
  // width their widest control needs on its line; 0 and 0 for none. They
  // are one more group of the form's layout (mitcad#5731): on their lines
  // with the form's groups, in its label column, while their labels are
  // within the column's most and their controls have their room there,
  // and only while a labelled row of the form is on its line too (never a
  // column that no row of the form uses); else under their labels, as the
  // form's stacked groups (outerInLine).
  void setOuterRows(int controlsStart, int controlsNeed);
  // Whether the owner's rows (setOuterRows) are on their lines: their
  // controls from controlsStart(); else their labels above their controls.
  bool outerInLine() const { return m_outerInLine; }
  // Where the controls of the rows on their line start and where every
  // control ends (the rows' buttons' room after it), in the form's
  // coordinates at its width now; -1 before it has one. controlsStart() is
  // -1 too while no labelled row of the form is on its line (every row's
  // label above its control: the owner's rows then go under their labels
  // too, mitcad#5731). columnsChanged() says when they or outerInLine()
  // changed: the owner lines its own rows up with them.
  int controlsStart() const { return m_controlsStart; }
  int controlsEnd() const { return m_controlsEnd; }
  // The layout's log lines ("<name> layout: …", above) of the rows shown,
  // as last laid out at the form's width, one per line.
  const QString& layoutText() const { return m_loggedLayout; }
  QComboBox* rowChooser() const { return m_rows; }
  // The row a closed table's options chose, shown under the fields
  // (forms::RowChoice::Shown); hidden otherwise.
  QLabel* shownRow() const { return m_shownRow; }
  // What takes the keyboard, in the form's order (the leading rows'
  // controls, the rows' drop-down while shown, then each shown field's control and its fx button), for the
  // owner's tab order: rows made after the owner's widgets would come last
  // in the window's otherwise.
  QList<QWidget*> focusOrder() const;

  // The fx affordance (above): which fields offer it (null: none, the
  // default), the bound fields' expressions by field name (shown from the
  // next setForm), and a call for each bound field's edit when it is made
  // (its owner gives it the parameter suggestions).
  using Bindable = std::function<bool(const forms::Field& field)>;
  void setBindable(Bindable bindable);
  void setBindings(const QHash<QString, QString>& bindings);
  const QHash<QString, QString>& bindings() const { return m_bindings; }
  using BindingEditor = std::function<void(QLineEdit* edit, const forms::Field& field)>;
  void setBindingEditor(BindingEditor editor);
  // The places of the fields' controls, the reset buttons and the
  // sections' headings as log lines (above), relative to `origin`'s top
  // left (the window the owner logs its places in; null: the form's
  // window), when they changed.
  void logPlaces(const QWidget* origin = nullptr);

signals:
  // The context menu asked for on a field's row or a section's heading.
  void fieldMenuRequested(const QString& name, const QPoint& global);
  void sectionMenuRequested(const QString& group, const QPoint& global);
  // The rows were made again (the owner's scroll area follows).
  void layoutChanged();
  // A field's binding edited (the fx affordance): `expression` is what it
  // is to be bound to, empty to unbind it.
  void bindingEdited(const QString& name, const QString& expression);
  // controlsStart(), controlsEnd() or outerInLine() changed (mitcad#5567,
  // mitcad#5731).
  void columnsChanged();
  // Something was typed in a field (typing(), mitcad#6708).
  void typed();

protected:
  // The layout (updateLabelColumn) at the form's width.
  void resizeEvent(QResizeEvent* event) override;
  void showEvent(QShowEvent* event) override;

private:
  friend class forms::FieldRow;
  friend class forms::SectionBox;

  void send(const QJsonObject& command);
  void nameSent(const QJsonObject& command);
  void showNotice(const QString& text, int level);
  // Builds the rows of `fields` and the boxes of `sections` into
  // `container`'s layout in order, keeping the rows and boxes in `oldRows`
  // and `oldSections` whose shape is the same (taken out of them). `depth`
  // is the fields' (0 for no group); a section's fields are one deeper.
  void place(QWidget* container, QVBoxLayout* layout, const QVector<forms::Field>& fields,
             const QVector<forms::Section>& sections, int depth, QHash<QString, forms::FieldRow*>& oldRows,
             QHash<QString, forms::SectionBox*>& oldSections);
  void updateRows();
  // One label column for every row (above), hidden ones too; at the
  // form's width, the rows whose label or value does not fit on their
  // line with their label above (mitcad#2868), and the layout's log.
  void updateLabelColumn();
  // The fields' bindable and binding as the owner gave them.
  void annotate(QVector<forms::Field>& fields, QVector<forms::Section>& sections) const;
  // The fx button of an unbound field: its value in a binding's field.
  void startBinding(const QString& name);
  // A binding started and left as it was: the control again.
  void cancelBinding();
  void edited(const QString& name, const QString& expression);

  Sink m_sink;
  bool m_compact = false;
  QString m_logName = QStringLiteral("Parameter form");
  int m_labelColumn = 0;
  forms::Form m_form;
  QString m_pictureFolder;
  QWidget* m_page = nullptr; // the form's content, at most kWidth wide
  QVBoxLayout* m_pageLayout = nullptr;
  QWidget* m_ownerRows = nullptr; // addLeadingRow's
  QVBoxLayout* m_ownerLayout = nullptr;
  QList<QLabel*> m_ownerLabels;
  QList<forms::LabelledRow*> m_ownerLines; // their rows
  // The room after the leading rows' and the rows' drop-down's controls, as
  // wide as a field row's buttons (updateLabelColumn).
  QList<QWidget*> m_trailing;
  QToolButton* m_fxProbe = nullptr; // the fx button's width, for that room
  forms::LabelledRow* m_rowLine = nullptr;
  QLabel* m_rowLabel = nullptr;
  QComboBox* m_rows = nullptr;
  QLabel* m_shownRow = nullptr; // forms::RowChoice::Shown's row
  bool m_designationOnly = false; // setDesignationOnly
  QLabel* m_notice = nullptr;
  QLabel* m_problems = nullptr;
  QLabel* m_warnings = nullptr; // the rules' warnings, under the fields
  QLabel* m_empty = nullptr;
  QWidget* m_top = nullptr; // the fields of no group
  QVBoxLayout* m_topLayout = nullptr;
  QWidget* m_body = nullptr; // the sections
  QVBoxLayout* m_bodyLayout = nullptr;
  QHash<QString, forms::FieldRow*> m_fieldRows;
  QHash<QString, forms::SectionBox*> m_sections;
  // A section the user opened or closed keeps that; else as its group starts.
  QHash<QString, bool> m_expanded;
  QString m_loggedForm;
  QString m_loggedPlaces;
  QString m_loggedNotice;
  QString m_loggedWarnings;
  QString m_loggedRows;
  QString m_loggedHandle;
  QString m_loggedLayout;
  bool m_layingOut = false; // updateLabelColumn running
  QString m_sentWhat; // the last edit, as a refusal names it; empty for several at once
  bool m_holding = false; // setHolding
  std::optional<forms::Form> m_applied; // setApplied's, read
  // The fx affordance.
  Bindable m_bindable;
  QHash<QString, QString> m_bindings;
  BindingEditor m_bindingEditor;
  QString m_starting; // a binding started by the fx button, not yet typed
  QJsonObject m_json;  // the form shown, for a binding started or left
  // The owner's rows lined up with the form (setOuterRows), whether they
  // are on their lines, and the controls' columns (mitcad#5567,
  // mitcad#5731).
  int m_outerControlsStart = 0;
  int m_outerControlsNeed = 0;
  bool m_outerInLine = false;
  int m_controlsStart = -1;
  int m_controlsEnd = -1;
};

} // namespace mitcad
