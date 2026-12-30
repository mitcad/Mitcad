// SPDX-License-Identifier: MIT
#pragma once

// The options of a component on Place Component's card (mitcad#2778;
// app/COMMANDS.md, "Component libraries"): the placing step shows them, with
// the preview following each change (MainWindowComponentOptions.cpp). Since
// mitcad#6923 the size and the options are chosen here only, not in Insert
// from Library before it.
//
// - A design with a form (mitcad#2691): the library design's form, compact
//   as the card's width asks (ParameterForm::setCompact), with its rows'
//   drop-down or the row a closed table's options chose, its sections and
//   the rules' warnings (`form` with `library` and `values`,
//   componentform::LibraryEdit). An edit is tried in the form; a refusal is
//   said under the Row drop-down and the values go back.
// - Else a table's choosers (OptionChooser, `library_configure`): an open
//   table's options or a closed table's rows, under the Standard and
//   Supplier filters where the rows name them (mitcad#949); a part cut to
//   length with its stock lengths (mitcad#1950).
// - Under them, for a component without a choice too (mitcad#6923): the
//   designation the size gets (mitcad#949) and its suppliers' articles
//   behind Supplier Articles (n)… (mitcad#979), as RowDetails gives them.
//
// They start on the size that came with the choice, else on the default
// row. config(), standard() and parameters() are insert_component's (and
// mount_preview's) `library.config`, `library.standard` and `parameters`.
// Logged: "Placing options form of <component>", the form's "Parameter form
// …" lines and places, "Placing options tried: <values> (<row>)", "Placing
// options refused: <why>", the choosers' "Placing options …" lines,
// "Placing options row <row>: designation <text>; supplier part numbers
// <list>" and "Placing options of <component>: none".
//
// The size follows the hole clicked (mitcad#6920): showSize puts the size
// the hole chose into the options, and optionSet says which ones the user
// sets, so that a size chosen by hand stays (MountCommands.hpp, setByHand).

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QTimer>
#include <QWidget>

#include "ComponentForm.hpp"
#include "PartOptions.hpp"
#include "SupplierPartsRequest.hpp"

class QLabel;
class QMoveEvent;
class QPushButton;
class QResizeEvent;
class QShowEvent;
class QVBoxLayout;

namespace mitcad {

class OptionChooser;
class ParameterForm;

class PlacingOptions : public QWidget {
  Q_OBJECT

public:
  // Where the options start.
  struct Start {
    // insert_component's `library`: {"id", "url", "rev", "component"},
    // "config" the size that came with the choice, if one did.
    QJsonObject library;
    // A design's form as the card left it before: the row chosen on it and
    // the values tried (componentform::LibraryEdit's).
    QString formConfig;
    QJsonObject formValues;
    // library_show's entry of the component (its `configurations`,
    // `standards`, `build`, `supplier_url` and own articles), and its
    // library's suppliers.
    QJsonObject component;
    QJsonArray suppliers;
    // The Supplier filter to start with, empty for All.
    QString supplierFilter;
    // An open table's options chosen before (`parameters`).
    QJsonObject parameters;
  };

  // `formQuery` runs the model's `form` query and `libraryRun` the library
  // commands (`library_configure`); a failure as {"error": {"message"}}.
  PlacingOptions(JsonRunner formQuery, JsonRunner libraryRun, const Start& start, QWidget* parent = nullptr);

  // Whether the card has anything of them to show: a form, a table's
  // choosers, a designation or articles.
  bool hasContent() const;
  // The design's form, null for the choosers (the card lines its own
  // inputs up with it, mitcad#5567).
  ParameterForm* form() const { return m_form; }
  // insert_component's `library.config`: the row the values match, else
  // the row chosen, else a table's only row; empty for none.
  QString config() const;
  // insert_component's `library.standard`: the Standard filter's, for All
  // the row's one of the region that the component picker's Standards filter
  // is on (mitcad#7833), empty when the row's first names it.
  QString standard() const;
  // insert_component's `parameters`: the form's values as constant
  // expressions of their fields, or an open table's options.
  QJsonObject parameters() const;
  // The form as it is, to start from again (Start's); empty without one.
  QString formConfig() const { return m_form != nullptr ? m_edit.config : QString(); }
  QJsonObject formValues() const { return m_form != nullptr ? m_edit.values : QJsonObject(); }
  // Whether the size has threads to model (mitcad#6716); none where the
  // library has not said.
  std::optional<bool> offersThreads() const { return m_offersThreads; }
  // "Width = 2, Depth = 1 (no row)" for the log.
  QString summary() const;
  // OK is coming: a field typed in and confirmed at once is taken first.
  // True when that changed the options.
  bool takeEdits();
  // The size a hole chose (`mount_preview`'s `size`, mitcad#6920) shown in
  // the options, the other ones as they are; no signal. True when that
  // changed the options.
  bool showSize(const QJsonObject& size);

signals:
  // The user set an option (kRowByName: a row by its name), or gave it back
  // to the row (`byHand` false); before `changed`.
  void optionSet(const QString& option, bool byHand);
  // The options or the standard changed: the preview follows.
  void changed();

protected:
  void showEvent(QShowEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void moveEvent(QMoveEvent* event) override;

private:
  // The form's edits, taken in order (out of the control's own handling).
  void takePending();
  // Where the fields are, for the UI tests, once the layout has settled, and
  // again when the panel scrolls:
  // "Placing options Size at 96,410", "Placing options articles at …".
  void placesLater();
  void logPlaces() const;
  // The row's standard of the region in use, "" for its first.
  QString regionStandard(const QString& row) const;
  // The `form` query's answer in the values of `edit`, named so.
  QJsonObject askForm(componentform::LibraryEdit& edit, const forms::Form* form) const;
  // The form of the design when it has one; false otherwise.
  bool buildForm(const Start& start);
  // The table's choosers when it offers a choice.
  void buildChooser(const Start& start);
  // Another size, standard or value chosen: its designation and articles,
  // then changed(). Nothing when they are as they were.
  void chosen();
  // The options as one object, to compare.
  QJsonObject choice() const;
  // The designation and the articles' button for the size chosen.
  void showDetails();

  JsonRunner m_formQuery;
  JsonRunner m_libraryRun;
  QString m_name; // "<library>/<component>" for the log
  QJsonObject m_library;   // {"id", "url", "rev", "component"}
  QJsonObject m_component; // library_show's entry
  QJsonArray m_suppliers;
  QString m_supplierFilter;
  QVBoxLayout* m_box = nullptr;
  ParameterForm* m_form = nullptr;
  componentform::LibraryEdit m_edit;
  QJsonObject m_formAnswer; // the form shown
  QList<QJsonObject> m_pending;
  OptionChooser* m_chooser = nullptr;
  QLabel* m_designation = nullptr;
  QPushButton* m_supplierButton = nullptr;
  SupplierPartsRequest m_supplierRequest;
  QJsonObject m_shownFor; // the choice() showDetails showed
  std::optional<bool> m_offersThreads;
  QTimer m_placesTimer;
};

} // namespace mitcad
