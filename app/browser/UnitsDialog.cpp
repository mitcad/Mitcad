// SPDX-License-Identifier: MIT
#include "UnitsDialog.hpp"

#include <algorithm>

#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QSpinBox>
#include <QVBoxLayout>
#include <QtLogging>

namespace mitcad {

UnitsDialog::UnitsDialog(QWidget* parent, const QStringList& units, const QString& current,
                         const QHash<QString, int>& decimals, const QString& display)
    : QDialog(parent), m_units(units) {
  setObjectName(QStringLiteral("unitsDialog"));
  setWindowTitle(tr("Units"));
  for (const QString& unit : units) {
    m_opened.insert(unit, std::clamp(decimals.value(unit, kDefaultDecimals), 0, kMaxDecimals));
  }
  m_places = m_opened;

  auto* form = new QFormLayout;
  m_unit = new QComboBox(this);
  m_unit->setObjectName(QStringLiteral("unitsLength"));
  m_unit->addItems(units);
  m_unit->setCurrentIndex(std::max(0, static_cast<int>(units.indexOf(current))));
  m_unit->setToolTip(tr("The unit the design's lengths are shown and typed in"));
  auto* unitLabel = new QLabel(tr("Design length &unit:"), this);
  unitLabel->setBuddy(m_unit);
  form->addRow(unitLabel, m_unit);

  m_decimals = new QSpinBox(this);
  m_decimals->setObjectName(QStringLiteral("unitsSketchDecimals"));
  m_decimals->setRange(0, kMaxDecimals);
  m_decimals->setToolTip(tr("How many decimal places sketch lengths show in this unit"));
  auto* decimalsLabel = new QLabel(tr("Sketch length &decimal places:"), this);
  decimalsLabel->setBuddy(m_decimals);
  form->addRow(decimalsLabel, m_decimals);

  // How lengths are shown (mitcad#3252), apart from the unit typed numbers
  // are read in.
  m_display = new QComboBox(this);
  m_display->setObjectName(QStringLiteral("unitsDisplay"));
  m_display->addItem(tr("Decimals of the unit"), QStringLiteral("decimal"));
  m_display->addItem(tr("Fractional inches (1 5/8\")"), QStringLiteral("fractional_inches"));
  m_display->addItem(tr("Feet and fractional inches (10' 2 1/2\")"), QStringLiteral("feet_inches"));
  m_display->setCurrentIndex(std::max(0, m_display->findData(display)));
  m_display->setToolTip(tr("How sketch dimensions and Measure show lengths, fractions to 1/64 inch"));
  auto* displayLabel = new QLabel(tr("Show lengths &as:"), this);
  displayLabel->setBuddy(m_display);
  form->addRow(displayLabel, m_display);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  auto* layout = new QVBoxLayout(this);
  layout->addLayout(form);
  layout->addWidget(buttons);

  showUnit(m_unit->currentText());
  // The places typed stay with the unit shown; another unit shows its own.
  connect(m_decimals, qOverload<int>(&QSpinBox::valueChanged), this, [this](int places) {
    if (!m_shown.isEmpty()) {
      m_places.insert(m_shown, places);
    }
  });
  connect(m_unit, &QComboBox::currentTextChanged, this, [this](const QString& unit) { showUnit(unit); });
  // The unit has the keyboard, as before (Up and Down choose it).
  m_unit->setFocus();
}

void UnitsDialog::showUnit(const QString& unit) {
  m_shown = QString(); // not a change of the unit left
  m_decimals->setValue(m_places.value(unit, kDefaultDecimals));
  m_shown = unit;
  qDebug().noquote() << QStringLiteral("Units dialog: sketch length decimal places %1 for %2")
                            .arg(m_decimals->value())
                            .arg(unit);
}

QString UnitsDialog::unit() const { return m_unit->currentText(); }

int UnitsDialog::decimals() const { return m_decimals->value(); }

QHash<QString, int> UnitsDialog::decimalsByUnit() const { return m_places; }

QString UnitsDialog::display() const { return m_display->currentData().toString(); }

QHash<QString, int> UnitsDialog::changedDecimals() const {
  QHash<QString, int> changed;
  for (const QString& unit : m_units) {
    if (m_places.value(unit) != m_opened.value(unit)) {
      changed.insert(unit, m_places.value(unit));
    }
  }
  return changed;
}

} // namespace mitcad
