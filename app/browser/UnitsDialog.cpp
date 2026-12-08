// SPDX-License-Identifier: MIT
#include "UnitsDialog.hpp"

#include <algorithm>

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QSpinBox>
#include <QVBoxLayout>
#include <QtLogging>

namespace mitcad {

UnitsDialog::UnitsDialog(QWidget* parent, const QStringList& units, const QString& current,
                         const QHash<QString, int>& decimals, const QString& display, bool lengthTrim,
                         int angleDecimals, bool angleTrim)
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

  // Without trailing zeros (mitcad#3618): at most the places, so at least
  // one; one choice for every unit.
  m_lengthTrim = new QCheckBox(tr("Trim trailing &zeros from sketch lengths"), this);
  m_lengthTrim->setObjectName(QStringLiteral("unitsTrimLengths"));
  m_lengthTrim->setChecked(lengthTrim);
  m_lengthTrim->setToolTip(tr("Sketch lengths show at most their decimal places, without zeros at the end"));
  form->addRow(QString(), m_lengthTrim);

  // The angles' places and trailing zeros (mitcad#3618), in degrees.
  m_angleDecimals = new QSpinBox(this);
  m_angleDecimals->setObjectName(QStringLiteral("unitsAngleDecimals"));
  m_angleDecimals->setRange(angleTrim ? 1 : 0, kMaxDecimals);
  m_angleDecimals->setValue(std::clamp(angleDecimals, 0, kMaxDecimals));
  m_angleDecimals->setToolTip(tr("How many decimal places sketch angles show in degrees"));
  auto* angleLabel = new QLabel(tr("Sketch an&gle decimal places:"), this);
  angleLabel->setBuddy(m_angleDecimals);
  form->addRow(angleLabel, m_angleDecimals);
  m_angleTrim = new QCheckBox(tr("Trim trailing zero&s from sketch angles"), this);
  m_angleTrim->setObjectName(QStringLiteral("unitsTrimAngles"));
  m_angleTrim->setChecked(angleTrim);
  m_angleTrim->setToolTip(tr("Sketch angles show at most their decimal places, without zeros at the end"));
  form->addRow(QString(), m_angleTrim);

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

  // Without trailing zeros, at least one place (mitcad#3618).
  m_decimals->setMinimum(lengthTrim ? 1 : 0);
  showUnit(m_unit->currentText());
  // The places typed stay with the unit shown; another unit shows its own.
  connect(m_decimals, qOverload<int>(&QSpinBox::valueChanged), this, [this](int places) {
    if (!m_shown.isEmpty()) {
      m_places.insert(m_shown, places);
    }
  });
  connect(m_unit, &QComboBox::currentTextChanged, this, [this](const QString& unit) { showUnit(unit); });
  connect(m_lengthTrim, &QCheckBox::toggled, this, [this](bool on) { m_decimals->setMinimum(on ? 1 : 0); });
  connect(m_angleTrim, &QCheckBox::toggled, this, [this](bool on) { m_angleDecimals->setMinimum(on ? 1 : 0); });
  const auto onOff = [](bool on) { return on ? QStringLiteral("on") : QStringLiteral("off"); };
  qDebug().noquote() << QStringLiteral("Units dialog: trim lengths %1, sketch angle decimal places %2, trim angles %3")
                            .arg(onOff(m_lengthTrim->isChecked()))
                            .arg(m_angleDecimals->value())
                            .arg(onOff(m_angleTrim->isChecked()));
  // The unit has the keyboard, as before (Up and Down choose it).
  m_unit->setFocus();
}

void UnitsDialog::showUnit(const QString& unit) {
  m_shown = QString(); // not a change of the unit left
  m_decimals->setValue(m_places.value(unit, kDefaultDecimals));
  // Held to at least one place while trailing zeros are trimmed
  // (mitcad#3618): what the box shows is what OK sends.
  m_places.insert(unit, m_decimals->value());
  m_shown = unit;
  qDebug().noquote() << QStringLiteral("Units dialog: sketch length decimal places %1 for %2")
                            .arg(m_decimals->value())
                            .arg(unit);
}

QString UnitsDialog::unit() const { return m_unit->currentText(); }

int UnitsDialog::decimals() const { return m_decimals->value(); }

QHash<QString, int> UnitsDialog::decimalsByUnit() const { return m_places; }

QString UnitsDialog::display() const { return m_display->currentData().toString(); }

bool UnitsDialog::lengthTrim() const { return m_lengthTrim->isChecked(); }

int UnitsDialog::angleDecimals() const { return m_angleDecimals->value(); }

bool UnitsDialog::angleTrim() const { return m_angleTrim->isChecked(); }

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
