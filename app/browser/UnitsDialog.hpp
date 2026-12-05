// SPDX-License-Identifier: MIT
#pragma once

#include <QCoreApplication>
#include <QDialog>
#include <QHash>
#include <QString>
#include <QStringList>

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
// Nothing changes until OK, which the caller turns into one `set_units`
// command (one undo step) with the unit and the places that changed
// (changedDecimals()), and `set_length_display` for another display.
// Logs "Units dialog: sketch length decimal places 4 for mm" as it opens
// and when another unit is chosen in it.
class UnitsDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(UnitsDialog)

public:
  // `units` offered (mm, cm, m, in, ft), `current` the design's;
  // `decimals` the places of each unit by its symbol, as the model's
  // `document` query answers them (4 for a unit not in it); `display` the
  // design's display of lengths by its name (`decimal`,
  // `fractional_inches`, `feet_inches`).
  UnitsDialog(QWidget* parent, const QStringList& units, const QString& current, const QHash<QString, int>& decimals,
              const QString& display = QStringLiteral("decimal"));

  // The unit chosen and the places shown for it.
  QString unit() const;
  int decimals() const;
  // The places of each offered unit as the dialog leaves them.
  QHash<QString, int> decimalsByUnit() const;
  // Only the units whose places differ from what the dialog opened with.
  QHash<QString, int> changedDecimals() const;
  // The display of lengths chosen, by its name.
  QString display() const;

  QComboBox* unitBox() const { return m_unit; }
  QSpinBox* decimalsBox() const { return m_decimals; }
  QComboBox* displayBox() const { return m_display; }

  // The places of a unit without a choice of its own and the most there
  // are (the model's).
  static constexpr int kDefaultDecimals = 4;
  static constexpr int kMaxDecimals = 12;

private:
  void showUnit(const QString& unit);

  QComboBox* m_unit = nullptr;
  QSpinBox* m_decimals = nullptr;
  QComboBox* m_display = nullptr;
  QStringList m_units;
  QHash<QString, int> m_opened; // each unit's places as the dialog opened
  QHash<QString, int> m_places; // as they are now
  QString m_shown;              // the unit whose places the box shows
};

} // namespace mitcad
