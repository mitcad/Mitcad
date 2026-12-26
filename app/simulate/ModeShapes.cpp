// SPDX-License-Identifier: MIT
// Modal and buckling results in the Simulate workspace (mitcad#3276): see
// ModeShapes.hpp.
#include "ModeShapes.hpp"

#include "SimulationUnits.hpp"

#include <cmath>
#include <cstddef>

#include <QCoreApplication>

namespace mitcad::simulate {

QString modeLabel(const QJsonObject& mode) {
  const QString name = mode.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    return QString();
  }
  if (mode.contains(QStringLiteral("multiplier"))) {
    const QString value = QString::number(mode.value(QStringLiteral("multiplier")).toDouble(), 'g', 3);
    return mode.value(QStringLiteral("reversed")).toBool()
               ? QCoreApplication::translate("SimulationModes", "%1: ×%2, reversed").arg(name, value)
               : QCoreApplication::translate("SimulationModes", "%1: ×%2").arg(name, value);
  }
  const QString frequency =
      withUnit(QString::number(mode.value(QStringLiteral("frequency")).toDouble(), 'g', 3), QStringLiteral("Hz"));
  return mode.value(QStringLiteral("rigid")).toBool()
             //: %1 the mode, %2 its frequency with its unit ("0 Hz").
             ? QCoreApplication::translate("SimulationModes", "%1: %2, rigid").arg(name, frequency)
             //: %1 the mode, %2 its frequency with its unit ("52.2 Hz").
             : QCoreApplication::translate("SimulationModes", "%1: %2").arg(name, frequency);
}

QStringList bucklingLines(const QJsonObject& results) {
  QStringList lines;
  const double followed = results.value(QStringLiteral("no_multiplier_up_to")).toDouble();
  if (followed > 0.0) {
    lines << QCoreApplication::translate("SimulationModes", "No buckling in the direction of the loads up to ×%1.")
                 .arg(QString::number(followed, 'g', 3));
  }
  if (results.value(QStringLiteral("analysis")).toString() == QStringLiteral("buckling")) {
    lines << QCoreApplication::translate(
        "SimulationModes",
        "The multipliers are upper bounds, for a perfect shape that does not yield. Thin shells often buckle at a third of them.");
  }
  return lines;
}

ModeAnimation::ModeAnimation(const ResultsMesh& rest, const ResultsMesh& deformed, bool swing) {
  if (rest.empty() || deformed.empty() || rest.points.size() != deformed.points.size() ||
      rest.triangles != deformed.triangles) {
    return;
  }
  m_rest = rest.points;
  m_deformed = deformed;
  m_restGlyphs = rest.glyphs;
  m_deformed.glyphs.size = deformed.glyphs.symbolSize();
  // The markers stay at the deformed places: not drawn while it moves.
  m_deformed.showMarkers = false;
  m_swing = swing;
}

ResultsMesh ModeAnimation::frame(double phase) const {
  ResultsMesh mesh = m_deformed;
  if (empty()) {
    return mesh;
  }
  const double angle = 2.0 * 3.14159265358979323846 * phase;
  const double swing = m_swing ? std::sin(angle) : 0.5 * (1.0 - std::cos(angle));
  for (std::size_t i = 0; i < mesh.points.size(); ++i) {
    const double rest = static_cast<double>(m_rest[i]);
    const double moved = static_cast<double>(m_deformed.points[i]);
    mesh.points[i] = static_cast<float>(rest + swing * (moved - rest));
  }
  mesh.glyphs = m_deformed.glyphs.between(m_restGlyphs, static_cast<float>(swing));
  return mesh;
}

QString ModeAnimation::log() const {
  if (empty()) {
    return QStringLiteral("Simulation animation: none");
  }
  return QStringLiteral("Simulation animation: %1 %2, %3 vertices")
      .arg(m_deformed.study, m_deformed.loadCase)
      .arg(m_deformed.vertices());
}

} // namespace mitcad::simulate
