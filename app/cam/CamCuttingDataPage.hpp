// SPDX-License-Identifier: MIT
// The CNC Libraries window's Cutting Data tab (calculator C1, S3): the
// shop's own speeds and feeds per material and the materials a mill and a
// router offer, in one file a place (mitcad#7226): the project's, shared by
// everyone who has it, and the user's (`cam/cutting-data.json`,
// `cam_cutting_data`, `cam_cutting_data_put`). A number is looked for in
// the project's first, then in the user's, then it is MitCad's, each number
// by itself, and the table shows from where each is: a number typed in the
// place shown is bold, My library's in the project's table italic, MitCad's
// grey. Nothing is written until Save.
#pragma once

#include "../print/PrintLibrary.hpp"
#include "CamMachinesDialog.hpp"

#include <QJsonObject>
#include <QVector>
#include <QWidget>

class QLabel;
class QPushButton;
class QTableWidget;

namespace mitcad {

class CamCuttingDataPage : public QWidget {
  Q_OBJECT

public:
  explicit CamCuttingDataPage(CamMachinesDialog::Host host, QWidget* parent = nullptr);

  // The tab's list: Milling and Router of each place, MitCad's numbers.
  QVector<LibraryItem> items() const;
  // Shows an item of it, read again; numbers typed for another place and
  // not saved are asked about first.
  void showItem(const LibraryItem& item);
  // Copies a list with its numbers to the other place, asked when that has
  // numbers already; false when it was not done.
  bool copyTo(const LibraryItem& item, const QString& place);

private:
  // A place's file as the query gives it; empty (said) when refused.
  QJsonObject readPlace(const QString& library);
  void read();
  void fill();
  void readTable();
  bool save();
  void addMaterial();
  void rowMenu(const QPoint& at);
  // The number a cell without one of the place's own uses, and its place.
  QJsonValue inherited(const QString& material, const QString& key, QString* place) const;
  void showOrigin();
  // What an empty cell of the place shown uses.
  void showHint();
  void edited();

  CamMachinesDialog::Host m_host;
  QString m_library; // "user", "project" or "examples", MitCad's own
  QString m_listKey; // "mill_materials" or "router_materials"
  QTableWidget* m_table = nullptr;
  QPushButton* m_add = nullptr;
  QPushButton* m_save = nullptr;
  QLabel* m_hint = nullptr;
  QLabel* m_origin = nullptr;
  QLabel* m_status = nullptr;
  QJsonObject m_data;     // the query's answer
  QJsonObject m_shop;     // the place's numbers as edited
  QJsonObject m_lists;    // mill_materials, router_materials as edited
  bool m_filling = false; // the table being filled, not edited
  bool m_changed = false;
};

} // namespace mitcad
