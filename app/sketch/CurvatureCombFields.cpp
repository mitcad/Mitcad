// SPDX-License-Identifier: MIT
#include "CurvatureCombFields.hpp"

#include <QDoubleSpinBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QtLogging>

#include "../commands/CurvatureComb.hpp"

namespace mitcad::sketch {

CurvatureCombFields::CurvatureCombFields(const QString& prefix, QWidget* parent) : QWidget(parent) {
  setObjectName(prefix + QStringLiteral("CombSettings"));
  auto* row = new QHBoxLayout(this);
  row->setContentsMargins(0, 0, 0, 0);
  m_densityLabel = new QLabel(tr("Density"));
  m_density = new QSpinBox;
  m_density->setObjectName(prefix + QStringLiteral("CombDensity"));
  m_density->setRange(CurvatureCombSettings::kMinTeeth, CurvatureCombSettings::kMaxTeeth);
  m_density->setToolTip(tr("Teeth along each curve, 2 to 1000"));
  m_densityLabel->setBuddy(m_density);
  m_scaleLabel = new QLabel(tr("Scale"));
  m_scale = new QDoubleSpinBox;
  m_scale->setObjectName(prefix + QStringLiteral("CombScale"));
  m_scale->setDecimals(3);
  m_scale->setRange(0.001, 1000.0);
  m_scale->setSingleStep(0.1);
  m_scale->setToolTip(tr("The longest tooth's length: 1 is a quarter of the curves' size"));
  m_scaleLabel->setBuddy(m_scale);
  row->addWidget(m_densityLabel);
  row->addWidget(m_density);
  row->addSpacing(8);
  row->addWidget(m_scaleLabel);
  row->addWidget(m_scale);
  row->addStretch(1);
  reload();
  connect(m_density, qOverload<int>(&QSpinBox::valueChanged), this, [this] { keep(); });
  connect(m_scale, qOverload<double>(&QDoubleSpinBox::valueChanged), this, [this] { keep(); });
}

void CurvatureCombFields::reload() {
  const CurvatureCombSettings kept = CurvatureCombSettings::load();
  const QSignalBlocker blockDensity(m_density);
  const QSignalBlocker blockScale(m_scale);
  m_density->setValue(kept.teeth);
  m_scale->setValue(kept.size);
}

void CurvatureCombFields::keep() {
  CurvatureCombSettings settings;
  settings.teeth = m_density->value();
  settings.size = m_scale->value();
  if (!settings.valid()) {
    return;
  }
  settings.save();
  // For UI tests (mitcad#3636).
  qDebug().noquote() << QStringLiteral("Curvature comb settings: density %1, scale %2")
                            .arg(settings.teeth)
                            .arg(settings.size, 0, 'g', 6);
  emit changed();
}

} // namespace mitcad::sketch
