// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QHash>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

class QComboBox;
class QDoubleSpinBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QPushButton;
class QTableWidget;
class QWidget;

namespace mitcad {

class LengthBox;

// New… and Edit… of the Sheet Rules Library window (mitcad#6984): the name,
// the category, the material and every value of library rules
// (core/model/src/sheet_rules_library.rs, RulesItem). Lengths are in the
// design's unit; one left as it was keeps its stored millimetres.
class SheetRulesForm : public QDialog {
  Q_OBJECT

public:
  // What the form asks of the window it belongs to.
  struct Setup {
    QString unit;             // the design's length unit
    double millimetres = 1.0; // ... in millimetres
    QStringList categories;   // those of the libraries, to choose from
    QVector<QPair<QString, QString>> materials; // (id, shown name) to choose from
    QHash<QString, QString> materialNames;      // the name stored, by id
    // Makes the change; what is wrong with it in words, empty when made.
    std::function<QString(const QJsonObject& fields)> save;
    // The model's `sheet_bend_table` answer; its `error` in words when the
    // table cannot be read.
    std::function<QJsonObject(const QJsonObject& allowance)> bendTable;
  };

  // `item` as the `sheet_rules_library` query lists rules; new ones hold
  // their starting values.
  SheetRulesForm(const QString& title, const QJsonObject& item, Setup setup, QWidget* parent);

  // The starting values of new rules, as the Sheet Rules panel's.
  static QJsonObject startingRules();

private:
  struct Relief {
    QComboBox* type = nullptr;
    LengthBox* width = nullptr;
    LengthBox* depth = nullptr; // the bend relief's only
  };
  struct CreaseRow {
    LengthBox* thickness = nullptr;
    QComboBox* flute = nullptr;
    QComboBox* direction = nullptr;
    QComboBox* side = nullptr;
    QComboBox* kind = nullptr;
    LengthBox* value = nullptr;
  };
  // A size for the Manufacturing Check (mitcad#7292): so many thicknesses,
  // or a length.
  struct Limit {
    QString field;
    double standard = 1.0; // the default, in thicknesses
    QComboBox* as = nullptr;
    QDoubleSpinBox* times = nullptr;
    LengthBox* length = nullptr;
  };

  void addLimitRows();
  void loadLimits();
  // The rules' `manufacturing`; empty when every size is its default.
  QJsonObject limits() const;
  LengthBox* lengthBox(const QString& name, const QString& tip, double millimetres, bool negative = false);
  void load(const QJsonObject& item);
  void addCreaseRow(const QJsonObject& row);
  void removeCreaseRow(const LengthBox* thickness);
  void showBendTable();
  void readBendTable();
  void writeBendTable();
  void updateRows();
  void commit();
  // The fields as the commands take them.
  QJsonObject fields() const;
  QJsonObject allowance() const;
  QJsonObject bendTable() const;

  Setup m_setup;
  QJsonObject m_rules; // as opened: what the form does not show stays
  QFormLayout* m_form = nullptr;
  QLineEdit* m_name = nullptr;
  QComboBox* m_category = nullptr;
  QComboBox* m_material = nullptr;
  QComboBox* m_process = nullptr;
  LengthBox* m_thickness = nullptr;
  LengthBox* m_radius = nullptr;
  QComboBox* m_method = nullptr;
  QLineEdit* m_kFactor = nullptr;
  LengthBox* m_allowance = nullptr;
  LengthBox* m_deduction = nullptr;
  QComboBox* m_flute = nullptr;
  QWidget* m_creases = nullptr;
  QTableWidget* m_creaseTable = nullptr;
  QVector<CreaseRow> m_creaseRows;
  QWidget* m_bendTableRow = nullptr;
  QComboBox* m_bendTable = nullptr;
  QLabel* m_bendTableText = nullptr;
  QJsonObject m_ownTable; // the rules' own rows, or a file's
  QLineEdit* m_equation = nullptr;
  LengthBox* m_slitLength = nullptr;
  LengthBox* m_slitGap = nullptr;
  LengthBox* m_slitPitch = nullptr;
  LengthBox* m_slitWidth = nullptr;
  LengthBox* m_kerf = nullptr;
  QComboBox* m_side = nullptr;
  Relief m_bendRelief;
  Relief m_cornerRelief;
  QVector<Limit> m_limits;
  LengthBox* m_blankWidth = nullptr;
  LengthBox* m_blankLength = nullptr;
  LengthBox* m_longestBend = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_ok = nullptr;
};

} // namespace mitcad
