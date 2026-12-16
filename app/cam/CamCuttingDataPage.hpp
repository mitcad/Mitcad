// SPDX-License-Identifier: MIT
// The Libraries window's Cutting Data tab (calculator C1, S3): the shop's
// own speeds and feeds per material, in one file shared by every machine
// (the user library's cam/cutting-data.json, `cam_cutting_data`,
// `cam_cutting_data_put`), and the materials a mill and a router offer.
// An empty cell is MitCad's number (shown in grey); a typed one is the
// shop's. Nothing is written until Save.
#pragma once

#include "CamMachinesDialog.hpp"

#include <QJsonObject>
#include <QWidget>

class QComboBox;
class QLabel;
class QPushButton;
class QTableWidget;

namespace mitcad {

class CamCuttingDataPage : public QWidget {
  Q_OBJECT

public:
  explicit CamCuttingDataPage(CamMachinesDialog::Host host, QWidget* parent = nullptr);

  // Reads the file again (what Save writes over).
  void refresh();

private:
  void fill();
  void readTable();
  void save();
  void addMaterial();
  void rowMenu(const QPoint& at);
  QString listKey() const;

  CamMachinesDialog::Host m_host;
  QComboBox* m_list = nullptr;
  QTableWidget* m_table = nullptr;
  QPushButton* m_add = nullptr;
  QPushButton* m_save = nullptr;
  QLabel* m_status = nullptr;
  QJsonObject m_data;     // the query's answer
  QJsonObject m_shop;     // the shop's numbers as edited
  QJsonObject m_lists;    // mill_materials, router_materials as edited
  bool m_filling = false; // the table being filled, not edited
  bool m_changed = false;
};

} // namespace mitcad
