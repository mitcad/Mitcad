// SPDX-License-Identifier: MIT
#pragma once

// Edit Machine's Table page (FX1, docs/cam.md "The machine's table"): the
// table of a milling machine or a router, as the machine file keeps it.

#include <functional>

#include <QCoreApplication>
#include <QJsonObject>
#include <QString>
#include <QWidget>

class QCheckBox;
class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QSpinBox;

namespace mitcad {

class CamMachineTablePage : public QWidget {
  // Its texts in the context lupdate files them under: without Q_OBJECT its
  // tr() would be QWidget's (docs/translations.md "Contexts").
  Q_DECLARE_TR_FUNCTIONS(mitcad::CamMachineTablePage)

public:
  // Evaluates a typed length in the document's units; false: not one.
  using Length = std::function<bool(const QString& typed, double* value)>;

  // The table a part file makes (the `cam_table_from_file` query's), `up`
  // the way that is up in it ("z", "y", "x"); empty with why in `problem`.
  using FromFile = std::function<QJsonObject(const QString& path, const QString& up, QString* problem)>;

  // `table` as the machine keeps it (empty: none), its lengths shown in
  // `unit`, the design's length unit (mitcad#6456).
  CamMachineTablePage(const QJsonObject& table, const QString& unit, FromFile fromFile);

  // The table as entered into `table` (empty: none); false with what is
  // wrong in `problem`.
  bool read(const Length& length, QJsonObject* table, QString* problem) const;

private:
  void showRows();
  // A part file's table (FX2).
  void choosePart();
  void readPart();
  void showPart(const QString& problem = QString());

  QFormLayout* m_form = nullptr;
  QComboBox* m_kind = nullptr;
  QLineEdit* m_size[3] = {};
  QSpinBox* m_slots = nullptr;
  QLineEdit* m_slotPitch = nullptr;
  QLineEdit* m_slotWidth = nullptr;
  QLineEdit* m_holePitch = nullptr;
  QLineEdit* m_first[2] = {};
  QLineEdit* m_hole = nullptr;
  QCheckBox* m_counterbored = nullptr;
  QLineEdit* m_counterbore[2] = {};
  QString m_unit; // the design's length unit
  FromFile m_fromFile;
  QJsonObject m_part;  // the table its file made, or the machine's
  QString m_partPath;  // the file chosen here; empty: the machine's kept one
  QWidget* m_partRow = nullptr;
  QLabel* m_partLabel = nullptr;
  QComboBox* m_partUp = nullptr;
  QCheckBox* m_placed = nullptr;
  QLineEdit* m_position[3] = {};
};

} // namespace mitcad
