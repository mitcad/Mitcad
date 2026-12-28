// SPDX-License-Identifier: MIT
// The target Lightest in the panels (mitcad#6645): see LightestInputs.hpp.
#include "LightestInputs.hpp"

#include <cmath>

#include <QCoreApplication>
#include <QtLogging>

#include "../framework/Json.hpp"

namespace mitcad::simulate {
namespace {

// The choice's label, given in English to the panels, which translate it in
// the "Choice" context.
[[maybe_unused]] const char* const kLightestChoices[] = {QT_TRANSLATE_NOOP("Choice", "Lightest")};

// The rows' ids. Topology Settings has another Minimum Safety Factor for
// its other targets (min_safety_factor), where it is not needed.
QString factorId() { return QStringLiteral("lightest_safety_factor"); }
QString displacementId() { return QStringLiteral("max_displacement"); }

QString numberText(double value) { return QString::number(value, 'g', 12); }

} // namespace

QString lightestTarget() { return QStringLiteral("lightest"); }

QPair<QString, QString> lightestChoice() {
  return {lightestTarget(), QStringLiteral("Lightest")};
}

bool isLightest(const QJsonObject& part) {
  const QJsonValue target = part.value(QStringLiteral("target"));
  return target.isString() && target.toString() == lightestTarget();
}

QVector<InputDef> lightestInputs(const std::function<bool(const CommandState&)>& shown) {
  return {
      valueInput(factorId(), QCoreApplication::translate("SimulationLightest", "Minimum Safety Factor"),
                 ValueKind::Unitless, QStringLiteral("2"))
          .withVisible(shown)
          .withTooltip(QCoreApplication::translate(
              "SimulationLightest", "How many times the loads it has to carry before the material gives way")),
      valueInput(displacementId(), QCoreApplication::translate("SimulationLightest", "Largest Displacement"),
                 ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) {
            return QCoreApplication::translate("SimulationLightest", "not limited");
          })
          .withVisible(shown)
          .withTooltip(QCoreApplication::translate(
              "SimulationLightest", "How far the loaded faces may move in any load case; empty: not limited")),
  };
}

void readLightest(CommandState& state, const QJsonObject& part) {
  if (!isLightest(part)) {
    return;
  }
  const QJsonValue factor = part.value(QStringLiteral("min_safety_factor"));
  if (factor.isDouble()) {
    state.setText(factorId(), numberText(factor.toDouble()));
  }
  const QJsonValue displacement = part.value(QStringLiteral("max_displacement"));
  if (displacement.isDouble()) {
    state.setText(displacementId(), numberText(displacement.toDouble()) + QStringLiteral(" mm"));
  }
  // For the UI tests: "Simulation lightest rows: safety factor 2, displacement
  // none".
  qInfo().noquote() << QStringLiteral("Simulation lightest rows: safety factor %1, displacement %2")
                           .arg(factor.isDouble() ? numberText(factor.toDouble()) : state.text(factorId()),
                                displacement.isDouble() ? numberText(displacement.toDouble())
                                                        : QStringLiteral("none"));
}

Built checkLightest(const CommandState& state) {
  const double factor = state.value(factorId());
  if (state.text(factorId()).trimmed().isEmpty() || !std::isfinite(factor) || factor <= 0.0) {
    return Built::failure(
        QCoreApplication::translate("SimulationLightest", "Type the safety factor it has to have, above 0."),
        factorId());
  }
  const double displacement = state.value(displacementId());
  if (!state.text(displacementId()).trimmed().isEmpty() && !(std::isfinite(displacement) && displacement > 0.0)) {
    return Built::failure(
        QCoreApplication::translate("SimulationLightest", "The largest displacement must be above 0, or left empty."),
        displacementId());
  }
  return Built::of(QJsonObject());
}

void writeLightest(const CommandState& state, QJsonObject& part) {
  part.insert(QStringLiteral("target"), lightestTarget());
  part.insert(QStringLiteral("min_safety_factor"), state.value(factorId()));
  if (state.text(displacementId()).trimmed().isEmpty()) {
    part.remove(QStringLiteral("max_displacement"));
  } else {
    part.insert(QStringLiteral("max_displacement"), state.value(displacementId()));
  }
}

} // namespace mitcad::simulate
