// SPDX-License-Identifier: MIT
#pragma once

// BUILD's OUTPUT group (mitcad#375): the cut list (the `build_cut_list`
// query: the cut parts grouped by identical result, their stock and the
// other parts) and the parts list (`parts_list`), each a table that copies
// and saves as CSV and as an aligned plain-text table (mitcad#1641,
// ListTables.hpp); the Bill of Materials filtered by Kind (mitcad#1980)
// and BOM Structure, as every component or in a structured or parts-only
// view (mitcad#1985), and the Sheet Metal list (`sheet_metal_list`), whose
// parts' Flat Patterns go onto a cut sheet (mitcad#1980), and the Welds list
// (`welds`, mitcad#2644). PDFs carry the design's name
// and the date, with the same layout used for printing (mitcad#1089). The
// Bill of Materials sorts by a header's click and filters each column by a
// header's filter button (mitcad#4627); Copy, Save and Print take its rows
// as shown, and so does Order List…, which makes one supplier's order of
// them (mitcad#6166, OrderListDialog.hpp).

#include <memory>

#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVector>

#include "BomSortFilter.hpp"
#include "CutListTables.hpp"
#include "ListPages.hpp"
#include "ListTables.hpp"
#include "OrderListDialog.hpp"
#include "ProjectBom.hpp"

class QCheckBox;
class QComboBox;
class QEvent;
class QFrame;
class QLabel;
class QDoubleSpinBox;
class QLineEdit;
class QPoint;
class QPushButton;
class QShowEvent;
class QTabWidget;
class QTableWidget;
class QTableWidgetItem;

namespace mitcad {

class CommandContext;
class DocumentHost;

namespace build {

class BomHeader;
class KerfSpinBox;

// The cut list's, the Sheet Metal list's and the Welds list's tables:
// CutListTables.hpp, in the design's length unit (mitcad#4287).
// The parts list's table from `parts_list`'s rows (with the suppliers' part
// numbers of each row, mitcad#949, and after them a column Product Pages
// when a row has links in the region chosen in Preferences: its
// `product_urls` separated by spaces, mitcad#950); with timber in the cut
// list (`cut`), the timber parts' material and grade; then a column per
// property key (`keys`, mitcad#496: `Key` or `Set/Key`) with the rows'
// `properties` (the `parts_list` query's `properties`). A structured or
// parts-only view (the answer's `view`, mitcad#1985) adds an Item column
// first and Mass (kg) after the component, indents the component by its
// level, and shows a Reference's quantity as Ref. The Project scope's
// answer (`project`, mitcad#3538) has a Design column first: each row's
// `design`. The mass in kg, or lb in an imperial design's `units`
// (mitcad#4287).
QVector<ListTable> partsListTables(const QJsonObject& answer, const QJsonObject& cut = QJsonObject(),
                                   const QStringList& keys = QStringList(), const LengthFormat& units = LengthFormat());
// Property keys as a user types them: separated by commas, trimmed, empty
// ones left out (mitcad#496).
QStringList propertyKeys(const QString& text);

class BuildListsDialog : public QDialog {
  Q_OBJECT

public:
  enum class Page { CutList, PartsList, SheetMetal, Welds };

  // `design` is the design's name for the PDF. With `host` (the window's),
  // the Bill of Materials' Part Number, Supplier and property cells are set
  // in place, and a design in a project has the Project scope and part
  // numbering (mitcad#3538, ProjectBom.hpp).
  BuildListsDialog(const CommandContext& model, const QString& design, Page page, QWidget* parent = nullptr,
                   DocumentHost* host = nullptr);

