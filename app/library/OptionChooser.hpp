// SPDX-License-Identifier: MIT
#pragma once

// The choosers of a configurable component (mitcad#810; docs/configurations.md,
// "Part pickers and BUILD"; app/COMMANDS.md, "Options of library components"):
// Insert from Library's size, the BUILD part picker's options and Edit
// Options… of an inserted component.
//
// - A closed table (and a table of the old form, `selectors`) is chosen by
//   its rows as before: a combo box per option of the values the rows with
//   the earlier choices have, or the rows by name.
// - An open table has a chooser per option, in the options' order: a combo
//   box for a list, a number field within the allowed range for a range or
//   a free number, a text field for a free text. Each change asks the
//   `configure` answer (PartOptions.hpp) with the values chosen so far: the
//   later options keep their values where the rules still allow them and
//   move where they do not, and the notice under the choosers names the
//   rule. A combination the rules refuse is not taken: the choosers go back
//   and the notice says why. A driven option (a formula) shows its value
//   and is not chosen here.
//
// Above the choosers, a Standard and a Supplier filter (mitcad#949) when the
// rows name standards or suppliers' articles: All, then each standard (or
// supplier) the rows name. A filter narrows the choices to the rows that
// match (a closed table's rows; an open table's list values to those of
// such rows); it changes no part and is not kept in the design. Logged:
// "<prefix> filter: Standard DIN 912, Supplier All: 7 of 20 rows" and, while
// a filter is on, "<prefix> <option> choices (<filter>): 8, 10, 12".
//
// Logged for the UI tests, with the prefix given (setLogName: "Library" by
// default): "<prefix> size <row>" (rows), "<prefix> options: Color = Black,
// Length = 800 mm (no row)", "<prefix> option Length allowed 300 mm … 1000
// mm, step 10 mm (Black is short)", "<prefix> option moves: Length 1200 mm
// → 1000 mm: Black is short" and "<prefix> option refused: <why>".
//
// One label column (mitcad#1007): the filters' rows, the choosers' rows and
// the rows of the forms given to alignLabelsWith (the dialog's Version row
// above the chooser) have labels of one width, so their fields start at the
// same x, in every dialog the chooser is in. Logged while shown, once the
// layout is done after the rows change: "<prefix> fields at x: Version 96,
// Standard 96, Supplier 96, Size 96, Length 96" (the fields shown, their
// left edges in the window).

#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QWidget>

#include "PartOptions.hpp"

class QComboBox;
class QEvent;
class QFormLayout;
class QLabel;
class QShowEvent;
class QTimer;

namespace mitcad {

class OptionChooser : public QWidget {
  Q_OBJECT

public:
  explicit OptionChooser(QWidget* parent = nullptr);

  // How an open table's options are asked (Insert from Library: the
  // library's component; Edit Options: the inserted component; empty: the
  // rows only, as before mitcad#810). Before setTable.
  void setOptionsQuery(OptionsQuery query) { m_query = std::move(query); }
  // The log lines' prefix ("Library", "BUILD", "Edit Options").
  void setLogName(const QString& name) { m_logName = name; }
  // Options left out of the choosers and of parameters() (mitcad#1950: BUILD's
  // part picker leaves out a part cut to length's length, which BUILD gives).
  // Before setTable.
  void setHiddenOptions(const QStringList& names) { m_hidden = names; }
  // A part cut to length (mitcad#1950): the option of its length and its
  // stock lengths (the manifest's `build.length.stock`). An open table's
  // rows that set only the length (its stock rows), else those lengths (a
  // closed table of sizes, whose rows cannot), are offered by a "Stock
  // length" chooser above the options: a stock length sets the option, and
  // the chooser shows Custom for any other length. Logged: "<prefix> stock
  // length <row>: <length>" (a length without a row: the length as the
  // row). Before setTable; an empty name: none.
  void setStockOption(const QString& name, const QStringList& lengths = QStringList()) {
    m_stockOption = name;
    m_stockLengths = lengths;
  }
  // The table as library_show gives it (`options`, `closed`, `rows`,
  // `default`; or the old `selectors`); `row`: the row to show first (else
  // the default). An open table without a query shows its rows as a closed
  // one. `parameters`: an open table's options to start with, over the
  // row's ({"Length": "800 mm"}, as parameters() gives them).
  void setTable(const QJsonObject& configurations, const QString& row = QString(),
                const QJsonObject& parameters = QJsonObject());
  // The options the query gives with no values (an inserted component's
  // own, Edit Options); false when it gives none (the notice says why).
  bool showOptions();
  // Asks the options again with the values chosen (Edit Options: an option
  // bound to the parent or set free).
  void requery();
  // An option set to a value (a text, or a number's constant), as if
  // chosen; the later options follow. An option not chosen here (bound,
  // driven, unknown) asks again instead.
  void setOption(const QString& option, const QJsonValue& value);
  // The size a hole chose (`mount_preview`'s `size`, mitcad#6920) shown: a
  // closed table's row by its name, an open table's options by their
  // values; nothing is said to be set by hand (optionSet) and no other
  // signal is sent. True when that changed the choice.
  bool showSize(const QJsonObject& size);

