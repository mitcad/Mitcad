// SPDX-License-Identifier: MIT
#pragma once

// Edit Options of an inserted component (mitcad#810; app/COMMANDS.md,
// "Options of library components"): the options of a library part, a linked
// design or a BUILD part, which belong to the component and so to all of
// its occurrences (docs/configurations.md, "Inserted components").
//
// Since mitcad#2778 a tool card, not a modal dialog: this widget is the
// card's content, a section of the Edit Options command's panel
// (commands/EditOptionsCommand.hpp), whose OK and Cancel are the panel's.
// What OK keeps (commands()) is applied to the design while the card is
// open, so that the view shows it (the command's live preview); OK keeps it
// as one undo step, Cancel takes it back. changed() says when it changed.
//
// Above, a chooser per option filtered by the source's rules
// (OptionChooser); below, each option's expression: a constant the
// chooser writes, or a formula of the design's own parameters (the field's
// suggestions, and the Formula Editor from its fx button or menu), which
// binds the option: the component then follows the parameter, and its
// chooser shows the value it gets.
//
// Above the choosers, the Standard and Supplier filters of a library part
// whose rows name standards or suppliers' articles (mitcad#949); under them
// the row's articles behind Supplier Articles (n)… (Alt+A), which opens
// their table (mitcad#979, SupplierPartsDialog.hpp; "Edit Options supplier
// part numbers: ..." in the log).
//
// A design with a form (mitcad#2691; docs/parameter-forms.md, "The form
// panel in the app", place 2): the source design's form with the
// component's values (the `form` query with `component`) in place of the
// choosers and the expressions, compact as the card's width asks
// (ParameterForm::setCompact), with its rows' drop-down (or the row a
// closed table's options chose, which the component then starts from:
// componentform::followRow), sections, help, the rules' warnings and the
// notice of the adjustments. Its edits are tried in the form (the `form`
// query) and then applied as the card's preview. An option's fx button
// binds it to a formula of this design's parameters (typed in its field
// with the parameter suggestions); a field kept per occurrence
// (`per_occurrence`) changes the occurrence the card was opened on
// (`set_occurrence_parameters`), shown under a heading of its own at the
// form's end, "This occurrence (Cable box:1)". A component with several
// occurrences offers the scope: All N occurrences (the component changes)
// or Only Cable box:1 (`occurrence`: this occurrence moves to a component
// with these values). Logged: "Edit Options form of <name>", the form
// panel's "Parameter form …" lines, "Edit Options tried: <summary>", "Edit
// Options bound <option> = <expression>", "Edit Options unbound <option>",
// "Edit Options scope: all N occurrences|only <occurrence>" and the form's
// places.
//
// Modeled threads (mitcad#6716): a library component whose design has a
// cosmetic thread has its choice below the options, also when it has none
// ("Edit Options modeled threads: offered, off", "…: on"). Under it, a
// warning when threads of the size stay cosmetic all the same (mitcad#7715:
// "Edit Options threads: <the note>", "…: none stays cosmetic").
//
// Logged for the UI tests: "Edit Options <option> expression at x,y" (in
// the main window, as the panels' places), "Edit Options bound <option> =
// <expression>" and the chooser's "Edit Options options: ..." lines.

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QWidget>

#include "ComponentForm.hpp"
#include "PartOptions.hpp"
#include "SupplierPartsDialog.hpp"

class QCheckBox;
class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QPushButton;
class QRadioButton;
class QShowEvent;
class QVBoxLayout;

namespace mitcad {

class KeptThreadsNote;
class OptionChooser;
class ParameterForm;

class EditOptionsPanel : public QWidget {
  Q_OBJECT

public:
  // `query` runs the model's queries (a failure as {"error": {"message"}});
  // the card's runner takes its applied preview back first, so that the
  // queries read the design as it was before the card. `component` the
  // inserted component's uid, `name` as the browser shows it;
  // `libraryTable` its library component's table as library_show gives it
  // (with the component's `standards`), when it has one: its rows'
  // standards and suppliers' articles make the Standard and Supplier
  // filters above the choosers and the row's articles under them
  // (mitcad#949); its `suppliers` ({id, name, url}) and `supplier_url` (the
  // component's product page) go to the articles' table (mitcad#979).
  EditOptionsPanel(JsonRunner query, const QString& component, const QString& name,
                   const QJsonObject& libraryTable = QJsonObject(), QWidget* parent = nullptr);

