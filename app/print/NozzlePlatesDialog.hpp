// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

class QComboBox;
class QLabel;

namespace mitcad {

class PrintItemsHost;

// Which plate of the design takes each plate's nozzle assignments
// (mitcad#6676), asked after an import whose project assigns nozzles on
// plates the design cannot tell apart (the answer's
// `nozzle_assignments.choose`): a row per plate of the project with a
// choice of the design's plates, or of the one print of a design without
// plates. A plate takes one row's; OK sets them in one undo step
// (`edit_print_plate`), Cancel leaves the design as imported.
//
// Logs `Nozzle plates opened: <n> rows`, `Nozzle plates: <the project's
// plate> on <the design's>` for each set, and `Nozzle plates cancelled`.
class NozzlePlatesDialog : public QDialog {
  Q_OBJECT

public:
  NozzlePlatesDialog(PrintItemsHost& host, const QJsonArray& choose, const QJsonArray& plates,
                     QWidget* parent = nullptr);
  ~NozzlePlatesDialog() override;

  // Asks when the import's answer says so; nothing otherwise.
  static void askAfterImport(PrintItemsHost& host, const QJsonObject& answer, QWidget* parent);

  void accept() override;

private:
  struct Row {
    QString name;
    QJsonArray nozzles;
    QComboBox* target = nullptr;
  };

  // Another row that had the plate just chosen gives it up.
  void chosen(int row);

  PrintItemsHost& m_host;
  std::vector<Row> m_rows;
  QLabel* m_message = nullptr;
};

} // namespace mitcad
