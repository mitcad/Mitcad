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
// and the date, with the same layout used for printing (mitcad#1089).

#include <memory>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "ListPages.hpp"
#include "ListTables.hpp"
#include "ProjectBom.hpp"

class QCheckBox;
class QComboBox;
class QLabel;
class QDoubleSpinBox;
class QLineEdit;
class QPushButton;
class QShowEvent;
class QTabWidget;
class QTableWidget;
class QTableWidgetItem;

namespace mitcad {

class CommandContext;
class DocumentHost;

namespace build {

// The cut list's tables from `build_cut_list`'s answer: the rows, the
// stock, the other parts. A design with timber (the answer's `timber`,
// mitcad#478) adds the timber columns after the others (material, grade,
// finish, nominal and actual section, running metres, volume), a totals
// row, and the stock's size and stock lengths; without timber the tables
// are as before.
QVector<ListTable> cutListTables(const QJsonObject& answer);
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
// `design`.
QVector<ListTable> partsListTables(const QJsonObject& answer, const QJsonObject& cut = QJsonObject(),
                                   const QStringList& keys = QStringList());
// The Sheet Metal list's table from `sheet_metal_list`'s rows
// (mitcad#1980): quantity, component, body, thickness, material, the
// developed blank's width, height and area, its bends, and why a part's
// Flat Pattern cannot be developed.
QVector<ListTable> sheetMetalTables(const QJsonObject& answer);
// The Welds list's table from the `welds` query's rows (mitcad#2644): each
// weld's name, type, parts, side, bead, size, welds (or spots), length,
// filler volume and mass, process and why it is not built; then a totals
// row of the built ones' length, volume and mass. No table without welds.
// The cut list and the Bill of Materials carry the same table (their
// answers' `welds`) when the design has welds.
QVector<ListTable> weldsTables(const QJsonArray& welds);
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

private:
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
  // What the row's cell `column` sets (its {set, key}); empty when none.
  QJsonObject targetOf(int row, int column) const;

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
  QDoubleSpinBox* m_kerf = nullptr;
  QVector<QTableWidget*> m_cutTables; // rows, stock, other, end cap plates, panels
  // The end cap plates' heading and table (mitcad#2243): shown when the
  // design has plates.
  QWidget* m_platesBox = nullptr;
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
};

} // namespace build
} // namespace mitcad