  // A design linked with its components (mitcad#2695): its configuration
  // rows (the `configure` answer's `rows`) offered by a chooser above the
  // options, Preset for an open table's and Row for a closed table's
  // (mitcad#2691, docs/ui-conventions.md), its own row (`config`, else
  // `default_row`) chosen first.
  // Another row chosen takes the row's values: the choosers and the
  // expressions are disabled, and OK sends the row as `config` with the
  // component's own values removed (null), but for the options bound to
  // the design's parameters. Nothing when the component has no options or
  // its source no rows. Logged: "Edit Options rows: Short, Long (Long
  // first)" and "Edit Options row chosen: Short".
  void offerRows();
  // The occurrence the card was opened on (its uid; empty: none), how
  // many occurrences the component has and the occurrence's name as its
  // Browser row shows it (mitcad#2691, "Cable box:1"): with several, the
  // scope's choice All N occurrences or Only Cable box:1; a form's
  // per-occurrence fields show and change this occurrence's values, under
  // their own heading This occurrence (Cable box:1) at the form's end.
  void setOccurrence(const QString& occurrence, int occurrences, const QString& shownName = QString());
  // The commands OK keeps, to run as one undo step: with a form, those of
  // what changed (componentform::commands, empty for nothing); else the
  // component's `set_component_parameters` with every option's expression,
  // its `config` and, for only this occurrence, its `occurrence`, once any
  // of them differs from what the card opened with. Empty while nothing
  // changed and while the component has no options.
  QJsonArray commands() const;
  // The commands' answer as the card's preview applied them, empty once it
  // is taken back or refused: the note of the threads that stay cosmetic
  // (mitcad#7715).
  void previewed(const QJsonObject& answer);
  // Whether the source design's form is shown (else the choosers).
  bool showsForm() const { return m_form != nullptr; }
  ParameterForm* form() const { return m_form; }
  // What the form's edits made so far (with a form).
  const componentform::ComponentEdit& edit() const { return m_edit; }
  // The row chosen when it is another than the component's (the
  // `set_component_parameters` command's `config`); else empty.
  QString config() const;
  // Whether the component has options (else the card says why and has
  // nothing to keep).
  bool hasOptions() const { return m_has; }
  // Every option's expression ({"Color": "'Black'", "Length": "Shelf_L"}),
  // as `set_component_parameters` keeps them; with another row chosen, the
  // bound ones and null for the others.
  QJsonObject parameters() const;
  // "Color = 'Black', Length = Shelf_L"; "row Short" first when another row
  // is chosen.
  QString summary() const;
  // The component's name as the card was opened with it.
  const QString& name() const { return m_name; }
  // OK is coming: a field typed in and confirmed with OK at once is taken
  // first (its edit is made out of the field's own handling). True when
  // that changed what OK keeps.
  bool takeEdits();

signals:
  // What OK keeps may have changed (an option chosen, typed or bound, a
  // row chosen, the scope): the card's preview follows.
  void changed();

protected:
  void showEvent(QShowEvent* event) override;

private:
  // The expressions' fields again from the chooser's answer.
  void fillExpressions();
  // The combination's row's suppliers' articles: the button's count and
  // what its table shows (mitcad#949, mitcad#979).
  void showSupplierParts();
  void expressionEdited(const QString& option);
  void logPlaces() const;
  // The choosers and expressions follow the row chosen (mitcad#2695).
  void rowChosen();
  // The source design's form (mitcad#2691) when its `form` answer has
  // fields: built in place of the choosers; false otherwise.
  bool buildForm(const QJsonObject& answer, const QJsonObject& libraryTable);
  // The form shown from a `form` answer: the per-occurrence fields under
  // their own heading once the occurrence is known
  // (componentform::withOccurrenceSection).
  void showForm(const QJsonObject& answer);
  // The form asked again with what is tried now; a refusal said in words
  // and the edit taken back to `before`.
  void refreshForm(const componentform::ComponentEdit& before);
  void formCommand(const QJsonObject& command);
  // The form's commands and bindings edited, taken in order.
  void takePending();
  void bindingEdited(const QString& option, const QString& expression);
  // The scope's choice (several occurrences).
  bool onlyThisOccurrence() const;
  // Modeled Threads offered from the component's `configure` or `form`
  // answer (mitcad#6716); false where it has nothing to choose.
  bool offerThreads(const QJsonObject& answer);
  // The places logged again once the layout settled (while shown).
  void placesLater();

  JsonRunner m_query;
  QString m_component;
  QVBoxLayout* m_box = nullptr;
  // The Row chooser (mitcad#2695), its note and the component's own row;
  // null and empty while not offered.
  QComboBox* m_row = nullptr;
  QLabel* m_rowNote = nullptr;
  QString m_startRow;
  bool m_presets = false; // an open table's rows: the Preset chooser
  OptionChooser* m_chooser = nullptr;
  QFormLayout* m_expressionsForm = nullptr;
  QLabel* m_intro = nullptr;
  QPushButton* m_supplierButton = nullptr;
  SupplierPartsRequest m_supplierRequest;
  QString m_name;
  QJsonArray m_suppliers;  // the library's suppliers
  QString m_productPage;   // the component's supplier_url
  QHash<QString, QLineEdit*> m_expressions;
  QStringList m_order;
  // The options bound to the design's parameters: option -> formula.
  QJsonObject m_bound;
  bool m_read = false; // the component's own expressions were read
  bool m_has = false;
  // The choosers' expressions as the card opened (mitcad#2778): OK keeps
  // nothing while they are the same, no other row is chosen and the scope
  // is all occurrences.
  QJsonObject m_startParameters;
  bool m_startRead = false;
  QTimer m_placesTimer;
  // The source design's form (mitcad#2691), null with the choosers.
  ParameterForm* m_form = nullptr;
  componentform::ComponentEdit m_edit;
  QJsonArray m_libraryRows; // the library's rows, for the row's articles
  QList<QJsonObject> m_pending; // the form's edits not yet taken
  QJsonObject m_formAnswer;      // the form shown
  // The scope (several occurrences); null while not offered.
  QWidget* m_scope = nullptr;
  bool m_scopeInForm = false; // the form's leading row (addLeadingRow)
  QRadioButton* m_all = nullptr;
  QRadioButton* m_only = nullptr;
  QString m_occurrence;
  QString m_occurrenceName; // as the Browser shows it
  int m_occurrences = 1;
  // Modeled threads (mitcad#6716); null while not offered. The change of it
  // is m_edit.modeledThreads, with the choosers too.
  QCheckBox* m_modeledThreads = nullptr;
  KeptThreadsNote* m_threadsNote = nullptr;
  QString m_ownKept; // the note of the component as the card opened
};

} // namespace mitcad
