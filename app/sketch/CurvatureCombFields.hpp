// SPDX-License-Identifier: MIT
#pragma once

// A sketch palette's Density and Scale of its curvature comb (mitcad#3636):
// the Sketch Palette and the 3D Sketch Palette show them under their
// Curvature Comb box while it is checked. They are the settings Inspect ›
// Curvature Comb keeps (CurvatureCombSettings, QSettings
// curvatureComb/teeth and curvatureComb/size): Density a whole number from
// 2 to 1000, initially 50; Scale more than 0, initially 1, where 1 makes
// the longest tooth a quarter of the combed curves' size. A change is
// kept at once and `changed` asks the sketch to comb again. A kept
// Curvature Comb analysis has settings of its own: these never change it.

#include <QWidget>

class QDoubleSpinBox;
class QLabel;
class QSpinBox;

namespace mitcad::sketch {

class CurvatureCombFields : public QWidget {
  Q_OBJECT

public:
  // `prefix` names the fields for UI tests: "<prefix>CombDensity",
  // "<prefix>CombScale".
  CurvatureCombFields(const QString& prefix, QWidget* parent = nullptr);

  // Shows the kept settings again (another panel may have changed them),
  // without `changed`.
  void reload();

signals:
  void changed();

private:
  void keep();

  QLabel* m_densityLabel = nullptr;
  QSpinBox* m_density = nullptr;
  QLabel* m_scaleLabel = nullptr;
  QDoubleSpinBox* m_scale = nullptr;
};

} // namespace mitcad::sketch
