// SPDX-License-Identifier: MIT
#pragma once

// The Bill of Materials' Order List… (mitcad#6166, app/COMMANDS.md "Order
// List"): the parts the Bill of Materials shows as one supplier's order.
// The supplier chosen, a line per article with its pieces and its product
// page, and for a supplier whose part numbers mean packs a field for the
// packs to order, without which the line is not ordered (mitcad#6313); a
// part with several articles of the supplier has a drop-down in its Part
// Number cell and stays out of the order until one is chosen; under it the parts to buy that the supplier
// does not sell. Copied and saved as CSV, and saved in the supplier's own
// upload forms where one can be written. The list itself is the model's
// (the library command `order_list`; OrderList.hpp reads its answer).

#include <functional>

#include <QDialog>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QMap>
#include <QString>

#include "OrderList.hpp"

class QComboBox;
class QLabel;
class QPushButton;
class QTableWidget;

namespace mitcad::build {

class OrderListDialog : public QDialog {
  Q_OBJECT

public:
  // Keeps the article `partNumber` for `choices` (OrderRow::choices) in
  // their designs, an empty one takes the choice away; then setRows with
  // the rows read again, or showProblem.
  using Choose = std::function<void(const QJsonArray& choices, const QString& partNumber)>;

  // `rows` are the Bill of Materials' rows shown, asked with `order`.
  // `design` names the saved files, `folder` is where the first one is
  // offered. Without `choose` the articles cannot be chosen.
  OrderListDialog(const QJsonArray& rows, const QString& design, const QString& folder, Choose choose,
                  QWidget* parent = nullptr);

  void setRows(const QJsonArray& rows);
  // Why a choice was not kept, in words, under the list; the drop-downs
  // show the design's choices again.
  void showProblem(const QString& message);

private:
  // The list for `supplier` (empty: the model's pick) as the model makes
  // it, with `extra` fields; the answer's `error` when it cannot.
  QJsonObject ask(const QString& supplier, const QJsonObject& extra = QJsonObject()) const;
  // The list asked again and shown, a field of packs that was cleared
  // filled again from My Part Numbers. Without `fill` the tables stay as
  // they are: the packs typed change no row, and the field keeps the
  // keyboard.
  void refresh(bool fill = true);
  void fillLines();
  // The field for a line's packs in its Packs cell.
  void addPacksField(int row, int column);
  void fillLeftOut();
  void openPages(const QModelIndex& index);
  void copy();
  void saveCsv();
  void saveUpload();
  bool write(const QString& path, const QString& contents);
  // The path offered for a file named after the design.
  QString suggested(const QString& extension) const;

  QJsonArray m_rows;
  QString m_design;
  QString m_folder;
  Choose m_choose;
  QString m_supplier; // the one chosen here; empty: the model's pick
  // The packs typed while the window is open, as `order_list` takes them
  // (`packs`; 0 for a field cleared since the list was read, whose line
  // waits), by the supplier and the part number. Not kept with the
  // design: they are for the pieces of today, which each entry names.
  QHash<QString, QMap<QString, QJsonObject>> m_packs;
  OrderListData m_list;
  QComboBox* m_suppliers = nullptr;
  QLabel* m_packsNote = nullptr;
  QTableWidget* m_lines = nullptr;
  QLabel* m_note = nullptr;
  QLabel* m_problem = nullptr;
  QLabel* m_leftOutHeading = nullptr;
  QTableWidget* m_leftOut = nullptr;
  QPushButton* m_copy = nullptr;
  QPushButton* m_save = nullptr;
  QPushButton* m_upload = nullptr;
};

} // namespace mitcad::build