  // Prints the tab shown as its PDF lays it out (mitcad#1089): its Print…
  // button, Ctrl+P, and File › Print while the window is open.
  void print();

protected:
  void showEvent(QShowEvent* event) override;
  // The design's units changed while the window was away: the tables again
  // (mitcad#4287).
  void changeEvent(QEvent* event) override;

private:
  // The design's length unit and display into m_units, the Kerf field in
  // the unit at the same length (at first 3 mm, or a sensible value of the
  // unit); true when they changed (mitcad#4287).
  bool readUnits();
  void load();
  void copyCsv();
  void savePdf();
  void saveCsv();
  // The tab shown as an aligned plain-text table (mitcad#1641): Copy as
  // Text, Save as Text….
  void copyText();
  void saveText();
  // Asks where to save the tab shown (`caption`, `extension` with its
  // `filter`) and writes `contents` there as UTF-8; `what` names the form
  // in the log ("CSV", "text"). False when it was not written.
  bool saveList(const QString& caption, const QString& extension, const QString& filter, const QString& errorTitle,
                const QString& what, const QString& contents);
  QVector<ListTable> shownTables() const;
  // The shown tab's title, for the PDF and printing.
  QString shownTitle() const;
  // The Sheet Metal list's parts that can be developed, each as many
  // times as the design places it, onto the cut sheet chosen (a new one
  // or one of the design's), as Flat Patterns (mitcad#1980).
  void addToCutSheet();
  // Shop drawings of the wooden parts (mitcad#2604, step 5): the model's
  // add_shop_drawings, one undo step; the result or why not in m_shopNote.
  void addShopDrawings();
  // The design's cut sheets in the Sheet Metal tab's choice.
  void loadCutSheets();
  // Logs where the property columns field is, for UI tests.
  void logLayout();
  // Editing the Bill of Materials (mitcad#3538): whether the Project scope
  // is chosen; the rows of every design of the project for `query`; the
  // cells that can be set made editable, the others with why not; a cell
  // set (one set_property in the row's own design); the project's part
  // numbering read again; Assign Missing Part Numbers.
  bool projectScope() const;
  QJsonObject projectParts(const QJsonObject& query);
  void markEditableCells();
  void cellChanged(QTableWidgetItem* item);
  void readNumbering();
  void assignMissingNumbers();
  // What the listed row's cell `column` sets (its {set, key}); empty when
  // none. `row` is the row as listed (m_partRows), not its place on screen.
  QJsonObject targetOf(int row, int column) const;
  // Sorting and quick filters (mitcad#4627, BomSortFilter.hpp): the Bill of
  // Materials' rows shown in the table by the sort and the filters (the
  // listed rows stay as listed); the listed row of a row on screen (-1 for
  // none); each column's comparison; a header's click (Not sorted, A-Z,
  // Z-A); a column's filter field opened under its header, in this window
  // (mitcad#5646), and closed; every filter cleared.
  void showParts(bool fit = false);
  int listedRow(int shownRow) const;
  QVector<BomColumnKind> partKinds() const;
  void sortClicked(int column);
  void openFilter(int column);
  void closeFilter();
  void clearFilters();

