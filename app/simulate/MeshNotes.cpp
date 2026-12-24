// SPDX-License-Identifier: MIT
// The mesh's and the refinement's notes in the Results panel: see
// MeshNotes.hpp.
#include "MeshNotes.hpp"

#include "../framework/ModelMessages.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::simulate {

namespace {

// Elements round a place that are larger than this share of what they were
// did not become finer there (the refinement makes them 0.7 as large).
constexpr double kStayed = 0.84;

// A smaller share left than this is not worth a line.
constexpr double kLeastLeft = 0.0005;

QString lines(const QJsonValue& messages) {
  QStringList shown;
  for (const QJsonValue& message : messages.toArray()) {
    shown << modelMessage(message.toString());
  }
  return shown.join(QLatin1Char('\n'));
}

} // namespace

QStringList convergenceDetails(const QJsonObject& history) {
  QStringList details;
  const QString loadCase = history.value(QStringLiteral("load_case")).toString();
  if (!loadCase.isEmpty()) {
    details << QCoreApplication::translate("SimulationMesh", "Every load case watched; %1 changed the most").arg(loadCase);
  }
  // A peak that keeps rising has no end to be near.
  const QJsonValue left = history.value(QStringLiteral("left"));
  if (left.isDouble() && left.toDouble() >= kLeastLeft && !history.value(QStringLiteral("rising")).toBool()) {
    details << QCoreApplication::translate("SimulationMesh", "Still finer meshes would change it by about %1 %")
                   .arg(QString::number(100.0 * left.toDouble(), 'g', 2));
  }
  return details;
}

QString convergenceWarning(const QJsonObject& history) {
  const QString why = history.value(QStringLiteral("stopped")).toString();
  if (!why.isEmpty()) {
    return QCoreApplication::translate("SimulationMesh",
                                       "A finer mesh could not be solved. The results are of the last one that was: %1")
        .arg(modelMessage(why));
  }
  if (history.value(QStringLiteral("converged")).toBool()) {
    return QString();
  }
  const QJsonArray steps = history.value(QStringLiteral("steps")).toArray();
  const QJsonObject last = steps.at(steps.size() - 1).toObject();
  const QJsonValue change = last.value(QStringLiteral("change"));
  const QJsonValue refined = last.value(QStringLiteral("refined"));
  if (change.isDouble() && change.toDouble() <= history.value(QStringLiteral("tolerance")).toDouble() &&
      refined.isDouble() && refined.toDouble() > kStayed) {
    return QCoreApplication::translate("SimulationMesh",
                                       "The mesh did not become finer where the result is read. Give the faces there a "
                                       "local size in Mesh Settings.");
  }
  return QString();
}

QString meshWarnings(const QJsonObject& results) {
  return lines(results.value(QStringLiteral("mesh")).toObject().value(QStringLiteral("warnings")));
}

QString timeStepWarnings(const QJsonObject& overTime) { return lines(overTime.value(QStringLiteral("warnings"))); }

} // namespace mitcad::simulate
