// SPDX-License-Identifier: MIT
// Nonlinear results in the Simulate workspace (mitcad#3279): see NonlinearSteps.hpp.
#include "NonlinearSteps.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QCoreApplication>
#include <QJsonValue>

namespace mitcad::simulate {

QString percentText(double factor) {
  const double value = std::round(factor * 10000.0) / 100.0;
  return QCoreApplication::translate("SimulationSteps", "%1 %").arg(QString::number(value, 'g', 6));
}

QString stepLabel(const QJsonObject& step) {
  const QString name = step.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    return QString();
  }
  return QCoreApplication::translate("SimulationSteps", "%1: %2")
      .arg(name, percentText(step.value(QStringLiteral("factor")).toDouble()));
}

namespace {

QString residualsText(const QJsonArray& residuals) {
  QStringList values;
  for (const QJsonValue& value : residuals) {
    // A residual that grew without bound comes as null.
    values << (value.isDouble() ? QString::number(value.toDouble(), 'g', 3) : QStringLiteral("∞"));
  }
  return values.join(QStringLiteral(", "));
}

} // namespace

QStringList convergenceLines(const QJsonObject& nonlinear) {
  QStringList lines;
  for (const QJsonValue& value : nonlinear.value(QStringLiteral("history")).toArray()) {
    const QJsonObject increment = value.toObject();
    const QJsonArray residuals = increment.value(QStringLiteral("residuals")).toArray();
    const QString from = percentText(increment.value(QStringLiteral("from")).toDouble());
    const QString to = percentText(increment.value(QStringLiteral("to")).toDouble());
    // The first residual is the one before any correction.
    const int iterations = std::max(0, static_cast<int>(residuals.size()) - 1);
    if (increment.value(QStringLiteral("converged")).toBool()) {
      lines << QCoreApplication::translate("SimulationSteps", "%1 to %2: %n iteration(s), residuals %3", nullptr,
                                           iterations)
                   .arg(from, to, residualsText(residuals));
    } else {
      lines << QCoreApplication::translate("SimulationSteps", "%1 to %2: did not converge, residuals %3")
                   .arg(from, to, residualsText(residuals));
    }
  }
  return lines;
}

QStringList curveLines(const QJsonArray& curve, const QuantityUnit& length) {
  QStringList lines;
  for (const QJsonValue& value : curve) {
    const QJsonObject point = value.toObject();
    const double size = toShown(point.value(QStringLiteral("magnitude")).toDouble(), length);
    lines << QCoreApplication::translate("SimulationSteps", "%1: %2 %3")
                 .arg(percentText(point.value(QStringLiteral("factor")).toDouble()), QString::number(size, 'g', 4),
                      length.name);
  }
  return lines;
}

NoteChart curveChart(const QJsonArray& curve, const QuantityUnit& length) {
  NoteChart chart;
  if (curve.isEmpty()) {
    return chart;
  }
  chart.xTitle = QCoreApplication::translate("SimulationSteps", "Displacement (%1)").arg(length.name);
  chart.yTitle = QCoreApplication::translate("SimulationSteps", "Load (%)");
  chart.points.emplace_back(0.0, 0.0);
  for (const QJsonValue& value : curve) {
    const QJsonObject point = value.toObject();
    chart.points.emplace_back(toShown(point.value(QStringLiteral("magnitude")).toDouble(), length),
                              100.0 * point.value(QStringLiteral("factor")).toDouble());
  }
  return chart;
}

QStringList strengthLines(const QJsonObject& resultsCase, const QuantityUnit& stress) {
  QStringList lines;
  const QJsonObject largest = resultsCase.value(QStringLiteral("max_von_mises")).toObject();
  const QJsonValue strength = largest.value(QStringLiteral("tensile_strength"));
  const double value = largest.value(QStringLiteral("value")).toDouble();
  if (strength.isDouble() && strength.toDouble() > 0.0) {
    const auto shown = [&stress](double model) { return QString::number(toShown(model, stress), 'g', 4); };
    lines << QCoreApplication::translate("SimulationSteps",
                                         "Largest von Mises stress %1 %2: %3 % of the tensile strength there (%4 %2)")
                 .arg(shown(value), stress.name, QString::number(100.0 * value / strength.toDouble(), 'f', 1),
                      shown(strength.toDouble()));
  }
  const QJsonValue factor = resultsCase.value(QStringLiteral("min_tensile_factor")).toObject().value(QStringLiteral("value"));
  if (factor.isDouble()) {
    lines << QCoreApplication::translate("SimulationSteps", "Lowest tensile strength over the stress: %1")
                 .arg(QString::number(factor.toDouble(), 'g', 3));
  }
  return lines;
}

QString stepsLog(const QString& study, const QJsonObject& nonlinear) {
  const QJsonArray steps = nonlinear.value(QStringLiteral("steps")).toArray();
  const double last = steps.isEmpty() ? 0.0 : steps.last().toObject().value(QStringLiteral("factor")).toDouble();
  const QString reached = QStringLiteral("Simulation steps of %1: %2 kept to %3 %")
                              .arg(study)
                              .arg(steps.size())
                              .arg(QString::number(std::round(last * 10000.0) / 100.0, 'g', 6));
  const QString stopped = nonlinear.value(QStringLiteral("stopped")).toString();
  return stopped.isEmpty() ? reached + QStringLiteral(", completed") : reached + QStringLiteral(", stopped: ") + stopped;
}

StepAnimation::StepAnimation(std::vector<ResultsMesh> steps) {
  if (steps.size() < 2 ||
      std::any_of(steps.begin(), steps.end(), [](const ResultsMesh& mesh) { return mesh.empty(); })) {
    return;
  }
  double low = steps.front().min;
  double high = steps.front().max;
  for (const ResultsMesh& mesh : steps) {
    low = std::min(low, mesh.min);
    high = std::max(high, mesh.max);
  }
  for (ResultsMesh& mesh : steps) {
    mesh.min = low;
    mesh.max = high;
  }
  m_steps = std::move(steps);
}

const ResultsMesh& StepAnimation::frame(int tick) const {
  static const ResultsMesh none;
  if (m_steps.empty()) {
    return none;
  }
  // Each step kHold ticks, the last one 2 kHold.
  const int cycle = (count() + 1) * kHold;
  const int at = ((tick % cycle) + cycle) % cycle;
  const int index = std::min(at / kHold, count() - 1);
  return m_steps[static_cast<size_t>(index)];
}

QString StepAnimation::log() const {
  if (m_steps.empty()) {
    return QStringLiteral("Simulation step animation: none");
  }
  return QStringLiteral("Simulation step animation: %1, %2 steps").arg(m_steps.front().study).arg(count());
}

} // namespace mitcad::simulate
