// SPDX-License-Identifier: MIT
#pragma once

#include <QCoreApplication>
#include <QDialog>
#include <QHash>
#include <QString>
#include <QStringList>

class QCheckBox;
class QComboBox;
class QSpinBox;

namespace mitcad {

// The Units dialog (mitcad#3401): Design Settings › Units in the Browser,
// Change Active Units and Manage › Design › Units… open it. Design length
// unit chooses the design's unit; Sketch length decimal places beside it
// the places sketch lengths are shown with in that unit, 0 to 12, one
// choice for each unit: choosing another unit in the dialog shows that
// unit's places, and the places set for one unit stay with it while
// another is chosen. A unit without a choice shows 4. Show lengths as
// (mitcad#3252) chooses how sketch dimensions and Measure show lengths:
// decimals of the unit, fractional inches or feet and fractional inches.
// Beside them (mitcad#3618): Trim trailing zeros from sketch lengths (one
// choice for every unit: at most the places, without trailing zeros, so at
// least one place), Sketch angle decimal places (0 to 12, 4 by default) and
// Trim trailing zeros from sketch angles. Nothing changes until OK, which
// the caller turns into one `set_units` command (one undo step) with the
// unit, the places that changed (changedDecimals()) and the other choices,
// and `set_length_display` for another display. Logs "Units dialog:
// sketch length decimal places 4 for mm" as it opens and when another unit
// is chosen in it, and "Units dialog: trim lengths off, sketch angle
// decimal places 4, trim angles off" as it opens.
class UnitsDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(UnitsDialog)

public:
  // `units` offered (mm, cm, m, in, ft), `current` the design's;
  // `decimals` the places of each unit by its symbol, as the model's
  // `document` query answers them (4 for a unit not in it); `display` the
  // design's display of lengths by its name (`decimal`,
  // `fractional_inches`, `feet_inches`).
  // `lengthTrim`, `angleDecimals` and `angleTrim` the design's trailing
  // zeros of lengths, angle places and trailing zeros of angles
  // (mitcad#3618).
  UnitsDialog(QWidget* parent, const QStringList& units, const QString& current, const QHash<QString, int>& decimals,
              const QString& display = QStringLiteral("decimal"), bool lengthTrim = false,
              int angleDecimals = kDefaultDecimals, bool angleTrim = false);

  // The unit chosen and the places shown for it.
  QString unit() const;
  int decimals() const;
  // The places of each offered unit as the dialog leaves them.
  QHash<QString, int> decimalsByUnit() const;
  // Only the units whose places differ from what the dialog opened with.
  QHash<QString, int> changedDecimals() const;
  // The display of lengths chosen, by its name.
  QString display() const;
  // The trailing zeros of lengths, the angles' places and their trailing
  // zeros as the dialog leaves them (mitcad#3618).
  bool lengthTrim() const;
  int angleDecimals() const;
  bool angleTrim() const;

  QComboBox* unitBox() const { return m_unit; }
  QSpinBox* decimalsBox() const { return m_decimals; }
  QComboBox* displayBox() const { return m_display; }
  QCheckBox* lengthTrimBox() const { return m_lengthTrim; }
  QSpinBox* angleDecimalsBox() const { return m_angleDecimals; }
  QCheckBox* angleTrimBox() const { return m_angleTrim; }

  // The places of a unit without a choice of its own and the most there
  // are (the model's).
  static constexpr int kDefaultDecimals = 4;
  static constexpr int kMaxDecimals = 12;

private:
  void showUnit(const QString& unit);

  QComboBox* m_unit = nullptr;
  QSpinBox* m_decimals = nullptr;
  QComboBox* m_display = nullptr;
  QCheckBox* m_lengthTrim = nullptr;
  QSpinBox* m_angleDecimals = nullptr;
  QCheckBox* m_angleTrim = nullptr;
  QStringList m_units;
  QHash<QString, int> m_opened; // each unit's places as the dialog opened
  QHash<QString, int> m_places; // as they are now
  QString m_shown;              // the unit whose places the box shows
};

} // namespace mitcad