  // The chosen row's name: a closed table's row, or the row an open
  // table's combination matches; empty for none.
  QString row() const { return m_row; }
  // Whether the options are chosen one by one (an open table).
  bool isOpen() const { return m_open; }
  // An open table's options as constant expressions for `parameters`
  // ({"Color": "'Black'", "Length": "800 mm"}), driven ones left out; empty
  // for a closed table.
  QJsonObject parameters() const;
  // The last answer (an open table's).
  const OptionsAnswer& answer() const { return m_answer; }
  // The fields in tab order: the filters shown (mitcad#949), then the
  // combo boxes, number and text fields.
  QList<QWidget*> fields() const;

  // The rows the Standard and Supplier filters narrow by (mitcad#949), when
  // the table given lacks them (Edit Options: the library's rows of the
  // component, as library_show gives them), with the standards' order (the
  // component's `standards`). Before setTable or showOptions.
  void setFilterRows(const QJsonArray& rows, const QStringList& standards = QStringList());
  // The filters chosen (empty fields: All).
  RowFilter rowFilter() const { return m_filter; }
  // The Standard filter's standard, empty for All: the designation follows it.
  QString standard() const { return m_filter.standard; }
  // The Supplier filter set to a supplier's id (the part grid's), when the
  // rows have it; else All. `apply` false: only the one the next table
  // starts with (before setTable). Until it is called, the filter starts
  // with the shops chosen in Preferences (mitcad#950).
  void setSupplierFilter(const QString& supplier, bool apply = true);
  // The row of the rows the filters narrow by (with its `standards` and
  // `supplier_parts`), empty when none is chosen or the rows lack it.
  QJsonObject filterRow(const QString& name) const;
  // The rows' combo boxes (a closed table's).
  QList<QComboBox*> combos() const { return m_combos; }
  // "Color = Black, Length = 800 mm (no row)"; a closed table's row.
  QString summary() const;
  // A form beside the chooser (above it: the Version row of Insert from
  // Library and Library Components) whose label column lines up with the
  // filters' and the choosers' (mitcad#1007); its rows come first in the
  // "fields at x" line.
  void alignLabelsWith(QFormLayout* form);
  // For the UI tests on a tool card (Place Component): where the fields
  // shown are in the window, "<prefix> Size at 96,410" by their labels.
  void logPlaces() const;

signals:
  // The user chose a value of an option, before the change's own signal; a
  // row by its name: kRowByName (MountFrames.hpp, mitcad#6920). Not for
  // what setTable, a filter or showSize choose.
  void optionSet(const QString& option);
  void rowChanged(const QString& row);
  // An open table's values changed (after the answer).
  void optionsChanged();
  // The Standard or Supplier filter changed (mitcad#949).
  void filterChanged();

protected:
  void showEvent(QShowEvent* event) override;
  void changeEvent(QEvent* event) override;

private:
  // One label column (mitcad#1007): every label of the filters, the
  // choosers and the forms aligned with them as wide as the widest; then
  // the fields' left edges logged.
  void alignLabels();
  // Logs where the fields start once the layout is done (while shown).
  void logFieldEdgesLater();
  void logFieldEdges();
  void clear();
  // The filters' choices from the rows; hidden when they name no standard
  // and no article.
  void fillFilters();
  // A filter chosen: the choosers again for the rows that match.
  void filterChosen();
  // The table shown with the filters applied.
  void applyTable(const QJsonObject& configurations, const QString& row, const QJsonObject& parameters);
  // While a filter is on: the choices of the options from `from` on.
  void logChoices(int from) const;
  // An open table's answer as shown: narrowed by the filters.
  OptionsAnswer narrowed(const OptionsAnswer& answer) const;
  // A closed table: the rows' choosers.
  void setRows(const QJsonObject& configurations, const QString& row);
  // The combo boxes on the row, without a signal of theirs.
  void showRow(const QJsonObject& row);
  void fill(int from);
  void choose();
  // An open table: asks with the values of `wanted` (option -> query value),
  // `changed` the index of the option the user changed (-1: none), keeping
  // the later options' values where they are allowed. False when the
  // answer refuses the values (the last ones stay).
  bool settle(const QJsonObject& wanted, int changed);
  void build();
  // The answer's options in the choosers, narrowed by the filters.
  void showAnswer(const OptionsAnswer& answer);
  void optionEdited(int index, const QJsonValue& value);
  void say(const QString& text, bool problem);
  // The query's answer without the hidden options (setHiddenOptions).
  OptionsAnswer ask(const QJsonObject& values) const;
  // The rows that set only the stock option, as (row, length text).
  QList<std::pair<QString, QString>> stockRows() const;
  // The Stock length chooser on the row of the length shown (Custom: none).
  void showStock(const OptionsAnswer& shown);
  // A stock length chosen: the length option set to it.
  void stockChosen();

