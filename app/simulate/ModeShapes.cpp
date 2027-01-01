// SPDX-License-Identifier: MIT
// Modal and buckling results in the Simulate workspace (mitcad#3276): see
// ModeShapes.hpp.
#include "ModeShapes.hpp"

#include "SimulationUnits.hpp"

#include <cmath>
#include <cstddef>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QJsonArray>

namespace mitcad::simulate {
namespace {

std::vector<float> coordinates(const QJsonValue& list) {
  const QJsonArray values = list.toArray();
  std::vector<float> read;
  read.reserve(static_cast<std::size_t>(values.size()));
  for (const QJsonValue& value : values) {
    read.push_back(static_cast<float>(value.toDouble()));
  }
  return read;
}

} // namespace

QString modeLabel(const QJsonObject& mode) {
  const QString name = mode.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    return QString();
  }
  if (mode.contains(QStringLiteral("multiplier"))) {
    const QString value = threeDigits(mode.value(QStringLiteral("multiplier")).toDouble());
    return mode.value(QStringLiteral("reversed")).toBool()
               ? QCoreApplication::translate("SimulationModes", "%1: ×%2, reversed").arg(name, value)
               : QCoreApplication::translate("SimulationModes", "%1: ×%2").arg(name, value);
  }
  const QString frequency =
      withUnit(threeDigits(mode.value(QStringLiteral("frequency")).toDouble()), QStringLiteral("Hz"));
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
                 .arg(threeDigits(followed));
  }
  if (results.value(QStringLiteral("analysis")).toString() == QStringLiteral("buckling")) {
    lines << QCoreApplication::translate(
        "SimulationModes",
        "The multipliers are upper bounds, for a perfect shape that does not yield. Thin shells often buckle at a third of them.");
  }
  const QJsonObject first = results.value(QStringLiteral("yields_first")).toObject();
  if (!first.isEmpty()) {
    //: %1 a body, %2 how many times the loads.
    lines << QCoreApplication::translate("SimulationModes",
                                         "%1 yields first, at its most stressed place from about ×%2.")
                 .arg(first.value(QStringLiteral("body")).toString(),
                      threeDigits(first.value(QStringLiteral("multiplier")).toDouble()));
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
  // Nor is a node read where it does not stay (mitcad#8205).
  m_deformed.elements.clear();
  m_swing = swing;
}

ModeAnimation ModeAnimation::phased(const QJsonObject& motion, const ResultsMesh& shown) {
  ModeAnimation animation;
  std::vector<float> rest = coordinates(motion.value(QStringLiteral("points")));
  std::vector<float> re = coordinates(motion.value(QStringLiteral("re")));
  std::vector<float> im = coordinates(motion.value(QStringLiteral("im")));
  if (shown.empty() || rest.size() != shown.points.size() || re.size() != rest.size() || im.size() != rest.size()) {
    return animation;
  }
  animation.m_rest = std::move(rest);
  animation.m_re = std::move(re);
  animation.m_im = std::move(im);
  animation.m_deformed = shown;
  animation.m_deformed.showMarkers = false;
  return animation;
}

ModeAnimation ModeAnimation::pulsed(const std::vector<float>& re, const std::vector<float>& im, double size,
                                    const ResultsMesh& shown) {
  ModeAnimation animation;
  if (shown.empty() || re.size() != static_cast<std::size_t>(shown.vertices()) || im.size() != re.size()) {
    return animation;
  }
  const auto scaled = [size](const std::vector<float>& values) {
    std::vector<float> out;
    out.reserve(values.size());
    for (const float value : values) {
      out.push_back(static_cast<float>(size * static_cast<double>(value)));
    }
    return out;
  };
  animation.m_valueRe = scaled(re);
  animation.m_valueIm = scaled(im);
  animation.m_deformed = shown;
  animation.m_deformed.showMarkers = false;
  return animation;
}

ResultsMesh ModeAnimation::frame(double phase) const {
  ResultsMesh mesh = m_deformed;
  if (empty()) {
    return mesh;
  }
  const double angle = 2.0 * 3.14159265358979323846 * phase;
  if (!m_valueRe.empty()) {
    const auto along = static_cast<float>(std::cos(angle));
    const auto across = static_cast<float>(std::sin(angle));
    mesh.values.resize(m_valueRe.size());
    for (std::size_t i = 0; i < m_valueRe.size(); ++i) {
      mesh.values[i] = along * m_valueRe[i] - across * m_valueIm[i];
    }
    return mesh;
  }
  if (!m_re.empty()) {
    const double along = m_deformed.scale * std::cos(angle);
    const double across = m_deformed.scale * std::sin(angle);
    for (std::size_t i = 0; i < mesh.points.size(); ++i) {
      mesh.points[i] = static_cast<float>(static_cast<double>(m_rest[i]) + along * static_cast<double>(m_re[i]) -
                                          across * static_cast<double>(m_im[i]));
    }
    return mesh;
  }
  const double swing = m_swing ? std::sin(angle) : 0.5 * (1.0 - std::cos(angle));
  for (std::size_t i = 0; i < mesh.points.size(); ++i) {
    const double rest = static_cast<double>(m_rest[i]);
    const double moved = static_cast<double>(m_deformed.points[i]);
    mesh.points[i] = static_cast<float>(rest + swing * (moved - rest));
  }
  mesh.glyphs = m_deformed.glyphs.between(m_restGlyphs, static_cast<float>(swing));
  mesh.scene.movePath(swing);
  return mesh;
}

QString ModeAnimation::log() const {
  if (empty()) {
    return QStringLiteral("Simulation animation: none");
  }
  // A vibration study has no load cases (mitcad#6852).
  const QString shown = m_deformed.loadCase.isEmpty()
                            ? m_deformed.study
                            : QStringLiteral("%1 %2").arg(m_deformed.study, m_deformed.loadCase);
  return QStringLiteral("Simulation animation: %1, %2 vertices").arg(shown).arg(m_deformed.vertices());
}

} // namespace mitcad::simulate