  const CommandContext& m_model;
  DocumentHost* m_host = nullptr;
  std::shared_ptr<ProjectBomHost> m_project;
  QComboBox* m_scope = nullptr;
  QPushButton* m_assign = nullptr;
  QLabel* m_partsNote = nullptr;
  // The Bill of Materials' rows as listed (each with `design` and
  // `design_path` in the Project scope), its property keys, and the
  // project's numbering (`part_numbers`) with every number's use.
  QVector<QJsonObject> m_partRows;
  QStringList m_partKeys;
  QJsonObject m_numbering;
  QVector<NumberUse> m_uses;
  QString m_partsProblem; // designs not read, read-only (the note's start)
  bool m_filling = false;
  QString m_design;
  QTabWidget* m_tabs = nullptr;
  KerfSpinBox* m_kerf = nullptr;
  // The design's length unit (never empty) and display the tables show.
  LengthFormat m_units;
  bool m_unitsRead = false;
  QVector<QTableWidget*> m_cutTables; // rows, stock, other, end cap plates, panels
  // The end cap plates' heading and table (mitcad#2243): shown when the
  // design has plates; the heading says Plates with a frame's plates among
  // them (mitcad#7286).
  QWidget* m_platesBox = nullptr;
  QLabel* m_platesHeading = nullptr;
  // The panels' heading and table (mitcad#2604): shown when the design has
  // panels.
  QWidget* m_panelsBox = nullptr;
  // What Shop Drawings made, or why not (mitcad#2604).
  QLabel* m_shopNote = nullptr;
  QTableWidget* m_partsTable = nullptr;
  // The keys of the parts list's property columns (mitcad#496).
  QLineEdit* m_columns = nullptr;
  QCheckBox* m_groupIdentical = nullptr;
  // The Bill of Materials' filters: a kind (mitcad#1980; empty: all) and a
  // BOM Structure (mitcad#1985; empty: all), and its view (`list`,
  // `structured`, `parts`).
  QComboBox* m_kind = nullptr;
  QComboBox* m_structure = nullptr;
  QComboBox* m_view = nullptr;
  // The Sheet Metal tab (mitcad#1980).
  QTableWidget* m_sheetTable = nullptr;
  QComboBox* m_cutSheet = nullptr;
  QLabel* m_sheetNote = nullptr;
  QJsonArray m_sheetRows;
  QString m_logged;
  QVector<ListTable> m_cut;
  QVector<ListTable> m_parts;
  QVector<ListTable> m_sheets;
  // The Welds tab (mitcad#2644): its table, its totals' line, and the
  // welds' table the cut list's and the Bill of Materials' exports carry
  // (empty without welds).
  QTableWidget* m_weldsTable = nullptr;
  QLabel* m_weldsTotal = nullptr;
  QVector<ListTable> m_welds;
  // Sorting and quick filters of the Bill of Materials (mitcad#4627): its
  // header; the column sorted by and its order, and each filtered column's
  // text, by the columns' headings (kept while the list is read again; a
  // column that is gone takes its sort or filter with it); the rows shown;
  // how many are shown, with Clear Filters; the filter field and the
  // heading it filters.
  BomHeader* m_partsHeader = nullptr;
  QString m_sortHeading;
  BomOrder m_sortOrder = BomOrder::None;
  QHash<QString, QString> m_filters;
  BomShown m_shown;
  QLabel* m_filterNote = nullptr;
  QPushButton* m_clearFilters = nullptr;
  QFrame* m_filterPopup = nullptr;
  QLineEdit* m_filterField = nullptr;
  // Closes the filter field on Enter, Return, Esc and a press elsewhere
  // (FilterCloser in BuildLists.cpp); in the application's event filters
  // only while the field is open.
  QObject* m_filterCloser = nullptr;
  QString m_filterHeading;

  // The design's own purchased items (mitcad#5005, PurchasedItems.hpp):
  // Add Purchased Item… (the button beside Assign Missing Part Numbers and
  // the rows' menu), a row's Edit Purchased Item… and Remove Purchased Item,
  // and its Component, Quantity, Supplier and Part Number cells typed in
  // place (edit_purchased_item); an inserted design's items stay read-only.
  // Each needs the window's host.
  void addPurchasedRow();
  void editPurchasedRow(const QString& designation);
  void removePurchasedRow(const QString& designation);
  void partsMenu(const QPoint& at);
  bool ownPurchased(const QJsonObject& row) const;
  void markPurchasedCell(QTableWidgetItem* item, const QJsonObject& row, const QString& heading);
  void purchasedCellChanged(QTableWidgetItem* item, const QJsonObject& row, const QString& heading);
  // The name of the component a row of the list stands for, by its uid;
  // empty when none is listed.
  QString componentNameOf(const QJsonValue& component) const;
  QPushButton* m_addPurchased = nullptr;
  // The `purchased_items` query's items of the design and its root's uid,
  // read with the list.
  QJsonArray m_ownItems;
  QStringList m_ownNames;
  QJsonValue m_root;

  // Order List… (mitcad#6166, OrderListDialog.hpp): the Bill of Materials'
  // rows shown (not a parent shown only for a row under it) as one
  // supplier's order, in a window of its own that follows the list while
  // it is open; the article chosen there for a part with several, kept
  // with the part's design (an empty part number clears it); and where
  // files are saved first.
  QJsonArray orderRows() const;
  void showOrderList();
  void chooseArticle(const QJsonArray& choices, const QString& partNumber);
  QString exportFolder() const;
  QPushButton* m_order = nullptr;
  QPointer<OrderListDialog> m_orderList;
};

} // namespace build
} // namespace mitcad