  QFormLayout* m_form = nullptr;
  QLabel* m_notice = nullptr;
  QList<QComboBox*> m_combos;
  QList<QWidget*> m_fields;
  QStringList m_selectors;
  QJsonArray m_rows;
  QString m_row;
  bool m_filling = false;
  // An open table.
  bool m_open = false;
  OptionsQuery m_query;
  QString m_logName = QStringLiteral("Library");
  QStringList m_names;     // the options' names, as the widgets were made
  QStringList m_kinds;     // "list", "number" or "text" per option, as made
  OptionsAnswer m_answer;
  QJsonObject m_wanted;    // the values chosen (option -> query value)
  QStringList m_hidden;    // options not chosen here (setHiddenOptions)
  QString m_stockOption;   // a part cut to length's length (setStockOption)
  QStringList m_stockLengths; // its stock lengths when no row sets only the length
  QComboBox* m_stock = nullptr; // its Stock length chooser, when it has stock rows
  // The Standard and Supplier filters (mitcad#949).
  QWidget* m_filters = nullptr;
  QFormLayout* m_filterForm = nullptr;
  QComboBox* m_standardFilter = nullptr;
  QComboBox* m_supplierFilter = nullptr;
  RowFilter m_filter;
  QJsonArray m_filterRows;     // the rows with their standards and articles
  QStringList m_filterOrder;   // the standards' order (the component's)
  bool m_ownFilterRows = false; // setFilterRows gave them
  QString m_wantedSupplier;    // setSupplierFilter's, until rows have it
  // The Supplier filter starts with the shops chosen in Preferences
  // (mitcad#950) until setSupplierFilter or the user chooses one: on a
  // table whose row asked for none of those shops sell, All (an inserted
  // component's row is never changed by a default).
  bool m_preferredSupplier = true;
  QString m_startRow;          // the row setTable asked for
  QJsonObject m_table;         // the table as given, all rows
  QJsonObject m_tableParameters;
  // The forms whose label column lines up with the chooser's (mitcad#1007).
  QList<QPointer<QFormLayout>> m_alignedForms;
  // The "fields at x" line's timer (restarted on each change) and how many
  // passes it has waited for fields just added to be shown.
  QTimer* m_edgeTimer = nullptr;
  int m_edgeWaits = 0;
};

} // namespace mitcad
